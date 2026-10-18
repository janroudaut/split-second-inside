//! The player's camera list `[chase, bumper, bonnet]` (cameraManager +0x5a0 / +0x5a4 / +0x5a8, built by 0xa97c20) and how one is picked.
//! Specification: `docs/27b-bonnet-bumper-cameras.md` section 2.

/// The three cameras of the player's car, in the order of the list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlayerCameraKind {
    Chase,
    Bumper,
    Bonnet,
}

/// The button handler of the director update (0xa99d70): on the rising edge of the input byte `+0x35` (latch `+0x635`) the cycled index
/// goes 0 -> 1 -> 0 (chase, bumper). The bonnet is never in the cycle: when it is current neither comparison of the handler matches and
/// nothing changes **[inf]**.
pub fn cycle(current: PlayerCameraKind) -> PlayerCameraKind {
    match current {
        PlayerCameraKind::Chase => PlayerCameraKind::Bumper,
        PlayerCameraKind::Bumper => PlayerCameraKind::Chase,
        PlayerCameraKind::Bonnet => PlayerCameraKind::Bonnet,
    }
}

/// 0xa99c30: the camera in use while the director is in mode 0: the static `[0xd9a2b8]` (the tweak variable `CameraDirector/Default Player
/// Cam`, an integer 0..2 registered by the initializer 0xb8fd90, default 0) overrides the cycled camera; 1 selects "Bumper Cam", 2
/// "Bonnet Cam" (found by name), anything else keeps the cycled one.
pub fn select(default_player_cam: u32, cycled: PlayerCameraKind) -> PlayerCameraKind {
    match default_player_cam {
        1 => PlayerCameraKind::Bumper,
        2 => PlayerCameraKind::Bonnet,
        _ => cycled,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use PlayerCameraKind::*;

    #[test]
    fn the_button_toggles_chase_and_bumper_only() {
        assert_eq!(cycle(Chase), Bumper);
        assert_eq!(cycle(cycle(Chase)), Chase);
        assert_eq!(cycle(Bonnet), Bonnet);
    }

    #[test]
    fn the_preference_overrides_the_cycle() {
        assert_eq!(select(0, Bumper), Bumper);
        assert_eq!(select(1, Chase), Bumper);
        assert_eq!(select(2, Chase), Bonnet);
        assert_eq!(select(2, cycle(Bumper)), Bonnet);
    }
}
