//! Continuous collision: linear conservative-advancement casts for bodies flagged `continuous`, with the studio's TOI policy
//! (`toi.rs`) deciding which impacts are applied. Havok's own TOI pipeline (`hkpContinuousSimulation`, solver jobs, 0xb20-byte
//! resource manager) is not reproduced; the policy constants and event shape are. Rotation is not swept.
use crate::body::BodyId;
use crate::config::*;
use crate::contact::mix_restitution;
use crate::gjk::{gjk, Convex, Core, Gjk};
use crate::math::{Aabb, Tf, V3};
use crate::shape::{clip_box, cylinder_core, Shape};
use crate::toi::{decide, ToiEvent};
use crate::world::World;

/// Convex leaves of `shape` posed at `tf` that can touch `region` (world box).
pub(crate) fn leaves<'a>(shape: &'a Shape, tf: &Tf, region: &Aabb, out: &mut Vec<Convex<'a>>) {
    match shape {
        Shape::Sphere { radius } => out.push(Convex { core: Core::Point, radius: *radius, tf: *tf }),
        Shape::Capsule { a, b, radius } => out.push(Convex { core: Core::Segment(*a, *b), radius: *radius, tf: *tf }),
        Shape::Box { half } => {
            if let Some((h, t)) = clip_box(*half, tf, region) {
                out.push(Convex { core: Core::Box(h), radius: 0.0, tf: t });
            }
        }
        Shape::Cylinder { half_height, radius } => {
            let (h, r, round) = cylinder_core(*half_height, *radius);
            out.push(Convex { core: Core::Cylinder { half_height: h, radius: r }, radius: round, tf: *tf })
        }
        Shape::Hull(p) => out.push(Convex { core: Core::Poly(p), radius: 0.0, tf: *tf }),
        Shape::Mesh(m) => {
            let mut ids = Vec::new();
            m.bvh.query(&region.transformed(&tf.inverse()), &mut ids);
            for t in ids {
                out.push(Convex { core: Core::Tri(m.tri(t)), radius: 0.0, tf: *tf });
            }
        }
        Shape::Compound(cs) => {
            for c in cs {
                leaves(&c.shape, &tf.mul(&c.tf), region, out);
            }
        }
    }
}

/// First time in `(0, 1]` at which `a` moved by `disp` comes within the early-out distance of `b`, with the normal A to B.
fn cast(a: &Convex, disp: V3, b: &Convex) -> Option<(f32, V3)> {
    let len = disp.len();
    if len < 1e-9 {
        return None;
    }
    let mut t = 0.0f32;
    for _ in 0..LINEAR_CAST_MAX_ITERATIONS {
        let mut at = *a;
        at.tf.pos += disp * t;
        let Gjk::Separated { dist, normal, .. } = gjk(&at, b) else { return None };
        let d = dist - a.radius - b.radius;
        if d <= LINEAR_CAST_EARLY_OUT_DISTANCE {
            return (t > 0.0 && disp.dot(normal) > 0.0).then_some((t, normal));
        }
        t += (d - 0.5 * LINEAR_CAST_EARLY_OUT_DISTANCE) / len;
        if t >= 1.0 {
            return None;
        }
    }
    None
}

impl World {
    /// Sweeps body `i` along `disp` against the step-start poses `snap`; earliest `(fraction, normal, other body)`.
    fn sweep(&self, i: usize, disp: V3, snap: &[Tf]) -> Option<(f32, V3, usize)> {
        let a = &self.bodies[i];
        let start = a.aabb();
        let region = start.union(&Aabb::new(start.min + disp, start.max + disp)).expanded(self.cfg.tolerance);
        let mut mine = Vec::new();
        leaves(&a.shape, &a.tf, &region, &mut mine);
        let mut best: Option<(f32, V3, usize)> = None;
        for o in self.bp.query(&region) {
            let o = o as usize;
            if o == i || !self.alive[o] {
                continue;
            }
            let ob = &self.bodies[o];
            if !self.filter.is_collision_enabled(a.filter_info, ob.filter_info) {
                continue;
            }
            let mut theirs = Vec::new();
            leaves(&ob.shape, &snap[o], &region, &mut theirs);
            for ca in &mine {
                for cb in &theirs {
                    if let Some((t, n)) = cast(ca, disp, cb)
                        && best.is_none_or(|b| t < b.0) {
                            best = Some((t, n, o));
                        }
                }
            }
        }
        best
    }

    /// Applies the TOIs of body `i` for this step: moves it to each accepted impact and resolves it. Returns the time left
    /// for the plain integration that follows.
    pub(crate) fn continuous_move(&mut self, i: usize, dt: f32, snap: &[Tf]) -> f32 {
        let mut remaining = dt;
        self.bodies[i].toi_history.clear();
        let min_extent = {
            let e = self.bodies[i].shape.local_aabb().extent();
            e.x.min(e.y).min(e.z)
        };
        for _ in 0..TOI_MAX_PER_BODY {
            let disp = self.bodies[i].lin_vel * remaining;
            if disp.len() <= self.cfg.tolerance.max(0.5 * min_extent) {
                break;
            }
            let Some((t, n, o)) = self.sweep(i, disp, snap) else { break };
            let time = (dt - remaining + t * remaining) / dt;
            let Some(grant) = decide(&self.bodies[i].toi_history, n, time, self.toi_events.len() as u32) else { break };
            self.bodies[i].toi_history.push(n, time);
            self.bodies[i].tf.pos += disp * t;
            remaining *= 1.0 - t;
            let (ia, io) = (self.bodies[i].inv_mass, self.bodies[o].inv_mass);
            let vrel = (self.bodies[i].lin_vel - self.bodies[o].lin_vel).dot(n);
            if vrel > 0.0 && ia + io > 0.0 {
                let e = mix_restitution(self.bodies[i].restitution, self.bodies[o].restitution);
                let e = if vrel > 2.0 * self.cfg.gravity.len() * dt { e } else { 0.0 };
                let j = (1.0 + e) * vrel / (ia + io);
                self.bodies[i].lin_vel -= n * (j * ia);
                if io > 0.0 {
                    self.bodies[o].lin_vel += n * (j * io);
                    self.activate(BodyId(o as u32));
                }
            }
            self.toi_events.push(ToiEvent { body_a: BodyId(i as u32), body_b: BodyId(o as u32), time, normal: n, grant });
        }
        remaining
    }
}
