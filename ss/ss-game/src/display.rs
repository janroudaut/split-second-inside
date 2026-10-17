//! Display-rate setting of decision C9: the simulation keeps its fixed 1/60 s step, the display runs at 30 (original) or above.

use crate::clock::{FrameLoop, REAL_DT_CAP, STEP};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum DisplayRate {
    /// The original pacing, bit for bit (`FrameLoop`).
    #[default]
    Hz30,
    Hz60,
    Hz120,
    Hz240,
    Uncapped,
}

impl DisplayRate {
    /// Rate class for an arbitrary target (`None` = unbounded or vsync-locked): only 30 Hz changes the tick logic, every other
    /// rate shares the 1/60 s accumulator (the platform paces; `sleep_ms` is advisory).
    pub fn for_target(target_hz: Option<f64>) -> Self {
        match target_hz {
            None => DisplayRate::Uncapped,
            Some(h) if (h - 30.0).abs() <= 0.15 => DisplayRate::Hz30,
            Some(_) => DisplayRate::Hz60,
        }
    }

    fn interval(self) -> Option<f64> {
        match self {
            DisplayRate::Hz30 => Some(1.0 / 30.0),
            DisplayRate::Hz60 => Some(1.0 / 60.0),
            DisplayRate::Hz120 => Some(1.0 / 120.0),
            DisplayRate::Hz240 => Some(1.0 / 240.0),
            DisplayRate::Uncapped => None,
        }
    }
}

/// Tolerance on the accumulator so that four 1/240 s frames make one tick despite float rounding.
const EPS: f64 = 1e-6;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DisplayPlan {
    /// Advisory `Sleep` before the frame; the platform skips it when vsync paces the frame.
    pub sleep_ms: u32,
    /// Simulation ticks to run; 0 is legal above 30 Hz (render only).
    pub ticks: u32,
    /// Fraction of the next tick already elapsed; 1 at 30 Hz (the latest state is drawn).
    pub alpha: f32,
}

pub trait DisplayHost {
    fn sleep_ms(&mut self, ms: u32);
    fn pump(&mut self);
    fn update(&mut self, ticks: u32);
    fn render(&mut self, alpha: f32);
}

#[derive(Clone, Copy, Debug, Default)]
pub struct DisplayLoop {
    rate: DisplayRate,
    legacy: FrameLoop,
    acc: f64,
}

impl DisplayLoop {
    pub fn new(rate: DisplayRate) -> Self {
        Self { rate, ..Self::default() }
    }

    pub fn rate(&self) -> DisplayRate {
        self.rate
    }

    /// Resets the accumulators.
    pub fn set_rate(&mut self, rate: DisplayRate) {
        *self = Self::new(rate);
    }

    /// `raw_dt`: real seconds since the previous call. Real time is capped at 0.2 s and never caught up, as in the original.
    pub fn plan(&mut self, raw_dt: f32, tick_rate_max: u32) -> DisplayPlan {
        if self.rate == DisplayRate::Hz30 {
            let p = self.legacy.plan(raw_dt, tick_rate_max);
            return DisplayPlan { sleep_ms: p.sleep_ms, ticks: p.ticks, alpha: 1.0 };
        }
        let dt = raw_dt.min(REAL_DT_CAP) as f64;
        self.acc += dt;
        let step = STEP as f64;
        let mut ticks = 0u32;
        while self.acc >= step - EPS {
            self.acc -= step;
            ticks += 1;
        }
        self.acc = self.acc.max(0.0);
        let sleep_ms = self.rate.interval().map_or(0, |i| ((i - dt).max(0.0) * 1000.0) as u32);
        DisplayPlan { sleep_ms, ticks: ticks.min(tick_rate_max.max(1)), alpha: (self.acc / step) as f32 }
    }

    /// One frame: pace, pump inputs, update when ticks are due, then render once with `alpha`.
    pub fn frame<H: DisplayHost>(&mut self, raw_dt: f32, tick_rate_max: u32, host: &mut H) -> DisplayPlan {
        let plan = self.plan(raw_dt, tick_rate_max);
        if plan.sleep_ms > 0 {
            host.sleep_ms(plan.sleep_ms);
        }
        host.pump();
        if plan.ticks > 0 {
            host.update(plan.ticks);
        }
        host.render(plan.alpha);
        plan
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clock::TICK_RATE_MAX;

    fn run(rate: DisplayRate, dt: f32, frames: usize) -> Vec<DisplayPlan> {
        let mut l = DisplayLoop::new(rate);
        (0..frames).map(|_| l.plan(dt, TICK_RATE_MAX)).collect()
    }

    #[test]
    fn hz30_is_the_original_loop() {
        let mut a = DisplayLoop::new(DisplayRate::Hz30);
        let mut b = FrameLoop::default();
        for dt in [0.0167, 0.045, 0.09, 0.0, 5.0, 0.034] {
            let (p, q) = (a.plan(dt, TICK_RATE_MAX), b.plan(dt, TICK_RATE_MAX));
            assert_eq!((p.sleep_ms, p.ticks, p.alpha), (q.sleep_ms, q.ticks, 1.0));
        }
    }

    #[test]
    fn hz240_renders_four_times_per_tick() {
        let p = run(DisplayRate::Hz240, 1.0 / 240.0, 8);
        let ticks: Vec<u32> = p.iter().map(|x| x.ticks).collect();
        assert_eq!(ticks, [0, 0, 0, 1, 0, 0, 0, 1]);
        let alphas: Vec<f32> = p.iter().take(4).map(|x| x.alpha).collect();
        for (a, e) in alphas.iter().zip([0.25, 0.5, 0.75, 0.0]) {
            assert!((a - e).abs() < 1e-3, "{alphas:?}");
        }
    }

    #[test]
    fn long_runs_keep_the_ratio() {
        for (rate, per_tick) in [(DisplayRate::Hz60, 1.0), (DisplayRate::Hz120, 2.0), (DisplayRate::Hz240, 4.0)] {
            let dt = 1.0 / (60.0 * per_tick as f32);
            let n = (600.0 * per_tick) as usize;
            let total: u32 = run(rate, dt, n).iter().map(|p| p.ticks).sum();
            assert!((total as i32 - 600).abs() <= 1, "{rate:?} {total}");
        }
    }

    #[test]
    fn hz60_runs_one_tick_per_frame() {
        assert!(run(DisplayRate::Hz60, 1.0 / 60.0, 10).iter().all(|p| p.ticks == 1));
    }

    #[test]
    fn real_dt_cap_and_no_catch_up() {
        let mut l = DisplayLoop::new(DisplayRate::Hz120);
        let p = l.plan(10.0, TICK_RATE_MAX);
        assert_eq!(p.ticks, TICK_RATE_MAX);
        assert!(p.alpha < 1.0);
        assert_eq!(l.plan(0.0, TICK_RATE_MAX).ticks, 0);
        assert_eq!(l.plan(0.0, TICK_RATE_MAX).alpha, p.alpha);
    }

    #[test]
    fn uncapped_never_sleeps_and_alpha_follows_time() {
        let p = run(DisplayRate::Uncapped, 0.001, 20);
        assert!(p.iter().all(|x| x.sleep_ms == 0));
        assert_eq!(p.iter().map(|x| x.ticks).sum::<u32>(), 1);
        assert!((p[19].alpha - (0.020 - 1.0 / 60.0) * 60.0).abs() < 1e-2);
    }

    #[test]
    fn sleep_hint_fills_the_interval_and_alpha_ignores_it() {
        let p = DisplayLoop::new(DisplayRate::Hz120).plan(0.002, TICK_RATE_MAX);
        assert_eq!(p.sleep_ms, 6);
        let slow = run(DisplayRate::Hz120, 0.02, 1)[0];
        assert_eq!(slow.sleep_ms, 0);
    }

    #[test]
    fn target_classes() {
        assert_eq!(DisplayRate::for_target(Some(30.0)), DisplayRate::Hz30);
        assert_eq!(DisplayRate::for_target(Some(144.0)), DisplayRate::Hz60);
        assert_eq!(DisplayRate::for_target(Some(239.76)), DisplayRate::Hz60);
        assert_eq!(DisplayRate::for_target(None), DisplayRate::Uncapped);
        let ticks: u32 = run(DisplayRate::for_target(Some(144.0)), 1.0 / 144.0, 144).iter().map(|p| p.ticks).sum();
        assert!((59..=60).contains(&ticks), "{ticks}");
    }

    struct Rec(Vec<String>);
    impl DisplayHost for Rec {
        fn sleep_ms(&mut self, _: u32) {}
        fn pump(&mut self) {
            self.0.push("pump".into());
        }
        fn update(&mut self, t: u32) {
            self.0.push(format!("update{t}"));
        }
        fn render(&mut self, _: f32) {
            self.0.push("render".into());
        }
    }

    #[test]
    fn frame_order_skips_update_without_ticks() {
        let mut h = Rec(vec![]);
        let mut l = DisplayLoop::new(DisplayRate::Hz120);
        l.frame(1.0 / 120.0, TICK_RATE_MAX, &mut h);
        l.frame(1.0 / 120.0, TICK_RATE_MAX, &mut h);
        assert_eq!(h.0, ["pump", "render", "pump", "update1", "render"]);
    }
}
