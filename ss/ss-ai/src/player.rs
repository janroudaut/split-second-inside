//! Driver construction (`cAIPlayer::Init`, `0x519d00`): the kind selects contexts, each context its actions.
//! Chapter 8 section 4; the constructor addresses are asserted by `check_ai_crate.py`.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Player = 0,
    NemesisTruck = 1,
    NemesisDemolition = 2,
    DemolitionBoss = 3,
    TutorialDrone = 4,
}

impl Kind {
    pub fn from_index(i: u32) -> Option<Kind> {
        Some(match i {
            0 => Kind::Player,
            1 => Kind::NemesisTruck,
            2 => Kind::NemesisDemolition,
            3 => Kind::DemolitionBoss,
            4 => Kind::TutorialDrone,
            _ => return None,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Context {
    PlayerDriving,
    NemesisTruckDriving,
    NemesisDemolitionDriving,
    DemolitionBossDriving,
    TutorialDrone,
    Powerplay,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Drift,
    FollowCloseRacingLine,
    FollowRacingLine,
    HoldFormation,
    TurnAround,
    Respawn,
    NemesisBlockVehicle,
    TruckFollowRacingLine,
    DroneFollowRacingLane,
    TutorialDroneFollowRacingLine,
    TriggerNemesis,
    GainPowerBar,
    TriggerPowerplay,
}

/// Contexts added by `Init`, in order (slot 5 of the player, one call per context).
pub fn contexts(kind: Kind) -> &'static [Context] {
    match kind {
        Kind::Player => &[Context::PlayerDriving, Context::Powerplay],
        Kind::NemesisTruck => &[Context::NemesisTruckDriving],
        Kind::NemesisDemolition => &[Context::NemesisDemolitionDriving],
        Kind::DemolitionBoss => &[Context::DemolitionBossDriving, Context::Powerplay],
        Kind::TutorialDrone => &[Context::TutorialDrone],
    }
}

/// Actions built by the slot 1 of each context.
pub fn actions(c: Context) -> &'static [Action] {
    use Action::*;
    match c {
        Context::PlayerDriving | Context::DemolitionBossDriving => {
            &[Drift, FollowCloseRacingLine, FollowRacingLine, HoldFormation, TurnAround, Respawn]
        }
        Context::NemesisTruckDriving => &[NemesisBlockVehicle, TruckFollowRacingLine],
        Context::NemesisDemolitionDriving => &[DroneFollowRacingLane],
        Context::TutorialDrone => &[TutorialDroneFollowRacingLine],
        Context::Powerplay => &[TriggerNemesis, GainPowerBar, TriggerPowerplay],
    }
}

/// Only kinds 0 and 3 get a powerplay context; powerbar, laps and progress statistics are updated for kind 0 only.
pub fn has_powerplay(kind: Kind) -> bool {
    contexts(kind).contains(&Context::Powerplay)
}

/// `AIStat_*` statistics. `PLAYER_TICK` are refreshed by `cAIPlayer` slot 3 (`0x51a8b0`); the script ones by `0x5276b0`.
pub const PLAYER_TICK: [&str; 17] = [
    "CurrentPowerbar",
    "CurrentLane",
    "TargetLane",
    "DestSpeed",
    "CurrentSpeed",
    "CurrentWidth",
    "LookAhead",
    "Steer",
    "Drift",
    "DistanceToCurve",
    "CurveAngle",
    "Laps",
    "PercentageComplete",
    "ReferencePlayerIndex",
    "ReferencePlayerLapPercentage",
    "SkillLevel",
    "DistanceFromPlayer",
];

pub const SCRIPT_TICK: [&str; 4] = ["DistanceFromPlayer", "IdealDistanceFromPlayer", "InitialDistance", "FinalDistance"];

/// Statistics updated by the player only when `kind == Player` (`this+0x20 == 0`).
pub const PLAYER_ONLY: [&str; 3] = ["CurrentPowerbar", "Laps", "PercentageComplete"];

/// Debug cheat forcing the bar (`DebugCheat_AIFullPowerbar`): value stored in the bar.
pub const FULL_POWERBAR: f32 = 100.0;
