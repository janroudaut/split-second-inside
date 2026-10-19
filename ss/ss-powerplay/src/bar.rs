//! The power bar sources of a driver (docs/46 section 5.13): drifting, jumping, drafting and the race-setup switches under
//! `RaceSetup/Scoring/*`. The rate functions are read in the scoring classes (`cScoreDrifting` `0x8245d0`, `cScoreJump` `0x823ef0`,
//! `cScoreDrafting` `0x824a80`); what turns the car state into their input flags (`ScoringManagerInput`) is not read and is stated at each
//! field **[inf]**.
use ss_ai::params::{self, Value};

/// Bar capacity in percent (the level costs of `RaceSetup/Powerbar` are percentages of it).
pub const FULL: f32 = 100.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Drift {
    pub enabled: bool,
    /// `Speed in mph (min)` and `Angle in degrees (min)`: the drift starts above both **[inf]**.
    pub speed_min_mph: f32,
    pub angle_min_deg: f32,
    /// `Drifting Power Per Meter` (`0xd36b78`, 0.07), `... Increase Multi` (`0xd36b80`, 0.0012) and `... Increase Power` (`0xd36b88`, 1.9).
    pub per_meter: f32,
    pub increase_multi: f32,
    pub increase_power: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Jump {
    pub enabled: bool,
    pub per_second: (f32, f32),
    pub speed_mph: (f32, f32),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Draft {
    pub enabled: bool,
    pub per_second: (f32, f32),
    pub distance: (f32, f32),
    pub half_cone_deg: f32,
    pub speed_min_mph: f32,
    pub time_min_s: f32,
    pub debounce_s: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Scoring {
    pub enabled: bool,
    pub drift: Drift,
    pub jump: Jump,
    pub draft: Draft,
    /// `NearMiss/Environmental/Power awarded` per event; the sandbox has no near-miss volumes **[?]**.
    pub near_miss: f32,
}

impl Default for Scoring {
    /// The exe's initial values of the tweak variables (`0xd36b..`, `0xd36c..`); the race setups set the ones in `from_params`.
    fn default() -> Scoring {
        Scoring {
            enabled: true,
            drift: Drift { enabled: true, speed_min_mph: 0.0, angle_min_deg: 0.0, per_meter: 0.07, increase_multi: 0.0012, increase_power: 1.9 },
            jump: Jump { enabled: true, per_second: (10.0, 25.0), speed_mph: (0.0, 0.0) },
            draft: Draft { enabled: true, per_second: (5.0, 20.0), distance: (1.0, 30.0), half_cone_deg: 15.0, speed_min_mph: 60.0, time_min_s: 3.0, debounce_s: 0.2 },
            near_miss: 0.0,
        }
    }
}

impl Scoring {
    pub fn from_params(text: &str) -> Scoring {
        let p = params::parse(text);
        let mut s = Scoring::default();
        let get = |path: &str, k: &str| p.group(path).and_then(|g| g.float(k));
        let on = |path: &str, k: &str, d: bool| p.group(path).and_then(|g| g.get(k)).map_or(d, |v| matches!(v, Value::Bool(true)));
        let f = |path: &str, k: &str, d: f32| get(path, k).unwrap_or(d);
        const D: &str = "/RaceSetup/Scoring/Drifting";
        const J: &str = "/RaceSetup/Scoring/Jumping";
        const F: &str = "/RaceSetup/Scoring/Drafting";
        s.enabled = on("/RaceSetup/Scoring", "Power enabled", s.enabled);
        s.drift = Drift {
            enabled: on(D, "Power enabled", s.drift.enabled),
            speed_min_mph: f(D, "Speed in mph (min)", s.drift.speed_min_mph),
            angle_min_deg: f(D, "Angle in degrees (min)", s.drift.angle_min_deg),
            per_meter: f(D, "Drifting Power Per Meter", s.drift.per_meter),
            increase_multi: f(D, "Drifting Power Per Meter Increase Multi", s.drift.increase_multi),
            increase_power: f(D, "Drifting Power Per Meter Increase Power", s.drift.increase_power),
        };
        s.jump = Jump {
            enabled: on(J, "Power enabled", s.jump.enabled),
            per_second: (f(J, "Power per second (min)", s.jump.per_second.0), f(J, "Power per second (max)", s.jump.per_second.1)),
            speed_mph: (f(J, "Speed in mph (min)", s.jump.speed_mph.0), f(J, "Speed in mph (max)", s.jump.speed_mph.1)),
        };
        s.draft = Draft {
            enabled: on(F, "Power enabled", s.draft.enabled),
            per_second: (f(F, "Power per second (min)", s.draft.per_second.0), f(F, "Power per second (max)", s.draft.per_second.1)),
            distance: (f(F, "Distance from opponent (min)", s.draft.distance.0), f(F, "Distance from opponent (max)", s.draft.distance.1)),
            half_cone_deg: f(F, "Half Cone angle (deg)", s.draft.half_cone_deg),
            speed_min_mph: f(F, "Speed in mph (min)", s.draft.speed_min_mph),
            time_min_s: f(F, "Time in secs (min)", s.draft.time_min_s),
            debounce_s: f(F, "Debounce Time", s.draft.debounce_s),
        };
        s.near_miss = f("/RaceSetup/Scoring/NearMiss/Environmental", "Power awarded", s.near_miss);
        s
    }
}

/// `cScoreDrifting` `0x8245d0`: cumulative power of a drift of `d` metres, `per_meter x d + increase_multi x d^increase_power`.
pub fn drift_curve(d: &Drift, metres: f32) -> f32 {
    metres * d.per_meter + metres.powf(d.increase_power) * d.increase_multi
}

/// `cScoreJump` `0x823ef0`: power per second in the air; none below the minimum speed, the maximum at or above the maximum speed, linear between.
pub fn jump_rate(j: &Jump, speed_mph: f32) -> f32 {
    if j.speed_mph.0 > speed_mph {
        return 0.0;
    }
    if speed_mph >= j.speed_mph.1 {
        return j.per_second.1;
    }
    let u = ((speed_mph - j.speed_mph.0) / (j.speed_mph.1 - j.speed_mph.0)).clamp(0.0, 1.0);
    j.per_second.1 * u + j.per_second.0 * (1.0 - u)
}

/// `cScoreDrafting` `0x824a80`: power per second behind a rival at `distance` metres; the interpolation parameter runs from the minimum distance
/// to the maximum one.
pub fn draft_rate(d: &Draft, distance: f32) -> f32 {
    let u = ((distance - d.distance.0) / (d.distance.1 - d.distance.0)).clamp(0.0, 1.0);
    d.per_second.1 * u + d.per_second.0 * (1.0 - u)
}

/// What the car does this tick, in the units of the race setup.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Input {
    pub dt: f32,
    pub speed_mph: f32,
    /// Angle between the velocity and the heading, degrees.
    pub slip_deg: f32,
    pub airborne: bool,
    /// Distance to a rival ahead inside the cone, `None` when there is none.
    pub draft_distance: Option<f32>,
    /// Distance covered since the previous tick, metres.
    pub moved_m: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Bar {
    pub power: f32,
    drifting: bool,
    drift_m: f32,
    drift_prev: f32,
    draft_t: f32,
    draft_active: bool,
    draft_lost: f32,
}

impl Bar {
    /// One tick; returns the power gained (before the AI multiplier, which the caller applies).
    pub fn step(&mut self, s: &Scoring, i: &Input) -> f32 {
        if !s.enabled {
            return 0.0;
        }
        let mut gain = 0.0;
        let drifting = i.speed_mph >= s.drift.speed_min_mph && i.slip_deg >= s.drift.angle_min_deg && i.slip_deg > 0.0 && !i.airborne;
        if drifting && s.drift.enabled {
            if !self.drifting {
                self.drift_m = 0.0;
                self.drift_prev = 0.0;
            }
            self.drift_m += i.moved_m;
            let f = drift_curve(&s.drift, self.drift_m);
            gain += f - self.drift_prev;
            self.drift_prev = f;
        }
        self.drifting = drifting;
        if i.airborne && s.jump.enabled {
            gain += jump_rate(&s.jump, i.speed_mph) * i.dt;
        }
        match i.draft_distance.filter(|_| i.speed_mph >= s.draft.speed_min_mph) {
            Some(d) => {
                self.draft_lost = 0.0;
                self.draft_t += i.dt;
                if self.draft_t >= s.draft.time_min_s {
                    self.draft_active = true;
                }
                if self.draft_active && s.draft.enabled {
                    gain += draft_rate(&s.draft, d) * i.dt;
                }
            }
            None => {
                self.draft_lost += i.dt;
                if self.draft_lost >= s.draft.debounce_s {
                    self.draft_t = 0.0;
                    self.draft_active = false;
                }
            }
        }
        gain
    }

    pub fn add(&mut self, g: f32) {
        self.power = (self.power + g).clamp(0.0, FULL);
    }

    pub fn spend(&mut self, cost: f32) {
        self.power = (self.power - cost).max(0.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rates_interpolate() {
        let s = Scoring::default();
        assert!((drift_curve(&s.drift, 100.0) - (7.0 + 100f32.powf(1.9) * 0.0012)).abs() < 1e-4);
        let j = Jump { enabled: true, per_second: (5.0, 10.0), speed_mph: (50.0, 100.0) };
        assert_eq!((jump_rate(&j, 40.0), jump_rate(&j, 75.0), jump_rate(&j, 120.0)), (0.0, 7.5, 10.0));
        let d = Draft { enabled: true, per_second: (2.0, 4.0), distance: (0.0, 45.0), half_cone_deg: 10.0, speed_min_mph: 75.0, time_min_s: 0.2, debounce_s: 0.2 };
        assert_eq!((draft_rate(&d, 0.0), draft_rate(&d, 22.5), draft_rate(&d, 90.0)), (2.0, 3.0, 4.0));
    }

    #[test]
    fn a_long_drift_pays_more_than_the_sum_of_short_ones() {
        let s = Scoring { drift: Drift { speed_min_mph: 50.0, angle_min_deg: 10.0, ..Scoring::default().drift }, ..Scoring::default() };
        let tick = |b: &mut Bar, slip: f32| b.step(&s, &Input { dt: 1.0 / 60.0, speed_mph: 80.0, slip_deg: slip, moved_m: 1.0, ..Default::default() });
        let mut long = Bar::default();
        let total: f32 = (0..100).map(|_| tick(&mut long, 20.0)).sum();
        assert!((total - drift_curve(&s.drift, 100.0)).abs() < 1e-3);
        let mut broken = Bar::default();
        let split: f32 = (0..100).map(|k| tick(&mut broken, if k % 50 == 49 { 0.0 } else { 20.0 })).sum();
        assert!(split < total);
    }

    #[test]
    fn drafting_waits_for_the_minimum_time() {
        let s = Scoring::default();
        let mut b = Bar::default();
        let i = Input { dt: 0.5, speed_mph: 100.0, draft_distance: Some(10.0), ..Default::default() };
        let g: Vec<f32> = (0..8).map(|_| b.step(&s, &i)).collect();
        assert_eq!(g[0..5], [0.0; 5], "3 s of drafting first");
        assert!(g[7] > 0.0);
    }
}
