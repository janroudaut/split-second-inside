//! "DCB" player-level chain (`GameLogic/RaceSetupStatic.params`, `/RaceSetupStatic/DCB/*`) and the initial skill of the AI.
//!
//! Initial skill (`0x51c990` -> `0x78d0e0`): the sum of four terms, logged by the exe as "DCB Player Profile",
//! "DCB Modifier Event", "DCB Modifier Vehicle" and "Track Circuit DCB Modifier". The profile term is the difficulty
//! choice (`0x78cca0`: index 0 = Easy, 2 = Hard, 3 = Demo, anything else = Medium). The meaning of the acronym, the source
//! of the event/vehicle terms and the application of the per-place increments are not read ([?]).

use crate::params::{self, Params};
use crate::tweaks_gen;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Mode {
    Helicopter,
    Race,
    Survival,
    TimeTrial,
}

const MODES: [(&str, Mode); 4] =
    [("Helicopter", Mode::Helicopter), ("Race", Mode::Race), ("Survival", Mode::Survival), ("TimeTrial", Mode::TimeTrial)];

#[derive(Debug, Clone, PartialEq)]
pub struct RaceSetupDcb {
    pub easy: f32,
    pub medium: f32,
    pub hard: f32,
    pub demo: f32,
    /// `increments[mode][place - 1]`, in `MODES` order.
    pub increments: [[f32; 8]; 4],
    pub max_player_dcb: f32,
    pub min_progress_to_affect_on_restart: f32,
}

fn tweak(path: &str) -> f32 {
    match tweaks_gen::find(path).map(|t| t.initial) {
        Some(tweaks_gen::TweakValue::Float(x)) => x,
        _ => 0.0,
    }
}

impl Default for RaceSetupDcb {
    /// Exe fallbacks: the `.data` values of the four difficulty choices (0.2 / 0.5 / 0.8 / 0.7); the rest is zero.
    fn default() -> Self {
        RaceSetupDcb {
            easy: tweak("RaceSetupStatic/DCB/Difficulty Choice/01;Easy"),
            medium: tweak("RaceSetupStatic/DCB/Difficulty Choice/02;Medium"),
            hard: tweak("RaceSetupStatic/DCB/Difficulty Choice/03;Hard"),
            demo: tweak("RaceSetupStatic/DCB/Difficulty Choice/10;Demo"),
            increments: [[0.0; 8]; 4],
            max_player_dcb: 0.0,
            min_progress_to_affect_on_restart: 0.0,
        }
    }
}

impl RaceSetupDcb {
    pub fn parse(text: &str) -> RaceSetupDcb {
        Self::from_params(&params::parse(text))
    }

    pub fn from_params(p: &Params) -> RaceSetupDcb {
        let mut d = RaceSetupDcb::default();
        if let Some(g) = p.group("/RaceSetupStatic/DCB/Difficulty Choice") {
            d.easy = g.float("Easy").unwrap_or(d.easy);
            d.medium = g.float("Medium").unwrap_or(d.medium);
            d.hard = g.float("Hard").unwrap_or(d.hard);
            d.demo = g.float("Demo").unwrap_or(d.demo);
        }
        for (k, (name, _)) in MODES.iter().enumerate() {
            if let Some(g) = p.group(&format!("/RaceSetupStatic/DCB/{name}")) {
                for place in 1..=8 {
                    if let Some(x) = g.float(&format!("Player DCB increment for leaderboard position {place}")) {
                        d.increments[k][place - 1] = x;
                    }
                }
            }
        }
        if let Some(g) = p.group("/RaceSetupStatic/DCB") {
            d.max_player_dcb = g.float("Max Player DCB allowed").unwrap_or(d.max_player_dcb);
            d.min_progress_to_affect_on_restart =
                g.float("Minimum race progress to affect DCB on Restart").unwrap_or(d.min_progress_to_affect_on_restart);
        }
        d
    }

    /// Profile term for a difficulty index, as `0x78cca0`.
    pub fn difficulty_choice(&self, index: u32) -> f32 {
        match index {
            0 => self.easy,
            2 => self.hard,
            3 => self.demo,
            _ => self.medium,
        }
    }

    pub fn increment(&self, mode: Mode, place: usize) -> Option<f32> {
        let k = MODES.iter().position(|(_, m)| *m == mode)?;
        self.increments[k].get(place.checked_sub(1)?).copied()
    }
}

/// How `0x78ccd0` may replace the profile term (debug tweaks `game_setup/dcb_difficulty_force`, `game_setup/dcb_value_force`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ProfileOverride {
    None,
    /// `game_setup/dcb_difficulty_force`: the choice index comes from a name resolved by `0x78cc40`.
    Difficulty(u32),
    /// `game_setup/dcb_value_force`: `game_setup/dcb_value * 0.1` (`0xba0d5c`).
    Value(f32),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SkillTerms {
    pub profile: f32,
    pub event: f32,
    pub vehicle: f32,
    pub track_circuit: f32,
}

impl SkillTerms {
    /// `0x78d0e0`: the override replaces the profile term, then the four terms are summed in the order profile, event,
    /// vehicle, track circuit (single-precision adds, as `addss`; arguments of `0x51c990` at `0x51ca6e..0x51ca89`).
    pub fn initial_skill(&self, ov: ProfileOverride, dcb: &RaceSetupDcb) -> f32 {
        let profile = match ov {
            ProfileOverride::None => self.profile,
            ProfileOverride::Difficulty(i) => dcb.difficulty_choice(i),
            ProfileOverride::Value(v) => v * 0.1,
        };
        profile + self.event + self.vehicle + self.track_circuit
    }
}
