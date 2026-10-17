//! The mode state machine of the vehicle: dispatcher `0x8cd730`, the work common to every crash motion (`0x8c9fb0`, `0x8ca0d0`,
//! `0x8ca1b0`, `0x8ca670`) and the per-state handlers (docs/review/06b-vehicle-update.md section 13.6).
//!
//! State `0x1d` is normal driving. The dispatcher classifies a new crash motion from the context kind, runs the handler of the
//! motion, then (outside `0x1d` and `0x1b`) applies the ramps of the motion's record to the body: centre of mass, extra downward
//! acceleration, angular damping with the rev limits, linear damping with the speed cap.

use crate::crash_classify::classify;
use crate::crash_ctx::{CornerWorld, CrashCtx, CrashState, Lcg};
use crate::crash_state::{CrashConfig, NORMAL, RECORDS, RECORD_SIZE};
use crate::interface::{RigidBodyCommands, RigidBodyView};

const TWO_PI_HALF: f32 = 3.1415927; // 0xbbbb08, multiplied after a 2.0
pub(crate) const MPH_PER_MPS: f32 = 2.2374146; // 0xbb7cc4
pub(crate) const MPS_PER_MPH: f32 = 0.44694445; // 0xba7b7c
const TICKS: f32 = 60.0; // 0xba0d24

/// A rigid body plus the chassis box that `0x8228a0` reads through the vehicle handle.
pub trait CrashBody: RigidBodyView + RigidBodyCommands + CornerWorld {
    /// `0x8228a0(3)`: the two corner points the call returns (their sum is halved to get the box centre).
    fn shape_bounds(&self) -> ([f32; 3], [f32; 3]);
    /// `motion+0xc0..0xc8`: the diagonal that motion slot `+0x14` (`0x644bc0`) divides 1.0 by to get the inertia tensor.
    fn inverse_inertia_diagonal(&self) -> [f32; 3];
    /// `0x630f40` (after `body+0x184` / `+0x188` took the two damping values): the centre of mass in the body frame.
    fn set_center_of_mass_local(&mut self, _c: [f32; 4]) {}
    fn set_damping(&mut self, _linear: f32, _angular: f32) {}
    /// Slot `+0x48`: `v += impulse * inverse mass`.
    fn linear_impulse(&mut self, i: [f32; 4]) {
        self.apply_impulse(i);
    }
    /// Slot `+0x50` (`0x6450c0`): `w += R^T D R f`, which slot `+0x5c` reaches with `dt = 1.0`.
    fn angular_impulse(&mut self, f: [f32; 4]) {
        self.apply_torque(1.0, f);
    }
}

pub(crate) const FRAME_EPS: f32 = 0.01; // 0xbc07ac
pub(crate) const REVS_PER_RAD: f32 = 0.15915494; // 0xbfb2dc
pub(crate) const TWO_PI: f32 = 6.2831855; // 0xba0c10
pub(crate) const DEG_TO_RAD: f32 = 0.017453292; // 0xba4c8c

/// `0x65f7f0`: world point to the body frame, `(((z c.z) + (y c.y)) + (x c.x))` per column of the rotation after subtracting the origin.
pub(crate) fn to_local(cols: [[f32; 4]; 3], origin: [f32; 3], p: [f32; 3]) -> [f32; 3] {
    let d = [p[0] - origin[0], p[1] - origin[1], p[2] - origin[2]];
    let dot = |c: [f32; 4]| ((d[2] * c[2]) + (d[1] * c[1])) + (d[0] * c[0]);
    [dot(cols[0]), dot(cols[1]), dot(cols[2])]
}

/// The angular impulse that spins the body about `axis` towards `revs` turns, signed by `side` (shared by the entry and the maintain step).
pub(crate) fn yaw_impulse(body: &mut impl CrashBody, axis: [f32; 4], yaw_rate: f32, side: f32, initial_revs: f32) {
    let inertia = body.inverse_inertia_diagonal();
    let i_yy = 1.0 / inertia[1];
    let mut revs = initial_revs;
    if side * yaw_rate > 0.0 {
        revs -= yaw_rate.abs() * REVS_PER_RAD;
    }
    let k = ((i_yy * side) * revs) * TWO_PI;
    body.angular_impulse([k * axis[0], axis[1] * k, axis[2] * k, axis[3] * k]);
}

/// States 2 to 7 (`0x8c9380`): yaw and slide, after a collision (kinds 2) or an explosion (kind 1). On entry the angular velocity is
/// scaled, a yaw spin is added towards `Initial yaw revs` and a sideways impulse of `Slide speed` is given; while the motion lasts
/// the yaw spin is topped up as long as the car stays within `Maintain yaw revs max angle to ground up` of the ground normal.
fn yaw_and_slide(st: &mut CrashState, cfg: &CrashConfig, ctx: &CrashCtx, body: &mut impl CrashBody, entering: bool) {
    let ext = 0x18f4 + 0x48 * st.state() as usize;
    st.set_vec3(0x48, cfg.ramp3(ext, st.f(0x2c)));
    let up = ctx.frame[1];
    let len2 = ((up[0] * up[0]) + (up[1] * up[1])) + (up[2] * up[2]);
    let bad_frame = (len2 - 1.0).abs() > FRAME_EPS;
    let up4 = [up[0], up[1], up[2], 0.0];
    if entering {
        let mut l = [0.0f32; 4];
        let mut s = 0.0f32;
        if ctx.kind == 2 {
            let ev = ctx.event.unwrap_or_default();
            st.set_f(0x60, if 0.0 > ev.side_x { -1.0 } else { 1.0 });
            l = [ev.direction[0], ev.direction[1], ev.direction[2], 0.0];
            let d = ev.direction;
            let t = ((d[2] * (ev.a[2] - ev.b[2])) + (d[1] * (ev.a[1] - ev.b[1]))) + (d[0] * (ev.a[0] - ev.b[0]));
            let x = ((-0.0 - t) * MPH_PER_MPS) / cfg.f(ext + 0x3c);
            s = if 0.0 > x { 0.0 } else if x > 1.0 { 1.0 } else { x };
        } else if ctx.kind == 1 {
            let c = body.rotation_columns();
            let local = to_local(c, body.origin(), ctx.v30);
            st.set_f(0x60, if 0.0 > local[0] { -1.0 } else { 1.0 });
            let o = body.origin();
            let (dw, dy, dz, dx) = (0.0 - 0.0, o[1] - ctx.v30[1], o[2] - ctx.v30[2], o[0] - ctx.v30[0]);
            let n2 = ((dz * dz) + (dy * dy)) + (dx * dx);
            l = [dx, dy, dz, dw];
            if n2 != 0.0 {
                let inv = 1.0 / n2.sqrt();
                l = [l[0] * inv, l[1] * inv, l[2] * inv, l[3] * inv];
            }
            s = 1.0;
        }
        let scale = cfg.f(ext + 0x30);
        let w = body.angular_velocity();
        body.set_angular_velocity([w[0] * scale, w[1] * scale, w[2] * scale, w[3] * scale]);
        let (axis, yaw) = if !bad_frame {
            let w = body.angular_velocity();
            (up4, ((up[2] * w[2]) + (up[1] * w[1])) + (w[0] * up[0]))
        } else {
            let c = body.rotation_columns()[1];
            (c, body.angular_velocity()[1])
        };
        yaw_impulse(body, axis, yaw, st.f(0x60), cfg.f(ext + 0x34));
        let dotv = ((up[2] * l[2]) + (up[1] * l[1])) + (up[0] * l[0]);
        let p = [l[0] - (up[0] * dotv), l[1] - (up[1] * dotv), l[2] - (up[2] * dotv), l[3] - (0.0 * dotv)];
        let mag = ((cfg.f(ext + 0x38) * MPS_PER_MPH) * body.mass()) * s;
        body.linear_impulse([mag * p[0], p[1] * mag, p[2] * mag, p[3] * mag]);
    } else if !bad_frame && cfg.f(ext + 0x40) > st.f(0x2c) {
        let b = body.rotation_columns()[1];
        let dot = ((b[2] * up[2]) + (b[1] * up[1])) + (b[0] * up[0]);
        if dot > ((cfg.f(ext + 0x44) * DEG_TO_RAD) as f64).cos() as f32 {
            let w = body.angular_velocity();
            let yaw = ((up[2] * w[2]) + (up[1] * w[1])) + (w[0] * up[0]);
            yaw_impulse(body, up4, yaw, st.f(0x60), cfg.f(ext + 0x34));
        }
    }
}


/// Inverse rotation of `v` by the orientation `q` (x y z w), operand order of the original.
fn rotate_inverse(q: [f32; 4], v: [f32; 4]) -> [f32; 4] {
    let (qx, qy, qz, qw) = (q[0], q[1], q[2], q[3]);
    let k = (qw * qw) - 0.5;
    let s = ((qx * v[0]) + (qz * v[2])) + (qy * v[1]);
    [
        ((((qz * v[1]) - (qy * v[2])) * qw) + ((qx * s) + (k * v[0]))) * 2.0,
        ((((qx * v[2]) - (qz * v[0])) * qw) + ((qy * s) + (v[1] * k))) * 2.0,
        ((((qy * v[0]) - (qx * v[1])) * qw) + ((qz * s) + (v[2] * k))) * 2.0,
        ((qw * 0.0) + ((qw * s) + (v[3] * k))) * 2.0,
    ]
}

/// Rotation of `n` by `q`; the fourth lane of `n` is the already damped one.
pub(crate) fn rotate(q: [f32; 4], n: [f32; 4]) -> [f32; 4] {
    let (qx, qy, qz, qw) = (q[0], q[1], q[2], q[3]);
    let k = (qw * qw) - 0.5;
    let s = ((qy * n[1]) + (qz * n[2])) + (qx * n[0]);
    [
        ((((qy * n[2]) - (qz * n[1])) * qw) + ((qx * s) + (k * n[0]))) * 2.0,
        ((((qz * n[0]) - (qx * n[2])) * qw) + ((qy * s) + (n[1] * k))) * 2.0,
        ((((qx * n[1]) - (qy * n[0])) * qw) + ((qz * s) + (n[2] * k))) * 2.0,
        ((qw * 0.0) + ((qw * s) + (n[3] * k))) * 2.0,
    ]
}

/// `1.0 > f ? f : 1.0` (the lane clamp of the damping factors).
fn cap1(f: f32) -> f32 {
    if 1.0 > f { f } else { 1.0 }
}

/// `0x8c9fb0`: the centre of mass moves from the context's start to the configured one (or the box centre when the ground-axes
/// flag `+0x124` is set) over `Common/Centre of mass change time`.
fn centre_of_mass(st: &mut CrashState, cfg: &CrashConfig, ctx: &CrashCtx, body: &impl CrashBody) {
    let change = cfg.f(0x560);
    let x = if change > 0.0 { st.f(0x2c) / change } else { 1.0 };
    let u = if x > 1.0 { 1.0 } else { x };
    let mut c = [cfg.f(0x540), cfg.f(0x544), cfg.f(0x548)];
    if st.b(0x124) != 0 {
        let (p0, p1) = body.shape_bounds();
        c = [(p1[0] + p0[0]) * 0.5, (p0[1] + p1[1]) * 0.5, (p0[2] + p1[2]) * 0.5];
    }
    let v40 = ctx.v40;
    let out = [v40[0] + ((c[0] - v40[0]) * u), v40[1] + ((c[1] - v40[1]) * u), v40[2] + ((c[2] - v40[2]) * u)];
    st.set_vec3(0x38, out);
}

/// `0x8ca0d0`: after the record's delay, accelerate the body downwards by the `ExtraDownAcceleration` ramp.
fn extra_down(st: &CrashState, cfg: &CrashConfig, ctx: &CrashCtx, body: &mut impl CrashBody) {
    let rec = RECORDS + RECORD_SIZE * st.state() as usize;
    let (t, delay) = (st.f(0x2c), cfg.f(rec + 0x90));
    if t < delay {
        return;
    }
    let a = cfg.ramp(rec + 0x80).eval(t - delay);
    let mut v = body.linear_velocity();
    v[1] -= (a * MPS_PER_MPH) * ctx.dt;
    body.set_linear_velocity(v);
}

/// `0x8ca1b0`: clamp the angular velocity (body frame) to the rev limits `st+0x48..0x50` and damp it by the `AngularDamping` ramps.
fn angular_damping(st: &CrashState, cfg: &CrashConfig, ctx: &CrashCtx, body: &mut impl CrashBody) {
    let q = body.orientation();
    let mut l = rotate_inverse(q, body.angular_velocity());
    for i in 0..3 {
        let lim = (st.f(0x48 + 4 * i) * 2.0) * TWO_PI_HALF;
        let neg = -0.0 - lim;
        if neg > l[i] {
            l[i] = neg;
        } else if l[i] > lim {
            l[i] = lim;
        }
    }
    let rec = RECORDS + RECORD_SIZE * st.state() as usize;
    let d = cfg.ramp3(rec, st.f(0x2c));
    let dtk = ctx.dt * TICKS;
    let f = [cap1(d[0] * dtk), cap1(d[1] * dtk), cap1(d[2] * dtk), 0.0];
    let n = [l[0] - (f[0] * l[0]), l[1] - (f[1] * l[1]), l[2] - (f[2] * l[2]), l[3] - (f[3] * l[3])];
    body.set_angular_velocity(rotate(q, n));
}

/// `0x8ca670(ctx, entering)`: damp the linear velocity (body frame) by the `LinearDamping` ramps, then hold the speed under the
/// record's maximum (mph), shedding `decel` mph per second once it has been exceeded on entry.
fn linear_damping(st: &mut CrashState, cfg: &CrashConfig, ctx: &CrashCtx, body: &mut impl CrashBody, entering: bool) {
    let q = body.orientation();
    let l = rotate_inverse(q, body.linear_velocity());
    let rec = RECORDS + RECORD_SIZE * st.state() as usize;
    let d = cfg.ramp3(rec + 0x30, st.f(0x2c));
    let dtk = ctx.dt * TICKS;
    let f = [cap1(d[0] * dtk), cap1(d[1] * dtk), cap1(d[2] * dtk), 0.0];
    let n = [l[0] - (f[0] * l[0]), l[1] - (f[1] * l[1]), l[2] - (f[2] * l[2]), l[3] - (f[3] * l[3])];
    body.set_linear_velocity(rotate(q, n));
    let v = body.linear_velocity();
    let speed = ((((v[0] * v[0]) + (v[1] * v[1])) + (v[2] * v[2])).sqrt()) * MPH_PER_MPS;
    let max = cfg.f(rec + 0x98);
    if entering {
        st.set_b(0x80, (speed > max) as u8);
    }
    let excess = speed - max;
    if excess > 0.0 {
        let target = if st.b(0x80) != 0 {
            let decel = cfg.f(rec + 0x9c) * ctx.dt;
            speed - if decel > excess { excess } else { decel }
        } else {
            max
        };
        let scale = target / speed;
        let v = body.linear_velocity();
        body.set_linear_velocity([v[0] * scale, v[1] * scale, v[2] * scale, v[3] * scale]);
    } else {
        st.set_b(0x80, 0);
    }
}

/// State 1 (`0x8c8200`): on entry scale both velocities by the record's initial scales; every update the rev limits follow the `RevLimits` ramp.
fn head_on(st: &mut CrashState, cfg: &CrashConfig, body: &mut impl CrashBody, entering: bool) {
    if entering {
        let s = cfg.f(0x197c);
        let v = body.linear_velocity();
        body.set_linear_velocity([v[0] * s, v[1] * s, v[2] * s, v[3] * s]);
        let s = cfg.f(0x1980);
        let w = body.angular_velocity();
        body.set_angular_velocity([w[0] * s, w[1] * s, w[2] * s, w[3] * s]);
    }
    let r = cfg.ramp3(0x194c, st.f(0x2c));
    st.set_vec3(0x48, r);
}

/// State `0x1a` (`0x8c8370`): on entry with the context's byte `+0x79`, stop the body dead; rev limits from the ramp at `0x23a0`.
fn crushed(st: &mut CrashState, cfg: &CrashConfig, ctx: &CrashCtx, body: &mut impl CrashBody, entering: bool) {
    if entering && ctx.flag79 {
        body.set_linear_velocity([0.0; 4]);
        body.set_angular_velocity([0.0; 4]);
    }
    let r = cfg.ramp3(0x23a0, st.f(0x2c));
    st.set_vec3(0x48, r);
}

/// `0x8c84e0(ctx, eps)`: the three rows of the ground frame are unit length within `eps` and no row leans onto the next (`row_i . row_(i+1) <= eps`).
pub(crate) fn frame_ok(ctx: &CrashCtx, eps: f32) -> bool {
    for i in 0..3 {
        let r = ctx.frame[i];
        let n = (((r[0] * r[0]) + (r[2] * r[2])) + (r[1] * r[1])) - 1.0;
        let abs = if 0.0 > n { -0.0 - n } else { n };
        if eps <= abs {
            return false;
        }
        let nx = ctx.frame[(i + 1) % 3];
        let dot = ((nx[2] * r[2]) + (nx[1] * r[1])) + (nx[0] * r[0]);
        if dot > eps {
            return false;
        }
    }
    true
}

/// The block that `0x8cabf0` reads: keep the body spinning about one frame axis at `revs` turns per second (signed by `sign`) once the
/// `hold` time is over, fading to zero over `decay`.
pub(crate) struct Spin {
    pub axis: usize,
    pub sign: f32,
    pub revs: f32,
    pub threshold: f32,
    pub elapsed: f32,
    pub hold: f32,
    pub decay: f32,
    pub ground: bool,
}

/// `0x8cabf0(this = state, ctx, spin)`. The flag byte `st+0x84+axis` is cleared when the spin is done.
pub(crate) fn maintain_spin(st: &mut CrashState, ctx: &CrashCtx, body: &mut impl CrashBody, b: &Spin) {
    if st.b(0x84 + b.axis) == 0 {
        return;
    }
    let q = body.orientation();
    let w = body.angular_velocity();
    let (qx, qy, qz, qw) = (q[0], q[1], q[2], q[3]);
    let k = (qw * qw) - 0.5;
    let s = ((qy * w[1]) + (qz * w[2])) + (qx * w[0]);
    let local = [
        ((((qz * w[1]) - (qy * w[2])) * qw) + ((qx * s) + (k * w[0]))) * 2.0,
        ((((qx * w[2]) - (qz * w[0])) * qw) + ((qy * s) + (w[1] * k))) * 2.0,
        ((((qy * w[0]) - (qx * w[1])) * qw) + ((qz * s) + (w[2] * k))) * 2.0,
    ];
    let mut target = (b.revs * b.sign) * TWO_PI;
    if b.elapsed > b.hold {
        if !(b.decay > 0.0) {
            st.set_b(0x84 + b.axis, 0);
            return;
        }
        let f = (b.elapsed - b.hold) / b.decay;
        let m = if f > 1.0 { 1.0 } else { f };
        target = (1.0 - m) * target;
    }
    let cur = local[b.axis];
    let diff = target - cur;
    if target == 0.0 || !((cur * b.sign) > (b.threshold * TWO_PI)) {
        st.set_b(0x84 + b.axis, 0);
        return;
    }
    let sd = if 0.0 > diff { -1.0f32 } else { 1.0 };
    let sg = if 0.0 > target { -1.0f32 } else { 1.0 };
    if sd != sg {
        return;
    }
    let r = ctx.frame[b.axis];
    let short = 0.98 > (((r[0] * r[0]) + (r[1] * r[1])) + (r[2] * r[2]));
    let axis = if !b.ground || short { body.rotation_columns()[b.axis] } else { [r[0], r[1], r[2], 0.0] };
    let k = (1.0 / body.inverse_inertia_diagonal()[b.axis]) * diff;
    body.angular_impulse([k * axis[0], axis[1] * k, axis[2] * k, axis[3] * k]);
}

/// Rotation matrix of `q` (x y z w) as `0x6674d0` builds it, rows of three.
fn matrix_of(q: [f32; 4]) -> [[f32; 3]; 3] {
    let t0 = 2.0 * q[2];
    let t1 = q[2] * t0;
    let t2 = q[1] * 2.0;
    let t3 = q[1] * t2;
    let t4 = t0 * q[3];
    let t5 = q[0] * t2;
    let t6 = q[0] * t0;
    let t7 = t2 * q[3];
    let t8 = q[0] * 2.0;
    let t9 = q[0] * t8;
    let t10 = t8 * q[3];
    let t11 = q[1] * t0;
    [[1.0 - (t1 + t3), t4 + t5, t6 - t7], [t5 - t4, 1.0 - (t1 + t9), t10 + t11], [t6 + t7, t11 - t10, 1.0 - (t9 + t3)]]
}

/// `0x667590`: the rotation about `axis` by `angle` (`0x667af0` then `0x6674d0`).
pub(crate) fn rotation_about(axis: [f32; 3], angle: f32) -> [[f32; 3]; 3] {
    let h = angle * 0.5;
    let s = (h as f64).sin() as f32;
    matrix_of([axis[0] * s, axis[1] * s, axis[2] * s, (h as f64).cos() as f32])
}

/// `0x65f850`: a vector times the three rows.
pub(crate) fn row_combine(m: &[[f32; 3]; 3], v: [f32; 3]) -> [f32; 4] {
    let (x, y, z) = (v[0], v[1], v[2]);
    [((m[2][0] * z) + (m[1][0] * y)) + (m[0][0] * x), ((m[2][1] * z) + (m[1][1] * y)) + (m[0][1] * x), ((m[2][2] * z) + (m[1][2] * y)) + (m[0][2] * x), 0.0]
}

/// States 14 and 15 (`0x8cb880`): forward and backward flips. On entry (after `Flip delay` / `Roll delay`) the body gets a flip spin
/// about its lateral axis, a roll spin about its forward axis and a launch impulse along the up vector tipped by `90 - Launch angle`;
/// afterwards both spins are maintained by [`maintain_spin`].
fn flip(st: &mut CrashState, cfg: &CrashConfig, ctx: &CrashCtx, body: &mut impl CrashBody, entering: bool) {
    let ext = 0x183c + 0x68 * st.state() as usize;
    let ok = frame_ok(ctx, FRAME_EPS);
    if entering {
        if ctx.kind == 2 {
            let ev = ctx.event.unwrap_or_default();
            st.set_f(0x5c, -0.0 - if 0.0 > ev.side_z { -1.0f32 } else { 1.0 });
            st.set_f(0x64, if 0.0 > ev.side_x { -1.0 } else { 1.0 });
        } else if ctx.kind == 1 {
            let local = to_local(body.rotation_columns(), body.origin(), ctx.v30);
            st.set_f(0x5c, -0.0 - if 0.0 > local[2] { -1.0f32 } else { 1.0 });
            st.set_f(0x64, if 0.0 > local[0] { -1.0 } else { 1.0 });
        }
    }
    let t = st.f(0x2c);
    let flip_delay = cfg.f(ext + 0x5c);
    let roll_delay = cfg.f(ext + 0x60);
    let flip_go = (entering && flip_delay == 0.0) || !(st.b(0x81) != 0 || t < flip_delay);
    let roll_go = (entering && roll_delay == 0.0) || !(st.b(0x83) != 0 || t < roll_delay);
    let ground = cfg.b(ext + 0x64) && ok;
    let cols = |body: &dyn RigidBodyView, k: usize| -> [f32; 4] {
        if ground {
            let r = ctx.frame[k];
            [r[0], r[1], r[2], 0.0]
        } else {
            body.rotation_columns()[k]
        }
    };
    let mut i_diag = None;
    if flip_go {
        st.set_b(0x81, 1);
        let s = cfg.f(ext + 0x48);
        let w = body.angular_velocity();
        body.set_angular_velocity([w[0] * s, w[1] * s, w[2] * s, w[3] * s]);
        st.set_f(0x68, cfg.f(ext + 0x4c) * st.f(0x5c));
        let axis = cols(body, 0);
        let i = body.inverse_inertia_diagonal().map(|x| 1.0 / x);
        i_diag = Some(i);
        let k = (st.f(0x68) * i[0]) * TWO_PI;
        body.angular_impulse([axis[0] * k, axis[1] * k, axis[2] * k, axis[3] * k]);
    } else if st.b(0x81) != 0 && t > flip_delay {
        let v = st.f(0x68);
        let b = Spin { axis: 0, sign: if 0.0 > v { -1.0 } else { 1.0 }, revs: v.abs(), threshold: cfg.f(ext + 0x30), elapsed: t - flip_delay, hold: cfg.f(ext + 0x34), decay: cfg.f(ext + 0x38), ground: false };
        maintain_spin(st, ctx, body, &b);
    }
    if roll_go {
        st.set_b(0x83, 1);
        let sgn = if 0.0 > st.f(0x64) { -1.0f32 } else { 1.0 };
        st.set_f(0x70, cfg.f(ext + 0x50) * sgn);
        let axis = cols(body, 2);
        let i = i_diag.unwrap_or_else(|| body.inverse_inertia_diagonal().map(|x| 1.0 / x));
        let k = (st.f(0x70) * i[2]) * TWO_PI;
        body.angular_impulse([axis[0] * k, axis[1] * k, axis[2] * k, axis[3] * k]);
        st.set_b(0x86, 1);
        let lateral = cols(body, 0);
        let angle = ((90.0 - cfg.f(ext + 0x54)) * DEG_TO_RAD) * st.f(0x5c);
        let m = rotation_about([lateral[0], lateral[1], lateral[2]], angle);
        let up = cols(body, 1);
        let d = row_combine(&m, [up[0], up[1], up[2]]);
        let mag = (cfg.f(ext + 0x58) * MPS_PER_MPH) * body.mass();
        body.linear_impulse([d[0] * mag, d[1] * mag, d[2] * mag, d[3] * mag]);
        st.set_b(0x84, 1);
    } else if st.b(0x81) != 0 && t > roll_delay {
        let v = st.f(0x70);
        let b = Spin { axis: 2, sign: if 0.0 > v { -1.0 } else { 1.0 }, revs: v.abs(), threshold: cfg.f(ext + 0x3c), elapsed: t - roll_delay, hold: cfg.f(ext + 0x40), decay: cfg.f(ext + 0x44), ground: false };
        maintain_spin(st, ctx, body, &b);
    }
    st.set_vec3(0x48, cfg.ramp3(ext, st.f(0x2c)));
}

/// State 25 (`0x8c9b00`): the car is shoved sideways off the drone that hit it (`ctx+0x5c`, the other body), spun by `Initial yaw revs`, and
/// slowed while it is not moving away from the drone's heading.
fn drone_takedown(cfg: &CrashConfig, ctx: &CrashCtx, body: &mut impl CrashBody, other: Option<&dyn RigidBodyView>, entering: bool) {
    let Some(o) = other else { return };
    let (bp, op) = (body.origin(), o.origin());
    let (mut x, mut y, mut z) = (bp[0] - op[0], bp[1] - op[1], bp[2] - op[2]);
    let n2 = ((z * z) + (y * y)) + (x * x);
    if n2 != 0.0 {
        let inv = 1.0 / n2.sqrt();
        x *= inv;
        y *= inv;
        z *= inv;
    }
    let oc = o.rotation_columns();
    let (fwd, lat) = (oc[2], oc[0]);
    let a = ((fwd[2] * z) + (fwd[1] * y)) + (fwd[0] * x);
    let b = ((lat[1] * y) + (lat[2] * z)) + (lat[0] * x);
    if entering {
        let up = ctx.frame[1];
        let use_body_up = 0.99 > (((up[0] * up[0]) + (up[1] * up[1])) + (up[2] * up[2]));
        let side = if 0.0 > b { -1.0f32 } else { 1.0 };
        let t = if 0.0 > a { 0.0 } else { a };
        let push = ((1.0 - t) * cfg.f(0x2384)) + (cfg.f(0x2388) * t);
        let dir = [lat[0] * side, lat[1] * side, lat[2] * side, lat[3] * side];
        let scale = body.mass() * (push * MPS_PER_MPH);
        body.linear_impulse([dir[0] * scale, dir[1] * scale, dir[2] * scale, dir[3] * scale]);
        let cols = body.rotation_columns();
        let upsign = if 0.0 > cols[1][1] { -1.0f32 } else { 1.0 };
        let axis = if cfg.b(0x2390) && !use_body_up { [up[0], up[1], up[2], 0.0] } else { cols[1] };
        let i_yy = 1.0 / body.inverse_inertia_diagonal()[1];
        let k = ((cfg.f(0x238c) * i_yy) * (upsign * side)) * TWO_PI;
        body.angular_impulse([axis[0] * k, axis[1] * k, axis[2] * k, axis[3] * k]);
    }
    if !(((cfg.f(0x2394) * DEG_TO_RAD) as f64).cos() as f32 > a) {
        return;
    }
    let v = body.linear_velocity();
    let speed = ((((v[0] * v[0]) + (v[1] * v[1])) + (v[2] * v[2])).sqrt()) * MPH_PER_MPS;
    let excess = speed - cfg.f(0x239c);
    if !(excess > 0.0) {
        return;
    }
    let decel = cfg.f(0x2398) * ctx.dt;
    let f = (speed - if decel > excess { excess } else { decel }) / speed;
    body.set_linear_velocity([v[0] * f, v[1] * f, v[2] * f, v[3] * f]);
}

/// `0x8cd730(this = state, ctx)`: the classification, the handler of the state (all eight are transcribed) and the common ramps.
pub fn update(st: &mut CrashState, cfg: &CrashConfig, ctx: &CrashCtx, body: &mut impl CrashBody, other: Option<&dyn RigidBodyView>, rng: &mut Lcg) {
    let prev = st.state();
    if prev == NORMAL && ctx.kind != 7 {
        let b: &_ = &*body;
        let next = classify(st, cfg, ctx, b, b, rng);
        st.set_u32(0x0c, next);
        st.set_u32(0x08, ctx.kind);
        if ctx.kind == 1 {
            st.set_vec3(0x14, ctx.v30);
        }
    } else if prev != 0x1a && ctx.kind == 3 {
        st.set_u32(0x0c, 0x1a);
        st.set_u32(0x08, 3);
    }
    if st.state() == NORMAL {
        st.set_vec3(0xb0, st.vec3(0xa0));
    }
    st.set_vec3(0x48, [cfg.f(0x550), cfg.f(0x554), cfg.f(0x558)]);
    let now = st.state();
    let entering = !(now == prev || now == NORMAL);
    let timer = if entering { 0.0 } else { st.f(0x30) };
    st.set_f(0x30, timer);
    match now {
        1 => head_on(st, cfg, body, entering),
        2..=7 => yaw_and_slide(st, cfg, ctx, body, entering),
        8..=13 => crate::crash_roll::yaw_then_roll(st, cfg, ctx, body),
        14 | 15 => flip(st, cfg, ctx, body, entering),
        16..=21 => crate::crash_roll::roll(st, cfg, ctx, body, entering),
        22..=24 => crate::crash_roll::corner_roll(st, cfg, ctx, body, entering),
        25 => drone_takedown(cfg, ctx, body, other, entering),
        0x1a => crushed(st, cfg, ctx, body, entering),
        _ => {}
    }
    let now = st.state();
    if now != NORMAL && now != 0x1b {
        let rec = RECORDS + RECORD_SIZE * now as usize;
        let t = st.f(0x2c);
        st.set_f(0x34, cfg.ramp(rec + 0x70).eval(t));
        centre_of_mass(st, cfg, ctx, body);
        extra_down(st, cfg, ctx, body);
        angular_damping(st, cfg, ctx, body);
        linear_damping(st, cfg, ctx, body, entering);
        st.set_f(0x58, cfg.ramp(rec + 0x60).eval(st.f(0x2c)));
        let v = body.linear_velocity();
        if ctx.wheels == 0 && ctx.counter == 0 && v[1] > 0.0 {
            body.set_linear_velocity([v[0], (1.0 - cfg.f(0x564)) * v[1], v[2], v[3]]);
        }
        st.set_f(0x2c, ctx.dt + st.f(0x2c));
        st.set_f(0x30, ctx.dt + st.f(0x30));
    }
    let v = body.linear_velocity();
    st.set_vec3(0xa0, [v[0], v[1], v[2]]);
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::crash_classify::tests::{ctx_from, Scripted};
    use crate::golden::{parse, Row};
    use crate::interface::SimpleBody;
    use std::collections::HashMap;

    /// A [`SimpleBody`] with the quaternion and the chassis box of the golden rows.
    pub(crate) struct TestBody {
        pub b: SimpleBody,
        pub bounds: ([f32; 3], [f32; 3]),
        pub rays: Scripted,
        pub damping: Option<(f32, f32)>,
        pub com_calls: Vec<[f32; 4]>,
    }

    impl CornerWorld for TestBody {
        fn set_aabb(&self, lo: [f32; 4], hi: [f32; 4]) {
            self.rays.set_aabb(lo, hi)
        }
        fn cast(&self, from: [f32; 4], to: [f32; 4]) -> Option<[f32; 3]> {
            self.rays.cast(from, to)
        }
    }

    impl RigidBodyView for TestBody {
        fn mass(&self) -> f32 {
            self.b.mass()
        }
        fn origin(&self) -> [f32; 3] {
            self.b.origin()
        }
        fn center_of_mass(&self) -> [f32; 3] {
            self.b.center_of_mass()
        }
        fn orientation(&self) -> [f32; 4] {
            self.b.orientation
        }
        fn rotation_columns(&self) -> [[f32; 4]; 3] {
            self.b.columns
        }
        fn linear_velocity(&self) -> [f32; 4] {
            self.b.velocity
        }
        fn angular_velocity(&self) -> [f32; 4] {
            self.b.angular
        }
    }

    impl RigidBodyCommands for TestBody {
        fn set_linear_velocity(&mut self, v: [f32; 4]) {
            self.b.velocity = v;
        }
        fn set_angular_velocity(&mut self, w: [f32; 4]) {
            self.b.angular = w;
        }
        fn apply_impulse(&mut self, i: [f32; 4]) {
            self.b.apply_impulse(i);
        }
        fn apply_force_at_point(&mut self, dt: f32, f: [f32; 4], p: [f32; 4]) {
            self.b.apply_force_at_point(dt, f, p);
        }
        fn apply_force(&mut self, dt: f32, f: [f32; 4]) {
            self.b.apply_force(dt, f);
        }
        fn apply_torque(&mut self, dt: f32, t: [f32; 4]) {
            self.b.apply_torque(dt, t);
        }
        fn set_position(&mut self, p: [f32; 4]) {
            self.b.set_position(p);
        }
        fn set_orientation(&mut self, q: [f32; 4]) {
            self.b.set_orientation(q);
        }
    }

    impl crate::interface::InertiaView for TestBody {
        fn inverse_inertia_world(&self) -> [[f32; 4]; 3] {
            self.b.inverse_inertia_world()
        }
        fn inverse_mass(&self) -> f32 {
            self.b.inverse_mass
        }
    }

    impl crate::interface::CarBody for TestBody {
        fn force_and_spin(&mut self, v: [f32; 4], dt: f32) {
            self.b.force_and_spin(v, dt)
        }
    }

    impl CrashBody for TestBody {
        fn shape_bounds(&self) -> ([f32; 3], [f32; 3]) {
            self.bounds
        }
        fn inverse_inertia_diagonal(&self) -> [f32; 3] {
            self.b.inverse_inertia
        }
        fn set_damping(&mut self, linear: f32, angular: f32) {
            self.damping = Some((linear, angular));
        }
        fn set_center_of_mass_local(&mut self, c: [f32; 4]) {
            self.com_calls.push(c);
        }
    }

    pub(crate) fn base_config() -> CrashConfig {
        let bytes: Vec<u8> = include_str!("../../../specs/data/vehicle-golden-crashowner.tsv")
            .lines()
            .flat_map(|l| (0..l.len() / 2).map(move |i| u8::from_str_radix(&l[2 * i..2 * i + 2], 16).unwrap()))
            .collect();
        CrashConfig::from_image(&bytes)
    }

    pub(crate) fn with_deltas(mut c: CrashConfig, m: &HashMap<String, u32>) -> CrashConfig {
        for (k, v) in m {
            if let Some(h) = k.strip_prefix("own.") {
                c.set_u32(usize::from_str_radix(h, 16).unwrap(), *v);
            } else if let Some(h) = k.strip_prefix("ownb.") {
                c.set_b(usize::from_str_radix(h, 16).unwrap(), *v != 0);
            }
        }
        c
    }

    pub(crate) fn body_of(m: &HashMap<String, u32>) -> TestBody {
        let mut b = crate::crash_classify::tests::body_from(m);
        b.orientation = Row::fv::<4>(m, "fquat");
        b.velocity = Row::fv::<4>(m, "fvel");
        b.angular = Row::fv::<4>(m, "fang");
        b.inverse_mass = Row::f(m, "finvm");
        b.inverse_inertia = Row::fv::<3>(m, "finvi");
        TestBody { b, bounds: if m.contains_key("fb0.0") { (Row::fv::<3>(m, "fb0"), Row::fv::<3>(m, "fb1")) } else { ([0.0; 3], [0.0; 3]) }, rays: Scripted::from(m), damping: None, com_calls: Vec::new() }
    }

    pub(crate) fn other_of(m: &HashMap<String, u32>) -> SimpleBody {
        let f = Row::fv::<16>(m, "ofr");
        let mut b = SimpleBody::default();
        b.columns = [[f[0], f[1], f[2], f[3]], [f[4], f[5], f[6], f[7]], [f[8], f[9], f[10], f[11]]];
        b.origin = [f[12], f[13], f[14]];
        b
    }

    pub(crate) fn ctx_full(m: &HashMap<String, u32>) -> CrashCtx {
        let mut c = ctx_from(m);
        let f9 = Row::fv::<9>(m, "fctxf9");
        c.frame = [[f9[0], f9[1], f9[2]], [f9[3], f9[4], f9[5]], [f9[6], f9[7], f9[8]]];
        c.dt = Row::f(m, "fdt");
        c.wheels = Row::i(m, "iwheels");
        c.counter = Row::i(m, "icounter");
        c.flag79 = Row::i(m, "iflag79") != 0;
        c.v30 = Row::fv::<3>(m, "fv30");
        c.v40 = Row::fv::<3>(m, "fv40");
        c
    }

    #[test]
    fn spin_replays_the_original() {
        let rows = parse(include_str!("../../../specs/data/vehicle-golden-crashspin.tsv"));
        let (mut acted, mut cleared, mut skipped) = (0, 0, 0);
        for (i, r) in rows.iter().enumerate() {
            let (m, w) = (&r.inp, &r.out);
            let mut body = body_of_spin(m);
            let f9 = Row::fv::<9>(m, "fctxf9");
            let ctx = CrashCtx { frame: [[f9[0], f9[1], f9[2]], [f9[3], f9[4], f9[5]], [f9[6], f9[7], f9[8]]], ..Default::default() };
            let mut st = CrashState::default();
            let fl = Row::iv::<3>(m, "iflags");
            for k in 0..3 {
                st.set_b(0x84 + k, fl[k] as u8);
            }
            let b = Row::fv::<6>(m, "fblk");
            let spin = Spin { axis: Row::i(m, "iaxis") as usize, sign: b[0], revs: b[1], threshold: b[2], elapsed: b[3], hold: b[4], decay: b[5], ground: Row::i(m, "iground") != 0 };
            let before = body.b.angular;
            maintain_spin(&mut st, &ctx, &mut body, &spin);
            assert_eq!(body.b.angular.map(f32::to_bits), Row::fv::<4>(w, "oang").map(f32::to_bits), "row {i} angular");
            let exp = Row::iv::<3>(w, "oflags");
            assert_eq!([st.b(0x84), st.b(0x85), st.b(0x86)].map(u32::from), exp, "row {i} flags");
            if body.b.angular != before { acted += 1 } else if st.b(0x84 + spin.axis) == 0 && fl[spin.axis] != 0 { cleared += 1 } else { skipped += 1 }
        }
        assert!(acted > 10 && cleared > 10 && skipped > 5, "coverage {acted} {cleared} {skipped}");
    }

    fn body_of_spin(m: &HashMap<String, u32>) -> TestBody {
        let mut b = crate::crash_classify::tests::body_from(m);
        b.orientation = Row::fv::<4>(m, "fquat");
        b.angular = Row::fv::<4>(m, "fang");
        b.inverse_inertia = Row::fv::<3>(m, "finvi");
        TestBody { b, bounds: ([0.0; 3], [0.0; 3]), rays: Scripted { hits: [(false, [0.0; 3]); 3], rays: Default::default(), aabb: Default::default() }, damping: None, com_calls: Vec::new() }
    }

    #[test]
    fn machine_replays_the_original() {
        let (seen, entered) = machine_rows(include_str!("../../../specs/data/vehicle-golden-crashmachine.tsv"));
        assert!(seen.len() >= 8, "coverage {seen:?}");
        let fam = |r: &[u32]| r.iter().map(|s| entered.get(s).copied().unwrap_or(0)).sum::<u32>();
        assert!([&[1][..], &[2, 3, 4, 5, 6, 7], &[14, 15], &[25], &[26]].iter().all(|f| fam(f) >= 2), "entries {entered:?}");
    }

    #[test]
    fn machine_replays_the_multi_phase_states() {
        let (seen, entered) = machine_rows(include_str!("../../../specs/data/vehicle-golden-crashmachine2.tsv"));
        let fam = |r: &[u32]| r.iter().map(|s| entered.get(s).copied().unwrap_or(0)).sum::<u32>();
        assert!([&[8, 9, 10, 11, 12, 13][..], &[16, 17, 18, 19, 20, 21], &[22, 23, 24]].iter().all(|f| fam(f) >= 5), "entries {entered:?} seen {seen:?}");
    }

    fn machine_rows(file: &str) -> (HashMap<u32, u32>, HashMap<u32, u32>) {
        let rows = parse(file);
        let base = base_config();
        let mut seen: HashMap<u32, u32> = HashMap::new();
        let mut entered: HashMap<u32, u32> = HashMap::new();
        for (i, r) in rows.iter().enumerate() {
            let (m, w) = (&r.inp, &r.out);
            let cfg = with_deltas(base.clone(), m);
            let ctx = ctx_full(m);
            let mut body = body_of(m);
            let words = Row::iv::<76>(m, "istate_in");
            let mut st = CrashState::default();
            for (k, x) in words.iter().enumerate() {
                st.set_u32(4 * k, *x);
            }
            let mut rng = Lcg { state: Row::i(m, "irng"), mult: Lcg::AT_START.mult };
            let other = (Row::i(m, "iother") != 0).then(|| other_of(m));
            update(&mut st, &cfg, &ctx, &mut body, other.as_ref().map(|b| b as &dyn RigidBodyView), &mut rng);
            let exp = Row::iv::<76>(w, "ost");
            for k in 0..76 {
                assert_eq!(st.u32(4 * k), exp[k], "row {i} state word {:#x} (state {:#x} -> {:#x})", 4 * k, words[0x0c / 4], st.state());
            }
            assert_eq!(body.b.velocity.map(f32::to_bits), Row::fv::<4>(w, "ovel").map(f32::to_bits), "row {i} velocity");
            assert_eq!(body.b.angular.map(f32::to_bits), Row::fv::<4>(w, "oang").map(f32::to_bits), "row {i} angular (state {:#x} -> {:#x}, kind {})", words[3], st.state(), ctx.kind);
            assert_eq!(rng.state, Row::i(w, "orng"), "row {i} rng");
            body.rays.check(&st, w, &format!("row {i}"));
            *seen.entry(st.state()).or_default() += 1;
            if words[0x0c / 4] != st.state() {
                *entered.entry(st.state()).or_default() += 1;
            }
        }
        println!("{seen:?} entered {entered:?}");
        (seen, entered)
    }
}
