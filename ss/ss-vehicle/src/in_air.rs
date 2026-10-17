//! In-air stabilisation, `0x8c2318..0x8c2656` of the per-vehicle update. While no wheel touches the ground (and
//! `veh+0x67c == 0x1d`), the angular velocity is nudged so that the car pitches and rolls back towards upright and
//! yaws towards its velocity direction. Tweaks `Vehicles/InAirStabilisation/000..007` (initial values below).

const DEG_TO_RAD: f32 = 0.0174532924;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct InAirTweaks {
    pub enabled: bool,
    /// 001: the stabilisation is skipped at or above this angular speed (rad/s)
    pub max_angular_speed: f32,
    /// 002, 004, 005
    pub pitch_strength: f32,
    pub roll_strength: f32,
    pub yaw_strength: f32,
    /// 003: pitch to align to, degrees
    pub pitch_align_degrees: f32,
    /// 006: seconds in the air before it starts
    pub start_time: f32,
    /// 007: the rates are scaled by this time and subtracted from the angles
    pub advance_time: f32,
}

impl Default for InAirTweaks {
    fn default() -> Self {
        Self { enabled: true, max_angular_speed: 5.0, pitch_strength: 1.0, roll_strength: 1.0, yaw_strength: 1.0, pitch_align_degrees: 5.0, start_time: 0.1, advance_time: 1.0 }
    }
}

pub struct Body {
    /// rotation columns 0, 1, 2 (`+0xe0`, `+0xf0`, `+0x100`), x y z w
    pub col0: [f32; 4],
    pub col1: [f32; 4],
    pub col2: [f32; 4],
    pub linear_velocity: [f32; 3],
    pub angular_velocity: [f32; 4],
}

/// New angular velocity to store through slot `+0x44`, or `None` when the stabilisation does not apply.
/// `air_time` is `veh+0x1898`.
pub fn stabilise(t: &InAirTweaks, air_time: f32, b: &Body) -> Option<[f32; 4]> {
    if !t.enabled || air_time < t.start_time {
        return None;
    }
    let w = b.angular_velocity;
    let speed_sq = (w[0] * w[0] + w[2] * w[2]) + w[1] * w[1];
    if !(t.max_angular_speed > speed_sq.sqrt()) {
        return None;
    }
    let (c0, c1, r2) = (b.col0, b.col1, b.col2);
    let dot0 = (c0[2] * w[2] + c0[0] * w[0]) + c0[1] * w[1];
    let a1 = r2[1].atan2(c1[1]);
    let p = ((a1 - dot0 * t.advance_time) + t.pitch_align_degrees * DEG_TO_RAD) * t.pitch_strength;
    let a2 = (-c0[1]).atan2(c1[1]);
    let dot_r = w[1] * r2[1] + (r2[0] * w[0] + r2[2] * w[2]);
    let q = (a2 - dot_r * t.advance_time) * t.roll_strength;
    let mut corr = [0.0; 4];
    for i in 0..4 {
        corr[i] = q * r2[i] + p * c0[i];
    }
    let v = b.linear_velocity;
    let v_sq = (v[0] * v[0] + v[2] * v[2]) + v[1] * v[1];
    if v_sq.sqrt() > 1.0 {
        let inv = 1.0 / v_sq.sqrt();
        let n = [v[0] * inv, v[1] * inv, v[2] * inv];
        let dotv0 = (c0[2] * n[2] + c0[0] * n[0]) + c0[1] * n[1];
        let dotv2 = (n[0] * r2[0] + n[2] * r2[2]) + r2[1] * n[1];
        let yaw = dotv0.atan2(dotv2);
        let dot1 = (c1[0] * w[0] + c1[2] * w[2]) + c1[1] * w[1];
        let yw = (yaw - dot1 * t.advance_time) * t.yaw_strength;
        for i in 0..4 {
            corr[i] += c1[i] * yw;
        }
    }
    Some([corr[0] + w[0], corr[1] + w[1], corr[2] + w[2], corr[3] + w[3]])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn level() -> Body {
        Body {
            col0: [1.0, 0.0, 0.0, 0.0],
            col1: [0.0, 1.0, 0.0, 0.0],
            col2: [0.0, 0.0, 1.0, 0.0],
            linear_velocity: [0.0, 0.0, 10.0],
            angular_velocity: [0.0; 4],
        }
    }

    #[test]
    fn level_car_is_pitched_by_the_alignment_angle() {
        // A1 = atan2(0, 1) = 0, no rates: P = (0 - 0 + 5 deg) * 1 = 0.0872665 rad about column 0
        // A2 = atan2(-0, 1) = 0, velocity along column 2: yaw angle 0 -> only the pitch term remains
        let w = stabilise(&InAirTweaks::default(), 0.5, &level()).unwrap();
        assert!((w[0] - 0.0872665).abs() < 1e-6 && w[1].abs() < 1e-6 && w[2] == 0.0, "{w:?}");
    }

    #[test]
    fn velocity_to_the_side_yaws_the_car_towards_it() {
        // n = (0.70710678, 0, 0.70710678): c0.n = r2.n = 0.7071 -> Y = atan2(0.7071, 0.7071) = pi/4 = 0.7853982
        // rate along column 1 is 0 -> yaw term 0.7853982 about the up axis
        let mut b = level();
        b.linear_velocity = [5.0, 0.0, 5.0];
        let w = stabilise(&InAirTweaks::default(), 0.5, &b).unwrap();
        assert!((w[1] - 0.7853982).abs() < 1e-5, "{w:?}");
    }

    #[test]
    fn gates() {
        let t = InAirTweaks::default();
        assert!(stabilise(&t, 0.05, &level()).is_none());
        let mut b = level();
        b.angular_velocity = [5.0, 0.0, 0.0, 0.0];
        assert!(stabilise(&t, 0.5, &b).is_none());
        assert!(stabilise(&InAirTweaks { enabled: false, ..t }, 0.5, &level()).is_none());
    }

    #[test]
    fn slow_cars_skip_the_yaw_term() {
        let mut b = level();
        b.linear_velocity = [0.5, 0.0, 0.5];
        let w = stabilise(&InAirTweaks::default(), 0.5, &b).unwrap();
        assert!(w[1].abs() < 1e-6);
    }
}
