//! Narrow phase: contact points between two posed shapes. Convex pairs of polyhedra use SAT with face clipping (up to 4
//! points per call); every other convex pair uses GJK/EPA with a tilted re-query for the patch edges; meshes query the BVH and
//! test each triangle.
use crate::gjk::{convex_contact, Convex, Core};
use crate::math::{Quat, Tf, V3};
use crate::poly::Poly;
use crate::shape::{clip_box, cylinder_core, Shape};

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

/// Contacts of `a` against `b` with separation below `tol`: the complete patch for this frame.
pub fn collide(a: &Shape, ta: &Tf, b: &Shape, tb: &Tf, tol: f32, out: &mut Vec<ContactPoint>) {
    collide_keyed(a, ta, 0, b, tb, 0, tol, out)
}

#[allow(clippy::too_many_arguments)]
fn collide_keyed(a: &Shape, ta: &Tf, ka: u32, b: &Shape, tb: &Tf, kb: u32, tol: f32, out: &mut Vec<ContactPoint>) {
    match (a, b) {
        (Shape::Compound(ca), _) => {
            for (i, c) in ca.iter().enumerate() {
                let key = if ka == 0 { i as u32 } else { ka };
                collide_keyed(&c.shape, &ta.mul(&c.tf), key, b, tb, kb, tol, out);
            }
        }
        (_, Shape::Compound(cb)) => {
            for (i, c) in cb.iter().enumerate() {
                let key = if kb == 0 { i as u32 } else { kb };
                collide_keyed(a, ta, ka, &c.shape, &tb.mul(&c.tf), key, tol, out);
            }
        }
        (Shape::Mesh(_), Shape::Mesh(_)) => {}
        (Shape::Mesh(_), _) => {
            let start = out.len();
            mesh_convex(b, tb, kb, a, ta, tol, out);
            for c in &mut out[start..] {
                c.normal = -c.normal;
                core::mem::swap(&mut c.key_a, &mut c.key_b);
            }
        }
        (_, Shape::Mesh(_)) => mesh_convex(a, ta, ka, b, tb, tol, out),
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
            if let Some(ca) = as_convex(c, tc) {
                let cb = Convex { core: Core::Tri(t.0), radius: 0.0, tf: *tm };
                push_gjk(&ca, &cb, kc, kt, tol, out);
            }
        }
    }
}

/// Convex view of a primitive shape (boxes and hulls take the SAT path unless paired with a round shape).
fn as_convex<'a>(s: &'a Shape, tf: &Tf) -> Option<Convex<'a>> {
    Some(match s {
        Shape::Sphere { radius } => Convex { core: Core::Point, radius: *radius, tf: *tf },
        Shape::Capsule { a, b, radius } => Convex { core: Core::Segment(*a, *b), radius: *radius, tf: *tf },
        Shape::Box { half } => Convex { core: Core::Box(*half), radius: 0.0, tf: *tf },
        Shape::Cylinder { half_height, radius } => {
            let (h, r, round) = cylinder_core(*half_height, *radius);
            Convex { core: Core::Cylinder { half_height: h, radius: r }, radius: round, tf: *tf }
        }
        Shape::Hull(p) => Convex { core: Core::Poly(p), radius: 0.0, tf: *tf },
        _ => return None,
    })
}

/// GJK/EPA contact patch: the base contact, then three to four more from `a` tilted by a small angle about two axes
/// perpendicular to the normal. Tilting a flat or straight feature (capsule or cylinder side, hull face) moves the closest point to
/// the patch edge, so a lying capsule yields both ends in one frame (Bullet's trick; Havok's GSK accumulates a manifold over
/// frames instead, which made rolling bodies gain speed here, see docs/25). Points are re-measured along the base normal.
fn conv<'a>(s: &'a Shape, t: &Tf, half: V3) -> Option<Convex<'a>> {
    match s {
        Shape::Box { .. } => Some(Convex { core: Core::Box(half), radius: 0.0, tf: *t }),
        _ => as_convex(s, t),
    }
}

fn push_gjk(a: &Convex, b: &Convex, ka: u32, kb: u32, tol: f32, out: &mut Vec<ContactPoint>) {
    let Some(c0) = convex_contact(a, b) else { return };
    if c0.dist >= tol {
        return;
    }
    let mut pts = vec![ContactPoint { pos: (c0.pa + c0.pb) * 0.5, normal: c0.normal, dist: c0.dist, key_a: ka, key_b: kb }];
    let u = c0.normal.any_perp();
    let w = c0.normal.cross(u);
    let reach = (c0.pa - a.tf.pos).len();
    for axis in [u, w] {
        for sign in [1.0f32, -1.0] {
            let q = Quat { x: axis.x * sign * TILT_SIN, y: axis.y * sign * TILT_SIN, z: axis.z * sign * TILT_SIN, w: TILT_COS };
            let mut at = *a;
            at.tf.rot = q.mul(a.tf.rot);
            let Some(c) = convex_contact(&at, b) else { continue };
            // witness on A in A's own frame, mapped back to the untilted pose
            let pa = a.tf.apply(at.tf.apply_inv(c.pa));
            let dist = (c.pb - pa).dot(c0.normal);
            let pos = (pa + c.pb) * 0.5;
            // a curved feature moves the witness by about `tilt * radius` without moving the world contact: not a new point
            let min_sep = 4.0 * TILT * reach;
            if dist < tol && pts.iter().all(|p| (p.pos - pos).len() > min_sep) {
                pts.push(ContactPoint { pos: (pa + c.pb) * 0.5, normal: c0.normal, dist, key_a: ka, key_b: kb });
            }
        }
    }
    out.extend(pts);
}

const TILT: f32 = 0.01;
const TILT_SIN: f32 = 0.0049999; // sin(TILT / 2)
const TILT_COS: f32 = 0.9999875;

fn convex_convex(a: &Shape, ta: &Tf, ka: u32, b: &Shape, tb: &Tf, kb: u32, tol: f32, out: &mut Vec<ContactPoint>) {
    if let (Shape::Sphere { radius: ra }, Shape::Sphere { radius: rb }) = (a, b) {
        let d = tb.pos - ta.pos;
        let n = d.norm_or(V3::Y);
        let dist = d.len() - ra - rb;
        if dist < tol {
            out.push(ContactPoint { pos: ta.pos + n * (*ra + 0.5 * dist), normal: n, dist, key_a: ka, key_b: kb });
        }
        return;
    }
    if let (Some(pa), Some(pb)) = (poly_of(a), poly_of(b)) {
        poly_poly(pa.as_ref(), ta, ka, pb.as_ref(), tb, kb, tol, out);
        return;
    }
    // GJK works on the part of a box near the other shape (precision, see `clip_box`)
    let margin = tol + 1.0;
    let (reg_a, reg_b) = (a.aabb(ta).expanded(margin), b.aabb(tb).expanded(margin));
    let (mut ta2, mut tb2) = (*ta, *tb);
    let (mut ha, mut hb) = (V3::ZERO, V3::ZERO);
    if let Shape::Box { half } = a {
        let Some((h, t)) = clip_box(*half, ta, &reg_b) else { return };
        (ha, ta2) = (h, t);
    }
    if let Shape::Box { half } = b {
        let Some((h, t)) = clip_box(*half, tb, &reg_a) else { return };
        (hb, tb2) = (h, t);
    }
    if let (Some(ca), Some(cb)) = (conv(a, &ta2, ha), conv(b, &tb2, hb)) {
        push_gjk(&ca, &cb, ka, kb, tol, out);
    }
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
            // parallel edges tie on the axis: take the ones that actually lie on the supporting planes
            let da = (a.v[pa.edges[ia][1] as usize] - a.v[pa.edges[ia][0] as usize]).normalized();
            let db = (b.v[pb.edges[ib][1] as usize] - b.v[pb.edges[ib][0] as usize]).normalized();
            let hi_a = a.v.iter().fold(f32::MIN, |m, v| m.max(ax.dot(*v)));
            let lo_b = b.v.iter().fold(f32::MAX, |m, v| m.min(ax.dot(*v)));
            let pick = |p: &Poly, w: &WPoly, dir: V3, on: &dyn Fn(f32) -> bool, fallback: usize| {
                p.edges
                    .iter()
                    .position(|e| {
                        let (v0, v1) = (w.v[e[0] as usize], w.v[e[1] as usize]);
                        (v1 - v0).normalized().cross(dir).len2() < 1e-8 && on(ax.dot(v0)) && on(ax.dot(v1))
                    })
                    .unwrap_or(fallback)
            };
            let ia = pick(pa, &a, da, &|d| d >= hi_a - 1e-4, ia);
            let ib = pick(pb, &b, db, &|d| d <= lo_b + 1e-4, ib);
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
