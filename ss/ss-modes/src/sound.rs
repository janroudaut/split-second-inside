//! The Elimination sounds of the local player (`0x4bbf80`): one cue per whole second of the window in the last ten seconds, chosen by whether the player is in the zone.

/// Events of the front-end bank (`Menu/Elimination/*`, strings `0xbb7aec..0xbb7b84`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cue {
    Counter,
    Danger,
    Eliminated,
    Beep1,
    Beep2,
    Beep3,
}

impl Cue {
    pub fn event(self) -> &'static str {
        match self {
            Cue::Counter => "Menu/Elimination/counter",
            Cue::Danger => "Menu/Elimination/danger",
            Cue::Eliminated => "Menu/Elimination/eliminated",
            Cue::Beep1 => "Menu/Elimination/warning_beep1",
            Cue::Beep2 => "Menu/Elimination/warning_beep2",
            Cue::Beep3 => "Menu/Elimination/warning_beep3",
        }
    }
}

/// `prev` and `now` are the window's remaining seconds on the previous and the current frame, `in_zone` the warning state 2. A second boundary crossed
/// gives that second (`trunc(prev)`); a new window opening (`prev` under 1, `now` over 10) gives 0.
pub fn cue(prev: f32, now: f32, in_zone: bool) -> Option<Cue> {
    let whole = prev as i32;
    let mut sec = if whole as f32 >= now && prev > whole as f32 { whole } else { -1 };
    if now > 10.0 && prev < 1.0 {
        sec = 0;
    }
    if !(0..=10).contains(&sec) {
        return None;
    }
    match (in_zone, sec) {
        (true, 10) => Some(Cue::Danger),
        (true, 6..=9) => Some(Cue::Beep1),
        (true, 3..=5) => Some(Cue::Beep2),
        (true, 1..=2) => Some(Cue::Beep3),
        (false, 1..=5) => Some(Cue::Counter),
        (false, 0) => Some(Cue::Eliminated),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_boundary_crossed_in_the_zone_beeps_by_band_and_outside_it_counts_the_last_five() {
        assert_eq!(cue(10.01, 9.99, true), Some(Cue::Danger));
        assert_eq!(cue(9.02, 8.98, true), Some(Cue::Beep1));
        assert_eq!(cue(5.02, 4.98, true), Some(Cue::Beep2));
        assert_eq!(cue(2.02, 1.98, true), Some(Cue::Beep3));
        assert_eq!(cue(5.02, 4.98, false), Some(Cue::Counter));
        assert_eq!(cue(6.02, 5.98, false), None);
        assert_eq!(cue(5.5, 5.49, false), None, "no boundary inside the frame");
    }

    #[test]
    fn a_new_window_after_the_old_one_ran_out_plays_the_eliminated_cue_outside_the_zone_only() {
        assert_eq!(cue(0.0, 20.0, false), Some(Cue::Eliminated));
        assert_eq!(cue(0.0, 20.0, true), None);
    }
}
