//! Queries: closest-hit ray casts (`hkpSimpleWorldRayCaster`, used for the wheel rays: from the anchor along its direction,
//! length 50, docs/review/05 section 11 group 9) and AABB phantoms with overlap listeners (`hkpAabbPhantom`,
//! `cRejectRaycastChassisListener`).
use std::collections::BTreeSet;

use crate::body::BodyId;
use crate::gjk::{gjk, Convex, Core, Gjk};
use crate::math::{Aabb, Tf, V3};
use crate::shape::{cylinder_core, Shape};
use crate::world::World;

#[derive(Clone, Copy, Debug)]
pub struct RayHit {
    pub body: BodyId,
    /// Fraction of `from -> to`.
    pub fraction: f32,
    pub normal: V3,
    pub position: V3,
    /// Sub-shape key (mesh triangle or compound child).
    pub key: u32,
}

/// Hit of a ray in local space: `(t, outward normal, key)`.
type Hit = (f32, V3, u32);

fn ray_sphere(r: f32, from: V3, dir: V3, tmax: f32) -> Option<Hit> {
    let (a, b, c) = (dir.len2(), from.dot(dir), from.len2() - r * r);
    if c <= 0.0 || a < 1e-24 {
        return None;
    }
    let disc = b * b - a * c;
    if disc < 0.0 || b >= 0.0 {
        return None;
    }
    let t = (-b - disc.sqrt()) / a;
    (t >= 0.0 && t <= tmax).then(|| (t, (from + dir * t) / r, 0))
}

fn ray_box(h: V3, from: V3, dir: V3, tmax: f32) -> Option<Hit> {
    let (mut t0, mut t1, mut n0) = (0.0f32, tmax, V3::ZERO);
    for i in 0..3 {
        let (o, d) = (from.get(i), dir.get(i));
        if d.abs() < 1e-20 {
            if o.abs() > h.get(i) {
                return None;
            }
            continue;
        }
        let inv = 1.0 / d;
        let (mut a, mut b) = ((-h.get(i) - o) * inv, (h.get(i) - o) * inv);
        let mut sign = -1.0;
        if a > b {
            core::mem::swap(&mut a, &mut b);
            sign = 1.0;
        }
        if a > t0 {
            t0 = a;
            n0 = V3::ZERO;
            n0.set(i, sign);
        }
        t1 = t1.min(b);
        if t0 > t1 {
            return None;
        }
    }
    (n0 != V3::ZERO).then_some((t0, n0, 0))
}

/// Ray against any convex by conservative advancement on the distance from the ray point to the shape.
fn ray_convex(c: &Convex, from: V3, dir: V3, tmax: f32) -> Option<Hit> {
    let len = dir.len();
    if len < 1e-12 {
        return None;
    }
    let mut t = 0.0f32;
    for _ in 0..64 {
        let p = Convex { core: Core::Point, radius: 0.0, tf: Tf::at(from + dir * t) };
        let Gjk::Separated { dist, normal, .. } = gjk(&p, c) else { return None };
        let d = dist - c.radius;
        if d <= 1e-4 {
            return (t > 0.0 || d > -1e-4).then_some((t, -normal, 0)).filter(|_| dir.dot(normal) > 0.0);
        }
        t += d * 0.98 / len;
        if t > tmax {
            return None;
        }
    }
    None
}

fn ray_tri(v: [V3; 3], from: V3, dir: V3, tmax: f32) -> Option<(f32, V3)> {
    let (e1, e2) = (v[1] - v[0], v[2] - v[0]);
    let p = dir.cross(e2);
    let det = e1.dot(p);
    if det.abs() < 1e-12 {
        return None;
    }
    let inv = 1.0 / det;
    let s = from - v[0];
    let u = s.dot(p) * inv;
    if !(0.0..=1.0).contains(&u) {
        return None;
    }
    let q = s.cross(e1);
    let w = dir.dot(q) * inv;
    if w < 0.0 || u + w > 1.0 {
        return None;
    }
    let t = e2.dot(q) * inv;
    if t < 0.0 || t > tmax {
        return None;
    }
    let n = e1.cross(e2).normalized();
    Some((t, if n.dot(dir) > 0.0 { -n } else { n }))
}

pub(crate) fn ray_shape(shape: &Shape, from: V3, dir: V3, tmax: f32) -> Option<Hit> {
    match shape {
        Shape::Sphere { radius } => ray_sphere(*radius, from, dir, tmax),
        Shape::Box { half } => ray_box(*half, from, dir, tmax),
        Shape::Capsule { a, b, radius } => ray_convex(&Convex { core: Core::Segment(*a, *b), radius: *radius, tf: Tf::IDENTITY }, from, dir, tmax),
        Shape::Cylinder { half_height, radius } => {
            let (h, r, round) = cylinder_core(*half_height, *radius);
            ray_convex(&Convex { core: Core::Cylinder { half_height: h, radius: r }, radius: round, tf: Tf::IDENTITY }, from, dir, tmax)
        }
        Shape::Hull(p) => ray_convex(&Convex { core: Core::Poly(p), radius: 0.0, tf: Tf::IDENTITY }, from, dir, tmax),
        Shape::Mesh(m) => {
            let mut ids = Vec::new();
            m.bvh.query_ray(from, dir, tmax, &mut ids);
            let mut best: Option<Hit> = None;
            for t in ids {
                if let Some((s, n)) = ray_tri(m.tri(t), from, dir, tmax)
                    && best.is_none_or(|b| s < b.0) {
                        best = Some((s, n, t));
                    }
            }
            best
        }
        Shape::Compound(cs) => {
            let mut best: Option<Hit> = None;
            for (i, c) in cs.iter().enumerate() {
                let inv = c.tf.inverse();
                let (f, d) = (inv.apply(from), inv.rot.rotate(dir));
                if let Some((t, n, _)) = ray_shape(&c.shape, f, d, tmax)
                    && best.is_none_or(|b| t < b.0) {
                        best = Some((t, c.tf.rot.rotate(n), i as u32));
                    }
            }
            best
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct PhantomId(pub u32);

/// `hkpPhantomOverlapListener`: asked once when a body starts overlapping a phantom.
pub trait PhantomListener: Send {
    /// Set `*accept = false` to ignore the body (it is then neither reported nor asked again until it leaves).
    fn collidable_added(&mut self, _body: BodyId, _accept: &mut bool) {}
    fn collidable_removed(&mut self, _body: BodyId) {}
}

/// `cRejectRaycastChassisListener`: rejects the one collidable it was given (the chassis owning the wheel rays). [inf]
pub struct RejectBody(pub BodyId);

impl PhantomListener for RejectBody {
    fn collidable_added(&mut self, body: BodyId, accept: &mut bool) {
        if body == self.0 {
            *accept = false;
        }
    }
}

struct Phantom {
    aabb: Aabb,
    info: u32,
    overlaps: BTreeSet<u32>,
    rejected: BTreeSet<u32>,
    listener: Option<Box<dyn PhantomListener>>,
}

#[derive(Default)]
pub struct Phantoms {
    items: Vec<Option<Phantom>>,
}

impl World {
    /// Closest hit of the segment `from -> to` against bodies the filter lets `filter_info` see. `reject` is skipped.
    pub fn cast_ray(&self, from: V3, to: V3, filter_info: u32, reject: Option<BodyId>) -> Option<RayHit> {
        self.cast_ray_among(self.body_ids(), from, to, filter_info, reject)
    }

    /// As `cast_ray`, restricted to `bodies` (e.g. the overlaps of a phantom, which already excludes the rejected chassis).
    pub fn cast_ray_among(&self, bodies: impl IntoIterator<Item = BodyId>, from: V3, to: V3, filter_info: u32, reject: Option<BodyId>) -> Option<RayHit> {
        let dir = to - from;
        let mut best: Option<RayHit> = None;
        for id in bodies {
            if Some(id) == reject || !self.is_alive(id) {
                continue;
            }
            let b = self.body(id);
            if !self.filter.is_collision_enabled(filter_info, b.filter_info) {
                continue;
            }
            let bb = b.aabb();
            if bb.ray(from, dir, 1.0).is_none() {
                continue;
            }
            let inv = b.tf.inverse();
            let Some((t, n, key)) = ray_shape(&b.shape, inv.apply(from), inv.rot.rotate(dir), 1.0) else { continue };
            if !self.filter.is_collision_enabled_keyed(filter_info, &Shape::Sphere { radius: 0.0 }, 0, b.filter_info, &b.shape, key) {
                continue;
            }
            if best.is_none_or(|h| t < h.fraction) {
                best = Some(RayHit { body: id, fraction: t, normal: b.tf.rot.rotate(n), position: from + dir * t, key });
            }
        }
        best
    }

    pub fn add_phantom(&mut self, aabb: Aabb, filter_info: u32, listener: Option<Box<dyn PhantomListener>>) -> PhantomId {
        self.phantoms.items.push(Some(Phantom { aabb, info: filter_info, overlaps: BTreeSet::new(), rejected: BTreeSet::new(), listener }));
        PhantomId(self.phantoms.items.len() as u32 - 1)
    }

    pub fn set_phantom_aabb(&mut self, id: PhantomId, aabb: Aabb) {
        if let Some(p) = self.phantoms.items[id.0 as usize].as_mut() {
            p.aabb = aabb;
        }
    }

    pub fn phantom_overlaps(&self, id: PhantomId) -> Vec<BodyId> {
        self.phantoms.items[id.0 as usize].as_ref().map_or(Vec::new(), |p| p.overlaps.iter().map(|&i| BodyId(i)).collect())
    }

    /// Recomputes overlaps (also callable between steps, e.g. after moving a phantom) and fires listener events.
    pub fn update_phantoms(&mut self) {
        for pi in 0..self.phantoms.items.len() {
            let Some(p) = self.phantoms.items[pi].as_ref() else { continue };
            let now: BTreeSet<u32> = self
                .body_ids()
                .filter(|&id| self.filter.is_collision_enabled(p.info, self.body(id).filter_info) && self.body(id).aabb().overlaps(&p.aabb))
                .map(|id| id.0)
                .collect();
            let p = self.phantoms.items[pi].as_mut().unwrap();
            let left: Vec<u32> = p.overlaps.iter().chain(p.rejected.iter()).filter(|i| !now.contains(i)).copied().collect();
            for i in left {
                if p.overlaps.remove(&i)
                    && let Some(l) = p.listener.as_mut() {
                        l.collidable_removed(BodyId(i));
                    }
                p.rejected.remove(&i);
            }
            for i in now {
                if p.overlaps.contains(&i) || p.rejected.contains(&i) {
                    continue;
                }
                let mut accept = true;
                if let Some(l) = p.listener.as_mut() {
                    l.collidable_added(BodyId(i), &mut accept);
                }
                if accept { p.overlaps.insert(i) } else { p.rejected.insert(i) };
            }
        }
    }
}
