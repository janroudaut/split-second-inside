//! `0x8d2490`: ramp of the high-speed effect scale (component at vehicle `+0x830`, settings `HighSpeedEffects`).

use crate::kinematics::MPH_PER_MPS;
use crate::settings::HighSpeedEffects;

/// Component fields: `+0x04` scale, `+0x08` time at high speed.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct HighSpeed {
    pub scale: f32,
    pub time: f32,
}

impl HighSpeed {
    /// `speed` is the vehicle speed in m/s (`veh+0x17fc`).
    pub fn update(&mut self, cfg: &HighSpeedEffects, speed: f32, dt: f32) {
        let full = cfg.m_time_at_high_speed_for_full_scale;
        if speed * MPH_PER_MPS > cfg.m_high_speed_mph {
            let t = self.time + dt;
            self.time = if t > full { full } else { t };
        } else {
            let t = self.time - cfg.m_decrease_scale * dt;
            self.time = if 0.0 > t { 0.0 } else { t };
        }
        let s = self.time / full;
        self.scale = if 0.0 > s { 0.0 } else if s > 1.0 { 1.0 } else { s };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg() -> HighSpeedEffects {
        HighSpeedEffects { m_high_speed_mph: 100.0, m_time_at_high_speed_for_full_scale: 2.0, m_decrease_scale: 4.0 }
    }

    #[test]
    fn ramps_up_then_saturates_then_decays() {
        // 50 m/s = 111.87 mph > 100: time 0 -> 0.5 -> 1.0 -> 1.5 -> 2.0 -> clamped 2.0
        let mut h = HighSpeed::default();
        for _ in 0..3 {
            h.update(&cfg(), 50.0, 0.5);
        }
        assert_eq!((h.time, h.scale), (1.5, 0.75));
        h.update(&cfg(), 50.0, 0.5);
        h.update(&cfg(), 50.0, 0.5);
        assert_eq!((h.time, h.scale), (2.0, 1.0));
        // 10 m/s = 22.4 mph <= 100: time -= 4 * 0.25 = 1.0 -> 1.0, scale 0.5, then 0
        h.update(&cfg(), 10.0, 0.25);
        assert_eq!((h.time, h.scale), (1.0, 0.5));
        h.update(&cfg(), 10.0, 0.5);
        assert_eq!((h.time, h.scale), (0.0, 0.0));
    }
}
