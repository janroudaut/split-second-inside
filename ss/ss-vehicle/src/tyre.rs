//! Per-wheel tyre model: `0x8ce010` (forces for the update: slip, grip, friction limits), `0x8ce780` (one friction
//! sub-step: accumulated impulses clamped by the friction circle, applied to the body), helpers `0x8d5130`,
//! `0x65f850`, `0x667590` (steering basis).
//!
//! Wheel object (0x390 bytes, constructor `0x8cda00`): only the fields these routines read or write are named. The
//! settings pointer at `+0x40` is replaced by [`WheelParams`]; the settings word `+0xe0` is the constant
//! [`crate::wheel::SETTINGS_E0`].

use crate::interface::CarBody;
use crate::settings::{FrontWheels, RearWheels};
use crate::wheel::SETTINGS_E0;
use crate::Curve;

const K_MPH: f32 = 2.2374146; // 0xbb7cc4
const RAD_TO_DEG: f32 = 57.2957764; // 0xbb8da0
const ONE_OVER_90: f32 = 0.0111111114; // 0xc27f60
const GRAVITY: f32 = 9.81000042; // 0xc36d8c
const BRAKE_ABS_LIMIT: f32 = 0.1; // 0xba0d5c
const BRAKE_EXTRA_INERTIA: f32 = 150.0; // .data 0xd48a8c, no tweak registration
const SLIP_MIN_SPEED: f32 = 0.05; // 0xba108c
const SLIDING_LATERAL_SCALE: f32 = 0.1; // 0xba0d5c

/// The `Wheels` settings block (`cfg+0x910` rear, `cfg+0xae0` front) as the tyre routines read it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WheelParams {
    /// `+0xe4`
    pub inertia: f32,
    /// `+0xe8`, `+0xec`
    pub lat_adhesive_limit: f32,
    pub long_adhesive_limit: f32,
    /// `+0x0`, `+0x70`, `+0xf8`, `+0x140`, `+0x188`
    pub long_slip_ratio_to_grip: Curve,
    pub lat_slip_angle_to_grip: Curve,
    pub vertical_load_to_lateral_force: Curve,
    pub speed_to_friction_downforce_factor: Curve,
    pub drift_angle_to_downforce_scale: Curve,
}

impl From<&RearWheels> for WheelParams {
    fn from(s: &RearWheels) -> Self {
        Self {
            inertia: s.wheel_inertia,
            lat_adhesive_limit: s.lat_adhesive_limit,
            long_adhesive_limit: s.long_adhesive_limit,
            long_slip_ratio_to_grip: s.long_slip_ratio_to_grip_curve.clone(),
            lat_slip_angle_to_grip: s.lat_slip_angle_to_grip_curve.clone(),
            vertical_load_to_lateral_force: s.vertical_load_to_lateral_force.clone(),
            speed_to_friction_downforce_factor: s.speed_to_friction_downforce_factor_curve.clone(),
            drift_angle_to_downforce_scale: s.drift_angle_to_downforce_scale.clone(),
        }
    }
}

impl From<&FrontWheels> for WheelParams {
    fn from(s: &FrontWheels) -> Self {
        Self {
            inertia: s.wheel_inertia,
            lat_adhesive_limit: s.lat_adhesive_limit,
            long_adhesive_limit: s.long_adhesive_limit,
            long_slip_ratio_to_grip: s.long_slip_ratio_to_grip_curve.clone(),
            lat_slip_angle_to_grip: s.lat_slip_angle_to_grip_curve.clone(),
            vertical_load_to_lateral_force: s.vertical_load_to_lateral_force.clone(),
            speed_to_friction_downforce_factor: s.speed_to_friction_downforce_factor_curve.clone(),
            drift_angle_to_downforce_scale: s.drift_angle_to_downforce_scale.clone(),
        }
    }
}

/// Fields of a wheel object. Names describe the value; roles are **[inf]**.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wheel {
    /// `+0x00` contact point projected on the plane through the centre of mass perpendicular to the body's up axis
    pub contact: [f32; 4],
    /// `+0x10` rolling direction in world space, `+0x20` lateral direction
    pub dir_long: [f32; 4],
    pub dir_lat: [f32; 4],
    /// `+0x30` ground normal of the ray hit
    pub normal: [f32; 4],
    /// `+0x44` rotation angle (`wheel::WheelRotation`), `+0x48` spin rate, `+0x84` extra spin
    pub angle: f32,
    pub spin: f32,
    pub extra_spin: f32,
    /// `+0x4c`, `+0x50`: effective masses along the lateral and rolling directions at the contact
    pub eff_mass_lat: f32,
    pub eff_mass_long: f32,
    /// `+0x54`: series combination of the rolling effective mass and the wheel inertia
    pub eff_mass_series: f32,
    /// `+0x58`: wheel inertia (plus 150 while braking hard)
    pub inertia: f32,
    /// `+0x5c`: longitudinal slip ratio in [0, 1]
    pub slip_ratio: f32,
    /// `+0x60`: slip angle over 90 degrees
    pub slip_angle: f32,
    /// `+0x64`: rim speed minus ground speed along the rolling direction
    pub slip_speed: f32,
    /// `+0x68`: signed ground speed along the lateral direction
    pub lateral_speed: f32,
    /// `+0x6c`, `+0x70`: grip from the slip curves
    pub grip_long: f32,
    pub grip_lat: f32,
    /// `+0x74`, `+0x78`: impulses accumulated over the sub-steps (rolling, lateral)
    pub acc_long: f32,
    pub acc_lat: f32,
    /// `+0x7c`, `+0x80`: per-sub-step ceilings of the lateral and rolling impulse
    pub limit_lat: f32,
    pub limit_long: f32,
    /// `+0x88`: the friction circle clipped the impulse this update
    pub saturated: bool,
    /// `+0x89`: wheel touches the ground (copied from `veh+0x18a6+k`)
    pub grounded: bool,
    /// `+0x8c`, `+0x90`: force ceilings along rolling and lateral directions
    pub force_long_max: f32,
    pub force_lat_max: f32,
    /// `+0x94`, `+0x98`, `+0x9c`, `+0xa0`, `+0x2f8`, `+0x2fc`: derived values that only the debug display reads **[inf]**
    pub o94: f32,
    pub o98: f32,
    pub o9c: f32,
    pub oa0: f32,
    pub o2f8: f32,
    pub o2fc: f32,
}

/// Arguments of `0x8ce010` besides the body and the settings.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ForceInputs {
    /// contact point `p_k = origin + dir * length`
    pub point: [f32; 4],
    /// hit normal (`veh+0x460 + 0x10 k`)
    pub normal: [f32; 4],
    /// wheel basis in the body frame: rows 0 (lateral) and 2 (rolling) are used; identity for rear wheels, steered for front
    pub basis: [[f32; 4]; 3],
    /// drive torque term and brake torque term
    pub drive: f32,
    pub brake: f32,
    /// vertical load (weight transfer output)
    pub load: f32,
    /// `veh+0x134`
    pub a7: f32,
    /// handling modifier of the wheel times `veh+0x6a4`
    pub modifier: f32,
    /// `veh+0x564`
    pub skid: f32,
    pub dt: f32,
    /// the car is sliding into a wall: lateral grip x 0.1
    pub sliding: bool,
}

fn abs(x: f32) -> f32 {
    if 0.0 > x { -0.0 - x } else { x }
}

/// `0x65f850`: `v` (rows of a matrix) times the body rotation `l`, w = 0.
pub fn vec_times_matrix(v: [f32; 3], l: [[f32; 4]; 3]) -> [f32; 4] {
    [
        ((l[2][0] * v[2]) + (l[1][0] * v[1])) + (l[0][0] * v[0]),
        ((l[2][1] * v[2]) + (l[1][1] * v[1])) + (l[0][1] * v[0]),
        ((v[2] * l[2][2]) + (v[1] * l[1][2])) + (v[0] * l[0][2]),
        0.0,
    ]
}

/// `0x6674d0` quaternion (x, y, z, w) to the 3x4 matrix.
pub fn quat_to_matrix(q: [f32; 4]) -> [[f32; 4]; 3] {
    let (x, y, z, w) = (q[0], q[1], q[2], q[3]);
    let (tx, ty, tz) = (x * 2.0, y * 2.0, z * 2.0);
    let (xx, xy, xz) = (x * tx, x * ty, x * tz);
    let (yy, yz) = (y * ty, y * tz);
    let zz = z * tz;
    let (xw, yw, zw) = (tx * w, ty * w, tz * w);
    [
        [1.0 - (zz + yy), zw + xy, xz - yw, 0.0],
        [xy - zw, 1.0 - (zz + xx), xw + yz, 0.0],
        [xz + yw, yz - xw, 1.0 - (xx + yy), 0.0],
    ]
}

/// `0x667590(axis, angle)` = `0x667af0` (half-angle quaternion) then `0x6674d0`.
pub fn axis_angle_matrix(axis: [f32; 4], angle: f32) -> [[f32; 4]; 3] {
    quat_to_matrix(axis_angle_quat(axis, angle))
}

/// `0x667af0`: `(axis * sin(angle / 2), cos(angle / 2))`.
pub fn axis_angle_quat(axis: [f32; 4], angle: f32) -> [f32; 4] {
    let half = angle * 0.5;
    let (s, c) = ((half as f64).sin() as f32, (half as f64).cos() as f32);
    [axis[0] * s, axis[1] * s, axis[2] * s, c]
}

/// `0x61f960(a, b)`: the quaternion product `a * b` in the operand order of the code (`b` is applied after `a`).
pub fn quat_mul(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    [
        (((b[2] * a[1]) - (a[2] * b[1])) + (b[0] * a[3])) + (a[0] * b[3]),
        (((a[2] * b[0]) - (b[2] * a[0])) + (b[1] * a[3])) + (b[3] * a[1]),
        (((b[1] * a[0]) - (b[0] * a[1])) + (b[2] * a[3])) + (a[2] * b[3]),
        (a[3] * b[3]) - (((a[0] * b[0]) + (b[1] * a[1])) + (a[2] * b[2])),
    ]
}

/// `0x8d5130(body, point, direction)`: `1 / (n . ((I^-1 (r x n)) x r) + inverse mass)`, `r = point - centre of mass`.
pub fn effective_mass<B: CarBody>(b: &B, point: [f32; 4], n: [f32; 4]) -> f32 {
    let m = b.inverse_inertia_world();
    let com = b.center_of_mass();
    let (rx, ry, rz) = (point[0] - com[0], point[1] - com[1], point[2] - com[2]);
    let (nx, ny, nz) = (n[0], n[1], n[2]);
    let a = [nz * ry - ny * rz, nx * rz - nz * rx, ny * rx - nx * ry];
    let a2 = [
        ((a[2] * m[2][0]) + (a[1] * m[1][0])) + (a[0] * m[0][0]),
        ((a[2] * m[2][1]) + (a[1] * m[1][1])) + (a[0] * m[0][1]),
        ((a[2] * m[2][2]) + (a[1] * m[1][2])) + (a[0] * m[0][2]),
    ];
    let y = a2[2] * rx - a2[0] * rz;
    let z = a2[0] * ry - a2[1] * rx;
    let x = a2[1] * rz - a2[2] * ry;
    1.0 / ((((ny * y) + (nz * z)) + (nx * x)) + b.inverse_mass())
}

impl Default for Wheel {
    /// The state left by the constructor `0x8cda00` (zeroed memory elsewhere).
    fn default() -> Self {
        Self {
            contact: [0.0; 4],
            dir_long: [0.0, 0.0, 1.0, 0.0],
            dir_lat: [1.0, 0.0, 0.0, 0.0],
            normal: [0.0; 4],
            angle: 0.0,
            spin: 0.0,
            extra_spin: 0.0,
            eff_mass_lat: 1.0,
            eff_mass_long: 1.0,
            eff_mass_series: 1.0,
            inertia: 1.0,
            slip_ratio: 0.0,
            slip_angle: 0.0,
            slip_speed: 0.0,
            lateral_speed: 0.0,
            grip_long: 0.0,
            grip_lat: 0.0,
            acc_long: 0.0,
            acc_lat: 0.0,
            limit_lat: 0.0,
            limit_long: 0.0,
            saturated: false,
            grounded: false,
            force_long_max: 0.0,
            force_lat_max: 0.0,
            o94: 0.0,
            o98: 0.0,
            o9c: 0.0,
            oa0: 0.0,
            o2f8: 0.0,
            o2fc: 0.0,
        }
    }
}

impl Wheel {
    /// `0x8ce010`. Computes the contact data, the spin update and the friction ceilings; clears the accumulated impulses.
    pub fn compute_forces<B: CarBody>(&mut self, p: &WheelParams, body: &B, i: &ForceInputs) {
        let rot = body.rotation_columns();
        let u = rot[1];
        let (v, w) = (body.linear_velocity(), body.angular_velocity());
        let com = body.center_of_mass();
        let speed = (v[2] * v[2] + (v[1] * v[1] + v[0] * v[0])).sqrt();
        let pt = i.point;
        let d = [pt[0] - com[0], pt[1] - com[1], pt[2] - com[2]];
        let t = ((u[0] * d[0]) + (u[2] * d[2])) + (u[1] * d[1]);
        let pp = [pt[0] - u[0] * t, pt[1] - u[1] * t, pt[2] - u[2] * t, pt[3] - u[3] * t];
        let r = [pp[0] - com[0], pp[1] - com[1], pp[2] - com[2]];
        let vp = [
            v[0] + (w[1] * r[2] - w[2] * r[1]),
            v[1] + (w[2] * r[0] - w[0] * r[2]),
            v[2] + (w[0] * r[1] - w[1] * r[0]),
        ];
        let m = &i.basis;
        self.dir_long = vec_times_matrix([m[2][0], m[2][1], m[2][2]], rot);
        self.dir_lat = vec_times_matrix([m[0][0], m[0][1], m[0][2]], rot);

        let inertia = p.inertia;
        let mut inertia2 = inertia;
        if abs(i.brake) > BRAKE_ABS_LIMIT {
            inertia2 = BRAKE_EXTRA_INERTIA + inertia;
        }
        let m_long = effective_mass(body, pp, self.dir_long);
        let m_lat = effective_mass(body, pp, self.dir_lat);
        let inv_e0 = 1.0 / SETTINGS_E0;
        let drive_term = (inv_e0 * i.drive) * i.dt;
        let brake_term = (inv_e0 * i.brake) * i.dt;
        let spin0 = (inertia + m_long) * drive_term + self.spin;
        let m_eff = 1.0 / ((1.0 / m_long) + (1.0 / inertia2));
        let abs0 = abs(spin0);
        let step = if abs0 > brake_term { brake_term } else { abs0 };
        let sg = if 0.0 > spin0 { -1.0 } else { 1.0 };
        let spin = spin0 - sg * step;
        self.spin = spin;

        let dl = self.dir_long;
        let s_long = ((dl[2] * vp[2]) + (dl[1] * vp[1])) + (dl[0] * vp[0]);
        let slip_diff = (SETTINGS_E0 * spin) - s_long;
        let slip_ratio = if s_long > SLIP_MIN_SPEED {
            let a = abs(slip_diff / s_long);
            if 0.0 > a { 0.0 } else if a > 1.0 { 1.0 } else { a }
        } else {
            0.0
        };
        let grip_long = p.long_slip_ratio_to_grip.eval(slip_ratio) * i.modifier;

        let l2 = (vp[0] * vp[0] + vp[2] * vp[2]) + vp[1] * vp[1];
        let inv = if l2 == 0.0 { 0.0 } else { 1.0 / l2.sqrt() };
        let c = ((dl[2] * (vp[2] * inv)) + (dl[1] * (vp[1] * inv))) + ((inv * vp[0]) * dl[0]);
        let mut ac = abs(c);
        ac = if 0.0 > ac { 0.0 } else if ac > 1.0 { 1.0 } else { ac };
        ac = if -1.0 > ac { -1.0 } else if ac > 1.0 { 1.0 } else { ac };
        let slip_angle = (((ac as f64).acos() as f32) * RAD_TO_DEG) * ONE_OVER_90;
        let mut grip_lat = p.lat_slip_angle_to_grip.eval(slip_angle) * i.modifier;
        if i.sliding {
            grip_lat *= SLIDING_LATERAL_SCALE;
        }

        let f_speed = p.speed_to_friction_downforce_factor.eval(speed * K_MPH);
        let df = (p.drift_angle_to_downforce_scale.eval(i.skid) * f_speed) + 1.0;
        let l1 = p.vertical_load_to_lateral_force.eval(i.load) * df;
        let t23 = l1 * df;
        let mass = body.mass();
        let force_long_max = ((mass * p.long_adhesive_limit) * df) * GRAVITY;
        let force_lat_max = (((mass * p.lat_adhesive_limit) * df) * i.a7) * GRAVITY;

        let dt_lat = self.dir_lat;
        let s_lat = ((dt_lat[2] * vp[2]) + (dt_lat[1] * vp[1])) + (dt_lat[0] * vp[0]);
        let inv_dt = 1.0 / i.dt;

        self.lateral_speed = s_lat;
        self.contact = pp;
        self.slip_ratio = slip_ratio;
        self.slip_angle = slip_angle;
        self.slip_speed = slip_diff;
        self.grip_long = grip_long;
        self.grip_lat = grip_lat;
        self.normal = i.normal;
        self.eff_mass_long = m_long;
        self.inertia = inertia2;
        self.limit_lat = t23 * grip_lat;
        self.limit_long = t23 * grip_long;
        self.o2f8 = i.modifier;
        self.o2fc = l1;
        self.o98 = (inv_dt * abs(s_lat)) * m_lat;
        self.o9c = l1 * grip_lat;
        self.force_long_max = force_long_max;
        self.eff_mass_lat = m_lat;
        self.eff_mass_series = m_eff;
        self.o94 = (inv_dt * abs(slip_diff)) * m_eff;
        self.oa0 = l1 * grip_long;
        self.force_lat_max = force_lat_max;
        self.saturated = false;
        self.acc_long = 0.0;
        self.acc_lat = 0.0;
    }

    /// `0x8ce780`: one friction sub-step. `frac` is the share of the update already elapsed (i / n).
    pub fn substep<B: CarBody>(&mut self, p: &WheelParams, body: &mut B, dt: f32, inv_dt: f32, frac: f32) {
        let _ = p;
        let (v, w) = (body.linear_velocity(), body.angular_velocity());
        let com = body.center_of_mass();
        let c = self.contact;
        let spin = self.spin;
        let r = [c[0] - com[0], c[1] - com[1], c[2] - com[2]];
        let wr = [w[1] * r[2] - w[2] * r[1], w[2] * r[0] - w[0] * r[2], w[0] * r[1] - w[1] * r[0]];
        let vp = [v[0] + wr[0], v[1] + wr[1], v[2] + wr[2]];
        let dl = self.dir_long;
        let s_long = ((dl[2] * vp[2]) + (dl[1] * vp[1])) + (dl[0] * vp[0]);
        let slip_diff = (SETTINGS_E0 * spin) - s_long;
        let pl = (self.eff_mass_series * abs(slip_diff)) * inv_dt;
        let da = self.dir_lat;
        let s_lat = ((da[2] * vp[2]) + (da[1] * vp[1])) + (da[0] * vp[0]);
        let ql = ((self.eff_mass_lat * abs(s_lat)) * inv_dt) + self.acc_lat;
        let pl_total = self.acc_long + pl;
        let lim_lat = self.limit_lat * frac;
        let lim_long = self.limit_long * frac;
        let ql_c = if ql > lim_lat { lim_lat } else { ql };
        let pl_c = if pl_total > lim_long { lim_long } else { pl_total };
        let a = pl_c / self.force_long_max;
        let b = ql_c / self.force_lat_max;
        let (bb, aa) = (b * b, a * a);
        let (mut pl_c, mut ql_c) = (pl_c, ql_c);
        if aa + bb > 1.0 {
            let s = aa + bb;
            let k = if s == 0.0 { 0.0 } else { 1.0 / s.sqrt() };
            pl_c = self.force_long_max * (k * a);
            ql_c = self.force_lat_max * (k * b);
            self.saturated = true;
        }
        let d_ql = ql_c - self.acc_lat;
        let d_pl = pl_c - self.acc_long;
        let sg_long = if 0.0 > slip_diff { -1.0 } else { 1.0 };
        let long_part = sg_long * d_pl;
        let sg_lat = if 0.0 > s_lat { -1.0 } else { 1.0 };
        let lat_part = sg_lat * d_ql;
        self.spin = spin - (((long_part / self.inertia) * dt) / SETTINGS_E0);
        let k_long = long_part * dt;
        let a_vec = [dl[0] * k_long, dl[1] * k_long, dl[2] * k_long, dl[3] * k_long];
        let k_lat = (-0.0 - lat_part) * dt;
        let imp = [
            (k_lat * da[0]) + a_vec[0],
            (da[1] * k_lat) + a_vec[1],
            (da[2] * k_lat) + a_vec[2],
            (da[3] * k_lat) + a_vec[3],
        ];
        let n = self.normal;
        let dn = ((n[2] * imp[2]) + (n[1] * imp[1])) + (imp[0] * n[0]);
        let imp = [imp[0] - n[0] * dn, imp[1] - n[1] * dn, imp[2] - n[2] * dn, imp[3] - n[3] * dn];
        body.apply_point_impulse(imp, self.contact);
        self.acc_lat = ql_c;
        self.acc_long = pl_c;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::interface::SimpleBody;

    fn identity_basis() -> [[f32; 4]; 3] {
        [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0]]
    }

    #[test]
    fn quaternion_of_a_quarter_turn_about_up_gives_the_row_matrix() {
        // q = (0, s, 0, s), s = sqrt(1/2): 2yy = 1, 2yw = 1 -> m00 = 0, m02 = -1, m20 = 1, m22 = 0, m11 = 1
        let s = 0.5f32.sqrt();
        let m = quat_to_matrix([0.0, s, 0.0, s]);
        assert!((m[0][0]).abs() < 1e-6 && (m[0][2] + 1.0).abs() < 1e-6 && (m[2][0] - 1.0).abs() < 1e-6 && (m[2][2]).abs() < 1e-6 && m[1][1] == 1.0);
        let r = axis_angle_matrix([0.0, 1.0, 0.0, 0.0], std::f32::consts::FRAC_PI_2);
        assert!((r[0][2] + 1.0).abs() < 1e-6 && (r[2][0] - 1.0).abs() < 1e-6);
    }

    #[test]
    fn quaternion_product_composes_two_quarter_turns_into_a_half_turn() {
        let s = 0.5f32.sqrt();
        let q = [0.0, s, 0.0, s];
        let h = quat_mul(q, q);
        // (0, 2 s c, 0, c^2 - s^2) = (0, 1, 0, 0)
        assert!((h[1] - 1.0).abs() < 1e-6 && h[0].abs() < 1e-6 && h[2].abs() < 1e-6 && h[3].abs() < 1e-6, "{h:?}");
        assert_eq!(quat_mul([0.0, 0.0, 0.0, 1.0], q), q);
        assert_eq!(axis_angle_quat([0.0, 1.0, 0.0, 0.0], 0.0), [0.0, 0.0, 0.0, 1.0]);
    }

    #[test]
    fn effective_mass_of_a_unit_body_at_lever_arm_one() {
        // unit mass and inertia, r = (1, 0, 0), n = (0, 1, 0): r x n = (0, 0, 1), (I^-1 a) x r = (0, 1, 0), n . that = 1
        // 1 / (1 + 1) = 0.5; at the centre of mass the inverse inertia drops out: 1 / invMass
        let b = SimpleBody::default();
        assert_eq!(effective_mass(&b, [1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0]), 0.5);
        assert_eq!(effective_mass(&b, [0.0; 4], [0.0, 1.0, 0.0, 0.0]), 1.0);
    }

    #[test]
    fn wheel_under_the_centre_of_mass_at_rest() {
        // 1024 kg (inverse mass 2^-10), contact 0.5 m under the COM: the projected contact is the COM, both effective
        // masses are 1024; inertia 10 -> series mass 1 / (1/1024 + 1/10) = 9.9033; rim 5 against ground 0 -> slip speed 5
        let body = SimpleBody { inverse_mass: 0.0009765625, inverse_inertia: [0.001; 3], ..Default::default() };
        let params = WheelParams {
            inertia: 10.0,
            lat_adhesive_limit: 1.0,
            long_adhesive_limit: 1.0,
            long_slip_ratio_to_grip: Curve::new(vec![1.0, 1.0], 1.0, 1.0),
            lat_slip_angle_to_grip: Curve::new(vec![1.0, 1.0], 1.0, 1.0),
            vertical_load_to_lateral_force: Curve::new(vec![0.0, 10000.0], 10000.0, 1.0),
            speed_to_friction_downforce_factor: Curve::new(vec![0.0, 0.0], 200.0, 1.0),
            drift_angle_to_downforce_scale: Curve::new(vec![0.0, 0.0], 90.0, 1.0),
        };
        let mut w = Wheel { spin: 5.0, ..Default::default() };
        let i = ForceInputs {
            point: [0.0, -0.5, 0.0, 0.0],
            normal: [0.0, 1.0, 0.0, 0.0],
            basis: identity_basis(),
            load: 4000.0,
            a7: 1.0,
            modifier: 1.0,
            dt: 0.1,
            ..Default::default()
        };
        w.compute_forces(&params, &body, &i);
        assert_eq!((w.contact, w.eff_mass_long, w.eff_mass_lat), ([0.0; 4], 1024.0, 1024.0));
        assert!((w.eff_mass_series - 9.9033).abs() < 1e-3);
        assert_eq!((w.spin, w.slip_speed, w.slip_ratio), (5.0, 5.0, 0.0));
        // no downforce: DF = 1; load curve at 4000 N = 4000; limits = 4000 * 1 * 1 each; force ceilings = 1024 * 9.81
        assert_eq!((w.limit_long, w.limit_lat), (4000.0, 4000.0));
        assert!((w.force_long_max - 10045.44).abs() < 0.01 && (w.force_lat_max - 10045.44).abs() < 0.01);
    }

    #[test]
    fn friction_substep_applies_the_clamped_impulse_along_the_rolling_direction() {
        // rim 5 m/s faster than the ground, series mass 9.90099, dt = 0.1: first sub-step at frac 0.5 with ceiling 4000:
        // P = 9.90099 * 5 / 0.1 = 495.0495 impulse-per-second units, below the ceilings -> unclipped, spin falls by (P*dt)/inertia
        let mut body = SimpleBody { inverse_mass: 0.001, inverse_inertia: [0.001; 3], ..Default::default() };
        let mut w = Wheel {
            spin: 5.0,
            eff_mass_series: 9.90099,
            inertia: 10.0,
            limit_long: 4000.0,
            limit_lat: 4000.0,
            force_long_max: 9810.0,
            force_lat_max: 9810.0,
            normal: [0.0, 1.0, 0.0, 0.0],
            ..Default::default()
        };
        let p = WheelParams::default();
        w.substep(&p, &mut body, 0.1, 10.0, 0.5);
        let pl = 9.90099f32 * 5.0 * 10.0;
        assert!((w.acc_long - pl).abs() < 0.05 && w.acc_lat == 0.0 && !w.saturated);
        assert!((w.spin - (5.0 - pl * 0.1 / 10.0)).abs() < 1e-3);
        // the body receives the impulse along +z (rolling direction) times dt: v.z = pl * 0.1 * invMass
        assert!((body.velocity[2] - pl * 0.1 * 0.001).abs() < 1e-4, "{}", body.velocity[2]);
    }
}
