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

/// Distance from `p` to the segment `a b`.
fn segment_distance(p: V3, a: V3, b: V3) -> f32 {
    let ab = b - a;
    let u = ((p - a).dot(ab) / ab.len2().max(1e-20)).clamp(0.0, 1.0);
    (p - (a + ab * u)).len()
}

/// `enableToiWeldRejection` (on in the exe cinfo, docs/review/05 section 8). **[inf]** the rule: a cast whose witness point on a mesh triangle is a vertex or an edge that another
/// triangle shares is dropped unless its normal lies in the cone of the face normals around that feature; outside the cone it is the ghost of an internal edge (a box sliding flush
/// along a wall meets the vertex of the next triangle with a normal turned towards the direction of travel) and the faces around the feature carry the real contact. A free edge, and a
/// feature with three or more distinct face normals, keep their impact. The tolerances are float noise, not fitted: a witness is on a feature within 1 mm, two faces are one within 2.6 degrees.
fn weld_rejected(tri: &[V3; 3], witness: V3, normal: V3, eye: V3, others: &[Convex]) -> bool {
    const ON_FEATURE: f32 = 1e-3;
    const SAME_FACE: f32 = 0.999;
    const CONE_SLACK: f32 = 0.05;
    let mut feature: Vec<V3> = tri.iter().copied().filter(|v| (witness - *v).len() < ON_FEATURE).collect();
    if feature.is_empty() {
        if let Some(k) = (0..3).find(|&k| segment_distance(witness, tri[k], tri[(k + 1) % 3]) < ON_FEATURE) {
            feature = vec![tri[k], tri[(k + 1) % 3]];
        }
    }
    if feature.is_empty() {
        return false;
    }
    let facing = |t: &[V3; 3]| {
        let f = (t[1] - t[0]).cross(t[2] - t[0]).normalized();
        if f.dot(eye - witness) < 0.0 { -f } else { f }
    };
    let mut faces = vec![facing(tri)];
    let mut shared = false;
    for o in others {
        let Core::Tri(u) = &o.core else { continue };
        if u == tri || !feature.iter().all(|v| u.contains(v)) {
            continue;
        }
        shared = true;
        let f = facing(u);
        if !faces.iter().any(|g| g.dot(f) > SAME_FACE) {
            faces.push(f);
        }
    }
    let m = -normal;
    match (shared, faces.as_slice()) {
        (false, _) => false,
        (true, [f]) => m.dot(*f) < SAME_FACE,
        (true, [f, g]) => {
            let (ff, fg, gg, mf, mg) = (f.dot(*f), f.dot(*g), g.dot(*g), m.dot(*f), m.dot(*g));
            let det = ff * gg - fg * fg;
            if det.abs() < 1e-6 {
                return mf < SAME_FACE;
            }
            let (a, b) = ((mf * gg - mg * fg) / det, (mg * ff - mf * fg) / det);
            !((m - (*f * a + *g * b)).len() < CONE_SLACK && a > -CONE_SLACK && b > -CONE_SLACK)
        }
        _ => false,
    }
}

/// First time in `(0, 1]` at which `a` moved by `disp` comes within the early-out distance of `b`, with the normal A to B and the witness point on `b`.
fn cast(a: &Convex, disp: V3, b: &Convex) -> Option<(f32, V3, V3)> {
    let len = disp.len();
    if len < 1e-9 {
        return None;
    }
    let mut t = 0.0f32;
    for _ in 0..LINEAR_CAST_MAX_ITERATIONS {
        let mut at = *a;
        at.tf.pos += disp * t;
        let Gjk::Separated { dist, normal, pb, .. } = gjk(&at, b) else { return None };
        let d = dist - a.radius - b.radius;
        if d <= LINEAR_CAST_EARLY_OUT_DISTANCE {
            return (t > 0.0 && disp.dot(normal) > 0.0).then_some((t, normal, pb));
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
                    if let Some((t, n, w)) = cast(ca, disp, cb)
                        && best.is_none_or(|b| t < b.0)
                        && !(self.cfg.toi_weld_rejection && matches!(&cb.core, Core::Tri(tri) if weld_rejected(tri, w, n, ca.tf.pos, &theirs))) {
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
                let e = if vrel > self.resting_velocity() { e } else { 0.0 };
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
