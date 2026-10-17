//! Convex polyhedra (box, hull, triangle) with faces and edges, for SAT contact generation and ray queries.
use crate::math::{v3, Aabb, V3};

#[derive(Clone, Debug)]
pub struct Face {
    pub normal: V3,
    /// Plane `normal . x = d`.
    pub d: f32,
    /// Vertex indices, counter-clockwise seen from outside.
    pub idx: Vec<u32>,
}

#[derive(Clone, Debug)]
pub struct Poly {
    pub verts: Vec<V3>,
    pub faces: Vec<Face>,
    pub edges: Vec<[u32; 2]>,
}

/// Monotonic stand-in for atan2 (no trig on the step path): increases with the angle around the origin.
fn pseudo_angle(x: f32, y: f32) -> f32 {
    let p = x / (x.abs() + y.abs());
    if y < 0.0 { 3.0 + p } else { 1.0 - p }
}

impl Poly {
    pub fn cuboid(h: V3) -> Poly {
        let verts: Vec<V3> = (0..8).map(|i| v3(if i & 1 == 0 { -h.x } else { h.x }, if i & 2 == 0 { -h.y } else { h.y }, if i & 4 == 0 { -h.z } else { h.z })).collect();
        let quad = |n: V3, i: [u32; 4]| Face { normal: n, d: n.dot(verts[i[0] as usize]), idx: i.to_vec() };
        let faces = vec![
            quad(-V3::X, [0, 4, 6, 2]),
            quad(V3::X, [1, 3, 7, 5]),
            quad(-V3::Y, [0, 1, 5, 4]),
            quad(V3::Y, [2, 6, 7, 3]),
            quad(-V3::Z, [0, 2, 3, 1]),
            quad(V3::Z, [4, 5, 7, 6]),
        ];
        let edges = vec![[0, 1], [2, 3], [4, 5], [6, 7], [0, 2], [1, 3], [4, 6], [5, 7], [0, 4], [1, 5], [2, 6], [3, 7]];
        Poly { verts, faces, edges }
    }

    /// Two-sided triangle: faces `+n` and `-n`.
    pub fn triangle(a: V3, b: V3, c: V3) -> Poly {
        let n = (b - a).cross(c - a).normalized();
        Poly {
            verts: vec![a, b, c],
            faces: vec![Face { normal: n, d: n.dot(a), idx: vec![0, 1, 2] }, Face { normal: -n, d: -n.dot(a), idx: vec![0, 2, 1] }],
            edges: vec![[0, 1], [1, 2], [2, 0]],
        }
    }

    /// Convex hull by brute force over vertex triples (O(n^4), meant for the <= 100 vertices of a collision hull).
    /// Returns `None` when the points are coplanar or fewer than 4 distinct.
    pub fn hull(points: &[V3]) -> Option<Poly> {
        let mut verts: Vec<V3> = Vec::new();
        for &p in points {
            if !verts.iter().any(|q| (*q - p).len2() < 1e-10) {
                verts.push(p);
            }
        }
        let n = verts.len();
        if n < 4 {
            return None;
        }
        let scale = verts.iter().fold(0.0f32, |m, v| m.max(v.abs().x.max(v.abs().y).max(v.abs().z))).max(1e-3);
        let eps = 1e-4 * scale;
        let mut faces: Vec<Face> = Vec::new();
        let mut seen: Vec<Vec<u32>> = Vec::new();
        for i in 0..n {
            for j in i + 1..n {
                for k in j + 1..n {
                    let nn = (verts[j] - verts[i]).cross(verts[k] - verts[i]);
                    if nn.len2() < 1e-12 * scale * scale * scale * scale {
                        continue;
                    }
                    let nn = nn.normalized();
                    let d = nn.dot(verts[i]);
                    let (mut pos, mut neg) = (false, false);
                    let mut on: Vec<u32> = Vec::new();
                    for (m, v) in verts.iter().enumerate() {
                        let s = nn.dot(*v) - d;
                        if s > eps {
                            pos = true;
                        } else if s < -eps {
                            neg = true;
                        } else {
                            on.push(m as u32);
                        }
                    }
                    if pos && neg {
                        continue;
                    }
                    if seen.contains(&on) {
                        continue;
                    }
                    seen.push(on.clone());
                    let (nn, d) = if pos { (-nn, -d) } else { (nn, d) };
                    let c = on.iter().fold(V3::ZERO, |a, &m| a + verts[m as usize]) / on.len() as f32;
                    let u = nn.any_perp();
                    let w = nn.cross(u);
                    on.sort_by(|&a, &b| {
                        let (pa, pb) = (verts[a as usize] - c, verts[b as usize] - c);
                        pseudo_angle(pa.dot(u), pa.dot(w)).partial_cmp(&pseudo_angle(pb.dot(u), pb.dot(w))).unwrap_or(core::cmp::Ordering::Equal)
                    });
                    faces.push(Face { normal: nn, d, idx: on });
                }
            }
        }
        if faces.len() < 4 {
            return None;
        }
        let mut edges: Vec<[u32; 2]> = Vec::new();
        for f in &faces {
            for w in 0..f.idx.len() {
                let (a, b) = (f.idx[w], f.idx[(w + 1) % f.idx.len()]);
                let e = [a.min(b), a.max(b)];
                if !edges.contains(&e) {
                    edges.push(e);
                }
            }
        }
        let used: Vec<bool> = (0..n as u32).map(|m| faces.iter().any(|f| f.idx.contains(&m))).collect();
        let mut remap = vec![0u32; n];
        let mut out = Vec::new();
        for m in 0..n {
            if used[m] {
                remap[m] = out.len() as u32;
                out.push(verts[m]);
            }
        }
        for f in &mut faces {
            for i in &mut f.idx {
                *i = remap[*i as usize];
            }
        }
        for e in &mut edges {
            *e = [remap[e[0] as usize], remap[e[1] as usize]];
        }
        Some(Poly { verts: out, faces, edges })
    }

    pub fn aabb(&self) -> Aabb {
        let mut b = Aabb::new(self.verts[0], self.verts[0]);
        for v in &self.verts[1..] {
            b = Aabb::new(b.min.min(*v), b.max.max(*v));
        }
        b
    }

    pub fn support(&self, d: V3) -> V3 {
        let mut best = self.verts[0];
        let mut bd = best.dot(d);
        for v in &self.verts[1..] {
            let s = v.dot(d);
            if s > bd {
                bd = s;
                best = *v;
            }
        }
        best
    }
}
