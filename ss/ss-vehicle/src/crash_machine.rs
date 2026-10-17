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
const MPH_PER_MPS: f32 = 2.2374146; // 0xbb7cc4
const MPS_PER_MPH: f32 = 0.44694445; // 0xba7b7c
const TICKS: f32 = 60.0; // 0xba0d24

/// A rigid body plus the chassis box that `0x8228a0` reads through the vehicle handle.
pub trait CrashBody: RigidBodyView + RigidBodyCommands {
    /// `0x8228a0(3)`: the two corner points the call returns (their sum is halved to get the box centre).
    fn shape_bounds(&self) -> ([f32; 3], [f32; 3]);
    /// `motion+0xc0..0xc8`: the diagonal that motion slot `+0x14` (`0x644bc0`) divides 1.0 by to get the inertia tensor.
    fn inverse_inertia_diagonal(&self) -> [f32; 3];
    /// Slot `+0x48`: `v += impulse * inverse mass`.
    fn linear_impulse(&mut self, i: [f32; 4]) {
        self.apply_impulse(i);
    }
    /// Slot `+0x50` (`0x6450c0`): `w += R^T D R f`, which slot `+0x5c` reaches with `dt = 1.0`.
    fn angular_impulse(&mut self, f: [f32; 4]) {
        self.apply_torque(1.0, f);
    }
}

const FRAME_EPS: f32 = 0.01; // 0xbc07ac
const REVS_PER_RAD: f32 = 0.15915494; // 0xbfb2dc
const TWO_PI: f32 = 6.2831855; // 0xba0c10
const DEG_TO_RAD: f32 = 0.017453292; // 0xba4c8c

/// `0x65f7f0`: world point to the body frame, `(((z c.z) + (y c.y)) + (x c.x))` per column of the rotation after subtracting the origin.
fn to_local(cols: [[f32; 4]; 3], origin: [f32; 3], p: [f32; 3]) -> [f32; 3] {
    let d = [p[0] - origin[0], p[1] - origin[1], p[2] - origin[2]];
    let dot = |c: [f32; 4]| ((d[2] * c[2]) + (d[1] * c[1])) + (d[0] * c[0]);
    [dot(cols[0]), dot(cols[1]), dot(cols[2])]
}

/// The angular impulse that spins the body about `axis` towards `revs` turns, signed by `side` (shared by the entry and the maintain step).
fn yaw_impulse(body: &mut impl CrashBody, axis: [f32; 4], yaw_rate: f32, side: f32, initial_revs: f32) {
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
fn rotate(q: [f32; 4], n: [f32; 4]) -> [f32; 4] {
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

/// `0x8cd730(this = state, ctx)`. Handlers not transcribed yet leave the state untouched beyond the common work.
pub fn update(st: &mut CrashState, cfg: &CrashConfig, ctx: &CrashCtx, body: &mut impl CrashBody, world: &mut dyn CornerWorld, rng: &mut Lcg) {
    let prev = st.state();
    if prev == NORMAL && ctx.kind != 7 {
        let next = classify(st, cfg, ctx, body, world, rng);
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

    impl CrashBody for TestBody {
        fn shape_bounds(&self) -> ([f32; 3], [f32; 3]) {
            self.bounds
        }
        fn inverse_inertia_diagonal(&self) -> [f32; 3] {
            self.b.inverse_inertia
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
        TestBody { b, bounds: (Row::fv::<3>(m, "fb0"), Row::fv::<3>(m, "fb1")) }
    }

    pub(crate) fn ctx_full(m: &HashMap<String, u32>) -> CrashCtx {
        let mut c = ctx_from(m);
        c.dt = Row::f(m, "fdt");
        c.wheels = Row::i(m, "iwheels");
        c.counter = Row::i(m, "icounter");
        c.flag79 = Row::i(m, "iflag79") != 0;
        c.v30 = Row::fv::<3>(m, "fv30");
        c.v40 = Row::fv::<3>(m, "fv40");
        c
    }

    #[test]
    fn machine_replays_the_original() {
        let rows = parse(include_str!("../../../specs/data/vehicle-golden-crashmachine.tsv"));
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
            let mut world = Scripted::from(m);
            let mut rng = Lcg { state: Row::i(m, "irng"), mult: Lcg::AT_START.mult };
            update(&mut st, &cfg, &ctx, &mut body, &mut world, &mut rng);
            let exp = Row::iv::<76>(w, "ost");
            for k in 0..76 {
                assert_eq!(st.u32(4 * k), exp[k], "row {i} state word {:#x} (state {:#x} -> {:#x})", 4 * k, words[0x0c / 4], st.state());
            }
            assert_eq!(body.b.velocity.map(f32::to_bits), Row::fv::<4>(w, "ovel").map(f32::to_bits), "row {i} velocity");
            assert_eq!(body.b.angular.map(f32::to_bits), Row::fv::<4>(w, "oang").map(f32::to_bits), "row {i} angular");
            assert_eq!(rng.state, Row::i(w, "orng"), "row {i} rng");
            world.check(&st, w, &format!("row {i}"));
            *seen.entry(st.state()).or_default() += 1;
            if words[0x0c / 4] != st.state() {
                *entered.entry(st.state()).or_default() += 1;
            }
        }
        println!("{seen:?} entered {entered:?}");
        assert!(seen.len() >= 8, "coverage {seen:?}");
        assert!((2..=7).all(|s| entered.get(&s).copied().unwrap_or(0) > 0), "entries {entered:?}");
    }
}
