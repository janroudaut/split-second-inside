//! The `Cameras` layer: modes (what the game is doing) and styles (how a shot is framed). Class names are the RTTI
//! names (`analysis/rtti-all.txt`); the mapping from the director's style strings to classes is `[inf]` except where the
//! string and the class name agree.

/// Camera modes, one class each (`cCameraMode` subclasses).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Player,
    Crash,
    NewCrash,
    SplitScreenCrash,
    TakeDown,
    PostRace,
    RubberNeck,
    OnlineIntro,
    Paused,
    WaitForRespot,
    GameEventSequence,
}

impl Mode {
    pub const ALL: [Mode; 11] = [
        Mode::Player, Mode::Crash, Mode::NewCrash, Mode::SplitScreenCrash, Mode::TakeDown, Mode::PostRace, Mode::RubberNeck,
        Mode::OnlineIntro, Mode::Paused, Mode::WaitForRespot, Mode::GameEventSequence,
    ];

    pub fn class(self) -> &'static str {
        match self {
            Mode::Player => "cPlayerCameraMode",
            Mode::Crash => "cCrashCameraMode",
            Mode::NewCrash => "cNewCrashCameraMode",
            Mode::SplitScreenCrash => "cSplitScreenCrashCameraMode",
            Mode::TakeDown => "cTakeDownCameraMode",
            Mode::PostRace => "cPostRaceCameraMode",
            Mode::RubberNeck => "cRubberNeckCameraMode",
            Mode::OnlineIntro => "cOnlineIntroCameraMode",
            Mode::Paused => "cPausedCameraMode",
            Mode::WaitForRespot => "cWaitForRespotCameraMode",
            Mode::GameEventSequence => "cGameEventSequenceCameraMode",
        }
    }
}

/// Camera styles (`cCameraStyle` subclasses).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Style {
    CarOffset,
    Detonation,
    DownTrackSide,
    FakeCar,
    LowDownCrash,
    PpClosestTrackSide,
    PpScrolling,
    Physical,
    Roll,
    Safety,
    TrackSide,
    TrackingCar,
    VelocityPrediction,
    ZoneBased,
}

impl Style {
    pub fn class(self) -> &'static str {
        match self {
            Style::CarOffset => "cCarOffsetCameraStyle",
            Style::Detonation => "cDetonationCameraStyle",
            Style::DownTrackSide => "cDownTrackSideCameraStyle",
            Style::FakeCar => "cFakeCarCameraStyle",
            Style::LowDownCrash => "cLowDownCrashCameraStyle",
            Style::PpClosestTrackSide => "cPPClosestTrackSideCameraStyle",
            Style::PpScrolling => "cPPScrollingCameraStyle",
            Style::Physical => "cPhysicalCameraStyle",
            Style::Roll => "cRollCameraStyle",
            Style::Safety => "cSafetyCameraStyle",
            Style::TrackSide => "cTrackSideCameraStyle",
            Style::TrackingCar => "cTrackingCarCameraStyle",
            Style::VelocityPrediction => "cVelocityPredictionCameraStyle",
            Style::ZoneBased => "cZoneBasedCameraStyle",
        }
    }
}

/// Value of the director's `Primary/Secondary Camera Style` field. The names are those written in the data
/// (`analysis/camera-knowledge.json`, `director.primary_styles` and `crashmode.primary_styles`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StyleChoice {
    None,
    /// A camera of the level selected by the shot's string.
    SelectByName,
    /// `Style` named by a string whose class is evident (`[inf]` for the others in `Other`).
    Known(Style),
    /// Name without an established class (Tumble Cam, Barrier Collision, Low Down Crash Point, Drive By Cam).
    Other(String),
}

impl StyleChoice {
    pub fn parse(s: &str) -> StyleChoice {
        let s = s.trim().trim_matches('\'');
        match s {
            "" | "None" => StyleChoice::None,
            "Select By Name" => StyleChoice::SelectByName,
            "Powerplay Detonation" => StyleChoice::Known(Style::Detonation),
            "Powerplay Scrolling" => StyleChoice::Known(Style::PpScrolling),
            "Powerplay Closest Trackside" => StyleChoice::Known(Style::PpClosestTrackSide),
            "Velocity Prediction" => StyleChoice::Known(Style::VelocityPrediction),
            other => StyleChoice::Other(other.to_string()),
        }
    }
}
