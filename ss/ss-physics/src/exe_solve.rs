//! The optional contact path of `World::step` (`WorldConfig::exe_solver`, off by default; docs/25 section 17): the contacts of the bodies that touch something go through the
//! exe's chain instead of the crate's rows: accumulators (`island::accumulate`, `0x6568f0`), contact Jacobians (`jacobian::build`, `0x6dbee0`), the solver (`hksolve::solve`, `0x6bf460`),
//! the integration (`island::integrate_one`, `0x656de0`). Every number the chain reads and the exe does not let the crate read from its own state is in [`ExeParams`], tagged **[?]**.

use std::collections::BTreeMap;

use crate::body::MotionType;
use crate::export::export;
use crate::hksolve::solve;
use crate::new_points::{new_points, Side};
use crate::island::{accumulate, integrate_one, Acc, Motion, RESET_VEC};
use crate::solver_info::{build as build_si, context, prologue, CInfo};
use crate::jacobian::{build, Constraint, Context};
use crate::math::{v3, Quat, V3};
use crate::motion_step::{quat_to_matrix, StepInfo};
use crate::config::RESTITUTION_SCALE;
use crate::tables::FRICTION_DECODE;
use crate::world::World;

/// What the chain still takes from a choice of the crate: the other inputs are the exe's own (`solver_info`, docs/25 section 18).
#[derive(Clone, Debug)]
pub struct ExeParams {
    /// Deactivation class of every body (the byte `+0xbe` of the motion, record `si + 0x64 + 28 class`): 2 is what the motion constructor `0x645fb0` leaves; the rigid-body
    /// constructor may overwrite it **[?]**.
    pub deactivation_class: u8,
}

impl Default for ExeParams {
    fn default() -> Self {
        ExeParams { deactivation_class: crate::solver_info::DEFAULT_CLASS as u8 }
    }
}

/// State the exe keeps inside the constraint between steps: the tangent axis, the mean distance, the friction cache (`+0x18 .. +0x2c`, written by the export pass) and, per
/// contact point, the property words `+0`, `+4`, `+0x10`.
#[derive(Clone, Debug, Default)]
pub(crate) struct ExeState {
    pub axis: u16,
    pub mean: f32,
    pub fc: [f32; 6],
    pub p: BTreeMap<u32, [f32; 3]>,
    /// Last step's points (`local_a`, `local_b`, keys, id): a point the manifold re-created near one of them inherits its property words.
    pub prev: Vec<(V3, V3, u32, u32, u32)>,
}

/// The distance (squared) under which a re-created point is read as the same contact in the local frame of either body (the crate's manifold merges on body A's frame only).
const INHERIT_DIST2: f32 = 0.02 * 0.02;

const PROPS: usize = 0x30 + 32 * 4;

fn put4(m: &mut Motion, off: usize, v: [f32; 4]) {
    for k in 0..4 {
        m.set(off + 4 * k, v[k]);
    }
}

fn motion_image(pos: V3, rot: Quat, lin: V3, ang: V3, inv_i: V3, inv_m: f32, damp: (f32, f32), keyframed: bool, class: u8) -> Motion {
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
    m.set_byte(0xbe, class);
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
            let mut m = motion_image(b.tf.pos, b.tf.rot, b.lin_vel, b.ang_vel, b.inv_inertia_local, b.inv_mass, (b.linear_damping, b.angular_damping), b.motion == MotionType::Keyframed, params.deactivation_class);
            let mut a = Acc::filled(0);
            accumulate(&s, &mut m, &mut a);
            motions.push(m);
            accs.push(a);
        }
        let mut end = Acc::filled(0);
        end.set_byte(0, 3);
        accs.push(end);

        let g = self.cfg.gravity;
        let mut si = build_si(
            &CInfo { gravity: [g.x, g.y, g.z], c24: 0.0, tau: self.cfg.tau, damp: self.cfg.damping, iterations: self.cfg.iterations as i32, micro_steps: 1, ca8: f32::from_bits(0x3ca3d70a), b84: 0, ba4: [0; 3] },
            0,
        );
        prologue(&mut si, [g.x, g.y, g.z, 0.0], &s);
        let mut x = Context::filled(0);
        for (k, w) in context(&si, &s).0.iter().enumerate() {
            x.0[k] = *w;
        }

        let side = |i: usize| -> Side {
            let sl = slot[i];
            if sl == 0 {
                return Side::default();
            }
            let m = &motions[sl - 1];
            Side { vel: [m.f(0xd0), m.f(0xd4), m.f(0xd8)], ang: [m.f(0xe0), m.f(0xe4), m.f(0xe8)], inv_mass: m.f(0xcc), pos: [accs[sl].f(0x40), accs[sl].f(0x44), accs[sl].f(0x48)] }
        };
        let mut stream: Vec<u32> = vec![0; 4];
        let mut cursor = 0usize;
        let mut ids: Vec<Vec<u32>> = Vec::new();
        for (kj, k) in keys.iter().enumerate() {
            let (ia, ib) = (k.0 as usize, k.1 as usize);
            let (ta, tb) = (self.bodies[ia].tf, self.bodies[ib].tf);
            let pts: Vec<usize> = (0..self.manifolds[k].points.len()).filter(|&i| !self.manifolds[k].points[i].rejected).take(4).collect();
            let mut c = Constraint::filled(0);
            let st = self.exe_state.entry(*k).or_default();
            c.0[4 / 4] = pts.len() as u32 | 4 << 16;
            c.0[0xa / 4 & !0] |= 0x14 << 16;
            c.0[0x10 / 4] = 4 | (st.axis as u32) << 16;
            c.set(0x14, st.mean);
            for (t, v) in st.fc.iter().enumerate() {
                c.set(0x18 + 4 * t, *v);
            }
            let mut point_ids = Vec::new();
            let mut claimed = vec![false; st.prev.len()];
            let mut inherited: Vec<Option<[f32; 3]>> = Vec::new();
            for &pi in &pts {
                let p = &self.manifolds[k].points[pi];
                let mut w = st.p.get(&p.id).copied();
                if w.is_none() {
                    let hit = st.prev.iter().enumerate().position(|(i, q)| {
                        !claimed[i] && q.2 == p.key_a && q.3 == p.key_b && ((q.0 - p.local_a).len2() < INHERIT_DIST2 || (q.1 - p.local_b).len2() < INHERIT_DIST2)
                    });
                    if let Some(i) = hit {
                        claimed[i] = true;
                        w = st.p.get(&st.prev[i].4).copied();
                    }
                }
                inherited.push(w);
            }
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
                let pb = PROPS + 0x14 * j;
                let idx = FRICTION_DECODE.partition_point(|&t| t < p.friction).min(255);
                c.0[(pb + 0xc) / 4] = idx as u32;
                c.set_byte(pb + 0xd, (p.restitution * RESTITUTION_SCALE).round().clamp(0.0, 255.0) as u8);
                match inherited[j] {
                    Some(w) => {
                        c.set(pb, w[0]);
                        c.set(pb + 4, w[1]);
                        c.set(pb + 0x10, w[2]);
                    }
                    None => c.set_byte(pb + 0xf, 1),
                }
                point_ids.push(p.id);
            }
            new_points(&mut c, x.f(0), &side(ia), &side(ib), f32::MAX);
            x.0[0x50 / 4] = slot[ia] as u32;
            x.0[0x54 / 4] = slot[ib] as u32;
            let (a, b) = (accs[slot[ia]].clone(), accs[slot[ib]].clone());
            stream.resize(cursor / 4 + 0x100, 0xA5A5_A5A5);
            cursor = build(&mut c, &x, &a, &b, true, ((kj as u32) + 1) << 16, &mut stream, cursor);
            let st = self.exe_state.get_mut(k).unwrap();
            st.axis = (c.0[0x10 / 4] >> 16) as u16;
            st.mean = c.f(0x14);
            for t in 0..6 {
                st.fc[t] = c.f(0x18 + 4 * t);
            }
            st.p.clear();
            st.prev.clear();
            for (j, &id) in point_ids.iter().enumerate() {
                let pb = PROPS + 0x14 * j;
                st.p.insert(id, [c.f(pb), c.f(pb + 4), c.f(pb + 0x10)]);
                let q = &self.manifolds[k].points[pts[j]];
                st.prev.push((q.local_a, q.local_b, q.key_a, q.key_b, id));
            }
            ids.push(point_ids);
        }
        stream.truncate(cursor / 4);
        stream.extend([0u32; 4]);
        let bytes: Vec<u8> = stream.iter().flat_map(|w| w.to_le_bytes()).collect();

        let mut res = vec![0.0f32; bytes.len() / 4 + 16];
        solve(&si, &mut accs, &bytes, &mut res);
        let mut writes: Vec<(u32, f32)> = Vec::new();
        export(&si, &accs, &bytes, &res, &mut |a, v| writes.push((a, v)));
        for (addr, v) in writes {
            let (kj, off) = ((addr >> 16) as usize - 1, (addr & 0xffff) as usize);
            let st = self.exe_state.get_mut(&keys[kj]).unwrap();
            if off >= PROPS {
                let (j, f) = ((off - PROPS) / 0x14, (off - PROPS) % 0x14);
                if let Some(w) = st.p.get_mut(&ids[kj][j]) {
                    w[f / 4] = v;
                }
            } else {
                st.fc[(off - 0x18) / 4] = v;
            }
        }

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

#[cfg(test)]
mod tests {
    use crate::config::WorldConfig;
    use crate::filter::{self, CollisionFilter};
    use crate::math::{v3, Tf};
    use crate::{BodyDesc, Shape, World};

    /// At rest the stored normal impulses of the four points carry the weight of one step, `m g dt`: the carried property word `+0` of 18.3.
    #[test]
    fn resting_box_carries_its_weight_in_the_property_words() {
        let mut w = World::new(WorldConfig { exe_solver: true, ..WorldConfig::default() }, CollisionFilter::shipped());
        w.add_body(BodyDesc::fixed(Shape::cuboid(100.0, 1.0, 100.0), Tf::at(v3(0.0, -1.0, 0.0))).layer(filter::info(9, 0)));
        let car = w.add_body(BodyDesc::dynamic(Shape::cuboid(1.0, 0.5, 2.2), Tf::at(v3(0.0, 0.52, 0.0)), 1400.0).layer(filter::info(2, 0)).damping(0.05, 0.05));
        for _ in 0..60 {
            w.step();
        }
        let total: f32 = w.exe_state.values().flat_map(|s| s.p.values().map(|p| p[0])).sum();
        let weight = 1400.0 * 16.0 / 60.0;
        assert!((total - weight).abs() < 0.02 * weight, "sum of the carried impulses {total}, weight of a step {weight}");
        assert!(w.body(car).lin_vel.len() < 1e-3);
    }
}
