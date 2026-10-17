//! Narrow phase: contact points between two posed shapes. Convex pairs of polyhedra use SAT with face clipping (up to 4
//! points per call); every other convex pair uses GJK/EPA (one point per call, the contact manager accumulates a manifold
//! over frames like `hkpGskManifold`); meshes query the BVH and test each triangle.
use crate::gjk::{convex_contact, Convex, Core};
use crate::math::{Tf, V3};
use crate::poly::Poly;
use crate::shape::Shape;

#[derive(Clone, Copy, Debug)]
pub struct ContactPoint {
    pub pos: V3,
    /// Unit normal from A to B.
    pub normal: V3,
    /// Signed separation along the normal; negative = penetration.
    pub dist: f32,
    pub key_a: u32,
    pub key_b: u32,
}

/// Contacts of `a` against `b` with separation below `tol`. Returns `true` when the list is a complete manifold for the
/// pair (the caller may drop older points), `false` when it holds a single fresh point to accumulate.
pub fn collide(a: &Shape, ta: &Tf, b: &Shape, tb: &Tf, tol: f32, out: &mut Vec<ContactPoint>) -> bool {
    collide_keyed(a, ta, 0, b, tb, 0, tol, out)
}

#[allow(clippy::too_many_arguments)]
fn collide_keyed(a: &Shape, ta: &Tf, ka: u32, b: &Shape, tb: &Tf, kb: u32, tol: f32, out: &mut Vec<ContactPoint>) -> bool {
    match (a, b) {
        (Shape::Compound(ca), _) => {
            let mut complete = true;
            for (i, c) in ca.iter().enumerate() {
                let key = if matches!(a, Shape::Compound(_)) && ka == 0 { i as u32 } else { ka };
                complete &= collide_keyed(&c.shape, &ta.mul(&c.tf), key, b, tb, kb, tol, out);
            }
            complete
        }
        (_, Shape::Compound(cb)) => {
            let mut complete = true;
            for (i, c) in cb.iter().enumerate() {
                let key = if kb == 0 { i as u32 } else { kb };
                complete &= collide_keyed(a, ta, ka, &c.shape, &tb.mul(&c.tf), key, tol, out);
            }
            complete
        }
        (Shape::Mesh(_), Shape::Mesh(_)) => true,
        (Shape::Mesh(_), _) => {
            let start = out.len();
            mesh_convex(b, tb, kb, a, ta, tol, out);
            for c in &mut out[start..] {
                c.normal = -c.normal;
                core::mem::swap(&mut c.key_a, &mut c.key_b);
            }
            true
        }
        (_, Shape::Mesh(_)) => {
            mesh_convex(a, ta, ka, b, tb, tol, out);
            true
        }
        _ => convex_convex(a, ta, ka, b, tb, kb, tol, out),
    }
}

fn mesh_convex(c: &Shape, tc: &Tf, kc: u32, m: &Shape, tm: &Tf, tol: f32, out: &mut Vec<ContactPoint>) {
    let Shape::Mesh(mesh) = m else { return };
    let q = c.aabb(tc).expanded(tol).transformed(&tm.inverse());
    let mut tris = Vec::new();
    mesh.bvh.query(&q, &mut tris);
    let mut found = Vec::new();
    for t in tris {
        let v = mesh.tri(t);
        convex_vs_tri(c, tc, kc, &TriRef(v), tm, t, tol, &mut found);
    }
    let kept = dedupe(&mut found);
    found.truncate(kept);
    reduce(&mut found, 4);
    out.extend(found);
}

struct TriRef([V3; 3]);

fn convex_vs_tri(c: &Shape, tc: &Tf, kc: u32, t: &TriRef, tm: &Tf, kt: u32, tol: f32, out: &mut Vec<ContactPoint>) {
    let poly_tri = Poly::triangle(t.0[0], t.0[1], t.0[2]);
    match c {
        Shape::Box { half } => {
            let pb = Poly::cuboid(*half);
            poly_poly(&pb, tc, kc, &poly_tri, tm, kt, tol, out);
        }
        Shape::Hull(p) => poly_poly(p, tc, kc, &poly_tri, tm, kt, tol, out),
        _ => {
            if let Some(ca) = as_convex(c, tc, &mut None) {
                let cb = Convex { core: Core::Tri(t.0), radius: 0.0, tf: *tm };
                push_gjk(&ca, &cb, kc, kt, tol, out);
            }
        }
    }
}

/// Convex view of a primitive shape; `holder` keeps a temporary polyhedron alive when needed.
fn as_convex<'a>(s: &'a Shape, tf: &Tf, _holder: &mut Option<Poly>) -> Option<Convex<'a>> {
    Some(match s {
        Shape::Sphere { radius } => Convex { core: Core::Point, radius: *radius, tf: *tf },
        Shape::Capsule { a, b, radius } => Convex { core: Core::Segment(*a, *b), radius: *radius, tf: *tf },
        Shape::Box { half } => Convex { core: Core::Box(*half), radius: 0.0, tf: *tf },
        Shape::Cylinder { half_height, radius } => Convex { core: Core::Cylinder { half_height: *half_height, radius: *radius }, radius: 0.0, tf: *tf },
        Shape::Hull(p) => Convex { core: Core::Poly(p), radius: 0.0, tf: *tf },
        _ => return None,
    })
}

fn push_gjk(a: &Convex, b: &Convex, ka: u32, kb: u32, tol: f32, out: &mut Vec<ContactPoint>) {
    if let Some(c) = convex_contact(a, b) {
        if c.dist < tol {
            out.push(ContactPoint { pos: (c.pa + c.pb) * 0.5, normal: c.normal, dist: c.dist, key_a: ka, key_b: kb });
        }
    }
}

fn convex_convex(a: &Shape, ta: &Tf, ka: u32, b: &Shape, tb: &Tf, kb: u32, tol: f32, out: &mut Vec<ContactPoint>) -> bool {
    if let (Shape::Sphere { radius: ra }, Shape::Sphere { radius: rb }) = (a, b) {
        let d = tb.pos - ta.pos;
        let l = d.len();
        let n = d.norm_or(V3::Y);
        let dist = l - ra - rb;
        if dist < tol {
            out.push(ContactPoint { pos: ta.pos + n * (*ra + 0.5 * dist), normal: n, dist, key_a: ka, key_b: kb });
        }
        return false;
    }
    let pa = poly_of(a);
    let pb = poly_of(b);
    if let (Some(pa), Some(pb)) = (&pa, &pb) {
        poly_poly(pa.as_ref(), ta, ka, pb.as_ref(), tb, kb, tol, out);
        return true;
    }
    if let (Some(ca), Some(cb)) = (as_convex(a, ta, &mut None), as_convex(b, tb, &mut None)) {
        push_gjk(&ca, &cb, ka, kb, tol, out);
    }
    false
}

enum PolyRef<'a> {
    Own(Poly),
    Shared(&'a Poly),
}

impl PolyRef<'_> {
    fn as_ref(&self) -> &Poly {
        match self {
            PolyRef::Own(p) => p,
            PolyRef::Shared(p) => p,
        }
    }
}

fn poly_of(s: &Shape) -> Option<PolyRef<'_>> {
    match s {
        Shape::Box { half } => Some(PolyRef::Own(Poly::cuboid(*half))),
        Shape::Hull(p) => Some(PolyRef::Shared(p)),
        _ => None,
    }
}

struct WPoly {
    v: Vec<V3>,
    n: Vec<V3>,
    d: Vec<f32>,
    c: V3,
}

fn world(p: &Poly, t: &Tf) -> WPoly {
    let v: Vec<V3> = p.verts.iter().map(|x| t.apply(*x)).collect();
    let n: Vec<V3> = p.faces.iter().map(|f| t.rot.rotate(f.normal)).collect();
    let d: Vec<f32> = p.faces.iter().enumerate().map(|(i, f)| n[i].dot(v[f.idx[0] as usize])).collect();
    let c = v.iter().fold(V3::ZERO, |a, x| a + *x) / v.len() as f32;
    WPoly { v, n, d, c }
}

/// Best face axis of `a` against the vertices of `b`: (separation, face index).
fn face_sep(a: &WPoly, b: &WPoly) -> (f32, usize) {
    let mut best = (f32::MIN, 0);
    for (i, n) in a.n.iter().enumerate() {
        let s = b.v.iter().fold(f32::MAX, |m, v| m.min(n.dot(*v))) - a.d[i];
        if s > best.0 {
            best = (s, i);
        }
    }
    best
}

fn better(s: f32, than: f32) -> bool {
    s > than + 0.001 + 0.02 * than.abs()
}

#[allow(clippy::too_many_arguments)]
fn poly_poly(pa: &Poly, ta: &Tf, ka: u32, pb: &Poly, tb: &Tf, kb: u32, tol: f32, out: &mut Vec<ContactPoint>) {
    let (a, b) = (world(pa, ta), world(pb, tb));
    let (sa, fa) = face_sep(&a, &b);
    let (sb, fb) = face_sep(&b, &a);
    if sa > tol || sb > tol {
        return;
    }
    // best edge-edge axis
    let mut edge: Option<(f32, usize, usize, V3)> = None;
    for (ia, ea) in pa.edges.iter().enumerate() {
        let da = a.v[ea[1] as usize] - a.v[ea[0] as usize];
        for (ib, eb) in pb.edges.iter().enumerate() {
            let db = b.v[eb[1] as usize] - b.v[eb[0] as usize];
            let ax = da.cross(db);
            let l2 = ax.len2();
            if l2 < 1e-10 * da.len2() * db.len2() {
                continue;
            }
            let mut ax = ax / l2.sqrt();
            if ax.dot(b.c - a.c) < 0.0 {
                ax = -ax;
            }
            let lo_b = b.v.iter().fold(f32::MAX, |m, v| m.min(ax.dot(*v)));
            let hi_a = a.v.iter().fold(f32::MIN, |m, v| m.max(ax.dot(*v)));
            let s = lo_b - hi_a;
            if edge.is_none_or(|e| s > e.0) {
                edge = Some((s, ia, ib, ax));
            }
        }
    }
    let best_face = sa.max(sb);
    if let Some((se, ia, ib, ax)) = edge {
        if se > tol {
            return;
        }
        if better(se, best_face) {
            let ea = pa.edges[ia];
            let eb = pb.edges[ib];
            let (p, q) = seg_seg(a.v[ea[0] as usize], a.v[ea[1] as usize], b.v[eb[0] as usize], b.v[eb[1] as usize]);
            out.push(ContactPoint { pos: (p + q) * 0.5, normal: ax, dist: se, key_a: ka, key_b: kb });
            return;
        }
    }
    let a_is_ref = !better(sb, sa);
    let (r, i, rf, flip) = if a_is_ref { (&a, &b, fa, false) } else { (&b, &a, fb, true) };
    let (rp, ip) = if a_is_ref { (pa, pb) } else { (pb, pa) };
    let rn = r.n[rf];
    // incident face: most anti-parallel to the reference normal
    let mut inc = 0;
    let mut dmin = f32::MAX;
    for (k, n) in i.n.iter().enumerate() {
        let d = n.dot(rn);
        if d < dmin {
            dmin = d;
            inc = k;
        }
    }
    let mut poly: Vec<V3> = ip.faces[inc].idx.iter().map(|&k| i.v[k as usize]).collect();
    let rface = &rp.faces[rf];
    let m = rface.idx.len();
    for e in 0..m {
        let p0 = r.v[rface.idx[e] as usize];
        let p1 = r.v[rface.idx[(e + 1) % m] as usize];
        let side = (p1 - p0).cross(rn).normalized();
        poly = clip(&poly, side, side.dot(p0));
        if poly.is_empty() {
            return;
        }
    }
    let mut pts: Vec<ContactPoint> = Vec::new();
    for p in poly {
        let sep = rn.dot(p) - r.d[rf];
        if sep <= tol {
            let n = if flip { -rn } else { rn };
            pts.push(ContactPoint { pos: p - rn * (0.5 * sep), normal: n, dist: sep, key_a: ka, key_b: kb });
        }
    }
    reduce(&mut pts, 4);
    out.extend(pts);
}

/// Sutherland-Hodgman against the half-space `n . x <= d`.
fn clip(poly: &[V3], n: V3, d: f32) -> Vec<V3> {
    let mut out = Vec::with_capacity(poly.len() + 2);
    for k in 0..poly.len() {
        let (p, q) = (poly[k], poly[(k + 1) % poly.len()]);
        let (sp, sq) = (n.dot(p) - d, n.dot(q) - d);
        if sp <= 0.0 {
            out.push(p);
        }
        if (sp < 0.0 && sq > 0.0) || (sp > 0.0 && sq < 0.0) {
            out.push(p + (q - p) * (sp / (sp - sq)));
        }
    }
    out
}

fn seg_seg(p1: V3, q1: V3, p2: V3, q2: V3) -> (V3, V3) {
    let (d1, d2, r) = (q1 - p1, q2 - p2, p1 - p2);
    let (a, e, f) = (d1.len2(), d2.len2(), d2.dot(r));
    let c = d1.dot(r);
    let b = d1.dot(d2);
    let den = a * e - b * b;
    let mut s = if den > 1e-20 { ((b * f - c * e) / den).clamp(0.0, 1.0) } else { 0.0 };
    let mut t = (b * s + f) / e.max(1e-20);
    if t < 0.0 {
        t = 0.0;
        s = (-c / a.max(1e-20)).clamp(0.0, 1.0);
    } else if t > 1.0 {
        t = 1.0;
        s = ((b - c) / a.max(1e-20)).clamp(0.0, 1.0);
    }
    (p1 + d1 * s, p2 + d2 * t)
}

/// Keep at most `max` points: the deepest, the farthest from it, then those maximising the covered area.
fn reduce(p: &mut Vec<ContactPoint>, max: usize) {
    if p.len() <= max {
        return;
    }
    let mut keep = vec![0usize];
    for (i, c) in p.iter().enumerate() {
        if c.dist < p[keep[0]].dist {
            keep[0] = i;
        }
    }
    let far = |from: V3, keep: &Vec<usize>, p: &Vec<ContactPoint>| {
        let mut best = (-1.0, 0);
        for (i, c) in p.iter().enumerate() {
            if !keep.contains(&i) {
                let d = (c.pos - from).len2();
                if d > best.0 {
                    best = (d, i);
                }
            }
        }
        best.1
    };
    let f = far(p[keep[0]].pos, &keep, p);
    keep.push(f);
    while keep.len() < max {
        let (a, b) = (p[keep[0]].pos, p[keep[1]].pos);
        let mut best = (-1.0, 0);
        for (i, c) in p.iter().enumerate() {
            if keep.contains(&i) {
                continue;
            }
            let area = (b - a).cross(c.pos - a).len2();
            let area = if keep.len() == 3 { area.max((p[keep[2]].pos - b).cross(c.pos - b).len2()) } else { area };
            if area > best.0 {
                best = (area, i);
            }
        }
        keep.push(best.1);
    }
    keep.sort_unstable();
    let kept: Vec<ContactPoint> = keep.into_iter().map(|i| p[i]).collect();
    *p = kept;
}

/// Compacts `out` in place, dropping points within 1 mm of a deeper one (shared mesh edges report the same contact twice).
fn dedupe(out: &mut [ContactPoint]) -> usize {
    let first = 0;
    let mut n = first;
    for i in first..out.len() {
        let c = out[i];
        let mut dup = false;
        for k in first..n {
            if (out[k].pos - c.pos).len2() < 1e-6 && out[k].normal.dot(c.normal) > 0.99 {
                if c.dist < out[k].dist {
                    out[k] = c;
                }
                dup = true;
                break;
            }
        }
        if !dup {
            out[n] = c;
            n += 1;
        }
    }
    n
}
