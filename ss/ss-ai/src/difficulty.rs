//! Difficulty files (`GameLogic/DifficultyModifiers/*.params`): the five variants load into the same block.
//!
//! The manager loads ONE file (0x5191d0): `001Default.params` when no name is set, otherwise
//! `GameLogic/DifficultyModifiers/<name>.params` (the name probably comes from `game_setup/ai_difficulty_file`, [inf]).
//! Variables absent from the file keep the constructor value (0x522990); names the registrar does not know are skipped.

use crate::difficulty_gen::DifficultySetting;
use crate::params::{self, Value};

/// File stems of the five shipped variants.
pub const FILES: [&str; 5] = ["001default", "002hardestppsc", "003hardest", "champ", "elimination"];

#[derive(Debug, Clone, PartialEq)]
pub struct Loaded {
    pub setting: DifficultySetting,
    /// Variables of the file that matched no registered name.
    pub unknown: Vec<String>,
    /// Number of variables applied.
    pub applied: usize,
}

pub fn load(text: &str) -> Loaded {
    apply(DifficultySetting::default(), text)
}

/// Applies a file on top of an existing block (the exe itself never layers two difficulty files).
pub fn apply(mut setting: DifficultySetting, text: &str) -> Loaded {
    let p = params::parse(text);
    let (mut unknown, mut applied) = (Vec::new(), 0);
    for e in p.groups.iter().flat_map(|g| g.entries.iter()) {
        if setting.set(&e.name, &e.value) {
            applied += 1;
        } else {
            unknown.push(e.name.clone());
        }
    }
    Loaded { setting, unknown, applied }
}

impl DifficultySetting {
    /// Speed multiplier of an AI of the given skill (0x4bee50 stores `curve(skill)` in the vehicle component).
    pub fn speed_multiplier_at(&self, skill: f32) -> f32 {
        self.speed_multiplier.eval(skill)
    }

    /// `veh+0x548` as `0x4bee50` leaves it: 1.0 for a human, else `curve(clamp(skill))` of the speed-multiplier curve, with the skill read as 1.0 when
    /// `skill_is_one` (`veh+0x169e`) and the factor replaced by `component_override` (`+0x18` of the component of slot `0xd02928`, flag `+4` set).
    pub fn engine_speed_factor(&self, skill: f32, human: bool, skill_is_one: bool, component_override: Option<f32>) -> f32 {
        let skill = if skill_is_one { 1.0 } else if 0.0 > skill { 0.0 } else if skill > 1.0 { 1.0 } else { skill };
        let factor = if human { 1.0 } else { self.speed_multiplier.eval(skill) };
        component_override.unwrap_or(factor)
    }

    /// Starting gap to the human, in metres, of AI `i` (0..8) at race start and at the end (`Drivers` group).
    pub fn gap_to_player(&self, i: usize) -> Option<(f32, f32)> {
        Some((*self.initial_distance.get(i)?, *self.final_distance.get(i)?))
    }

    /// Powerplay chance multiplier by the player's leaderboard place (1-based).
    pub fn powerplay_multiplier(&self, place: usize) -> Option<f32> {
        self.place_multiplier.get(place.checked_sub(1)?).copied()
    }
}

pub fn is_bool(v: &Value) -> bool {
    matches!(v, Value::Bool(_))
}
