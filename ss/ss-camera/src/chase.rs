//! The in-race chase camera `cChaseCamera` (vtable 0xc5ae50), ported from the executable and driven by the data of
//! `vehicles/cameras/chasecameras/<name>.params` ([`crate::chase_params`]). Specification: `docs/27-camera-crate.md` section 8.
//!
//! The camera object (`this`) keeps its state at fixed offsets; they are named by constants below and stored in a byte array so
//! that a test can compare the whole object with the original (`state_words`). Every function cites the address it was read at.
//!
//! Not ported (documented, `docs/27` section 8.6): the camera collision against the world (0xa87b90, a Havok shape query), the
//! collision / powerplay / nemesis shakes and bump springs when their events fire, free look, look back, the landing spring.

use crate::chase_events::{adjust_position, free_look, free_look_position, interest_point, bump, car_lean, nemesis_shake, powerplay_roll, powerplay_shake, shake_params, shake_position, shake_roll, Inputs};
use crate::chase_params::ChaseParams;
use crate::chase_world::{camera_collision, chassis_box, CameraWorld, NoWorld};
use crate::math::V3;
use crate::noise;
use crate::Camera;

pub const TWO_PI: f32 = std::f32::consts::TAU; // 0xba0c10
pub const PI: f32 = std::f32::consts::PI; // 0xc5ae2c
pub const DEG2RAD: f32 = 0.017453292; // 0xba4c8c
pub const RAD2DEG: f32 = 57.295776; // 0xbb8da0
/// m/s to the mph of the original (0xbb7cc4).
pub const MPH: f32 = 2.2374146;
pub(crate) const EPS: f32 = 1.0e-6; // 0xc5deec

/// The vehicle snapshot the camera reads through the `cVehicleSubject` getters (vtable 0xc5a15c, filled by 0xa81c60 from the
/// vehicle at `veh+0x1754..`). Field comments give the offset in the subject object.
#[derive(Clone, Debug, PartialEq)]
pub struct Subject {
    /// +0x04, slot 0x04
    pub pos: V3,
    /// +0x14 rows (right, up, forward), slot 0x08
    pub rot: [V3; 3],
    /// +0x44, slot 0x0c
    pub vel: V3,
    /// +0x54, slot 0x10
    pub ang_vel: V3,
    /// +0x64 rows (lateral, ground normal, forward), slot 0x18
    pub frame: [V3; 3],
    /// +0x94, slot 0x1c: velocity in the ground frame
    pub local_vel: V3,
    /// +0xa4, slot 0x58
    pub wheel_pt: V3,
    /// +0xb4 (`veh+0x1800`, radians), slot 0x20
    pub angle: f32,
    /// +0xb8 (`angle` in degrees), slot 0x24
    pub angle_deg: f32,
    /// +0xbc (`veh+0x1898` when above its floor, else 0), slot 0x28
    pub air_time: f32,
    /// +0xc0 (always 0 for a vehicle), slot 0x2c
    pub time_to_land: f32,
    /// +0xc4, slot 0x30
    pub near_rel: V3,
    /// +0xd4 (5 = none), slot 0x34
    pub near_kind: i32,
    /// +0xd8, slot 0x38
    pub near_dist: f32,
    /// +0xdc, slot 0x3c
    pub near_pos: V3,
    /// +0xec, slot 0x40
    pub f_ec: f32,
    /// +0xf0 (`veh+0x14c > 0`), slot 0x44
    pub drifting: bool,
    /// +0xf1, slot 0x48
    pub flag_f1: bool,
    /// +0xf4 (`max(0, veh+0x14c)`), slot 0x54
    pub drift_time: f32,
    /// +0xf8, slot 0x4c
    pub f_f8: f32,
    /// +0xfc, slot 0x50
    pub f_fc: f32,
}

impl Default for Subject {
    fn default() -> Subject {
        let id = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
        Subject {
            pos: [0.0; 3],
            rot: id,
            vel: [0.0; 3],
            ang_vel: [0.0; 3],
            frame: id,
            local_vel: [0.0; 3],
            wheel_pt: [0.0; 3],
            angle: 0.0,
            angle_deg: 0.0,
            air_time: 0.0,
            time_to_land: 0.0,
            near_rel: [0.0; 3],
            near_kind: 5,
            near_dist: 999.0,
            near_pos: [0.0; 3],
            f_ec: 0.5,
            drifting: false,
            flag_f1: false,
            drift_time: 0.0,
            f_f8: 0.0,
            f_fc: 0.0,
        }
    }
}

/// Byte image of the camera object, offsets as in the executable.
#[derive(Clone)]
pub struct State(Vec<u8>);

const STATE_SIZE: usize = 0x470;

impl State {
    fn new() -> State {
        State(vec![0; STATE_SIZE])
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
}

/// Transcendentals as the x87 computes them: in double precision, rounded to binary32.
pub(crate) trait X87: Sized {
    fn sin_x(self) -> f32;
    fn cos_x(self) -> f32;
    fn tan_x(self) -> f32;
    fn acos_x(self) -> f32;
    fn asin_x(self) -> f32;
    fn atan2_x(self, x: f32) -> f32;
}

impl X87 for f32 {
    fn sin_x(self) -> f32 {
        (self as f64).sin() as f32
    }
    fn cos_x(self) -> f32 {
        (self as f64).cos() as f32
    }
    fn tan_x(self) -> f32 {
        (self as f64).tan() as f32
    }
    fn acos_x(self) -> f32 {
        (self as f64).acos() as f32
    }
    fn asin_x(self) -> f32 {
        (self as f64).asin() as f32
    }
    fn atan2_x(self, x: f32) -> f32 {
        (self as f64).atan2(x as f64) as f32
    }
}

pub(crate) fn clamp_unit(x: f32) -> f32 {
    if -1.0 > x {
        -1.0
    } else if x > 1.0 {
        1.0
    } else {
        x
    }
}

/// 0xaabef0: the direction the camera should look along (on the ground: the heading blended with the velocity by
/// `CourseFollow`) and its angle in [0, 2 pi); in the last moments of a jump the velocity heading is blended in
/// (`InAirCourseFollow`). `None` when the direction degenerates. State: `0x2a0` correction, `0x2a4` blend.
fn course_follow(st: &mut State, dt: f32, subj: &Subject, p: &ChaseParams) -> Option<(V3, f32)> {
    let a = &p.in_air_course_follow;
    let t = p.course_follow.look_vs_velocity_heading_interpolation;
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
    let landing =
        subj.air_time > 0.0 && subj.time_to_land > a.minimum_time_to_landing && (a.minimum_off_up_angle * DEG2RAD).cos_x() > subj.rot[1][1];
    let mut blend = st.f(0x2a4);
    if landing {
        blend += a.interpolation_rate * dt;
    } else if blend > 0.0 {
        blend -= a.interpolation_rate * dt;
    } else {
        st.set_f(0x2a0, 0.0);
        return Some(([ox, 0.0, oz], ang1));
    }
    if 0.0 > blend {
        blend = 0.0;
    } else if blend > 1.0 {
        blend = 1.0;
    }
    st.set_f(0x2a4, blend);
    if !(blend > 0.0) {
        st.set_f(0x2a0, 0.0);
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
    st.set_f(0x2a0, if p.free_look.follow_course_in_air { 0.0 } else { ang1 - r });
    Some(([r.sin_x(), 0.0, r.cos_x()], r))
}

/// The simple spring-damper (`cSpring`, 0x24 bytes) used by the speed and landing springs. Layout at `b`:
/// `+0` 1/mass `+4` stiffness `+8` damping `+0xc` max displacement `+0x10` max velocity `+0x14` rest `+0x18` force
/// `+0x1c` position `+0x20` velocity.
pub(crate) mod spring {
    use super::State;

    /// 0xb20600
    pub fn config(st: &mut State, b: usize, mass: f32, k: f32, c: f32, max_disp: f32, max_vel: f32) {
        st.set_f(b, 1.0 / mass);
        st.set_f(b + 4, k);
        st.set_f(b + 8, c);
        st.set_f(b + 0xc, max_disp);
        st.set_f(b + 0x10, max_vel);
    }

    /// 0xb20650: one step; the force accumulator is cleared.
    pub fn step(st: &mut State, b: usize, dt: f32) {
        let x = st.f(b + 0x1c);
        let force = st.f(b + 0x18) - (x - st.f(b + 0x14)) * st.f(b + 4);
        st.set_f(b + 0x18, force);
        let w0 = st.f(b + 0x20);
        let mut w = force * st.f(b) * dt - st.f(b + 8) * w0 + w0;
        let vmax = st.f(b + 0x10);
        if -vmax > w {
            w = -vmax;
        } else if w > vmax {
            w = vmax;
        }
        st.set_f(b + 0x20, w);
        let dmax = st.f(b + 0xc);
        let mut nx = w * dt + x;
        if -dmax > nx {
            nx = -dmax;
        } else if nx > dmax {
            nx = dmax;
        }
        st.set_f(b + 0x1c, nx);
        st.set_f(b + 0x18, 0.0);
    }

    /// 0xb20710: moves the position toward the rest value by at most `speed * dt`, velocity cleared.
    pub fn relax(st: &mut State, b: usize, speed: f32, dt: f32) {
        let x = st.f(b + 0x1c);
        let d = x - st.f(b + 0x14);
        let toward = -(if 0.0 > d { -1.0 } else { 1.0 });
        let step = speed * dt;
        st.set_f(b + 0x20, 0.0);
        let ad = if 0.0 > d { -d } else { d };
        let m = if ad > step { step } else { ad };
        st.set_f(b + 0x1c, m * toward + x);
    }
}

/// 0xa883d0: the speed-dependent camera offset. A lateral shift following the slip angle, a longitudinal spring pushed by the
/// acceleration (`SpeedToLongAccel...`) and a pitch spring; adds the offset (in the car frame) to `out` and returns the pitch in
/// radians. State: `0x134` lateral, `0x138` long spring, `0x15c` pitch spring, `0x1a8` last speed, `0x1ac` vertical velocity.
fn speed_spring(st: &mut State, dt: f32, subj: &Subject, d: &crate::chase_params::SpeedToPositionSpring, out: &mut V3) -> f32 {
    let (rot0, rot1, rot2) = (subj.rot[0], subj.rot[1], subj.rot[2]);
    let v = subj.vel;
    let v2 = v[1] * v[1] + v[2] * v[2] + v[0] * v[0];
    let speed = if v2 > 0.1 { v2.sqrt() } else { 0.0 };
    let mph = speed * MPH;
    let accel = if dt > 1.0e-5 { (speed - st.f(0x1a8)) / dt } else { 0.0 };
    st.set_f(0x1a8, speed);
    st.set_f(0x1ac, v[1]);
    let angle = subj.angle_deg;
    let target = if speed > 0.1 {
        spring::config(st, 0x138, 1.0, d.long_strength, d.long_dampening, d.long_max_displacement, d.long_max_velocity);
        spring::config(st, 0x15c, 1.0, d.pitch_strength, d.pitch_dampening, d.pitch_max_displacement, d.pitch_max_velocity);
        let (a, sign) = if 0.0 > angle { (-angle, -1.0) } else { (angle, 1.0) };
        let side = -(d.angle_to_side_movement_curve.eval(a) * sign);
        let lateral = d.speed_to_side_movement_scale_curve.eval(mph) * side;
        let (long, pitch) = if accel > 0.0 {
            (&d.speed_to_long_accel_to_spring_rest_length_curve, &d.speed_to_long_accel_to_pitch_spring_rest_length_curve)
        } else {
            (&d.speed_to_long_decel_to_spring_rest_length_curve, &d.speed_to_long_decel_to_pitch_spring_rest_length_curve)
        };
        st.set_f(0x14c, -(long.eval(mph) * accel));
        st.set_f(0x170, -(pitch.eval(mph) * accel));
        spring::step(st, 0x138, dt);
        spring::step(st, 0x15c, dt);
        lateral
    } else {
        st.set_f(0x14c, 0.0);
        st.set_f(0x170, 0.0);
        spring::relax(st, 0x138, 1.0, dt);
        spring::relax(st, 0x15c, 1.0, dt);
        0.0
    };
    let max_step = d.max_lat_movement_per_second * dt;
    let delta = target - st.f(0x134);
    let hi = max_step;
    let lo = -0.0 - max_step;
    let mut s = if delta > lo { delta } else { lo };
    if !(hi > s) {
        s = hi;
    }
    let lat = st.f(0x134) + s;
    st.set_f(0x134, lat);
    let abs_lat = if 0.0 > lat { -0.0 - lat } else { lat };
    let at = d.at_scale_factor * abs_lat + st.f(0x154);
    for i in 0..3 {
        out[i] += rot0[i] * lat + (rot1[i] * abs_lat) * d.up_scale_factor + rot2[i] * at;
    }
    st.f(0x178) * DEG2RAD
}

fn powerslide(subj: &Subject, p: &crate::chase_params::YawChangeRatePowerslideBehavior, angle: &mut f32) {
    let clamp01 = |x: f32| {
        if 0.0 > x {
            0.0
        } else if x > 1.0 {
            1.0
        } else {
            x
        }
    };
    let time = clamp01(subj.drift_time / p.time_to_max_angle);
    let a = if 0.0 > subj.angle_deg { -subj.angle_deg } else { subj.angle_deg };
    let slip = clamp01(a / p.max_slip_angle);
    let sign = if 0.0 > subj.local_vel[0] { 1.0 } else { -1.0 };
    *angle += p.max_yaw_change * DEG2RAD * sign * slip * time;
}

/// 0xaac3f0: moves the camera yaw (`yaw`, radians in [0, 2 pi)) toward `target` at a rate that depends on the angle error and the
/// speed, limited per second by `RateMaximumVsSpeed`.
fn yaw_follow(yaw: &mut f32, dt: f32, target: f32, subj: &Subject, d: &crate::chase_params::YawChangeRate) {
    let mut diff = target - *yaw;
    if -PI > diff {
        diff += TWO_PI;
    } else if diff > PI {
        diff -= TWO_PI;
    }
    let v = subj.vel;
    let speed = if d.use_forward_speed { subj.local_vel[2] * MPH } else { (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt() * MPH };
    let a = if 0.0 > diff { -0.0 - diff } else { diff };
    let curve = if subj.drifting { &d.yaw_change_fraction_rate_vs_angle_drifting } else { &d.yaw_change_fraction_rate_vs_angle };
    let r1 = curve.eval(a * RAD2DEG) * dt;
    let frac = if r1 > 1.0 { 1.0 } else { r1 };
    let max_step = d.rate_maximum_vs_speed.eval(speed) * dt * DEG2RAD;
    let mut step = frac * diff;
    if step.abs() > max_step {
        step = if 0.0 > step { -1.0 } else { 1.0 } * max_step;
    }
    let mut y = *yaw + step;
    while 0.0 > y {
        y += TWO_PI;
    }
    while y >= TWO_PI {
        y -= TWO_PI;
    }
    *yaw = y;
}

/// 0xaaa490: piecewise-linear ramp between two (angle, value) points, clamped outside.
fn ramp(a0: f32, v0: f32, a1: f32, v1: f32, x: f32) -> f32 {
    if a0 >= x {
        v0
    } else if x >= a1 {
        v1
    } else {
        v0 + (v1 - v0) * (x - a0) / (a1 - a0)
    }
}

/// 0xaaa9b0: the camera backs off and rises with speed (`SpeedDependence`), more at the top speed bracket (`f_fc`).
fn speed_dependence(subj: &Subject, d: &crate::chase_params::SpeedDependence, vec: &mut V3) {
    let v = subj.vel;
    let speed = (v[2] * v[2] + v[1] * v[1] + v[0] * v[0]).sqrt() * MPH;
    let (mut dist, mut height) = (d.distance_change_maximum, d.height_change_maximum);
    if d.maximum_speed > speed {
        let r = speed / d.maximum_speed;
        dist = r * d.distance_change_maximum;
        height = r * d.height_change_maximum;
    }
    vec[1] += height;
    vec[2] += dist;
    vec[1] += d.high_speed_height_change * subj.f_fc;
    vec[2] += d.high_speed_distance_change * subj.f_fc;
}

/// 0xaabb90: the camera climbs with the slope of the road (`Elevation/Position`): the pitch of the car's ground frame selects an
/// offset (height, distance) from four ramps, followed with `ChangeFraction` / `MaximumChangeRate`. State `0x388` height,
/// `0x38c` distance. `snap` (the activation) takes the target at once.
fn elevation_position(st: &mut State, dt: f32, subj: &Subject, p: &ChaseParams, snap: bool, vec: &mut V3) {
    let (e, dc, hc) = (&p.elevation_position, &p.elevation_position_distance_change, &p.elevation_position_height_change);
    let (mut e_h, mut e_d) = (0.0f32, 0.0f32);
    if 0.1 > subj.air_time {
        let slope = clamp_unit(clamp_unit(subj.frame[2][1])).asin_x() * RAD2DEG;
        if slope > 0.0 {
            e_h = ramp(0.0, 0.0, hc.uphill_maximum_angle, hc.uphill_maximum_change, slope);
            e_d = ramp(0.0, 0.0, dc.uphill_maximum_angle, dc.uphill_maximum_change, slope);
        } else if 0.0 > slope {
            let a = slope.abs();
            e_h = ramp(0.0, 0.0, hc.downhill_maximum_angle, hc.downhill_maximum_change, a);
            e_d = ramp(0.0, 0.0, dc.downhill_maximum_angle, dc.downhill_maximum_change, a);
        }
    }
    let (mut dh, mut dd);
    if snap {
        dh = e_h - st.f(0x388);
        dd = e_d - st.f(0x38c);
    } else {
        let frac = if e.change_fraction * dt > 1.0 { 1.0 } else { e.change_fraction * dt };
        let rate = e.maximum_change_rate * dt;
        dh = (e_h - st.f(0x388)) * frac;
        if dh.abs() > rate {
            dh = if 0.0 > dh { -1.0 } else { 1.0 } * rate;
        }
        dd = (e_d - st.f(0x38c)) * frac;
        if dd.abs() > rate {
            dd = if 0.0 > dd { -1.0 } else { 1.0 } * rate;
        }
    }
    let _ = (&mut dh, &mut dd);
    let h = st.f(0x388) + dh;
    let dist = st.f(0x38c) + dd;
    st.set_f(0x388, h);
    st.set_f(0x38c, dist);
    vec[1] += h;
    vec[2] += dist;
}

pub(crate) type M3 = [V3; 3];

/// 0x5768a0: the matrix of a rotation by `th` about the unit `a`, for row vectors (`v' = v M`).
pub(crate) fn axis_angle(a: V3, th: f32) -> M3 {
    let (c, s) = (th.cos_x(), th.sin_x());
    let m = |i: usize, j: usize| a[i] * a[j] - a[i] * a[j] * c;
    [
        [a[0] * a[0] - a[0] * a[0] * c + c, m(0, 1) + a[2] * s, m(0, 2) - a[1] * s],
        [m(0, 1) - a[2] * s, a[1] * a[1] - a[1] * a[1] * c + c, m(1, 2) + a[0] * s],
        [m(0, 2) + a[1] * s, m(1, 2) - a[0] * s, a[2] * a[2] - a[2] * a[2] * c + c],
    ]
}

/// 0x577190: rotation about x for row vectors.
pub(crate) fn rot_x(th: f32) -> M3 {
    let (c, s) = (th.cos_x(), th.sin_x());
    [[1.0, 0.0, 0.0], [0.0, c, s], [0.0, -s, c]]
}

pub(crate) fn vm(v: V3, m: &M3) -> V3 {
    [
        v[0] * m[0][0] + v[1] * m[1][0] + v[2] * m[2][0],
        v[0] * m[0][1] + v[1] * m[1][1] + v[2] * m[2][1],
        v[0] * m[0][2] + v[1] * m[1][2] + v[2] * m[2][2],
    ]
}

/// `a b` for row vectors (a is applied first).
pub(crate) fn mm(a: &M3, b: &M3) -> M3 {
    [vm(a[0], b), vm(a[1], b), vm(a[2], b)]
}

struct PoseIn {
    /// camera position and view vector (focal point minus position), the look-ahead yaw as sin/cos
    pos: V3,
    view: V3,
    look_sin: f32,
    look_cos: f32,
    /// total roll angle (rad), pitch spring (deg), shake angles (rad), pivot distance, bump springs, landing spring
    roll: f32,
    pitch_deg: f32,
    shake: V3,
    pivot: f32,
    bump: [f32; 2],
    landing: f32,
    landing_pitch: f32,
    landing_on: bool,
}

/// The pose of the camera from the view vector up to and including the speed shake (0xa89240 after the vertical smoothing,
/// 0xaaceb0): look basis, roll, pitch spring, the shake as a rotation about a pivot ahead of the camera. Returns the position and
/// the orientation.
fn pose_base(i: &PoseIn) -> (V3, M3) {
    let v = i.view;
    let vr = [i.look_sin * v[2] + i.look_cos * v[0], v[1], i.look_cos * v[2] - i.look_sin * v[0]];
    let inv = 1.0 / (vr[0] * vr[0] + vr[1] * vr[1] + vr[2] * vr[2]).sqrt();
    let f = [vr[0] * inv, vr[1] * inv, vr[2] * inv];
    let u = [-(f[0] * f[1]), 1.0 - f[1] * f[1], -(f[2] * f[1])];
    let iu = 1.0 / (u[0] * u[0] + (u[1] * u[1] + u[2] * u[2])).sqrt();
    let u = [u[0] * iu, u[1] * iu, u[2] * iu];
    let r = [u[1] * f[2] - u[2] * f[1], u[2] * f[0] - u[0] * f[2], u[0] * f[1] - u[1] * f[0]];
    let roll = axis_angle(f, i.roll);
    let b1 = [vm(r, &roll), vm(u, &roll), vm(f, &roll)];
    let b2 = mm(&rot_x(i.pitch_deg * DEG2RAD), &b1);
    let s = mm(
        &mm(&axis_angle([1.0, 0.0, 0.0], i.shake[0]), &axis_angle([0.0, 1.0, 0.0], i.shake[1])),
        &axis_angle([0.0, 0.0, 1.0], i.shake[2]),
    );
    let b3 = mm(&s, &b2);
    let q = [i.pos[0] + b2[2][0] * i.pivot, i.pos[1] + b2[2][1] * i.pivot, i.pos[2] + b2[2][2] * i.pivot];
    let local = vm([0.0, 0.0, -i.pivot], &s);
    let p3 = vm(local, &b2);
    ([q[0] + p3[0], q[1] + p3[1], q[2] + p3[2]], b3)
}

/// The landing spring (0xa88820: the camera drops with the car's air time, pitched by `landing_pitch`) and the bump springs.
fn pose_end(subj: &Subject, i: &PoseIn, mut p: V3, b3: M3, cam: &mut Camera) {
    let mut b4 = b3;
    if i.landing_on {
        p[1] += i.landing;
        b4 = mm(&rot_x(i.landing_pitch), &b3);
    }
    for k in 0..3 {
        p[k] += subj.rot[1][k] * i.bump[0] + subj.rot[2][k] * i.bump[1];
    }
    cam.pos = p;
    cam.basis = b4;
}

/// End of 0xa89240 in split screen (`this+0x261`): the camera backs off along its forward axis until the car is at least 6 m ahead.
fn split_pull(subj: &Subject, cam: &mut Camera) {
    let d = [subj.pos[0] - cam.pos[0], subj.pos[1] - cam.pos[1], subj.pos[2] - cam.pos[2]];
    let f = cam.basis[2];
    let dot = (f[2] * d[2] + f[1] * d[1]) + f[0] * d[0];
    if 6.0 > dot {
        let k = 6.0 - dot;
        for i in 0..3 {
            cam.pos[i] -= f[i] * k;
        }
    }
}

pub struct ChaseCamera {
    pub params: ChaseParams,
    pub st: State,
    /// The executable's global at 0xd9a4a4: seconds the powerplay audio shake stayed above its decay threshold.
    pub powerplay_accum: f32,
}

/// Target of the vertical smoothing rate: faster upward or downward, on the ground or in the air (`VerticalPositionChangeFractions`).
fn vertical_fraction(subj: &Subject, vp: &crate::chase_params::VerticalPositionChangeFractions) -> f32 {
    let on_ground = subj.air_time <= 0.2;
    if subj.vel[1] > 0.0 {
        if on_ground {
            vp.upwards_on_ground
        } else {
            vp.upwards_in_air
        }
    } else if 0.0 > subj.vel[1] {
        if on_ground {
            vp.downwards_on_ground
        } else {
            vp.downwards_in_air
        }
    } else if on_ground {
        (vp.downwards_on_ground + vp.upwards_on_ground) * 0.5
    } else {
        (vp.downwards_in_air + vp.upwards_in_air) * 0.5
    }
}

pub(crate) fn wrap_pm_pi(mut x: f32) -> f32 {
    if -PI > x {
        x += TWO_PI;
    } else if x > PI {
        x -= TWO_PI;
    }
    x
}

pub(crate) fn wrap_2pi(mut x: f32) -> f32 {
    while 0.0 > x {
        x += TWO_PI;
    }
    while x >= TWO_PI {
        x -= TWO_PI;
    }
    x
}

/// `std::max(1, x)` as the executable's look-yaw and roll fractions are written (their `min` picks the larger operand).
pub(crate) fn max1(x: f32) -> f32 {
    if 1.0 > x {
        1.0
    } else {
        x
    }
}

pub(crate) fn min1(x: f32) -> f32 {
    if x > 1.0 {
        1.0
    } else {
        x
    }
}

/// 0x4496d0
pub(crate) fn sign(x: f32) -> f32 {
    if 0.0 > x {
        -1.0
    } else {
        1.0
    }
}

/// 0xaae980 / 0xaaea20: the nearest nemesis truck pulls the camera: a target offset scaled by the distance ratio, followed with a
/// damping fraction. `st` holds the state at `off`.
fn proximity_ratio(st: &State, p: &crate::chase_params::NemesisProximity) -> f32 {
    let t = (st.f(0x390) - p.min_distance) / (p.max_distance - p.min_distance);
    if 0.0 > t {
        0.0
    } else if t > 1.0 {
        1.0
    } else {
        t
    }
}

impl ChaseCamera {
    pub fn new(params: ChaseParams) -> ChaseCamera {
        let mut c = ChaseCamera { params, st: State::new(), powerplay_accum: 0.0 };
        c.st.set_f(0x390, 999.0);
        c
    }

    /// Words 0x134..0x460 of the object that differ from zero, for comparison with the original.
    pub fn state_words(&self) -> Vec<(usize, u32)> {
        (0x134..0x460).step_by(4).map(|o| (o, self.st.w(o))).filter(|&(_, w)| w != 0).collect()
    }

    /// Test aid: sets the words of the camera object (offset, bits).
    pub fn load_state(&mut self, words: &std::collections::HashMap<usize, u32>) {
        for (&o, &w) in words {
            self.st.set_w(o, w);
        }
    }

    /// Activation (0xa87ad0): the camera snaps behind the car (0xa87040), runs one update of 1/60 s, and clears the roll and the springs.
    pub fn reset(&mut self, subj: &Subject, cam: &mut Camera) {
        let inp = Inputs::default();
        self.st = State::new();
        inp.apply(&mut self.st);
        let p = &self.params;
        let st = &mut self.st;
        let dt = 1.0 / 60.0;
        let Some((dir, ang)) = course_follow(st, dt, subj, p) else { return };
        st.set_f(0x298, 1.0);
        st.set_b(0x27c, false);
        st.set_b(0x29c, false);
        st.set_f(0x278, ang);
        st.set_f(0x1b0, ang);
        let speed_mph = (subj.vel[0] * subj.vel[0] + subj.vel[1] * subj.vel[1] + subj.vel[2] * subj.vel[2]).sqrt() * MPH;
        let mut vec = [0.0, p.basic_position.height, p.basic_position.distance];
        speed_dependence(subj, &p.speed_dependence, &mut vec);
        elevation_position(st, dt, subj, p, true, &mut vec);
        let (sa, ca) = (ang.sin_x(), ang.cos_x());
        let pos = [
            subj.pos[0] + ((ca * 0.0 + sa * vec[2]) + 0.0 * vec[1]),
            subj.pos[1] + ((0.0 + 0.0 * vec[2]) + 1.0 * vec[1]),
            subj.pos[2] + (((-sa) * 0.0 + ca * vec[2]) + 0.0 * vec[1]),
        ];
        let vp = &p.vertical_position_change_fractions;
        st.set_f(0x214, vertical_fraction(subj, vp));
        st.set_f(0x24c, pos[0]);
        st.set_f(0x250, pos[1]);
        st.set_f(0x254, pos[2]);
        for i in 0..3 {
            cam.pos[i] = subj.pos[i] + p.basic_position.distance * subj.rot[2][i] + subj.rot[1][i] * p.basic_position.height;
        }
        cam.basis = subj.rot;
        let fov = p.vertical_fov.speed_to_fov_curve.eval(speed_mph) * DEG2RAD;
        cam.fov += fov - cam.fov;
        cam.fov_4_3 += fov * 0.75 - cam.fov_4_3;
        let v2 = subj.vel[0] * subj.vel[0] + subj.vel[1] * subj.vel[1] + subj.vel[2] * subj.vel[2];
        st.set_f(0x1a8, if v2 > 0.1 { v2.sqrt() } else { v2.sqrt() * MPH });
        st.set_f(0x1ac, subj.vel[1]);
        st.set_f(0x390, 999.0);
        for off in [0x2d4, 0x2f8, 0x2fc, 0x300, 0x304, 0x350, 0x374] {
            st.set_f(off, 1.0);
        }
        st.set_w(0x2cc, 5);
        let _ = dir;
        self.step(dt, subj, &inp, &mut NoWorld, cam);
        let st = &mut self.st;
        st.set_f(0x210, 0.0);
        for b in [0x138, 0x15c, 0x180, 0x1b8, 0x1dc] {
            for o in [0x14, 0x18, 0x1c, 0x20] {
                st.set_f(b + o, 0.0);
            }
        }
        for o in [0x218, 0x21c, 0x220, 0x228, 0x22c, 0x230] {
            st.set_f(o, 0.0);
        }
    }

    /// 0xa89240, ground path with the idle events.
    pub fn update(&mut self, dt: f32, subj: &Subject, cam: &mut Camera) {
        self.update_with(dt, subj, &Inputs::default(), cam);
    }

    /// `update` with the camera-object inputs (`Inputs`) the game writes before each update.
    pub fn update_with(&mut self, dt: f32, subj: &Subject, inp: &Inputs, cam: &mut Camera) {
        self.update_in_world(dt, subj, inp, &mut NoWorld, cam);
    }

    /// `update_with` with the collision world the camera is cast against (`CameraWorld`).
    pub fn update_in_world(&mut self, dt: f32, subj: &Subject, inp: &Inputs, world: &mut dyn CameraWorld, cam: &mut Camera) {
        inp.apply(&mut self.st);
        self.step(dt, subj, inp, world, cam);
    }

    fn step(&mut self, dt: f32, subj: &Subject, inp: &Inputs, world: &mut dyn CameraWorld, cam: &mut Camera) {
        let mut prev_pos = cam.pos;
        let p = &self.params;
        let st = &mut self.st;
        // course and yaw (0xaabef0, 0xaaace0, 0xaac3f0)
        let Some((dir, mut ang)) = course_follow(st, dt, subj, p) else { return };
        if subj.drifting {
            powerslide(subj, &p.yaw_change_rate_powerslide_behavior, &mut ang);
        }
        let mut yaw = st.f(0x278);
        yaw_follow(&mut yaw, dt, ang, subj, &p.yaw_change_rate);
        st.set_f(0x278, yaw);
        // free look (0xaae330): the camera yaw, the world-up quaternion and the blend toward the free-look camera
        if st.b(0x274) {
            st.set_f(0x264, -1.0);
            st.set_f(0x268, 0.0);
        }
        let blend = free_look(st, dt, p, subj, ang, yaw);
        let yaw1 = st.f(0x1b0);
        // offset of the camera from the car in the course frame (0xaae980, 0xaaa9b0, 0xaabb90)
        let np = &p.nemesis_proximity;
        let ratio = proximity_ratio(st, np);
        let prox_h = (np.camera_height_offset * ratio - st.f(0x394)) * np.camera_height_damping + st.f(0x394);
        let prox_d = (np.camera_distance_offset * ratio - st.f(0x398)) * np.camera_distance_damping + st.f(0x398);
        st.set_f(0x394, prox_h);
        st.set_f(0x398, prox_d);
        let v = &p.vertical_fov;
        let base_d = if v.auto_correct_fov {
            let fov0 = v.speed_to_fov_curve.eval(0.0) * DEG2RAD;
            (p.basic_position.distance + v.approx_distance_between_focal_point_and_car_rear) * (fov0 * 0.5).tan_x()
                / (0.5 * cam.fov).tan_x()
                - v.approx_distance_between_focal_point_and_car_rear
        } else {
            p.basic_position.distance
        };
        let base_d = if st.b(0x261) { base_d * 0.9 } else { base_d };
        let mut vec = [0.0, p.basic_position.height, base_d];
        vec[1] += prox_h;
        vec[2] += prox_d;
        speed_dependence(subj, &p.speed_dependence, &mut vec);
        elevation_position(st, dt, subj, p, false, &mut vec);
        // the offset as a pitch and a length, turned by the camera yaw and added to the car position
        let (oy, oz) = (vec[1], vec[2]);
        let mut phi = if oz.abs() > EPS { (oy / oz.abs()).atan2_x(1.0) } else { 0.0 };
        if oz > 0.0 {
            phi = PI - sign(oy) * phi;
        }
        let r = (oz * oz + oy * oy + 0.0).sqrt();
        let w = [r * 0.0, phi.sin_x() * r, -phi.cos_x() * r];
        let a = -yaw1;
        let (sa, ca) = (a.sin_x(), a.cos_x());
        let mut pos = [
            (sa * w[2] + 0.0 * w[1]) + ca * w[0] + subj.pos[0],
            (0.0 * w[2] + 1.0 * w[1]) + w[0] * 0.0 + subj.pos[1],
            (ca * w[2] + 0.0 * w[1]) + w[0] * (-sa) + subj.pos[2],
        ];
        let mut pitch = 0.0;
        let flagged = st.b(0x27c) || st.b(0x260);
        if !flagged {
            let d = if subj.drifting { &p.speed_to_position_spring_drift } else { &p.speed_to_position_spring_standard };
            pitch = speed_spring(st, dt, subj, d, &mut pos);
        }
        // vertical smoothing of the camera height (VerticalPositionChangeFractions)
        let vp = &p.vertical_position_change_fractions;
        let target = vertical_fraction(subj, vp);
        let mut f = st.f(0x214);
        if target > f {
            f += vp.interpolation_rate * dt;
            if f > target {
                f = target;
            }
        } else if f > target {
            f -= vp.interpolation_rate * dt;
            if target > f {
                f = target;
            }
        }
        st.set_f(0x214, f);
        let k = min1(f * dt);
        let y_old = st.f(0x250);
        let k = if dt != 0.0 { k } else { min1(f * 0.033333335) };
        let y = y_old + (pos[1] - y_old) * k;
        st.set_f(0x24c, pos[0]);
        st.set_f(0x250, y);
        st.set_f(0x254, pos[2]);

        // focal point and view vector (0xa89a7f)
        let speed_mph = (subj.vel[0] * subj.vel[0] + subj.vel[1] * subj.vel[1] + subj.vel[2] * subj.vel[2]).sqrt() * MPH;
        let fcs = &p.focal_point_change_with_speed;
        let extra = if fcs.maximum_speed > speed_mph { fcs.maximum_change / fcs.maximum_speed * speed_mph } else { fcs.maximum_change };
        let prox_f = ((np.focal_point_height_offset * ratio - st.f(0x39c)) * np.focal_point_height_damping) + st.f(0x39c);
        st.set_f(0x39c, prox_f);
        let fp = &p.focal_point;
        let (mut fdist, mut fheight) = (fp.distance, fp.height + extra);
        if blend > 0.0 {
            fheight = (p.free_look.focal_point_height - fheight) * blend + fheight;
            fdist = (p.free_look.focal_point_distance - fdist) * blend + fdist;
        }
        let focal = [
            (subj.rot[0][0] * 0.0 + dir[0] * fdist) + subj.pos[0],
            subj.pos[1] + (fheight + prox_f),
            subj.pos[2] + (subj.rot[0][2] * 0.0 + dir[2] * fdist),
        ];
        let mut cpos = [pos[0], y, pos[2]];
        if blend > 0.0 {
            free_look_position(st, p, subj, yaw1, blend, &mut cpos);
        }
        let prev_basis = cam.basis;
        for kind in 0..3 {
            if kind == 1 && subj.drifting {
                continue;
            }
            shake_position(st, dt, subj, kind, shake_params(p, kind), &mut cpos, &prev_basis, focal);
        }
        powerplay_shake(st, &mut self.powerplay_accum, dt, p, &mut cpos, &prev_basis, focal);
        let (vx, vy, vz) = (focal[0] - cpos[0], focal[1] - cpos[1], focal[2] - cpos[2]);

        // look-ahead yaw into the turn (LookYaw)
        let ly = &p.look_yaw;
        let side = subj.local_vel[0] * MPH;
        let by_side = ly.look_yaw_vs_side_speed.eval(side.abs()) * DEG2RAD;
        let by_fwd = ly.look_yaw_scale_vs_forward_speed.eval(subj.local_vel[2] * MPH);
        let mut look = by_fwd * if st.b(0x27c) { 0.0 } else { by_side };
        if side > 0.0 {
            look = -0.0 - look;
        }
        let prev = st.f(0x1b4);
        let ldiff = wrap_pm_pi(look - prev);
        let mut dl = max1(ly.look_yaw_change_fraction_rate * dt) * ldiff;
        let lmax = ly.look_yaw_change_rate_maximum * dt * DEG2RAD;
        if dl.abs() > lmax {
            dl = sign(dl) * lmax;
        }
        let look_yaw = wrap_2pi(dl + prev);
        st.set_f(0x1b4, look_yaw);
        {
            let (ls, lc) = (look_yaw.sin_x(), look_yaw.cos_x());
            let vr = [ls * vz + lc * vx, vy, lc * vz - ls * vx];
            let len = (vr[0] * vr[0] + vr[1] * vr[1] + vr[2] * vr[2]).sqrt();
            let fy = vr[1] * (1.0 / len);
            if !(len > EPS) || EPS > ((fy.abs()) - 1.0).abs() {
                cam.pos = cpos;
                return;
            }
        }

        // roll with the lateral speed (Roll)
        let rl = &p.roll;
        let mut roll = rl.roll_scale_vs_forward_speed.eval(subj.local_vel[2] * MPH) * (rl.roll_vs_side_speed.eval(side.abs()) * DEG2RAD);
        if 0.0 > side {
            roll = -0.0 - roll;
        }
        if rl.flip_direction {
            roll = -0.0 - roll;
        }
        let target = roll + st.f(0x230);
        let r0 = st.f(0x210);
        let mut rd = max1(rl.change_fraction_rate * dt) * (target - r0);
        let mut rmax = rl.change_rate_maximum * dt * DEG2RAD;
        if sign(r0) * sign(rd) < 0.0 || target.abs() < r0.abs() {
            rmax *= 2.0;
        }
        if rd.abs() > rmax {
            rd = sign(rd) * rmax;
        }
        let roll_state = r0 + rd;
        st.set_f(0x210, roll_state);

        // field of view (0xaabdd0)
        let vf = &p.vertical_fov;
        let mut fov_deg = vf.speed_to_fov_curve.eval(speed_mph);
        if st.b(0x27c) {
            fov_deg = vf.free_look_field_of_view;
        }
        let fov_deg = if fov_deg > 90.0 { 90.0 } else { fov_deg };
        let fov = fov_deg * DEG2RAD;
        let rate = if st.b(0x29c) { 1.0 } else { min1(vf.vertical_fov_change_fraction_rate * dt) };
        cam.fov = (fov - cam.fov) * rate + cam.fov;
        cam.fov_4_3 = (fov * 0.75 - cam.fov_4_3) * rate + cam.fov_4_3;
        if st.b(0x261) {
            cam.fov *= 0.9;
            cam.fov_4_3 *= 0.9;
        }

        // speed shake amplitude and phase (0xaaceb0)
        let sk = &p.shake_speed_shake;
        let v2 = subj.vel[0] * subj.vel[0] + subj.vel[1] * subj.vel[1] + subj.vel[2] * subj.vel[2];
        let sp = if v2.abs() > EPS { v2.sqrt() * MPH } else { v2 };
        let mut amp = sk.speed_to_rotational_amplitude_curve.eval(sp) * (subj.f_f8 * 0.7 + 0.3);
        amp += subj.f_fc * sk.high_speed_amplitude;
        if subj.air_time > 0.0 {
            amp += sk.in_air_amplitude * min1(subj.air_time);
        }
        let split = st.b(0x261) || st.b(0x262);
        amp *= if split { 1.2 } else { 1.0 };
        if amp > sk.max_total_amplitude {
            amp = sk.max_total_amplitude;
        }
        let persistence = (sk.high_rev_persistence - sk.low_rev_persistence) * subj.f_f8 * subj.f_f8 + sk.low_rev_persistence;
        let phase = dt * 60.0 * sk.frequency * st.f(0x2d4) * 0.01 + st.f(0x2d0);
        if phase > 100.0 {
            st.set_f(0x2d4, -1.0);
        } else if 0.0 > phase {
            st.set_f(0x2d4, 1.0);
        }
        st.set_f(0x2d0, phase);

        // bump springs (idle without collision events) and the landing spring (0xa88820)
        spring::config(st, 0x1b8, 1.0, 20.0, 0.1, 3.0, 100.0);
        spring::config(st, 0x1dc, 1.0, 20.0, 0.1, 3.0, 100.0);
        spring::step(st, 0x1b8, dt);
        spring::step(st, 0x1dc, dt);
        let ls = &p.landing_spring;
        if !flagged {
            if subj.air_time.abs() > EPS {
                st.set_f(0x1a4, 0.0);
            } else {
                st.set_f(0x1a4, dt + st.f(0x1a4));
            }
            if st.f(0x1a4) > 2.0 {
                st.set_f(0x194, 0.0);
                spring::relax(st, 0x180, 1.0, dt);
            } else {
                let mut rest = subj.air_time * ls.time_in_air_to_rest_length;
                if rest > ls.max_rest_length {
                    rest = ls.max_rest_length;
                }
                spring::config(
                    st,
                    0x180,
                    1.0,
                    ls.spring_strength,
                    ls.spring_dampening,
                    ls.spring_max_displacement * 0.95,
                    ls.spring_max_velocity,
                );
                st.set_f(0x194, rest);
                spring::step(st, 0x180, dt);
            }
        }
        let amp_rad = amp * DEG2RAD;
        let shake = [
            noise::fbm_plain(phase, persistence, sk.number_of_octaves) * amp_rad,
            noise::fbm_plain(phase + 20.0, persistence, sk.number_of_octaves) * amp_rad,
            noise::fbm_plain(phase + 40.0, persistence, sk.number_of_octaves) * amp_rad,
        ];
        let mut ppos = cpos;
        let mut roll_add = 0.0f32;
        bump(st, dt, subj, p, &mut ppos, &mut roll_add);
        let i = PoseIn {
            pos: ppos,
            view: [vx, vy, vz],
            look_sin: look_yaw.sin_x(),
            look_cos: look_yaw.cos_x(),
            roll: st.f(0x230) + roll_state,
            pitch_deg: if flagged { 0.0 } else { st.f(0x178) },
            shake,
            pivot: sk.shake_origin_distance,
            bump: [st.f(0x1d4), st.f(0x1f8)],
            landing: st.f(0x19c),
            landing_pitch: ls.rest_length_to_pitch * st.f(0x19c),
            landing_on: !flagged,
        };
        let (mut pp, mut b3) = pose_base(&i);
        nemesis_shake(st, dt, p, roll_add, &mut b3);
        for kind in 0..3 {
            if kind == 1 && subj.drifting {
                continue;
            }
            shake_roll(st, kind, &p.shake_collisions_car, &mut b3);
        }
        powerplay_roll(st, p);
        car_lean(st, dt, subj, p, &mut pp);
        if inp.interest_weight != 0.0 {
            interest_point(subj, inp.interest_weight, inp.interest_point, pp, &mut b3, p);
        }
        adjust_position(inp, &b3, &mut pp);
        pose_end(subj, &i, pp, b3, cam);
        chassis_box(st, &inp.chassis);
        camera_collision(st, subj, cam, &mut prev_pos, world);
        if st.b(0x261) {
            split_pull(subj, cam);
        }
        let _ = pitch;
    }
}
