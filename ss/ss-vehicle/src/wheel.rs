//! Wheel rotation integrator `0x8cdaa0(this = wheel, dt, wheel index)`; the index argument is not read.

/// 180 mph in m/s (`0xc36d90`).
const MAX_RIM_SPEED: f32 = 80.45;

/// Wheel object fields: `+0x44` rotation angle, `+0x48` angular velocity, `+0x84` extra spin.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WheelRotation {
    pub angle: f32,
    pub velocity: f32,
    pub extra_spin: f32,
}

impl WheelRotation {
    /// `radius` is `[wheel+0x40] + 0xe0` (the wheel settings; the quotient `80.45 / x` caps the angular velocity,
    /// so `x` is read as the rolling radius **[inf]**; `wheel+0x48` is also overwritten by the dispatcher `0x8cd730`, see chapter 6b section 7).
    pub fn integrate(&mut self, radius: f32, dt: f32) {
        let hi = MAX_RIM_SPEED / radius;
        let lo = -0.0 - hi;
        if lo > self.velocity {
            self.velocity = lo;
        } else if self.velocity > hi {
            self.velocity = hi;
        }
        self.angle = (self.extra_spin + self.velocity) * dt + self.angle;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clamps_to_rim_speed_over_radius_then_integrates() {
        // radius 0.5 -> limit 80.45 / 0.5 = 160.9; velocity 200 -> 160.9; angle = (10 + 160.9) * 0.1 + 1 = 18.09
        let mut w = WheelRotation { angle: 1.0, velocity: 200.0, extra_spin: 10.0 };
        w.integrate(0.5, 0.1);
        assert!((w.velocity - 160.9).abs() < 1e-3 && (w.angle - 18.09).abs() < 1e-3);
        w.velocity = -500.0;
        w.integrate(0.5, 0.0);
        assert!((w.velocity + 160.9).abs() < 1e-3);
    }

    #[test]
    fn inside_the_limit_the_velocity_is_kept() {
        let mut w = WheelRotation { velocity: 30.0, ..Default::default() };
        w.integrate(0.4, 0.5);
        assert_eq!((w.velocity, w.angle), (30.0, 15.0));
    }
}
