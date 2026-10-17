//! `0x8d1dc0`: multiplayer catch-up ("MultplayerCatchup" tweaks) state at vehicle `+0x8c8`.

/// Tweak variables registered by `0xb8c560..0xb8c5d0`; the values are the initial ones.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CatchupTweaks {
    /// `MultplayerCatchup/Top speed delta` (`0xd48c60`)
    pub top_speed_delta: f32,
    /// `MultplayerCatchup/MaxFrictionMultiplier` (`0xd48c68`)
    pub max_friction_multiplier: f32,
    /// `MultplayerCatchup/LowerLimitFrictionMultiplier` (`0xd48c70`)
    pub lower_limit_friction_multiplier: f32,
}

impl Default for CatchupTweaks {
    fn default() -> Self {
        Self { top_speed_delta: 30.0, max_friction_multiplier: 2.0, lower_limit_friction_multiplier: 0.2 }
    }
}

/// Fields `+0x00..+0x0c`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Catchup {
    pub friction_multiplier: f32,
    pub top_speed_delta: f32,
    pub speed_mph: f32,
    pub amount: f32,
}

impl Catchup {
    /// `amount` = `veh+0x1858` (per-slot value of the race manager, 0 when catch-up is off).
    pub fn update(&mut self, t: &CatchupTweaks, speed_mph: f32, amount: f32) {
        let f = t.max_friction_multiplier * amount + 1.0;
        self.friction_multiplier = if f > t.lower_limit_friction_multiplier { f } else { t.lower_limit_friction_multiplier };
        self.top_speed_delta = t.top_speed_delta * amount;
        self.speed_mph = speed_mph;
        self.amount = amount;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn friction_multiplier_follows_amount() {
        let t = CatchupTweaks::default();
        let mut c = Catchup::default();
        // amount 0.25: 2 * 0.25 + 1 = 1.5; top speed delta 30 * 0.25 = 7.5
        c.update(&t, 80.0, 0.25);
        assert_eq!((c.friction_multiplier, c.top_speed_delta, c.speed_mph, c.amount), (1.5, 7.5, 80.0, 0.25));
        // amount -0.9: 2 * -0.9 + 1 = -0.8 -> lower limit 0.2
        c.update(&t, 80.0, -0.9);
        assert_eq!(c.friction_multiplier, 0.2);
    }
}
