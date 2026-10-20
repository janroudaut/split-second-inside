//! The Time Based variant of `cElimination` (docs/51 section 3): every window the worst-placed racers are flagged and, after a short delay, eliminated.
//! `pre_update` is `0x4443a0` (arm and fire, once per logic frame), `update_racer` is the time-based part of `0x4444f0` (once per racer).
//! Position Based (`0xd6ba28`), Cross Finish Line (`0xd6ba29`) and Lapped Car Elimination (`0xd6ba2a`) are off in every shipped setup and are not ported.
use crate::setup::Setup;

/// Seconds of remaining window under which a racer in the zone is warned (`0xbc1bbc`).
pub const WARNING_S: f32 = 10.0;

#[derive(Clone, Debug, PartialEq)]
pub struct Config {
    pub time_based: bool,
    /// Race time after which the first window may start (`0xd6ba24`).
    pub start_delay: f32,
    /// `Elimination Time 1..7` (`0xd6ba04..0xd6ba1c`), seconds.
    pub times: [f32; 7],
    /// `Delay before player is eliminated` (`0xd6ba4c`).
    pub delay: f32,
    /// Variants that the port does not run; a setup that enables one is refused by [`Config::from_setup`].
    pub unported: Vec<&'static str>,
}

impl Config {
    pub fn from_setup(s: &Setup) -> Config {
        let mut times = [30.0; 7];
        for (i, t) in times.iter_mut().enumerate() {
            *t = s.num("Logic/Elimination/Time Based", &format!("Elimination Time {}", i + 1)).unwrap_or(30.0);
        }
        let unported = [("Logic/Elimination/Position Based", "Position Based"), ("Logic/Elimination/Cross Finish Line", "Cross Finish Line")]
            .iter()
            .filter(|(g, _)| s.flag(g, "Enabled"))
            .map(|&(_, n)| n)
            .chain(s.flag("Logic/Elimination", "Lapped Car Elimination Enabled").then_some("Lapped Car Elimination"))
            .collect();
        Config {
            time_based: s.flag("Logic/Elimination/Time Based", "Enabled"),
            start_delay: s.num("Logic/Elimination/Time Based", "Start Time Delay").unwrap_or(0.0),
            times,
            delay: s.num("Logic/Elimination", "Delay before player is eliminated").unwrap_or(1.0),
            unported,
        }
    }
}

/// Warning state shown to a racer (output `+0x18`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Danger {
    Safe,
    /// Next to the zone.
    Near,
    /// In the zone: the window ends with this racer out.
    In,
}

/// Per-racer output of the component (`cEliminationOutput`) and its private countdown.
#[derive(Clone, Debug, PartialEq)]
pub struct Racer {
    /// Output `+0x5`.
    pub eliminated: bool,
    /// `+0x14`: flagged, the delay is running (or already out).
    pub flagged: bool,
    pending: bool,
    delay_left: f32,
    /// `+0xc`: seconds left in the window.
    pub remaining: f32,
    /// `+0x10`: `remaining` of the previous frame.
    pub prev_remaining: f32,
    /// `+0x8`: racers with a rank at or past this are out when the window ends.
    pub target: i32,
    pub danger: Danger,
}

impl Racer {
    /// The sound this frame owes the racer if it is a local player (`crate::sound::cue`).
    pub fn cue(&self) -> Option<crate::sound::Cue> {
        crate::sound::cue(self.prev_remaining, self.remaining, self.danger == Danger::In)
    }

    fn new() -> Racer {
        Racer { eliminated: false, flagged: false, pending: false, delay_left: 0.0, remaining: -1.0, prev_remaining: -1.0, target: -1, danger: Danger::Safe }
    }
}

#[derive(Clone, Debug)]
pub struct Elimination {
    pub cfg: Config,
    /// `0xd6ba34`: windows started so far, at most 7.
    pub idx: usize,
    /// `0xd6ba44`: length of the window in progress, 0 when none.
    pub timer: f32,
    /// `0xd6ba3c`: race time at which the window started.
    pub start: f32,
    /// `0xd6ba38`: the window ended on this frame.
    pub fire: bool,
    pub racers: Vec<Racer>,
}

impl Elimination {
    pub fn new(cfg: Config, racers: usize) -> Elimination {
        Elimination { cfg, idx: 0, timer: 0.0, start: 0.0, fire: false, racers: vec![Racer::new(); racers] }
    }

    /// `0x4443a0`: clears the fire flag, then arms the next window when none runs and fires the running one when its time is up. The window after a fire
    /// is armed on the next call, so a window lasts its table time plus up to one frame.
    pub fn pre_update(&mut self, now: f32) {
        self.fire = false;
        if !self.cfg.time_based || now <= self.cfg.start_delay {
            return;
        }
        if self.timer == 0.0 {
            if self.idx + 1 < self.racers.len() {
                self.start = now;
                self.timer = self.cfg.times[self.idx];
                self.idx = (self.idx + 1).min(7);
            }
        } else if now - self.start >= self.timer {
            self.fire = true;
            self.timer = 0.0;
        }
    }

    /// Racers still in the race.
    pub fn alive(&self) -> usize {
        self.racers.iter().filter(|r| !r.eliminated).count()
    }

    /// The time-based part of `0x4444f0` for racer `me` of 0-based rank `rank`; `dt` is the logic frame time.
    pub fn update_racer(&mut self, me: usize, now: f32, rank: usize, dt: f32) {
        if !self.cfg.time_based {
            return;
        }
        let (timer, start, fire, n, idx, delay) = (self.timer, self.start, self.fire, self.racers.len(), self.idx, self.cfg.delay);
        let r = &mut self.racers[me];
        r.prev_remaining = r.remaining;
        let rank = rank as i32;
        if timer > 0.0 {
            r.remaining = (timer - (now - start)).max(0.0);
            r.target = n as i32 - idx as i32;
        }
        if fire && rank >= r.target {
            r.pending = true;
            r.delay_left = delay;
        }
        if r.eliminated {
            r.flagged = true;
            return;
        }
        r.danger = if WARNING_S > r.remaining && timer > 0.0 {
            if rank >= r.target {
                Danger::In
            } else if rank >= r.target - 1 {
                Danger::Near
            } else {
                Danger::Safe
            }
        } else {
            Danger::Safe
        };
        if r.pending {
            r.flagged = true;
            r.delay_left -= dt;
            if r.delay_left < 0.0 {
                r.eliminated = true;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg() -> Config {
        Config { time_based: true, start_delay: 0.0, times: [60.0, 20.0, 20.0, 20.0, 20.0, 20.0, 20.0], delay: 0.1, unported: vec![] }
    }

    /// One logic frame of `n` racers where the rank of racer `i` is `i` (racer 7 is last), run by the rules of the exe's order.
    fn frame(e: &mut Elimination, now: f32, dt: f32) {
        e.pre_update(now);
        for i in 0..e.racers.len() {
            let rank = i;
            e.update_racer(i, now, rank, dt);
        }
    }

    #[test]
    fn the_first_window_is_armed_after_the_start_delay_and_fires_at_its_length() {
        let mut e = Elimination::new(Config { start_delay: 5.0, ..cfg() }, 8);
        e.pre_update(5.0);
        assert_eq!((e.idx, e.timer), (0, 0.0), "now must exceed the delay");
        e.pre_update(5.0 + 1.0 / 60.0);
        assert_eq!((e.idx, e.timer, e.start), (1, 60.0, 5.0 + 1.0 / 60.0));
        e.pre_update(65.0);
        assert!(!e.fire, "60 s not yet elapsed");
        e.pre_update(5.0 + 1.0 / 60.0 + 60.0);
        assert!(e.fire && e.timer == 0.0);
    }

    #[test]
    fn the_last_ranked_racer_goes_out_first_then_one_more_per_window_and_never_the_last_survivor() {
        let (dt, mut now) = (1.0f32 / 60.0, 0.0f32);
        let mut e = Elimination::new(cfg(), 8);
        let mut out = vec![];
        while now < 400.0 {
            now += dt;
            let before: Vec<bool> = e.racers.iter().map(|r| r.eliminated).collect();
            frame(&mut e, now, dt);
            for (i, r) in e.racers.iter().enumerate() {
                if r.eliminated && !before[i] {
                    out.push((i, now));
                }
            }
        }
        assert_eq!(out.iter().map(|o| o.0).collect::<Vec<_>>(), vec![7, 6, 5, 4, 3, 2, 1]);
        assert_eq!(e.idx, 7);
        assert_eq!(e.alive(), 1);
        let gaps: Vec<f32> = out.windows(2).map(|w| w[1].1 - w[0].1).collect();
        assert!(gaps.iter().all(|g| (20.0..20.1).contains(g)), "{gaps:?}");
        assert!((60.0..60.3).contains(&out[0].1), "{:?}", out[0]);
    }

    #[test]
    fn a_racer_in_the_zone_is_warned_in_the_last_ten_seconds_only() {
        let (dt, mut now) = (1.0f32 / 60.0, 0.0f32);
        let mut e = Elimination::new(cfg(), 8);
        let mut states = vec![];
        for _ in 0..3300 {
            now += dt;
            frame(&mut e, now, dt);
            states.push((now, e.racers[7].danger, e.racers[6].danger, e.racers[5].danger));
        }
        assert!(states.iter().filter(|s| s.0 < 49.9).all(|s| s.1 == Danger::Safe));
        let late = states.last().unwrap();
        assert_eq!((late.1, late.2, late.3), (Danger::In, Danger::Near, Danger::Safe));
    }
}
