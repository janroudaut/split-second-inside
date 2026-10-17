//! Scalar derivations at the head of the per-vehicle update `0x8c1450` and the two body corrections around the
//! wheel forces. Body layout: `+0xe0/+0xf0/+0x100` rotation columns, `+0x1a0` linear and `+0x1b0` angular velocity.

/// Conversion constant `0xbb7cc4` (the literal is 2.2374146, not 2.2369363).
pub const MPH_PER_MPS: f32 = 2.2374146;
/// Literal `0xc35234`.
pub const GRAVITY: f32 = 9.81;
/// `.data` value `0xd48714`, read by the grounded branch of the update; no code writes it.
pub const ROLL_RATE_LIMIT: f32 = 1.0;

/// Forward speed in mph: velocity projected on rotation column 2.
pub fn forward_speed_mph(col2: [f32; 3], v: [f32; 3]) -> f32 {
    (col2[2] * v[2] + col2[1] * v[1] + col2[0] * v[0]) * MPH_PER_MPS
}

/// Speed in mph as computed before the sub-updates (`0x8c1516`): `z^2 + (y^2 + x^2)`.
pub fn speed_mph_before(v: [f32; 3]) -> f32 {
    (v[2] * v[2] + (v[1] * v[1] + v[0] * v[0])).sqrt() * MPH_PER_MPS
}

/// Speed in mph as recomputed after the wheel update (`0x8c1608`): `(x^2 + z^2) + y^2`.
pub fn speed_mph_after(v: [f32; 3]) -> f32 {
    ((v[0] * v[0] + v[2] * v[2]) + v[1] * v[1]).sqrt() * MPH_PER_MPS
}

/// Force that cancels the lateral component of gravity (`0x8c1621..0x8c1708`): `(m * col0.y * g) * col0`.
pub fn lateral_gravity_force(mass: f32, col0: [f32; 4]) -> [f32; 4] {
    let s = mass * col0[1] * GRAVITY;
    [s * col0[0], s * col0[1], s * col0[2], s * col0[3]]
}

/// Grounded branch (`0x8c2222..0x8c230c`): the angular-velocity component about rotation column 2 is clamped to
/// `[-1, 1]` rad/s. Returns the new angular velocity when the clamp applies.
pub fn limit_roll_rate(col2: [f32; 4], w: [f32; 4]) -> Option<[f32; 4]> {
    let d = (col2[0] * w[0] + col2[2] * w[2]) + col2[1] * w[1];
    if !(d > ROLL_RATE_LIMIT || -ROLL_RATE_LIMIT > d) {
        return None;
    }
    let c = if -ROLL_RATE_LIMIT > d { -ROLL_RATE_LIMIT } else if d > ROLL_RATE_LIMIT { ROLL_RATE_LIMIT } else { d };
    let mut out = [0.0; 4];
    for i in 0..4 {
        out[i] = col2[i] * c + (w[i] - col2[i] * d);
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn speeds() {
        // v = (3, 4, 12): |v| = 13 -> 13 * 2.2374146 = 29.086390
        assert!((speed_mph_before([3.0, 4.0, 12.0]) - 29.08639).abs() < 1e-4);
        assert!((speed_mph_after([3.0, 4.0, 12.0]) - 29.08639).abs() < 1e-4);
        // column 2 = (0, 0, 1): forward speed = vz * K = 12 * 2.2374146 = 26.848975
        assert!((forward_speed_mph([0.0, 0.0, 1.0], [3.0, 4.0, 12.0]) - 26.848975).abs() < 1e-4);
    }

    #[test]
    fn lateral_gravity() {
        // m = 1000, col0 = (0.6, 0.8, 0, 0): s = 1000 * 0.8 * 9.81 = 7848 -> (4708.8, 6278.4, 0, 0)
        let f = lateral_gravity_force(1000.0, [0.6, 0.8, 0.0, 0.0]);
        assert!((f[0] - 4708.8).abs() < 0.01 && (f[1] - 6278.4).abs() < 0.01 && f[2] == 0.0);
    }

    #[test]
    fn roll_rate_clamp() {
        // axis z, w = (0, 0, 3, 0): d = 3 -> w' = axis * 1 + (w - axis * 3) = (0, 0, 1, 0)
        let w = limit_roll_rate([0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 3.0, 0.0]).unwrap();
        assert_eq!(w, [0.0, 0.0, 1.0, 0.0]);
        // d = -2.5 -> clamp to -1: z = -1
        assert_eq!(limit_roll_rate([0.0, 0.0, 1.0, 0.0], [0.5, 0.0, -2.5, 0.0]).unwrap(), [0.5, 0.0, -1.0, 0.0]);
        // |d| <= 1: untouched
        assert!(limit_roll_rate([0.0, 0.0, 1.0, 0.0], [0.5, 0.0, 0.9, 0.0]).is_none());
    }
}
