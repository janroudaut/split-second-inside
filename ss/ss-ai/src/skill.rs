//! Skill (rubber banding) of one AI driver: `0x5276b0` per-driver tick, `0x527140` distance gain, `0x527470` neighbour rules.
//!
//! Skill is a scalar in `[0, 1]` stored in the player (`+0x24`); the vehicle reads it through the speed-multiplier curve
//! (`DifficultySetting::speed_multiplier_at`). Inputs are plain numbers so that the logic is testable without a race:
//! distances along the track in metres, places from 1 up. Where the exe reads two fields for the "reference" human
//! (`0x526f20` and the rank record of `0x51a250`) one value is taken ([inf]: same player).

use crate::difficulty_gen::DifficultySetting;
use crate::tweaks_gen::{self, TweakValue};

/// `RaceSetup/DCB/AI Skill/01..04` (event overlays override them; 14 files, 5 variants). The window of skill around the
/// initial skill shrinks from the initial to the final pair as the race progresses (`0x527140`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Amplitudes {
    pub initial_min: f32,
    pub initial_max: f32,
    pub final_min: f32,
    pub final_max: f32,
}

fn tweak(path: &str) -> f32 {
    match tweaks_gen::find(path).map(|t| t.initial) {
        Some(TweakValue::Float(x)) => x,
        _ => 0.0,
    }
}

impl Default for Amplitudes {
    fn default() -> Self {
        Amplitudes {
            initial_min: tweak("RaceSetup/DCB/AI Skill/01;Initial Range Min Limit"),
            initial_max: tweak("RaceSetup/DCB/AI Skill/02;Initial Range Max Limit"),
            final_min: tweak("RaceSetup/DCB/AI Skill/03;Final Range Min Limit"),
            final_max: tweak("RaceSetup/DCB/AI Skill/04;Final Range Max Limit"),
        }
    }
}

/// Distance scale of the gain: `GameplayParameters/AI Skills/Skill update buffer distance` (exe fallback 20 m,
/// `gameplayparameters.params` sets 200 m).
pub const EXE_BUFFER_DISTANCE: f32 = 20.0;

/// `0x527140`. `delta_m = ideal - actual` gap to the human (positive: the AI is behind its ideal slot), `remaining_m` race
/// distance left, `t` race fraction in `[0, 1]`. Returns the skill offset: negative side scaled by the "min" amplitude,
/// positive side by the "max" amplitude, which is cut to 0 within `end_distance_no_increase` of the finish and ramps up
/// to `end_distance_start_reducing`.
pub fn skill_gain(delta_m: f32, remaining_m: f32, buffer_m: f32, t: f32, amp: &Amplitudes, block: &DifficultySetting) -> f32 {
    let mut x = delta_m / buffer_m;
    if x < -1.0 {
        x = -1.0;
    } else if x > 1.0 {
        x = 1.0;
    }
    let neg = (amp.final_min - amp.initial_min) * t + amp.initial_min;
    let pos_full = (amp.final_max - amp.initial_max) * t + amp.initial_max;
    let mut pos = pos_full;
    if block.end_distance_no_increase > remaining_m {
        pos = 0.0;
    } else if block.end_distance_start_reducing > remaining_m {
        pos = (remaining_m - block.end_distance_no_increase)
            / (block.end_distance_start_reducing - block.end_distance_no_increase)
            * pos_full;
    }
    if x > 0.0 { pos * x } else { neg * x }
}

/// The human closest to this AI, as seen by the neighbour rules.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Neighbour {
    pub my_place: i32,
    pub ref_place: i32,
    pub my_progress_m: f32,
    pub ref_progress_m: f32,
}

fn toward(v: f32, target: f32, num: f32, den: f32, start: f32) -> f32 {
    let t = (num - start) / (den - start);
    (target - v) * t + v
}

/// `0x527470`: pulls the skill toward 1 (AI that must catch up) or 0 (AI that must wait) by the distance rules of the
/// `RaceScript` group. Disabled when `fail_safe` is off (`block+0xc4`). The "any AI behind" maximum is `any_behind_max`
/// (`block+0xe4`), which the registrar never binds to a file variable (see docs/30).
pub fn neighbour_rules(v: f32, n: &Neighbour, b: &DifficultySetting) -> f32 {
    if !b.fail_safe {
        return v;
    }
    if n.ref_place == n.my_place - 1 {
        let d = n.ref_progress_m - n.my_progress_m;
        if d < b.just_behind_start {
            v
        } else if d >= b.just_behind_max {
            1.0
        } else {
            toward(v, 1.0, d, b.just_behind_max, b.just_behind_start)
        }
    } else if n.ref_place == n.my_place + 1 {
        let d = n.my_progress_m - n.ref_progress_m;
        if d < b.just_ahead_start {
            v
        } else if d >= b.just_ahead_min {
            0.0
        } else {
            toward(v, -0.0, d, b.just_ahead_min, b.just_ahead_start)
        }
    } else {
        let d = n.my_progress_m - n.ref_progress_m;
        if d > 0.0 {
            if d < b.any_ahead_start {
                v
            } else if d >= b.any_ahead_min {
                0.0
            } else {
                toward(v, -0.0, d, b.any_ahead_min, b.any_ahead_start)
            }
        } else {
            let back = -0.0 - d;
            if back < b.any_behind_start {
                v
            } else if back >= b.any_behind_max {
                1.0
            } else {
                toward(v, 1.0, back, b.any_behind_max, b.any_behind_start)
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DriverScript {
    /// Gap to the human at the start and at the end of the race (`Drivers` group), metres.
    pub initial_distance_m: f32,
    pub final_distance_m: f32,
    /// Initial skill (the same value for every AI of a race: the DCB sum).
    pub base_skill: f32,
    /// Race fraction in `[0, 1]` (after the division by `script_end_race_fraction`), kept between ticks like `+0x0c`.
    pub progress: f32,
    /// Debug override (`Force_skill_to_player_%d` / `Skill_forced_on_player_%d`).
    pub forced: Option<f32>,
}

/// Inputs of one tick (fields of the AI input record and of the manager clock).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Frame {
    /// `None` when the input has no reference player (`+0x15f4 == -1`): the skill is `human_skill`.
    pub reference: Option<Neighbour>,
    pub laps_completed: i32,
    pub lap_fraction: f32,
    pub lap_count: i32,
    pub lap_length_m: f32,
    /// Distance along the track of this AI (`+0x1608`).
    pub progress_m: f32,
    /// Seconds since the race clock was started (`manager +0x20 - +0x24`).
    pub elapsed_s: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Config {
    pub block: DifficultySetting,
    pub amplitudes: Amplitudes,
    pub buffer_m: f32,
    /// `SSAI/Skill for AI human players`.
    pub human_skill: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tick {
    pub skill: f32,
    pub distance_from_player_m: f32,
    pub ideal_distance_m: f32,
}

impl DriverScript {
    pub fn tick(&mut self, f: &Frame, cfg: &Config) -> Tick {
        let mut out = Tick { skill: cfg.human_skill, distance_from_player_m: 0.0, ideal_distance_m: 0.0 };
        if let Some(n) = &f.reference {
            let laps = f.lap_count as f32;
            let t = ((f.laps_completed as f32 + f.lap_fraction) / laps) / cfg.block.script_end_race_fraction;
            self.progress = t.clamp(0.0, 1.0);
            let dist = f.progress_m - n.ref_progress_m;
            let ideal = (self.final_distance_m - self.initial_distance_m) * self.progress + self.initial_distance_m;
            out.distance_from_player_m = dist;
            out.ideal_distance_m = ideal;
            out.skill = if f.elapsed_s >= cfg.block.time_to_set_skill1 {
                let remaining = f.lap_length_m * laps - f.progress_m;
                let g = skill_gain(ideal - dist, remaining, cfg.buffer_m, self.progress, &cfg.amplitudes, &cfg.block);
                let v = neighbour_rules(g + self.base_skill, n, &cfg.block);
                v.clamp(0.0, 1.0)
            } else {
                1.0
            };
        }
        if let Some(s) = self.forced {
            out.skill = s;
        }
        out
    }
}
