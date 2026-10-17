//! Control hand-back timers of `0x4bd0d0` (docs/review/07 §7): `game_setup/ai_to_human_control_timer[...]`.

pub const TAKEDOWN_CAMERA_MODE_ID: u32 = 5;
pub const TWEAK_RANGE: (f32, f32) = (0.0, 10.0);

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HandBack {
    generic: f32,
    after_takedown: f32,
}

impl Default for HandBack {
    fn default() -> Self {
        Self { generic: 0.5, after_takedown: 2.0 }
    }
}

impl HandBack {
    pub fn set(&mut self, generic: f32, after_takedown: f32) {
        let c = |v: f32| v.clamp(TWEAK_RANGE.0, TWEAK_RANGE.1);
        (self.generic, self.after_takedown) = (c(generic), c(after_takedown));
    }

    /// Timer value armed at player block `+0x114`, chosen by the player's camera mode id.
    pub fn timer(&self, camera_mode_id: u32) -> f32 {
        if camera_mode_id == TAKEDOWN_CAMERA_MODE_ID { self.after_takedown } else { self.generic }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_and_mode_selection() {
        let h = HandBack::default();
        assert_eq!((h.timer(5), h.timer(0), h.timer(4)), (2.0, 0.5, 0.5));
    }

    #[test]
    fn tweaks_clamped_to_range() {
        let mut h = HandBack::default();
        h.set(-1.0, 99.0);
        assert_eq!((h.timer(0), h.timer(5)), (0.0, 10.0));
    }
}
