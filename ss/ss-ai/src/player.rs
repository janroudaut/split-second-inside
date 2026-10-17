//! Driver construction (`cAIPlayer::Init`, `0x519d00`): the kind selects contexts, each context its actions.
//! The constructor and action classes are asserted by `check_ai_crate.py` (chapter 8 section 4 listed six actions for the
//! player; the code builds five, or four with the Forza-like flag off).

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

/// `SSAI/Driving/Use Forza-like Follow Racing Line Action` (`0xd16f9c`, `.data` value 1, no data file sets it): selects the
/// follower built by slot 1 of the player, boss and demolition contexts and the control path of `cAIPlayer` slot 3
/// (`0x524ac0` when set, `0x525530` otherwise).
pub const FORZA_LIKE_DEFAULT: bool = true;

/// Actions built by slot 1 of each context, in construction order (`0x525c20` player and boss, `0x525f80` demolition,
/// `0x526070` truck, `0x525b30` drone, `0x5263a0` powerplay). The base `cDrivingContext` (`0x5281d0`) is never built on its own.
pub fn actions(c: Context, forza_like: bool) -> &'static [Action] {
    use Action::*;
    match (c, forza_like) {
        (Context::PlayerDriving | Context::DemolitionBossDriving, true) => &[FollowCloseRacingLine, Drift, Respawn, TurnAround, HoldFormation],
        (Context::PlayerDriving | Context::DemolitionBossDriving, false) => &[FollowRacingLine, Respawn, TurnAround, HoldFormation],
        (Context::NemesisTruckDriving, _) => &[TruckFollowRacingLine, NemesisBlockVehicle],
        (Context::NemesisDemolitionDriving, true) => &[DroneFollowRacingLane],
        (Context::NemesisDemolitionDriving, false) => &[FollowRacingLine],
        (Context::TutorialDrone, _) => &[TutorialDroneFollowRacingLine],
        (Context::Powerplay, _) => &[TriggerPowerplay, GainPowerBar, TriggerNemesis],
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
