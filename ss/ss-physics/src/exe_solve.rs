//! The optional contact path of `World::step` (`WorldConfig::exe_solver`, off by default; docs/25 section 17): the contacts of the bodies that touch something go through the
//! exe's chain instead of the crate's rows: accumulators (`island::accumulate`, `0x6568f0`), contact Jacobians (`jacobian::build`, `0x6dbee0`), the solver (`hksolve::solve`, `0x6bf460`),
//! the integration (`island::integrate_one`, `0x656de0`). Every number the chain reads and the exe does not let the crate read from its own state is in [`ExeParams`], tagged **[?]**.

use std::collections::BTreeMap;

use crate::body::MotionType;
use crate::hksolve::solve;
use crate::island::{accumulate, integrate_one, Acc, Motion, SolverInfo, RESET_VEC};
use crate::jacobian::{build, Constraint, Context};
use crate::math::{v3, Quat, V3};
use crate::motion_step::{quat_to_matrix, StepInfo};
use crate::tables::FRICTION_DECODE;
use crate::world::World;

/// The inputs of the chain that the exe takes from state this crate does not reproduce. Defaults are the values the arithmetic of `0x6dbee0` suggests **[inf]**.
#[derive(Clone, Debug)]
pub struct ExeParams {
    /// Context word `+0x20`: numerator of every effective mass (`x20 / d`).
    pub mass_numerator: f32,
    /// Context word `+0x1c`: scale of the right-hand side of a normal row; `None` is `tau / dt`.
    pub rhs_scale: Option<f32>,
    /// Context word `+0x0c`: penetration depth beyond which the recovery velocity is capped; `None` is `penetration_recovery_max_speed / rhs_scale`.
    pub recovery_depth: Option<f32>,
    /// Context word `+0x18`: the friction impulse limit is `mu n x18` per sweep (`mu` the table coefficient, `n` the point count), so `x18` is a normal impulse per point and sweep; `None` is the
    /// weight of the lighter dynamic body over one sub-step, shared by the points. Context word `+0x24`: carry-over factor of the stored friction impulses.
    pub friction_scale: Option<f32>,
    pub impulse_carry: f32,
    /// Class record of the solver info (`si + 0x64 + 28 class`): measure weights, scale and clear threshold; the neutral choice keeps every velocity.
    pub class_record: [f32; 4],
}

impl Default for ExeParams {
    fn default() -> Self {
        ExeParams { mass_numerator: 1.0, rhs_scale: None, recovery_depth: None, friction_scale: None, impulse_carry: 1.0, class_record: [0.0, 0.0, 1.0, -1.0] }
    }
}

/// State the exe keeps inside the constraint between steps: the tangent axis, the flags word, the friction impulses and the per-point word at `+0x10` of the property record.
#[derive(Clone, Debug, Default)]
pub(crate) struct ExeState {
    pub axis: u16,
    pub mean: f32,
    pub imp: [f32; 2],
    pub p: BTreeMap<u32, f32>,
}

fn put4(m: &mut Motion, off: usize, v: [f32; 4]) {
    for k in 0..4 {
        m.set(off + 4 * k, v[k]);
    }
}

fn motion_image(pos: V3, rot: Quat, lin: V3, ang: V3, inv_i: V3, inv_m: f32, damp: (f32, f32), keyframed: bool) -> Motion {
    let mut m = Motion::filled(0);
    m.set_byte(8, if keyframed { 6 } else { 4 });
    let q = [rot.x, rot.y, rot.z, rot.w];
    for (i, row) in quat_to_matrix(q).iter().enumerate() {
        put4(&mut m, 0x10 + 0x10 * i, *row);
    }
    let p = [pos.x, pos.y, pos.z, 0.0];
    put4(&mut m, 0x40, p);
    put4(&mut m, 0x50, p);
    put4(&mut m, 0x60, p);
    put4(&mut m, 0x80, q);
    m.set(0xb4, damp.0);
    m.set(0xb8, damp.1);
    put4(&mut m, 0xc0, [inv_i.x, inv_i.y, inv_i.z, inv_m]);
    put4(&mut m, 0xd0, [lin.x, lin.y, lin.z, 0.0]);
    put4(&mut m, 0xe0, [ang.x, ang.y, ang.z, 0.0]);
    m.set_byte(0xbc, 127);
    m.set_byte(0xbd, 127);
    m
}

impl World {
    /// Runs the chain for every body that is part of a live manifold; returns the bodies it moved.
    pub(crate) fn exe_contacts(&mut self, dt: f32) -> Vec<bool> {
        let n = self.bodies.len();
        let mut done = vec![false; n];
        let live = |b: &crate::body::Body| b.is_dynamic() && b.active || b.motion == MotionType::Keyframed;
        let keys: Vec<(u32, u32)> = self
            .manifolds
            .iter()
            .filter(|(k, m)| {
                let (a, b) = (&self.bodies[k.0 as usize], &self.bodies[k.1 as usize]);
                (live(a) || live(b)) && !(a.is_dynamic() && !a.active) && !(b.is_dynamic() && !b.active) && m.points.iter().any(|p| !p.rejected)
            })
            .map(|(k, _)| *k)
            .collect();
        if keys.is_empty() {
            return done;
        }
        let params = self.cfg.exe_params.clone();
        let mut slot = vec![0usize; n];
        let mut order: Vec<usize> = Vec::new();
        for k in &keys {
            for &i in &[k.0 as usize, k.1 as usize] {
                if self.bodies[i].motion != MotionType::Fixed && slot[i] == 0 {
                    order.push(i);
                    slot[i] = order.len();
                }
            }
        }
        let s = StepInfo { t0: 0.0, t1: dt, dt, inv_dt: 1.0 / dt };
        let mut motions: Vec<Motion> = Vec::new();
        let mut accs: Vec<Acc> = vec![Acc::filled(0)];
        accs[0].set_byte(0, 1);
        for &i in &order {
            let b = &mut self.bodies[i];
            if b.is_dynamic() {
                let f = b.force;
                b.lin_vel += (f * b.inv_mass) * dt;
                b.ang_vel += b.inv_inertia_mul(b.torque) * dt;
            }
            b.force = V3::ZERO;
            b.torque = V3::ZERO;
            let mut m = motion_image(b.tf.pos, b.tf.rot, b.lin_vel, b.ang_vel, b.inv_inertia_local, b.inv_mass, (b.linear_damping, b.angular_damping), b.motion == MotionType::Keyframed);
            let mut a = Acc::filled(0);
            accumulate(&s, &mut m, &mut a);
            motions.push(m);
            accs.push(a);
        }
        let mut end = Acc::filled(0);
        end.set_byte(0, 3);
        accs.push(end);

        let rhs_scale = params.rhs_scale.unwrap_or(self.cfg.tau / dt);
        let mut x = Context::filled(0);
        x.set(0x0c, params.recovery_depth.unwrap_or(self.cfg.penetration_recovery_max_speed / rhs_scale));
        x.set(0x1c, rhs_scale);
        x.set(0x20, params.mass_numerator);
        x.set(0x24, params.impulse_carry);

        let mut stream: Vec<u32> = vec![0; 4];
        let mut cursor = 0usize;
        for k in &keys {
            let (ia, ib) = (k.0 as usize, k.1 as usize);
            let (ta, tb) = (self.bodies[ia].tf, self.bodies[ib].tf);
            let pts: Vec<usize> = (0..self.manifolds[k].points.len()).filter(|&i| !self.manifolds[k].points[i].rejected).take(4).collect();
            let mut c = Constraint::filled(0);
            let st = self.exe_state.entry(*k).or_default();
            c.0[4 / 4] = pts.len() as u32 | 4 << 16;
            c.0[0xa / 4 & !0] |= 0x14 << 16;
            c.0[0x10 / 4] = 4 | (st.axis as u32) << 16;
            c.set(0x14, st.mean);
            c.set(0x1c, st.imp[0]);
            c.set(0x24, st.imp[1]);
            for (j, &pi) in pts.iter().enumerate() {
                let p = &self.manifolds[k].points[pi];
                let (pos, n, dist) = crate::contact::Manifold::eval(p, &ta, &tb);
                let nn = -n;
                let o = 0x30 + 32 * j;
                for (t, v) in [pos.x, pos.y, pos.z].iter().enumerate() {
                    c.set(o + 4 * t, *v);
                }
                for (t, v) in [nn.x, nn.y, nn.z, dist].iter().enumerate() {
                    c.set(o + 0x10 + 4 * t, *v);
                }
                let pb = 0x30 + 32 * 4 + 0x14 * j;
                c.set(pb, 1.0);
                c.set(pb + 4, 0.0);
                let idx = FRICTION_DECODE.partition_point(|&t| t < p.friction).min(255);
                c.0[(pb + 0xc) / 4] = idx as u32;
                c.set(pb + 0x10, *st.p.get(&p.id).unwrap_or(&0.0));
            }
            let weight = [ia, ib].iter().filter(|&&i| self.bodies[i].is_dynamic()).map(|&i| self.bodies[i].mass()).fold(f32::MAX, f32::min);
            let per_point = if weight == f32::MAX { 0.0 } else { weight * self.cfg.gravity.len() * dt / 8.0 / pts.len() as f32 };
            x.set(0x18, params.friction_scale.unwrap_or(per_point));
            x.0[0x50 / 4] = slot[ia] as u32;
            x.0[0x54 / 4] = slot[ib] as u32;
            let (a, b) = (accs[slot[ia]].clone(), accs[slot[ib]].clone());
            stream.resize(cursor / 4 + 0x100, 0xA5A5_A5A5);
            cursor = build(&mut c, &x, &a, &b, true, 0, &mut stream, cursor);
            let st = self.exe_state.get_mut(k).unwrap();
            st.axis = (c.0[0x10 / 4] >> 16) as u16;
            st.mean = c.f(0x14);
            st.imp = [c.f(0x1c), c.f(0x24)];
            for (j, &pi) in pts.iter().enumerate() {
                let id = self.manifolds[k].points[pi].id;
                st.p.insert(id, c.f(0x30 + 32 * 4 + 0x14 * j + 0x10));
            }
        }
        stream.truncate(cursor / 4);
        stream.extend([0u32; 4]);
        let bytes: Vec<u8> = stream.iter().flat_map(|w| w.to_le_bytes()).collect();

        let mut si = SolverInfo::filled(0);
        let sub = dt / 8.0;
        let g = self.cfg.gravity;
        si.set(0x00, 1.0);
        si.set(0x04, self.cfg.tau);
        si.set(0x08, self.cfg.damping);
        for (t, v) in [g.x * sub, g.y * sub, g.z * sub, 0.0].iter().enumerate() {
            si.set(0x10 + 4 * t, *v);
        }
        for t in 0..4 {
            si.set(0x30 + 4 * t, self.cfg.tau / self.cfg.damping);
            si.set(0x40 + 4 * t, self.cfg.damping / self.cfg.tau);
        }
        si.0[0x114 / 4] = 8;
        si.0[0x118 / 4] = 1;
        si.set(0x120, 0.125);
        for class in 0..4 {
            for t in 0..4 {
                si.set(0x64 + 28 * class + 4 * t, params.class_record[t]);
            }
        }
        let mut res = vec![0.0f32; bytes.len() / 4 + 16];
        solve(&si, &mut accs, &bytes, &mut res);

        for (j, &i) in order.iter().enumerate() {
            let mut m = motions[j].clone();
            integrate_one(&si, &s, &accs[j + 1], &mut m, RESET_VEC);
            let g3 = |o: usize| v3(m.f(o), m.f(o + 4), m.f(o + 8));
            let b = &mut self.bodies[i];
            b.lin_vel = g3(0xd0);
            b.ang_vel = g3(0xe0);
            b.tf.pos = g3(0x60);
            b.tf.rot = Quat { x: m.f(0x80), y: m.f(0x84), z: m.f(0x88), w: m.f(0x8c) };
            done[i] = true;
        }
        done
    }
}
