//! Frame pacing of `0x558880`: 30 frames/s display cap, accumulator in 1/30 s slices, 2 ticks of 1/60 s per slice.

/// Display slice, constant `0xba0c14` [obs].
pub const SLICE: f32 = 1.0 / 30.0;
/// Fixed simulation step, constant `0xba0d20` [obs].
pub const STEP: f32 = 1.0 / 60.0;
/// Cap of the measured real frame time (`0x50cf60`) [obs].
pub const REAL_DT_CAP: f32 = 0.2;
/// `NetTemp/TickRateMax`, static value in the file [obs].
pub const TICK_RATE_MAX: u32 = 10;
pub const TICKS_PER_SLICE: u32 = 2;
/// `lag >= 5` triggers `Sleep(5)` [obs].
pub const LAG_SLEEP_THRESHOLD: u32 = 5;
pub const LAG_SLEEP_MS: u32 = 5;

/// What one frame must do; `sleep_ms` is a `Sleep` before the pump.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FramePlan {
    pub sleep_ms: u32,
    pub ticks: u32,
}

/// Accumulator and lag counter; only this type touches them, so a game-state change never resets them [obs].
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FrameLoop {
    acc: f32,
    lag: u32,
}

impl FrameLoop {
    pub fn accumulator(&self) -> f32 {
        self.acc
    }

    /// `raw_dt` is the real time since the previous call, in seconds. No catch-up beyond the clamp.
    pub fn plan(&mut self, raw_dt: f32, tick_rate_max: u32) -> FramePlan {
        self.acc += raw_dt.min(REAL_DT_CAP);
        let (mut ticks, mut sleep_ms) = (0, 0);
        if self.acc >= SLICE {
            while self.acc >= SLICE {
                ticks += TICKS_PER_SLICE;
                self.acc -= SLICE;
                self.lag += 1;
            }
        } else {
            self.lag = 0;
            sleep_ms = ((SLICE - self.acc) * 1000.0) as u32;
            self.acc -= SLICE;
            ticks = TICKS_PER_SLICE;
        }
        if self.lag >= LAG_SLEEP_THRESHOLD {
            sleep_ms = LAG_SLEEP_MS;
        }
        FramePlan { sleep_ms, ticks: ticks.clamp(1, tick_rate_max.max(1)) }
    }

    /// One frame: pace, pump inputs once, update, then render once.
    pub fn frame<H: FrameHost>(&mut self, raw_dt: f32, tick_rate_max: u32, host: &mut H) -> FramePlan {
        let plan = self.plan(raw_dt, tick_rate_max);
        if plan.sleep_ms > 0 {
            host.sleep_ms(plan.sleep_ms);
        }
        host.pump();
        host.update(plan.ticks);
        host.render();
        plan
    }
}

pub trait FrameHost {
    fn sleep_ms(&mut self, ms: u32);
    fn pump(&mut self);
    fn update(&mut self, ticks: u32);
    fn render(&mut self);
}

/// Tick-count overrides applied in `0x4b4f90` after the frame loop's clamp.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TickOverrides {
    /// `NetTemp/FixTickRate` (`0xd66b38`): replaces the count when > 0 [obs].
    pub fix_tick_rate: i32,
    /// `Force Num Ticks from Replay Inputs` (`0x4b4f90`): the replay imposes its count [obs].
    pub replay_ticks: Option<u32>,
    /// Single-local-player case imposing 1 tick [inf on the condition].
    pub single_player_one_tick: bool,
}

impl TickOverrides {
    // TODO [?]: relative priority of the three overrides is not measured; this order is a guess.
    pub fn apply(&self, ticks: u32) -> u32 {
        let mut t = ticks;
        if self.fix_tick_rate > 0 {
            t = self.fix_tick_rate as u32;
        }
        if let Some(r) = self.replay_ticks {
            t = r;
        }
        if self.single_player_one_tick {
            t = 1;
        }
        t
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ticks_for(dt: f32) -> u32 {
        FrameLoop::default().plan(dt, TICK_RATE_MAX).ticks
    }

    #[test]
    fn chapter_table() {
        assert_eq!(ticks_for(0.0167), 2);
        assert_eq!(ticks_for(0.0333), 2);
        assert_eq!(ticks_for(0.045), 2);
        assert_eq!(ticks_for(0.09), 4);
        assert_eq!(ticks_for(0.2), 10);
        assert_eq!(ticks_for(5.0), 10);
    }

    #[test]
    fn fast_frame_sleeps_to_slice() {
        let p = FrameLoop::default().plan(0.0167, TICK_RATE_MAX);
        assert_eq!(p.sleep_ms, 16);
    }

    #[test]
    fn leftover_stays_in_accumulator() {
        let mut l = FrameLoop::default();
        l.plan(0.045, TICK_RATE_MAX);
        assert!((l.accumulator() - (0.045 - SLICE)).abs() < 1e-6);
    }

    #[test]
    fn ticks_even_below_cap_and_clamped_to_one() {
        for ms in 1..200 {
            let t = ticks_for(ms as f32 / 1000.0);
            assert!(t.is_multiple_of(2) || t == TICK_RATE_MAX, "{ms} ms -> {t}");
        }
        assert_eq!(FrameLoop::default().plan(0.1, 1).ticks, 1);
    }

    #[test]
    fn slice_sleeps_make_no_catch_up() {
        let mut l = FrameLoop::default();
        l.plan(10.0, TICK_RATE_MAX);
        assert!(l.accumulator() < SLICE);
    }

    #[test]
    fn lag_sleep_after_five_slow_frames() {
        let mut l = FrameLoop::default();
        let sleeps: Vec<u32> = (0..6).map(|_| l.plan(0.034, TICK_RATE_MAX).sleep_ms).collect();
        assert_eq!(sleeps[..4], [0, 0, 0, 0]);
        assert_eq!(sleeps[4..], [LAG_SLEEP_MS, LAG_SLEEP_MS]);
        assert!(l.plan(0.0, TICK_RATE_MAX).sleep_ms > LAG_SLEEP_MS);
    }

    #[test]
    fn overrides() {
        let o = TickOverrides::default();
        assert_eq!(o.apply(4), 4);
        assert_eq!(TickOverrides { fix_tick_rate: 3, ..o }.apply(4), 3);
        assert_eq!(TickOverrides { fix_tick_rate: -1, ..o }.apply(4), 4);
        assert_eq!(TickOverrides { replay_ticks: Some(6), ..o }.apply(4), 6);
        assert_eq!(TickOverrides { single_player_one_tick: true, ..o }.apply(4), 1);
    }
}
