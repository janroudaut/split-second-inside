//! `0x8d1f10`: body roll and pitch (component at vehicle `+0x84c`, settings `BodyRoll`, `cfg+0x1490`).
//! Two springs follow the scaled roll and pitch inputs; their angles (degrees) become a rotation matrix.

use crate::settings::BodyRoll;
use crate::spring::Spring;

const DEG_TO_RAD: f32 = 0.017453292;

pub type Mat3 = [[f32; 3]; 3];

pub const IDENTITY: Mat3 = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];

/// Fields: matrix at `+0x00..+0x28` (rows of stride 0x10), roll spring `+0x34`, pitch spring `+0x58`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BodyRollState {
    pub matrix: Mat3,
    pub roll: Spring,
    pub pitch: Spring,
}

impl Default for BodyRollState {
    fn default() -> Self {
        Self { matrix: IDENTITY, roll: Spring::default(), pitch: Spring::default() }
    }
}

/// `0x5768a0(axis, angle)`: row-vector rotation matrix about `axis`.
pub fn axis_angle(axis: [f32; 3], angle: f32) -> Mat3 {
    let [x, y, z] = axis;
    let c = (angle as f64).cos() as f32;
    let ns = -((angle as f64).sin() as f32);
    let k = |a: f32, b: f32| a * b - a * b * c;
    [
        [x * x - x * x * c + c, k(y, x) - z * ns, k(x, z) + y * ns],
        [k(y, x) + z * ns, y * y - y * y * c + c, k(y, z) - x * ns],
        [k(x, z) - y * ns, k(y, z) + x * ns, z * z - z * z * c + c],
    ]
}

/// `0x449710(out, a, b)`: `out = a * b`, each cell `(a_i0 b_0j + a_i1 b_1j) + a_i2 b_2j`.
pub fn mul(a: &Mat3, b: &Mat3) -> Mat3 {
    let mut o = [[0.0; 3]; 3];
    for i in 0..3 {
        for j in 0..3 {
            o[i][j] = a[i][0] * b[0][j] + a[i][1] * b[1][j] + a[i][2] * b[2][j];
        }
    }
    o
}

impl BodyRollState {
    /// `drift` selects the `Drift*` setting variants (the byte argument of the original).
    pub fn update(&mut self, cfg: &BodyRoll, roll_in: f32, pitch_in: f32, drift: bool, dt: f32) {
        let (r, p) = if drift {
            (
                [cfg.roll_drift_spring_strength, cfg.roll_drift_spring_dampening, cfg.roll_drift_input_scale, cfg.roll_max_velocity_009, cfg.roll_drift_max_angle],
                [cfg.pitch_drift_spring_strength, cfg.pitch_drift_spring_dampening, cfg.pitch_drift_input_scale, cfg.pitch_max_velocity_009, cfg.pitch_drift_max_angle],
            )
        } else {
            (
                [cfg.roll_spring_strength, cfg.roll_spring_dampening, cfg.roll_input_scale, cfg.roll_max_velocity_004, cfg.roll_max_angle],
                [cfg.pitch_spring_strength, cfg.pitch_spring_dampening, cfg.pitch_input_scale, cfg.pitch_max_velocity_004, cfg.pitch_max_angle],
            )
        };
        self.roll.configure(1.0, r[0], r[1], r[4], r[3]);
        self.pitch.configure(1.0, p[0], p[1], p[4], p[3]);
        self.roll.target = r[2] * roll_in;
        self.pitch.target = -0.0 - p[2] * pitch_in;
        self.roll.step(dt);
        self.pitch.step(dt);
        let about_z = axis_angle([0.0, 0.0, 1.0], self.roll.pos * DEG_TO_RAD);
        let about_x = axis_angle([1.0, 0.0, 0.0], self.pitch.pos * DEG_TO_RAD);
        self.matrix = mul(&about_z, &about_x);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: &Mat3, b: &Mat3) -> bool {
        (0..3).all(|i| (0..3).all(|j| (a[i][j] - b[i][j]).abs() < 1e-6))
    }

    #[test]
    fn quarter_turn_about_z() {
        // c = 0, s = 1: m01 = 0 - z*(-s) = 1, m10 = z*(-s) = -1, m22 = 1
        let m = axis_angle([0.0, 0.0, 1.0], core::f32::consts::FRAC_PI_2);
        assert!(close(&m, &[[0.0, 1.0, 0.0], [-1.0, 0.0, 0.0], [0.0, 0.0, 1.0]]));
    }

    #[test]
    fn product_by_hand() {
        let a = [[1.0, 2.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
        let b = [[1.0, 0.0, 0.0], [3.0, 1.0, 0.0], [0.0, 0.0, 2.0]];
        // row 0: (1*1 + 2*3, 1*0 + 2*1, 0) = (7, 2, 0)
        assert_eq!(mul(&a, &b), [[7.0, 2.0, 0.0], [3.0, 1.0, 0.0], [0.0, 0.0, 2.0]]);
    }

    #[test]
    fn first_update_moves_roll_spring() {
        // strength 10, damping 0, input scale 0.5, max angle 10, max velocity 100; roll input 4 -> target 2
        // a = 20; v = 20 * 0.1 = 2; angle = 0.2 deg; the pitch input 0 keeps the pitch spring at 0
        let cfg = BodyRoll {
            roll_spring_strength: 10.0,
            roll_input_scale: 0.5,
            roll_max_angle: 10.0,
            roll_max_velocity_004: 100.0,
            pitch_spring_strength: 10.0,
            pitch_max_angle: 10.0,
            pitch_max_velocity_004: 100.0,
            ..BodyRoll::default()
        };
        let mut s = BodyRollState::default();
        s.update(&cfg, 4.0, 0.0, false, 0.1);
        assert!((s.roll.pos - 0.2).abs() < 1e-6 && s.pitch.pos == 0.0);
        let want = axis_angle([0.0, 0.0, 1.0], 0.2 * DEG_TO_RAD);
        assert!(close(&s.matrix, &want));
        assert!((s.matrix[0][1] - (0.2f32 * DEG_TO_RAD)).abs() < 1e-6);
    }
}
