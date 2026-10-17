//! The multi-phase crash handlers of the mode state machine: yaw then roll (states 8-13, `0x8cb190`), the roll families (16-21,
//! `0x8cbf60`) and the corner rolls (22-24, `0x8cca40`). Each keeps a phase in `st+0x10` (0 start, 1 and 2 running, 3 done).
//! Record base of state `s` in the crash-state object: `0x1794 + 0x74 s`.

use crate::crash_ctx::{CrashCtx, CrashState};
use crate::crash_machine::{frame_ok, maintain_spin, rotate, rotation_about, row_combine, to_local, yaw_impulse, CrashBody, Spin, DEG_TO_RAD, FRAME_EPS, MPS_PER_MPH, TWO_PI};
use crate::crash_state::CrashConfig;

/// `0x4496d0`: -1 for a negative value, +1 otherwise (NaN included).
fn sign1(x: f32) -> f32 {
    if 0.0 > x {
        -1.0
    } else {
        1.0
    }
}

fn scaled(w: [f32; 4], s: f32) -> [f32; 4] {
    [w[0] * s, w[1] * s, w[2] * s, w[3] * s]
}

fn rev_limits(st: &mut CrashState, cfg: &CrashConfig, rec: usize) {
    st.set_vec3(0x48, [cfg.f(rec), cfg.f(rec + 4), cfg.f(rec + 8)]);
}

/// States 8 to 13 (`0x8cb190`): yaw first, then roll. Phase 0 (speed above `Min trigger speed`) scales the angular velocity, picks the
/// yaw side and gives the initial yaw spin; phase 1 counts the half rotations of the yaw (a half rotation is a stretch where the velocity
/// is within `Min sideslip for roll` of the car's lateral plane) and, after `Number of yaw half rotations`, switches to the roll: angular
/// velocity scaled again, roll spin about the forward axis signed by the sideslip, rev limits of the rolling ramp. Phase 2 maintains the roll
/// with `0x8cabf0`. Speeds at or under `Cancel speed` end the motion (phase 3).
pub(crate) fn yaw_then_roll(st: &mut CrashState, cfg: &CrashConfig, ctx: &CrashCtx, body: &mut impl CrashBody) {
    let rec = 0x1794 + 0x74 * st.state() as usize;
    let f = |o: usize| cfg.f(rec + o);
    let v = body.linear_velocity();
    let w = body.angular_velocity();
    let rows = body.rotation_columns();
    let speed = (((v[0] * v[0]) + (v[2] * v[2])) + (v[1] * v[1])).sqrt();
    let up = ctx.frame[1];
    match st.u32(0x10) {
        0 => {
            if !(speed > f(0x40) * MPS_PER_MPH) {
                st.set_u32(0x10, 3);
                return;
            }
            let side = if ctx.kind == 2 {
                sign1(ctx.event.unwrap_or_default().side_x)
            } else if ctx.kind == 1 {
                let local = to_local(rows, body.origin(), ctx.v30);
                -sign1(local[2] * local[0])
            } else {
                let yaw = if cfg.b(rec + 0x70) { ((up[2] * w[2]) + (up[1] * w[1])) + (up[0] * w[0]) } else { w[1] };
                if yaw.abs() > f(0x48) * DEG_TO_RAD {
                    sign1(yaw)
                } else {
                    -sign1(((rows[0][0] * v[0]) + (rows[0][2] * v[2])) + (rows[0][1] * v[1]))
                }
            };
            st.set_f(0x60, side);
            body.set_angular_velocity(scaled(body.angular_velocity(), f(0x4c)));
            let axis = if cfg.b(rec + 0x70) { [up[0], up[1], up[2], 0.0] } else { [rows[1][0], rows[1][1], rows[1][2], 0.0] };
            let revs = f(0x50) * side;
            st.set_f(0x6c, revs);
            let i_yy = 1.0 / body.inverse_inertia_diagonal()[1];
            let k = (revs * i_yy) * TWO_PI;
            body.angular_impulse([axis[0] * k, axis[1] * k, axis[2] * k, axis[3] * k]);
            st.set_u32(0x10, 1);
            st.set_u32(0x24, 0);
            st.set_b(0x28, 0);
            rev_limits(st, cfg, rec);
        }
        1 => {
            if f(0x44) * MPS_PER_MPH >= speed {
                st.set_u32(0x10, 3);
                return;
            }
            rev_limits(st, cfg, rec);
            let fwd = rows[2];
            let cos_v = (((fwd[0] * v[0]) + (fwd[2] * v[2])) + (fwd[1] * v[1])) / speed;
            let limit = ((f(0x58) * DEG_TO_RAD) as f64).cos() as f32;
            if !(limit > cos_v.abs()) {
                st.set_b(0x28, 0);
                return;
            }
            if st.b(0x28) != 0 {
                return;
            }
            let count = (st.u32(0x24) as i32).wrapping_add(1);
            st.set_u32(0x24, count as u32);
            st.set_b(0x28, 1);
            if count < cfg.u32(rec + 0x54) as i32 {
                return;
            }
            let s = f(0x5c);
            body.set_angular_velocity([w[0] * s, w[1] * s, w[2] * s, 0.0 * s]);
            let side = sign1((fwd[0] * v[2]) - (fwd[2] * v[0]));
            let axis = if cfg.b(rec + 0x71) { [ctx.frame[2][0], ctx.frame[2][1], ctx.frame[2][2], 0.0] } else { [fwd[0], fwd[1], fwd[2], 0.0] };
            let revs = f(0x60) * side;
            st.set_f(0x70, revs);
            let i_zz = 1.0 / body.inverse_inertia_diagonal()[2];
            let k = (i_zz * revs) * TWO_PI;
            body.angular_impulse([axis[0] * k, axis[1] * k, axis[2] * k, axis[3] * k]);
            st.set_u32(0x10, 2);
            st.set_b(0x86, 1);
            st.set_vec3(0x48, cfg.ramp3(rec + 0x10, 0.0));
            st.set_f(0x7c, 0.0);
        }
        2 => {
            let roll = st.f(0x70);
            let spin = Spin { axis: 2, sign: sign1(roll), revs: roll.abs(), threshold: f(0x64), elapsed: st.f(0x7c), hold: f(0x68), decay: f(0x6c), ground: false };
            maintain_spin(st, ctx, body, &spin);
            let t = ctx.dt + st.f(0x7c);
            st.set_f(0x7c, t);
            st.set_vec3(0x48, cfg.ramp3(rec + 0x10, t));
        }
        _ => {}
    }
}

/// World to body frame for the flip damping of `0x8cbf60`; the dot product runs y, z, x there (`0x8ca1b0` runs x, z, y).
fn to_body_frame(q: [f32; 4], w: [f32; 4]) -> [f32; 4] {
    let (qx, qy, qz, qw) = (q[0], q[1], q[2], q[3]);
    let k = (qw * qw) - 0.5;
    let s = ((w[1] * qy) + (w[2] * qz)) + (qx * w[0]);
    [
        ((((w[1] * qz) - (w[2] * qy)) * qw) + ((qx * s) + (w[0] * k))) * 2.0,
        ((((w[2] * qx) - (qz * w[0])) * qw) + ((qy * s) + (w[1] * k))) * 2.0,
        ((((qy * w[0]) - (w[1] * qx)) * qw) + ((qz * s) + (w[2] * k))) * 2.0,
        ((qw * 0.0) + ((qw * s) + (w[3] * k))) * 2.0,
    ]
}

/// States 16 to 21 (`0x8cbf60`): rolls with a flip. Entering sets the side signs from the hit; after `Flip delay` the body gets a flip spin about
/// its lateral axis (`Initial flip revs`), after `Roll delay` the roll spin about its forward axis, scaled angular velocity and a launch impulse
/// (the up vector turned about the forward axis by `90 - Launch angle`). Both spins are maintained by `0x8cabf0`; between `Flip damping delay`
/// and `maximum time` the pitch component of the angular velocity (body frame) decays until it is under `Flip damping off revs`.
pub(crate) fn roll(st: &mut CrashState, cfg: &CrashConfig, ctx: &CrashCtx, body: &mut impl CrashBody, entering: bool) {
    let rec = 0x173c + 0x78 * st.state() as usize;
    let f = |o: usize| cfg.f(rec + o);
    let t = st.f(0x2c);
    if entering {
        if ctx.kind == 2 {
            let ev = ctx.event.unwrap_or_default();
            st.set_f(0x64, sign1(ev.side_x));
            st.set_f(0x5c, -0.0 - sign1(ev.side_z));
        } else if ctx.kind == 1 {
            let local = to_local(body.rotation_columns(), body.origin(), ctx.v30);
            st.set_f(0x64, sign1(local[0]));
            st.set_f(0x5c, -0.0 - sign1(local[2]));
        }
    }
    let flip_go = (entering && f(0x6c) == 0.0) || !(st.b(0x81) != 0 || t < f(0x6c));
    let roll_go = (entering && f(0x70) == 0.0) || (st.b(0x83) == 0 && t >= f(0x70));
    if roll_go {
        st.set_b(0x83, 1);
        body.set_angular_velocity(scaled(body.angular_velocity(), f(0x3c)));
        let revs = f(0x40) * st.f(0x64);
        st.set_f(0x70, revs);
        let ground = cfg.b(rec + 0x74) && frame_ok(ctx, FRAME_EPS);
        let rows = body.rotation_columns();
        let fwd = if ground { [ctx.frame[2][0], ctx.frame[2][1], ctx.frame[2][2], 0.0] } else { rows[2] };
        let k = (st.f(0x70) * (1.0 / body.inverse_inertia_diagonal()[2])) * TWO_PI;
        body.angular_impulse([k * fwd[0], fwd[1] * k, fwd[2] * k, fwd[3] * k]);
        let angle = ((90.0 - f(0x44)) * DEG_TO_RAD) * st.f(0x64);
        let m = rotation_about([fwd[0], fwd[1], fwd[2]], angle);
        let up = if ground { ctx.frame[1] } else { [rows[1][0], rows[1][1], rows[1][2]] };
        let d = row_combine(&m, up);
        let mag = (f(0x48) * MPS_PER_MPH) * body.mass();
        body.linear_impulse([d[0] * mag, d[1] * mag, d[2] * mag, d[3] * mag]);
        st.set_b(0x86, 1);
    } else if st.b(0x83) != 0 {
        let v = st.f(0x70);
        let spin = Spin { axis: 2, sign: sign1(v), revs: v.abs(), threshold: f(0x30), elapsed: t - f(0x70), hold: f(0x34), decay: f(0x38), ground: false };
        maintain_spin(st, ctx, body, &spin);
    }
    if flip_go {
        st.set_b(0x81, 1);
        st.set_b(0x78, 0);
        let revs = f(0x58) * st.f(0x5c);
        st.set_f(0x68, revs);
        let ground = cfg.b(rec + 0x74) && frame_ok(ctx, FRAME_EPS);
        let lat = if ground { [ctx.frame[0][0], ctx.frame[0][1], ctx.frame[0][2], 0.0] } else { body.rotation_columns()[0] };
        let k = ((1.0 / body.inverse_inertia_diagonal()[0]) * st.f(0x68)) * TWO_PI;
        body.angular_impulse([k * lat[0], lat[1] * k, lat[2] * k, lat[3] * k]);
        st.set_b(0x84, 1);
    } else if st.b(0x81) != 0 {
        let v = st.f(0x68);
        let spin = Spin { axis: 0, sign: sign1(v), revs: v.abs(), threshold: f(0x4c), elapsed: t - f(0x6c), hold: f(0x50), decay: f(0x54), ground: false };
        maintain_spin(st, ctx, body, &spin);
        if st.b(0x78) == 0 && !(t < f(0x5c)) && !(f(0x60) < t) {
            let local = to_body_frame(body.orientation(), body.angular_velocity());
            let scale = (f(0x68) * ctx.dt) * 60.0;
            let m = if scale > 1.0 { 1.0 } else { scale };
            let damped = (1.0 - m) * local[0];
            let w = rotate(body.orientation(), [damped, local[1], local[2], local[3]]);
            body.set_angular_velocity(w);
            if f(0x64) * TWO_PI >= damped.abs() {
                st.set_b(0x78, 1);
            }
        }
    }
    st.set_vec3(0x48, cfg.ramp3(rec, st.f(0x2c)));
}

fn dot_zyx(a: [f32; 3], b: [f32; 3]) -> f32 {
    ((a[2] * b[2]) + (a[1] * b[1])) + (a[0] * b[0])
}

/// States 22 to 24 (`0x8cca40`): corner rolls. Entering scales both velocities, spins the car in yaw (about the ground up or the body's
/// own), shoves it sideways and flips it forward or back. Afterwards the three spins are maintained; the car is pushed back towards the
/// pre-crash course (`st+0xb0`, the velocity before the hit) at `ContinuationTargetSpeed`; once, when the course and look angles have
/// opened enough, the roll starts (`st+0x7c` counts it).
pub(crate) fn corner_roll(st: &mut CrashState, cfg: &CrashConfig, ctx: &CrashCtx, body: &mut impl CrashBody, entering: bool) {
    let rec = 0x131c + 0xa8 * st.state() as usize;
    let f = |o: usize| cfg.f(rec + o);
    let t = st.f(0x2c);
    st.set_vec3(0x48, cfg.ramp3(rec, t));
    let on_ground = cfg.f(0x574) > ctx.f68;
    if entering {
        st.set_f(0x7c, 0.0);
        body.set_linear_velocity(scaled(body.linear_velocity(), f(0x30)));
        body.set_angular_velocity(scaled(body.angular_velocity(), f(0x34)));
        let side = sign1(ctx.event.unwrap_or_default().side_x);
        st.set_f(0x60, side);
        let negs = -0.0 - side;
        let rows = body.rotation_columns();
        let lat = [negs * rows[0][0], rows[0][1] * negs, rows[0][2] * negs, rows[0][3] * negs];
        let up = ctx.frame[1];
        let w = body.angular_velocity();
        let (axis, yaw) = if on_ground { ([up[0], up[1], up[2], 0.0], ((up[2] * w[2]) + (up[1] * w[1])) + (up[0] * w[0])) } else { (rows[1], w[1]) };
        yaw_impulse(body, axis, yaw, side, f(0x6c));
        st.set_f(0x6c, st.f(0x6c) * st.f(0x60));
        st.set_b(0x85, 1);
        let d = ((up[2] * lat[2]) + (up[1] * lat[1])) + (up[0] * lat[0]);
        let p = [lat[0] - (d * up[0]), lat[1] - (up[1] * d), lat[2] - (up[2] * d), lat[3] - (0.0 * d)];
        let mag = (f(0x74) * MPS_PER_MPH) * body.mass();
        body.linear_impulse([p[0] * mag, p[1] * mag, p[2] * mag, p[3] * mag]);
        st.set_f(0x68, f(0x68));
        let flip = st.f(0x68) * if cfg.b(rec + 0xa4) { 1.0 } else { -1.0 };
        st.set_f(0x68, flip);
        let k = (flip * (1.0 / body.inverse_inertia_diagonal()[0])) * TWO_PI;
        let rows = body.rotation_columns();
        let axis = if on_ground { [ctx.frame[0][0], ctx.frame[0][1], ctx.frame[0][2], 0.0] } else { rows[0] };
        body.angular_impulse([axis[0] * k, axis[1] * k, axis[2] * k, axis[3] * k]);
        st.set_b(0x84, 1);
        return;
    }
    let v = body.linear_velocity();
    let rows = body.rotation_columns();
    let fwd = [rows[2][0], rows[2][1], rows[2][2]];
    let speed = (((v[2] * v[2]) + (v[1] * v[1])) + (v[0] * v[0])).sqrt();
    let inv = 1.0 / if speed > 0.0 { speed } else { 1.0 };
    let u = [inv * v[0], v[1] * inv, v[2] * inv];
    let b = [st.f(0xb0), st.f(0xb4), st.f(0xb8)];
    let b_len = (((b[2] * b[2]) + (b[1] * b[1])) + (b[0] * b[0])).sqrt();
    let bn = if b_len != 0.0 {
        let k = 1.0 / b_len;
        [k * b[0], b[1] * k, b[2] * k]
    } else {
        b
    };
    let d_look = dot_zyx(bn, fwd);
    let d_course = dot_zyx(bn, u);
    if ((f(0x9c) * DEG_TO_RAD) as f64).cos() as f32 > d_look {
        st.set_b(0x85, 0);
    }
    for i in 0..3 {
        let val = st.f(0x68 + 4 * i);
        let spin = Spin { axis: i, sign: sign1(val), revs: val.abs(), threshold: f(0x78 + 12 * i), elapsed: st.f(0x2c), hold: f(0x7c + 12 * i), decay: f(0x80 + 12 * i), ground: false };
        maintain_spin(st, ctx, body, &spin);
    }
    // the fourth lane of the 0.9 scaling below is a stale stack word: the last spin block's threshold, or the damped lane when the damping ran
    let mut stale = f(0x90);
    if st.b(0x85) == 0 {
        let x = (f(0xa0) * ctx.dt) * 60.0;
        let m = 1.0 - x;
        let w = scaled(body.angular_velocity(), m);
        stale = w[3];
        body.set_angular_velocity(w);
    }
    let b3 = st.f(0xbc);
    let b_len = (((b[2] * b[2]) + (b[1] * b[1])) + (b[0] * b[0])).sqrt();
    let k = if b_len > 0.0 { 1.0 / b_len } else { 1.0 };
    let course = [b[0] * k, b[1] * k, b[2] * k, b3 * k];
    let target_mps = cfg.ramp(rec + 0x38).eval(t) * MPS_PER_MPH;
    let target = if 0.0 > target_mps { 0.0 } else if target_mps > b_len { b_len } else { target_mps };
    let v = body.linear_velocity();
    let along = ((v[2] * course[2]) + (v[1] * course[1])) + (v[0] * course[0]);
    if target - along > 0.0 {
        let accel = (MPS_PER_MPH * f(0x48)) * ctx.dt;
        let mag = body.mass() * accel;
        body.linear_impulse([course[0] * mag, course[1] * mag, course[2] * mag, course[3] * mag]);
    }
    let near_course = d_course > ((f(0x4c) * DEG_TO_RAD) as f64).cos() as f32;
    let looks_away = (((f(0x50) * DEG_TO_RAD) as f64).cos() as f32) > d_look;
    if st.f(0x7c) == 0.0 && near_course && looks_away {
        let slide = ((u[1] * fwd[1]) + (fwd[2] * u[2])) + (u[0] * fwd[0]);
        if (((f(0x54) * DEG_TO_RAD) as f64).cos() as f32) > slide.abs() {
            let w = body.angular_velocity();
            body.set_angular_velocity([w[0] * 0.9, w[1] * 0.9, w[2] * 0.9, stale * 0.9]);
            let cross = (st.f(0xb8) * fwd[0]) - (st.f(0xb0) * fwd[2]);
            let revs = f(0x70) * sign1(cross);
            st.set_f(0x70, revs);
            let k = (revs * (1.0 / body.inverse_inertia_diagonal()[2])) * TWO_PI;
            body.angular_impulse([fwd[0] * k, fwd[1] * k, fwd[2] * k, 0.0 * k]);
            st.set_b(0x86, 1);
            st.set_f(0x7c, ctx.dt + st.f(0x7c));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::crash_machine::tests::{base_config, body_of, ctx_full, with_deltas};
    use crate::golden::{parse, Row};
    use std::collections::HashMap;

    fn load_state(m: &HashMap<String, u32>) -> CrashState {
        let mut st = CrashState::default();
        for (k, x) in Row::iv::<76>(m, "istate_in").iter().enumerate() {
            st.set_u32(4 * k, *x);
        }
        st
    }

    /// Replays a golden file of one handler; returns `(phase in, phase out)` counts.
    fn replay(file: &str, key: impl Fn(&CrashState) -> u32, run: impl Fn(&mut CrashState, &CrashConfig, &CrashCtx, &mut crate::crash_machine::tests::TestBody, bool)) -> HashMap<(u32, u32), u32> {
        let rows = parse(file);
        let base = base_config();
        let mut seen: HashMap<(u32, u32), u32> = HashMap::new();
        for (i, r) in rows.iter().enumerate() {
            let (m, w) = (&r.inp, &r.out);
            let cfg = with_deltas(base.clone(), m);
            let ctx = ctx_full(m);
            let mut body = body_of(m);
            let mut st = load_state(m);
            let before = key(&st);
            run(&mut st, &cfg, &ctx, &mut body, Row::i(m, "ientering") != 0);
            let exp = Row::iv::<76>(w, "ost");
            for k in 0..76 {
                assert_eq!(st.u32(4 * k), exp[k], "row {i} state word {:#x} (state {} phase {before})", 4 * k, st.state());
            }
            assert_eq!(body.b.velocity.map(f32::to_bits), Row::fv::<4>(w, "ovel").map(f32::to_bits), "row {i} velocity");
            assert_eq!(body.b.angular.map(f32::to_bits), Row::fv::<4>(w, "oang").map(f32::to_bits), "row {i} angular (state {} phase {before})", st.state());
            *seen.entry((before, key(&st))).or_default() += 1;
        }
        seen
    }

    #[test]
    fn roll_replays_the_original() {
        let seen = replay(include_str!("../../../specs/data/vehicle-golden-crashroll.tsv"), |st| u32::from(st.b(0x81)) | u32::from(st.b(0x83)) << 1 | u32::from(st.b(0x78)) << 2 | u32::from(st.b(0x84)) << 3 | u32::from(st.b(0x86)) << 4, |st, cfg, ctx, body, entering| roll(st, cfg, ctx, body, entering));
        let bit = |b: u32, n: u32| seen.iter().filter(|((x, y), _)| (x >> b) & 1 == 0 && (y >> b) & 1 == 1 && n == 0).map(|(_, c)| *c).sum::<u32>();
        // flip started, roll started, damping finished: each must happen in several rows
        assert!(bit(0, 0) > 20 && bit(1, 0) > 20 && bit(2, 0) > 5, "coverage {seen:?}");
    }

    #[test]
    fn corner_roll_replays_the_original() {
        let seen = replay(include_str!("../../../specs/data/vehicle-golden-crashcorner2.tsv"), |st| u32::from(st.b(0x85)) | u32::from(st.b(0x86)) << 1, |st, cfg, ctx, body, entering| corner_roll(st, cfg, ctx, body, entering));
        let n = |f: &dyn Fn(u32, u32) -> bool| seen.iter().filter(|((x, y), _)| f(*x, *y)).map(|(_, c)| *c).sum::<u32>();
        // yaw flag set by the entry, cleared by the course test or the spin, roll started once
        assert!(n(&|x, y| x & 1 == 0 && y & 1 == 1) > 10 && n(&|x, y| x & 1 == 1 && y & 1 == 0) > 20 && n(&|x, y| x & 2 == 0 && y & 2 == 2) >= 5, "coverage {seen:?}");
    }

    #[test]
    fn yaw_then_roll_replays_the_original() {
        let seen = replay(include_str!("../../../specs/data/vehicle-golden-crashyawroll.tsv"), |st| st.u32(0x10), |st, cfg, ctx, body, _| yaw_then_roll(st, cfg, ctx, body));
        for k in [(0, 1), (0, 3), (1, 1), (1, 2), (1, 3), (2, 2), (3, 3)] {
            assert!(seen.get(&k).copied().unwrap_or(0) >= 3, "coverage {seen:?}");
        }
    }
}
