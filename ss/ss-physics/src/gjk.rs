//! GJK distance and EPA penetration on convex cores plus a rounding radius (sphere = point + radius, capsule = segment +
//! radius). Havok's `hkpGskConvexConvex` (docs/12 section 3, "GSK") plays this role in the exe.
use crate::math::{v3, Tf, V3};
use crate::poly::Poly;

#[derive(Clone, Copy)]
pub enum Core<'a> {
    Point,
    Segment(V3, V3),
    Box(V3),
    Poly(&'a Poly),
    Cylinder { half_height: f32, radius: f32 },
    Tri([V3; 3]),
}

#[derive(Clone, Copy)]
pub struct Convex<'a> {
    pub core: Core<'a>,
    pub radius: f32,
    pub tf: Tf,
}

impl Convex<'_> {
    /// World-space support point of the core in world direction `d`.
    pub fn support(&self, d: V3) -> V3 {
        let l = self.tf.rot.conj().rotate(d);
        let p = match &self.core {
            Core::Point => V3::ZERO,
            Core::Segment(a, b) => {
                if a.dot(l) >= b.dot(l) { *a } else { *b }
            }
            Core::Box(h) => v3(if l.x >= 0.0 { h.x } else { -h.x }, if l.y >= 0.0 { h.y } else { -h.y }, if l.z >= 0.0 { h.z } else { -h.z }),
            Core::Poly(p) => p.support(l),
            Core::Cylinder { half_height, radius } => {
                let r2 = l.x * l.x + l.z * l.z;
                let k = if r2 > 1e-24 { radius / r2.sqrt() } else { 0.0 };
                v3(l.x * k, if l.y >= 0.0 { *half_height } else { -half_height }, l.z * k)
            }
            Core::Tri(t) => {
                let mut best = t[0];
                for v in &t[1..] {
                    if v.dot(l) > best.dot(l) {
                        best = *v;
                    }
                }
                best
            }
        };
        self.tf.apply(p)
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Contact {
    /// Unit normal from A to B.
    pub normal: V3,
    /// Signed distance between the rounded surfaces; negative = penetration.
    pub dist: f32,
    /// Witness on A's surface and on B's surface.
    pub pa: V3,
    pub pb: V3,
}

#[derive(Clone, Copy, Default)]
struct Sv {
    w: V3,
    pa: V3,
    pb: V3,
}

fn support_diff(a: &Convex, b: &Convex, d: V3) -> Sv {
    let pa = a.support(d);
    let pb = b.support(-d);
    Sv { w: pa - pb, pa, pb }
}

/// Closest point to the origin on the simplex `s` (1 to 4 vertices). Returns the point, the barycentric weights, and the
/// reduced simplex that carries it (`None` when the origin lies inside a tetrahedron).
fn closest(s: &[Sv]) -> Option<(V3, [f32; 4], Vec<Sv>)> {
    match s.len() {
        1 => Some((s[0].w, [1.0, 0.0, 0.0, 0.0], vec![s[0]])),
        2 => {
            let (a, b) = (s[0].w, s[1].w);
            let ab = b - a;
            let t = (-a.dot(ab)) / ab.len2().max(1e-30);
            if t <= 0.0 {
                Some((a, [1.0, 0.0, 0.0, 0.0], vec![s[0]]))
            } else if t >= 1.0 {
                Some((b, [1.0, 0.0, 0.0, 0.0], vec![s[1]]))
            } else {
                Some((a + ab * t, [1.0 - t, t, 0.0, 0.0], vec![s[0], s[1]]))
            }
        }
        3 => {
            let (p, w, idx) = closest_tri(s[0].w, s[1].w, s[2].w);
            let red: Vec<Sv> = idx.iter().map(|&i| s[i]).collect();
            let mut ww = [0.0; 4];
            for (k, wk) in w.iter().take(red.len()).enumerate() {
                ww[k] = *wk;
            }
            Some((p, ww, red))
        }
        _ => {
            let (a, b, c, d) = (s[0].w, s[1].w, s[2].w, s[3].w);
            let faces = [(0usize, 1usize, 2usize, d), (0, 2, 3, b), (0, 3, 1, c), (1, 3, 2, a)];
            // a flat tetrahedron has no inside: every face is a candidate
            let vol = (b - a).cross(c - a).dot(d - a).abs();
            let scale = (b - a).len() * (c - a).len() * (d - a).len();
            let flat = vol <= 1e-6 * scale.max(1e-20);
            let mut best: Option<(f32, V3, [f32; 4], Vec<Sv>)> = None;
            for (i, j, k, opp) in faces {
                let n = (s[j].w - s[i].w).cross(s[k].w - s[i].w);
                let side_o = n.dot(opp - s[i].w);
                let side_0 = n.dot(-s[i].w);
                if flat || side_o * side_0 < 0.0 || (side_0 == 0.0 && side_o != 0.0) {
                    let (p, w, idx) = closest_tri(s[i].w, s[j].w, s[k].w);
                    let tri = [i, j, k];
                    let red: Vec<Sv> = idx.iter().map(|&q| s[tri[q]]).collect();
                    let mut ww = [0.0; 4];
                    for (q, wq) in w.iter().take(red.len()).enumerate() {
                        ww[q] = *wq;
                    }
                    let d2 = p.len2();
                    if best.as_ref().is_none_or(|b| d2 < b.0) {
                        best = Some((d2, p, ww, red));
                    }
                }
            }
            best.map(|(_, p, w, r)| (p, w, r))
        }
    }
}

/// Closest point to the origin on triangle abc: point, weights over the returned vertex indices (0..3).
fn closest_tri(a: V3, b: V3, c: V3) -> (V3, [f32; 3], Vec<usize>) {
    let ab = b - a;
    let ac = c - a;
    let ap = -a;
    let d1 = ab.dot(ap);
    let d2 = ac.dot(ap);
    if d1 <= 0.0 && d2 <= 0.0 {
        return (a, [1.0, 0.0, 0.0], vec![0]);
    }
    let bp = -b;
    let d3 = ab.dot(bp);
    let d4 = ac.dot(bp);
    if d3 >= 0.0 && d4 <= d3 {
        return (b, [1.0, 0.0, 0.0], vec![1]);
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        let v = d1 / (d1 - d3);
        return (a + ab * v, [1.0 - v, v, 0.0], vec![0, 1]);
    }
    let cp = -c;
    let d5 = ab.dot(cp);
    let d6 = ac.dot(cp);
    if d6 >= 0.0 && d5 <= d6 {
        return (c, [1.0, 0.0, 0.0], vec![2]);
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        let w = d2 / (d2 - d6);
        return (a + ac * w, [1.0 - w, w, 0.0], vec![0, 2]);
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && (d4 - d3) >= 0.0 && (d5 - d6) >= 0.0 {
        let w = (d4 - d3) / ((d4 - d3) + (d5 - d6));
        return (b + (c - b) * w, [1.0 - w, w, 0.0], vec![1, 2]);
    }
    let den = 1.0 / (va + vb + vc);
    let v = vb * den;
    let w = vc * den;
    (a + ab * v + ac * w, [1.0 - v - w, v, w], vec![0, 1, 2])
}

pub enum Gjk {
    Separated { dist: f32, normal: V3, pa: V3, pb: V3 },
    /// Cores intersect; the final simplex seeds EPA.
    Overlap(Vec<Sv2>),
}

#[derive(Clone, Copy)]
pub struct Sv2(Sv);

const GJK_ITER: usize = 48;

/// Distance between the cores of `a` and `b` (radii ignored).
pub fn gjk(a: &Convex, b: &Convex) -> Gjk {
    let mut d = b.tf.pos - a.tf.pos;
    if d.len2() < 1e-12 {
        d = V3::X;
    }
    let mut s: Vec<Sv> = vec![support_diff(a, b, d)];
    let mut cl = s[0].w;
    let mut wts = [1.0, 0.0, 0.0, 0.0];
    for _ in 0..GJK_ITER {
        if cl.len2() < 1e-14 {
            return Gjk::Overlap(s.into_iter().map(Sv2).collect());
        }
        let dir = -cl;
        let w = support_diff(a, b, dir);
        // progress test: the new support must pass the current closest point along dir
        if w.w.dot(dir) - cl.dot(dir) <= 1e-6 * cl.len2().max(1e-12) || s.iter().any(|v| (v.w - w.w).len2() < 1e-14) {
            break;
        }
        s.push(w);
        match closest(&s) {
            Some((p, ww, red)) => {
                cl = p;
                wts = ww;
                s = red;
            }
            None => return Gjk::Overlap(s.into_iter().map(Sv2).collect()),
        }
    }
    if cl.len2() < 1e-14 {
        return Gjk::Overlap(s.into_iter().map(Sv2).collect());
    }
    let (mut pa, mut pb) = (V3::ZERO, V3::ZERO);
    for (k, v) in s.iter().enumerate() {
        pa += v.pa * wts[k];
        pb += v.pb * wts[k];
    }
    let dist = cl.len();
    Gjk::Separated { dist, normal: -cl / dist, pa, pb }
}

struct Face {
    i: [usize; 3],
    n: V3,
    d: f32,
}

fn make_face(v: &[Sv], i: usize, j: usize, k: usize) -> Option<Face> {
    let n = (v[j].w - v[i].w).cross(v[k].w - v[i].w);
    let l2 = n.len2();
    if l2 < 1e-24 {
        return None;
    }
    let mut n = n / l2.sqrt();
    let mut d = n.dot(v[i].w);
    let mut idx = [i, j, k];
    if d < 0.0 {
        n = -n;
        d = -d;
        idx = [i, k, j];
    }
    Some(Face { i: idx, n, d })
}

/// A healthy polytope holds a few hundred faces after 64 iterations; an unclosed horizon on a degenerate hull multiplies them each pass.
const EPA_MAX_FACES: usize = 1024;

/// Penetration of overlapping cores from the GJK simplex. Returns the contact with `dist` = -depth (radii not added).
fn epa(a: &Convex, b: &Convex, seed: Vec<Sv2>) -> Option<Contact> {
    let mut v: Vec<Sv> = seed.into_iter().map(|s| s.0).collect();
    let dirs = [V3::X, -V3::X, V3::Y, -V3::Y, V3::Z, -V3::Z, v3(1.0, 1.0, 1.0), v3(-1.0, 1.0, -1.0)];
    let mut di = 0;
    while v.len() < 4 && di < dirs.len() {
        let w = support_diff(a, b, dirs[di]);
        di += 1;
        if !v.iter().any(|q| (q.w - w.w).len2() < 1e-10) {
            let mut t = v.clone();
            t.push(w);
            let ok = match t.len() {
                3 => (t[1].w - t[0].w).cross(t[2].w - t[0].w).len2() > 1e-12,
                4 => (t[1].w - t[0].w).cross(t[2].w - t[0].w).dot(t[3].w - t[0].w).abs() > 1e-9,
                _ => true,
            };
            if ok {
                v = t;
            }
        }
    }
    if v.len() < 4 {
        return None;
    }
    let mut faces: Vec<Face> = Vec::new();
    for (i, j, k) in [(0, 1, 2), (0, 3, 1), (0, 2, 3), (1, 3, 2)] {
        faces.push(make_face(&v, i, j, k)?);
    }
    // orient faces outward: centroid must be behind each face
    let c = (v[0].w + v[1].w + v[2].w + v[3].w) * 0.25;
    for f in &mut faces {
        if f.n.dot(c) - f.d > 0.0 {
            f.n = -f.n;
            f.d = -f.d;
            f.i.swap(1, 2);
        }
    }
    for _ in 0..64 {
        let (bi, _) = faces.iter().enumerate().fold((0, f32::MAX), |m, (i, f)| if f.d < m.1 { (i, f.d) } else { m });
        let (fn_, fd) = (faces[bi].n, faces[bi].d);
        let w = support_diff(a, b, fn_);
        if w.w.dot(fn_) - fd < 1e-5 || faces.len() > EPA_MAX_FACES {
            return Some(face_contact(&v, &faces[bi]));
        }
        let wi = v.len();
        v.push(w);
        let mut edges: Vec<(usize, usize)> = Vec::new();
        let mut keep: Vec<Face> = Vec::new();
        for f in faces.drain(..) {
            if f.n.dot(w.w - v[f.i[0]].w) > 1e-9 {
                for e in 0..3 {
                    let (p, q) = (f.i[e], f.i[(e + 1) % 3]);
                    if let Some(pos) = edges.iter().position(|&(x, y)| x == q && y == p) {
                        edges.swap_remove(pos);
                    } else {
                        edges.push((p, q));
                    }
                }
            } else {
                keep.push(f);
            }
        }
        faces = keep;
        for (p, q) in edges {
            if let Some(mut f) = make_face(&v, p, q, wi) {
                if f.n.dot(c) - f.d > 0.0 {
                    f.n = -f.n;
                    f.d = -f.d;
                    f.i.swap(1, 2);
                }
                faces.push(f);
            }
        }
        if faces.is_empty() {
            return None;
        }
    }
    let (bi, _) = faces.iter().enumerate().fold((0, f32::MAX), |m, (i, f)| if f.d < m.1 { (i, f.d) } else { m });
    Some(face_contact(&v, &faces[bi]))
}

fn face_contact(v: &[Sv], f: &Face) -> Contact {
    let (a, b, c) = (v[f.i[0]], v[f.i[1]], v[f.i[2]]);
    let p = f.n * f.d;
    let (e0, e1, e2) = (b.w - a.w, c.w - a.w, p - a.w);
    let (d00, d01, d11, d20, d21) = (e0.dot(e0), e0.dot(e1), e1.dot(e1), e2.dot(e0), e2.dot(e1));
    let den = d00 * d11 - d01 * d01;
    let (u, w) = if den.abs() > 1e-20 { ((d11 * d20 - d01 * d21) / den, (d00 * d21 - d01 * d20) / den) } else { (0.0, 0.0) };
    let t = 1.0 - u - w;
    Contact { normal: f.n, dist: -f.d, pa: a.pa * t + b.pa * u + c.pa * w, pb: a.pb * t + b.pb * u + c.pb * w }
}

/// Rounded-convex contact: distance (or penetration) between `a` and `b` including their radii.
pub fn convex_contact(a: &Convex, b: &Convex) -> Option<Contact> {
    match gjk(a, b) {
        Gjk::Separated { dist, normal, pa, pb } => Some(Contact { normal, dist: dist - a.radius - b.radius, pa: pa + normal * a.radius, pb: pb - normal * b.radius }),
        Gjk::Overlap(s) => {
            let c = epa(a, b, s)?;
            Some(Contact { normal: c.normal, dist: c.dist - a.radius - b.radius, pa: c.pa + c.normal * a.radius, pb: c.pb - c.normal * b.radius })
        }
    }
}
