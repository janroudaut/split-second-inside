//! Helpers shared by the bonnet and bumper cameras: the byte image of the camera object, the x87 transcendentals, the matrix helpers
//! of the executable (0x5768a0, 0x449710, 0x5025c0), the course and yaw filters and the speed shake (0xaaceb0). `chase.rs` keeps its own private versions.

use crate::chase::{Subject, DEG2RAD, MPH, PI, RAD2DEG, TWO_PI};
use crate::Curve;
use crate::math::V3;
use crate::noise;
use crate::Camera;

/// Byte image of the camera object, offsets as in the executable.
#[derive(Clone)]
pub struct State(Vec<u8>);

impl State {
    pub fn new(size: usize) -> State {
        State(vec![0; size])
    }
    pub fn f(&self, off: usize) -> f32 {
        f32::from_le_bytes(self.0[off..off + 4].try_into().unwrap())
    }
    pub fn set_f(&mut self, off: usize, v: f32) {
        self.0[off..off + 4].copy_from_slice(&v.to_le_bytes());
    }
    pub fn b(&self, off: usize) -> bool {
        self.0[off] != 0
    }
    pub fn set_b(&mut self, off: usize, v: bool) {
        self.0[off] = v as u8;
    }
    pub fn w(&self, off: usize) -> u32 {
        u32::from_le_bytes(self.0[off..off + 4].try_into().unwrap())
    }
    pub fn set_w(&mut self, off: usize, v: u32) {
        self.0[off..off + 4].copy_from_slice(&v.to_le_bytes());
    }
    /// The non-zero 32-bit words of `from..to`, for comparison with the original.
    pub fn words(&self, from: usize, to: usize) -> Vec<(usize, u32)> {
        (from..to).step_by(4).map(|o| (o, self.w(o))).filter(|&(_, w)| w != 0).collect()
    }
}

/// Transcendentals as the x87 computes them: in double precision, rounded to binary32.
pub trait X87: Sized {
    fn sin_x(self) -> f32;
    fn cos_x(self) -> f32;
    fn acos_x(self) -> f32;
    fn atan2_x(self, x: f32) -> f32;
}

impl X87 for f32 {
    fn sin_x(self) -> f32 {
        (self as f64).sin() as f32
    }
    fn cos_x(self) -> f32 {
        (self as f64).cos() as f32
    }
    fn acos_x(self) -> f32 {
        (self as f64).acos() as f32
    }
    fn atan2_x(self, x: f32) -> f32 {
        (self as f64).atan2(x as f64) as f32
    }
}

pub type M3 = [V3; 3];

/// 0x5768a0: the matrix of a rotation by `th` about the unit `a`, for row vectors (`v' = v M`).
pub fn axis_angle(a: V3, th: f32) -> M3 {
    let (c, s) = (th.cos_x(), th.sin_x());
    let m = |i: usize, j: usize| a[i] * a[j] - a[i] * a[j] * c;
    [
        [a[0] * a[0] - a[0] * a[0] * c + c, m(0, 1) + a[2] * s, m(0, 2) - a[1] * s],
        [m(0, 1) - a[2] * s, a[1] * a[1] - a[1] * a[1] * c + c, m(1, 2) + a[0] * s],
        [m(0, 2) + a[1] * s, m(1, 2) - a[0] * s, a[2] * a[2] - a[2] * a[2] * c + c],
    ]
}

pub fn vm(v: V3, m: &M3) -> V3 {
    [
        v[0] * m[0][0] + v[1] * m[1][0] + v[2] * m[2][0],
        v[0] * m[0][1] + v[1] * m[1][1] + v[2] * m[2][1],
        v[0] * m[0][2] + v[1] * m[1][2] + v[2] * m[2][2],
    ]
}

/// 0x449710: `a b` for row vectors (a is applied first).
pub fn mm(a: &M3, b: &M3) -> M3 {
    [vm(a[0], b), vm(a[1], b), vm(a[2], b)]
}

/// 0x5025c0: turns every row of the basis by `m`.
pub fn apply(basis: &M3, m: &M3) -> M3 {
    [vm(basis[0], m), vm(basis[1], m), vm(basis[2], m)]
}

/// `std::min(1, x)` as the original writes it.
pub fn min1(x: f32) -> f32 {
    if x > 1.0 {
        1.0
    } else {
        x
    }
}

pub fn wrap_pm_pi(mut x: f32) -> f32 {
    if -PI > x {
        x += TWO_PI;
    } else if x > PI {
        x -= TWO_PI;
    }
    x
}

/// 0x57a220 with the range [0, 2 pi).
pub fn wrap_2pi(mut x: f32) -> f32 {
    while 0.0 > x {
        x += TWO_PI;
    }
    while x >= TWO_PI {
        x -= TWO_PI;
    }
    x
}

/// 0x4496d0
pub fn sign(x: f32) -> f32 {
    if 0.0 > x {
        -1.0
    } else {
        1.0
    }
}

/// 0xaabdd0: eases the field of view toward `fov_deg` (the speed curve, or the free-look value); `snap` takes it at once.
pub fn ease_fov(cam: &mut Camera, dt: f32, fov_deg: f32, rate: f32, snap: bool) {
    let fov_deg = if fov_deg > 90.0 { 90.0 } else { fov_deg };
    let fov = fov_deg * DEG2RAD;
    let k = if snap { 1.0 } else { min1(rate * dt) };
    cam.fov = (fov - cam.fov) * k + cam.fov;
    cam.fov_4_3 = (fov * 0.75 - cam.fov_4_3) * k + cam.fov_4_3;
}

/// The settings of the speed shake (`Shake/SpeedShake`), as the two data classes carry them.
pub struct SpeedShakeIn<'a> {
    pub amplitude: &'a crate::Curve,
    pub high_speed_amplitude: f32,
    pub low_rev_persistence: f32,
    pub high_rev_persistence: f32,
    pub number_of_octaves: i32,
    pub frequency: f32,
    pub origin_distance: f32,
    pub in_air_amplitude: f32,
    pub max_total_amplitude: f32,
}

/// 0xaaceb0: the camera shakes with the speed: the phase `st[at]` (direction `st[at + 4]`) advances, three octave noises at phases
/// 0 / 20 / 40 scale to angles, and the camera turns by them about a pivot `origin_distance` ahead of itself. `factor` scales the amplitude.
pub fn speed_shake(st: &mut State, at: usize, dt: f32, subj: &Subject, s: &SpeedShakeIn, factor: f32, cam: &mut Camera) {
    const EPS: f32 = 1.0e-6;
    let v2 = subj.vel[0] * subj.vel[0] + subj.vel[1] * subj.vel[1] + subj.vel[2] * subj.vel[2];
    let sp = if v2.abs() > EPS { v2.sqrt() * MPH } else { v2 };
    let mut amp = s.amplitude.eval(sp) * (subj.f_f8 * 0.7 + 0.3);
    amp += subj.f_fc * s.high_speed_amplitude;
    if subj.air_time > 0.0 {
        amp += s.in_air_amplitude * min1(subj.air_time);
    }
    amp *= factor;
    if amp > s.max_total_amplitude {
        amp = s.max_total_amplitude;
    }
    let persistence = (s.high_rev_persistence - s.low_rev_persistence) * subj.f_f8 * subj.f_f8 + s.low_rev_persistence;
    let phase = dt * 60.0 * s.frequency * st.f(at + 4) * 0.01 + st.f(at);
    if phase > 100.0 {
        st.set_f(at + 4, -1.0);
    } else if 0.0 > phase {
        st.set_f(at + 4, 1.0);
    }
    st.set_f(at, phase);
    let amp_rad = amp * DEG2RAD;
    let shake = [
        noise::fbm_plain(phase, persistence, s.number_of_octaves) * amp_rad,
        noise::fbm_plain(phase + 20.0, persistence, s.number_of_octaves) * amp_rad,
        noise::fbm_plain(phase + 40.0, persistence, s.number_of_octaves) * amp_rad,
    ];
    let b2 = cam.basis;
    let pivot = s.origin_distance;
    let rot = mm(
        &mm(&axis_angle([1.0, 0.0, 0.0], shake[0]), &axis_angle([0.0, 1.0, 0.0], shake[1])),
        &axis_angle([0.0, 0.0, 1.0], shake[2]),
    );
    let b3 = mm(&rot, &b2);
    let q = [cam.pos[0] + b2[2][0] * pivot, cam.pos[1] + b2[2][1] * pivot, cam.pos[2] + b2[2][2] * pivot];
    let local = vm([0.0, 0.0, -pivot], &rot);
    let p3 = vm(local, &b2);
    cam.pos = [q[0] + p3[0], q[1] + p3[1], q[2] + p3[2]];
    cam.basis = b3;
}

pub const EPS: f32 = 1.0e-6; // 0xc5deec

/// `std::max(1, x)` as the executable's look-yaw and roll fractions are written (their `min` picks the larger operand).
pub fn max1(x: f32) -> f32 {
    if 1.0 > x {
        1.0
    } else {
        x
    }
}

pub fn clamp_unit(x: f32) -> f32 {
    if -1.0 > x {
        -1.0
    } else if x > 1.0 {
        1.0
    } else {
        x
    }
}

/// The inputs of the course (0xaabef0): `CourseFollow/Look Vs Velocity Heading Interpolation`, `InAirCourseFollow/*`, `FreeLook/FollowCourseInAir`.
pub struct CourseIn {
    pub look_vs_velocity: f32,
    pub min_time_to_landing: f32,
    pub interpolation_rate: f32,
    pub min_off_up_angle: f32,
    pub follow_in_air: bool,
}

/// 0xaabef0: the direction the camera should look along (on the ground: the heading blended with the velocity by
/// `CourseFollow`) and its angle in [0, 2 pi); in the last moments of a jump the velocity heading is blended in
/// (`InAirCourseFollow`). `None` when the direction degenerates. State: `at` correction, `at + 4` blend.
pub fn course_follow(st: &mut State, at: usize, dt: f32, subj: &Subject, c: &CourseIn) -> Option<(V3, f32)> {
    let t = c.look_vs_velocity;
    let fwd = subj.rot[2];
    let (x, y, z) = (subj.vel[0] + fwd[0], subj.vel[1] + fwd[1], subj.vel[2] + fwd[2]);
    let n = (x * x + (y * y + z * z)).sqrt();
    let (mut x, mut z) = (x, z);
    if n != 0.0 {
        let inv = 1.0 / n;
        x *= inv;
        z *= inv;
    }
    let vz = fwd[2] * (1.0 - t) + z * t;
    let vx = fwd[0] * (1.0 - t) + x * t;
    let l = (vz * vz + vx * vx).sqrt();
    let (mut ox, mut oz) = (vx, vz);
    if l != 0.0 {
        let inv = 1.0 / l;
        ox = inv * vx;
        oz = vz * inv;
    }
    let len = (oz * oz + ox * ox).sqrt();
    if len <= EPS {
        return None;
    }
    let inv = 1.0 / len;
    let (ox, oz) = (ox * inv, oz * inv);
    let mut ang1 = clamp_unit(clamp_unit(oz)).acos_x();
    if ox > 0.0 {
        ang1 = TWO_PI - ang1;
    }
    let hs = (subj.vel[2] * subj.vel[2] + subj.vel[0] * subj.vel[0]).sqrt();
    let (dx, dz) = if hs > EPS { (subj.vel[0] * (1.0 / hs), subj.vel[2] * (1.0 / hs)) } else { (ox, oz) };
    let mut ang2 = clamp_unit(clamp_unit(dz)).acos_x();
    if 0.0 > dx {
        ang2 = TWO_PI - ang2;
    }
    let landing = subj.air_time > 0.0 && subj.time_to_land > c.min_time_to_landing && (c.min_off_up_angle * DEG2RAD).cos_x() > subj.rot[1][1];
    let mut blend = st.f(at + 4);
    if landing {
        blend += c.interpolation_rate * dt;
    } else if blend > 0.0 {
        blend -= c.interpolation_rate * dt;
    } else {
        st.set_f(at, 0.0);
        return Some(([ox, 0.0, oz], ang1));
    }
    if 0.0 > blend {
        blend = 0.0;
    } else if blend > 1.0 {
        blend = 1.0;
    }
    st.set_f(at + 4, blend);
    if !(blend > 0.0) {
        st.set_f(at, 0.0);
        return Some(([ox, 0.0, oz], ang1));
    }
    let mut diff = ang2 - ang1;
    if -PI > diff {
        diff += TWO_PI;
    } else if diff > PI {
        diff -= TWO_PI;
    }
    let mut r = blend * diff + ang1;
    while 0.0 > r {
        r += TWO_PI;
    }
    while r >= TWO_PI {
        r -= TWO_PI;
    }
    st.set_f(at, if c.follow_in_air { 0.0 } else { ang1 - r });
    Some(([r.sin_x(), 0.0, r.cos_x()], r))
}

/// 0xaac3f0: moves the camera yaw toward `target` at a rate that depends on the angle error and the speed, limited per second by
/// `RateMaximumVsSpeed`.
pub fn yaw_follow(yaw: &mut f32, dt: f32, target: f32, subj: &Subject, angle: &Curve, drifting: &Curve, rate_max: &Curve, forward_speed: bool) {
    let mut diff = target - *yaw;
    if -PI > diff {
        diff += TWO_PI;
    } else if diff > PI {
        diff -= TWO_PI;
    }
    let v = subj.vel;
    let speed = if forward_speed { subj.local_vel[2] * MPH } else { (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt() * MPH };
    let a = if 0.0 > diff { -0.0 - diff } else { diff };
    let curve = if subj.drifting { drifting } else { angle };
    let r1 = curve.eval(a * RAD2DEG) * dt;
    let frac = if r1 > 1.0 { 1.0 } else { r1 };
    let max_step = rate_max.eval(speed) * dt * DEG2RAD;
    let mut step = frac * diff;
    if step.abs() > max_step {
        step = if 0.0 > step { -1.0 } else { 1.0 } * max_step;
    }
    *yaw = wrap_2pi(*yaw + step);
}

/// Target of the vertical smoothing rate: faster upward or downward, on the ground or in the air (`VerticalPositionChangeFractions`);
/// inline in the bonnet's base reset 0xa91c40 (0xa91ee0..0xa91fdc) and update 0xa92520 (0xa92784..0xa92855).
pub fn vertical_fraction(subj: &Subject, up_ground: f32, up_air: f32, down_ground: f32, down_air: f32) -> f32 {
    let on_ground = subj.air_time <= 0.2;
    if subj.vel[1] > 0.0 {
        if on_ground {
            up_ground
        } else {
            up_air
        }
    } else if 0.0 > subj.vel[1] {
        if on_ground {
            down_ground
        } else {
            down_air
        }
    } else if on_ground {
        (down_ground + up_ground) * 0.5
    } else {
        (down_air + up_air) * 0.5
    }
}
