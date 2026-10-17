//! Collision shapes: the set the game builds or loads (docs/12 section 5: sphere, box, capsule, convex vertices, cylinder,
//! list/transform wrappers, mesh) with an AABB tree in place of the MOPP.
use std::sync::Arc;

use crate::bvh::Bvh;
use crate::math::{v3, Aabb, Tf, V3};
use crate::poly::Poly;

#[derive(Clone, Debug)]
pub struct Mesh {
    pub verts: Vec<V3>,
    pub tris: Vec<[u32; 3]>,
    pub bvh: Bvh,
    /// Per-triangle filter info (layer in bits 0-4, group bits 16-31), consulted by the layer-9 rule (docs/review/05 5.3).
    pub tri_filter: Option<Vec<u32>>,
}

impl Mesh {
    pub fn new(verts: Vec<V3>, tris: Vec<[u32; 3]>) -> Mesh {
        let boxes: Vec<Aabb> = tris
            .iter()
            .map(|t| {
                let (a, b, c) = (verts[t[0] as usize], verts[t[1] as usize], verts[t[2] as usize]);
                Aabb::new(a.min(b).min(c), a.max(b).max(c))
            })
            .collect();
        Mesh { bvh: Bvh::build(&boxes), verts, tris, tri_filter: None }
    }
    pub fn with_tri_filter(mut self, f: Vec<u32>) -> Mesh {
        assert_eq!(f.len(), self.tris.len());
        self.tri_filter = Some(f);
        self
    }
    pub fn tri(&self, i: u32) -> [V3; 3] {
        let t = self.tris[i as usize];
        [self.verts[t[0] as usize], self.verts[t[1] as usize], self.verts[t[2] as usize]]
    }
}

#[derive(Clone, Debug)]
pub struct Child {
    pub tf: Tf,
    pub shape: Shape,
}

#[derive(Clone, Debug)]
pub enum Shape {
    Sphere { radius: f32 },
    Capsule { a: V3, b: V3, radius: f32 },
    /// Half extents.
    Box { half: V3 },
    /// Axis Y, total length `2 * half_height`.
    Cylinder { half_height: f32, radius: f32 },
    Hull(Arc<Poly>),
    Mesh(Arc<Mesh>),
    /// `hkpListShape` / convex-transform wrappers. Sub-shape key = child index.
    Compound(Vec<Child>),
}

impl Shape {
    pub fn cuboid(x: f32, y: f32, z: f32) -> Shape {
        Shape::Box { half: v3(x, y, z) }
    }
    pub fn hull(points: &[V3]) -> Option<Shape> {
        Poly::hull(points).map(|p| Shape::Hull(Arc::new(p)))
    }
    pub fn is_mesh_like(&self) -> bool {
        matches!(self, Shape::Mesh(_))
    }

    pub fn local_aabb(&self) -> Aabb {
        match self {
            Shape::Sphere { radius } => Aabb::new(V3::splat(-radius), V3::splat(*radius)),
            Shape::Capsule { a, b, radius } => Aabb::new(a.min(*b) - V3::splat(*radius), a.max(*b) + V3::splat(*radius)),
            Shape::Box { half } => Aabb::new(-*half, *half),
            Shape::Cylinder { half_height, radius } => Aabb::new(v3(-radius, -half_height, -radius), v3(*radius, *half_height, *radius)),
            Shape::Hull(p) => p.aabb(),
            Shape::Mesh(m) => m.bvh.bounds().unwrap_or(Aabb::new(V3::ZERO, V3::ZERO)),
            Shape::Compound(c) => c.iter().map(|ch| ch.shape.local_aabb().transformed(&ch.tf)).reduce(|a, b| a.union(&b)).unwrap_or(Aabb::new(V3::ZERO, V3::ZERO)),
        }
    }

    pub fn aabb(&self, tf: &Tf) -> Aabb {
        match self {
            Shape::Sphere { radius } => Aabb::new(tf.pos - V3::splat(*radius), tf.pos + V3::splat(*radius)),
            _ => self.local_aabb().transformed(tf),
        }
    }

    /// Principal inertia (local axes) of a body of this `mass`. Closed forms for the primitives; hull, mesh and compound use
    /// the solid box of their AABB, a coarse stand-in [inf] (the exe computes inertia in the data export, not at run time).
    pub fn inertia_diag(&self, mass: f32) -> V3 {
        match self {
            Shape::Sphere { radius } => V3::splat(0.4 * mass * radius * radius),
            Shape::Box { half } => box_inertia(mass, *half),
            Shape::Cylinder { half_height, radius } => {
                let ia = mass * (3.0 * radius * radius + 4.0 * half_height * half_height) / 12.0;
                v3(ia, 0.5 * mass * radius * radius, ia)
            }
            Shape::Capsule { a, b, radius } => {
                // cylinder along (b - a) plus two hemispheres, mass split by volume, hemisphere offset by the parallel-axis term
                let h = (*b - *a).len();
                let (vc, vs) = (core::f32::consts::PI * radius * radius * h, 4.0 / 3.0 * core::f32::consts::PI * radius * radius * radius);
                let (mc, ms) = (mass * vc / (vc + vs), mass * vs / (vc + vs));
                let axial = 0.5 * mc * radius * radius + 0.4 * ms * radius * radius;
                let d = h * 0.5 + 3.0 * radius / 8.0;
                let lat = mc * (3.0 * radius * radius + h * h) / 12.0 + ms * (0.4 * radius * radius + d * d);
                // the axis is taken as the dominant local axis (capsules are authored axis-aligned)
                let ax = (*b - *a).abs();
                let k = if ax.x >= ax.y && ax.x >= ax.z { 0 } else if ax.y >= ax.z { 1 } else { 2 };
                let mut i = V3::splat(lat);
                i.set(k, axial);
                i
            }
            _ => box_inertia(mass, self.local_aabb().extent()),
        }
    }

    /// Filter info of sub-shape `key`, when the shape carries one (mesh triangles).
    pub fn sub_shape_filter(&self, key: u32) -> Option<u32> {
        match self {
            Shape::Mesh(m) => m.tri_filter.as_ref().and_then(|f| f.get(key as usize).copied()),
            _ => None,
        }
    }
}

fn box_inertia(m: f32, h: V3) -> V3 {
    let k = m / 3.0;
    v3(k * (h.y * h.y + h.z * h.z), k * (h.x * h.x + h.z * h.z), k * (h.x * h.x + h.y * h.y))
}

/// Havok's default convex radius (the four dummy bodies of docs/review/05 7.3 use 0.05). GJK runs on the shape shrunk by it, so a
/// resting contact keeps the cores apart and never enters the EPA path. [obs] value on boxes, [inf] for cylinders.
pub const CONVEX_RADIUS: f32 = 0.05;

/// Core cylinder `(half_height, radius)` and its rounding radius.
pub fn cylinder_core(half_height: f32, radius: f32) -> (f32, f32, f32) {
    let r = CONVEX_RADIUS.min(0.5 * half_height.min(radius));
    (half_height - r, radius - r, r)
}

/// Part of a box that can matter for `region` (a world box): GJK on a 2 km ground slab loses all precision, so boxes are cut to
/// the neighbourhood first. Returns the cut half extents and pose, or `None` when the box misses the region.
pub fn clip_box(half: V3, tf: &Tf, region: &Aabb) -> Option<(V3, Tf)> {
    let local = region.transformed(&tf.inverse());
    let (lo, hi) = (local.min.max(-half), local.max.min(half));
    if lo.x > hi.x || lo.y > hi.y || lo.z > hi.z {
        return None;
    }
    let c = (lo + hi) * 0.5;
    Some(((hi - lo) * 0.5, Tf { pos: tf.apply(c), rot: tf.rot }))
}
