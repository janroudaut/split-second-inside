//! The contact Jacobian builder `0x6dbee0(constraint, context, header, &cursor)` of the Havok island solve (docs/25 section 17): one contact constraint (a manifold of one to
//! four points) becomes rows of the stream that `hksolve::solve` walks. x87 code at 24-bit precision: every operation rounds to `f32` in the operand order of the code (the
//! flow read from the disassembly with the symbolic stack of `tools/vehicle/ssa.py`). Replayed bit for bit by `specs/data/vehicle-golden-jacobian-contact.tsv`. Not wired into `World`.
//!
//! ```text
//! constraint image                      solver body (A, B)                 stream written (byte offsets from the cursor)
//!  +0x04 u16 point count n               +0x01 u8  1: rows are world-frame   [header 0x10 bytes when asked: type 1, strides, indices, props pointer, [ctx+0x48]]
//!  +0x06 u16 capacity (props follow      +0x30 inverse inertia xyz           per point, 0x30 bytes: type 0xf (or 0x11 with a limit in word 11)
//!        the points at 0x30 + 32 cap)    +0x3c inverse mass                    +0x00 normal xyz, +0x0c rhs, +0x10 angular A, +0x1c 1/d, +0x20 angular B, +0x2c d
//!  +0x0a u8  property stride            +0x40 position                      flagged pair (property flag 2): previous row retyped 0x13, 0x70 bytes with the 2 x 2 inverse
//!  +0x10 u16 flags (bit 2: recompute    +0x50/0x60/0x70 rotation rows       friction group: two tangent rows + coupling, 0x70 bytes (0x15), or 0x90 (0x16) with the
//!        the mean distance)                                                   torsional row when n > 1
//!  +0x12 u16 tangent axis                context: +0x0c, +0x18, +0x1c, +0x20, +0x24 floats, +0x48/+0x50/+0x54 words
//!  +0x14 mean distance
//!  +0x1c, +0x24 friction impulses
//!  +0x30 + 32 k: position xyz, +0x10 normal xyz, distance
//!  props (stride): +0 f32, +4 f32, +0xc u8 friction index, +0xe u8 limit, +0xf u8 flags, +0x10 f32
//! ```
//! Only what the replay measures is claimed: the field names are the roles the arithmetic gives them **[inf]**.

use crate::island::Words;
use crate::tables::FRICTION_DECODE;

pub type Constraint = Words<80>;
pub type Context = Words<24>;
pub type SolverBody = Words<32>;

const EPS: f32 = f32::EPSILON;
/// The rows of the identity block the static initialiser `0xb77b20` copies to `0xd7a6d0`: the tangent seeds.
const AXES: [[f32; 3]; 4] = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0], [0.0, 0.0, 0.0]];

fn half(w: &Constraint, off: usize) -> u16 {
    (w.0[off / 4] >> (8 * (off % 4))) as u16
}

fn set_half(w: &mut [u32], off: usize, v: u16) {
    let s = 8 * (off % 4);
    w[off / 4] = (w[off / 4] & !(0xffff << s)) | ((v as u32) << s);
}

fn set_byte(w: &mut [u32], off: usize, v: u8) {
    let s = 8 * (off % 4);
    w[off / 4] = (w[off / 4] & !(0xff << s)) | ((v as u32) << s);
}

fn put(w: &mut [u32], off: usize, v: f32) {
    w[off / 4] = v.to_bits();
}

fn get(w: &[u32], off: usize) -> f32 {
    f32::from_bits(w[off / 4])
}

/// `fld [row]; fadd eps; fstp [row]; mov byte [row], ty`.
fn tag(w: &mut [u32], off: usize, ty: u8) {
    put(w, off, get(w, off) + EPS);
    set_byte(w, off, ty);
}

fn sub3(a: [f32; 3], b: &SolverBody) -> [f32; 3] {
    [a[0] - b.f(0x40), a[1] - b.f(0x44), a[2] - b.f(0x48)]
}

fn cross(u: [f32; 3], v: [f32; 3]) -> [f32; 3] {
    [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]]
}

/// The body-frame image of a world vector for the normal row, and for the torsional row of body B.
fn frame1(m: &SolverBody, j: [f32; 3]) -> [f32; 3] {
    [
        (m.f(0x70) * j[2]) + ((m.f(0x60) * j[1]) + (j[0] * m.f(0x50))),
        ((m.f(0x64) * j[1]) + (m.f(0x54) * j[0])) + (m.f(0x74) * j[2]),
        (j[2] * m.f(0x78)) + ((j[1] * m.f(0x68)) + (j[0] * m.f(0x58))),
    ]
}

/// The same for the friction rows and the torsional row of body A.
fn frame2(m: &SolverBody, j: [f32; 3]) -> [f32; 3] {
    [
        ((m.f(0x60) * j[1]) + (m.f(0x50) * j[0])) + (m.f(0x70) * j[2]),
        ((m.f(0x64) * j[1]) + (m.f(0x54) * j[0])) + (m.f(0x74) * j[2]),
        ((m.f(0x68) * j[1]) + (m.f(0x58) * j[0])) + (m.f(0x78) * j[2]),
    ]
}

/// `sum_k (invI_B,k jB_k^2 + invI_A,k jA_k^2)`, plus the inverse masses for a row that moves the bodies linearly.
fn inertia_sum(a: &SolverBody, b: &SolverBody, ja: [f32; 3], jb: [f32; 3]) -> f32 {
    let t = |k: usize| (b.f(0x30 + 4 * k) * (jb[k] * jb[k])) + (a.f(0x30 + 4 * k) * (ja[k] * ja[k]));
    (t(0) + t(1)) + t(2)
}

fn sqrt(x: f32) -> f32 {
    x.sqrt()
}

/// `0x6dbee0`: appends the rows of one contact constraint at byte `cursor` of `out` and returns the new cursor. `c_addr` is the address of `c` in the original image (the
/// header and the friction group store pointers into it). The constraint is written back (tangent axis, impulses, mean distance, the per-point word at `+0x10`).
pub fn build(c: &mut Constraint, x: &Context, a: &SolverBody, b: &SolverBody, header: bool, c_addr: u32, out: &mut [u32], cursor: usize) -> usize {
    let n = half(c, 4) as usize;
    let props = 0x30 + 32 * half(c, 6) as usize;
    let stride = (c.0[0xa / 4] >> 16) as u8 as usize;
    let fc = 1.0f32 / n as f32;
    let tau = x.f(0x20);
    let mut sum_pos = [0.0f32; 3];
    let mut sum_n = [0.0f32; 4];
    let (mut s88, mut f8) = (0.0f32, 0.0f32);
    let mut esi = cursor;

    if header {
        tag(out, esi, 1);
        set_half(out, esi + 4, x.0[0x50 / 4] as u16);
        set_half(out, esi + 6, x.0[0x54 / 4] as u16);
        out[esi / 4 + 2] = c_addr + props as u32;
        out[esi / 4 + 3] = x.0[0x48 / 4];
        set_byte(out, esi + 1, stride as u8);
        esi += 0x10;
    }

    let mut k = 0;
    loop {
        let pb = props + stride * k;
        let pt = 0x30 + 32 * k;
        let flagged = c.byte(pb + 0xf) & 2 != 0;
        let pos = [c.f(pt), c.f(pt + 4), c.f(pt + 8)];
        let nrm = [c.f(pt + 0x10), c.f(pt + 0x14), c.f(pt + 0x18)];
        let dist = c.f(pt + 0x1c);
        for i in 0..3 {
            put(out, esi + 4 * i, nrm[i]);
        }
        put(out, esi + 0xc, dist);
        let ja_w = cross(sub3(pos, a), nrm);
        let jb_w = cross(nrm, sub3(pos, b));
        let ja = if a.byte(1) != 0 { ja_w } else { frame1(a, ja_w) };
        let jb = if b.byte(1) != 0 { jb_w } else { frame1(b, jb_w) };
        for i in 0..3 {
            put(out, esi + 0x10 + 4 * i, ja[i]);
            put(out, esi + 0x20 + 4 * i, jb[i]);
        }
        let d = (inertia_sum(a, b, ja, jb) + (b.f(0x3c) + a.f(0x3c))) + EPS;
        put(out, esi + 0x2c, d);
        put(out, esi + 0x1c, tau / d);
        f8 += FRICTION_DECODE[c.byte(pb + 0xc) as usize];
        s88 += c.f(pb);

        let p = c.f(pb + 0x10);
        let q = c.f(pb + 4);
        let t0 = dist - p;
        let f4 = (-q) - t0;
        let xv = x.f(0x0c);
        let yv = (-0.05f32) * p;
        let m = if xv > yv { yv } else { xv };
        let mut v5c = p + m;
        let mut v2c = t0 - m;
        if (xv + (m + m)) < f4 {
            v5c -= f4;
            v2c += f4;
        }
        c.set(pb + 0x10, if v5c < -EPS { v5c } else { -EPS });
        put(out, esi + 0xc, (-v2c) * x.f(0x1c));
        for i in 0..3 {
            sum_pos[i] += pos[i];
            sum_n[i] += nrm[i];
        }
        sum_n[3] += dist;

        if !flagged {
            tag(out, esi, 0xf);
            let lim = c.byte(pb + 0xe) as usize;
            if lim != 0 {
                tag(out, esi, 0x11);
                put(out, esi + 0x2c, FRICTION_DECODE[lim]);
            }
            esi += 0x30;
        } else {
            let prev = esi - 0x30;
            let l: Vec<f32> = (0..3).map(|i| get(out, esi + 4 * i) * get(out, prev + 4 * i)).collect();
            let mut aa: Vec<f32> = (0..3).map(|i| get(out, esi + 0x10 + 4 * i) * get(out, prev + 0x10 + 4 * i)).collect();
            let mut bb: Vec<f32> = (0..3).map(|i| get(out, esi + 0x20 + 4 * i) * get(out, prev + 0x20 + 4 * i)).collect();
            let (am, bm) = (a.f(0x3c), b.f(0x3c));
            let e = coupling(a, b, &l, &mut aa, &mut bb, am, bm) * 0.99f32;
            esi += 0x40;
            let pd = get(out, esi - 0x44);
            let cd = get(out, esi - 0x14);
            let den = (cd * pd) - (e * e);
            let inv = tau / den;
            put(out, esi - 0x44, cd * inv);
            put(out, esi - 0x14, pd * inv);
            put(out, esi - 0x10, inv * (-e));
            tag(out, esi - 0x70, 0x13);
        }
        k += 1;
        if k >= n {
            break;
        }
    }

    friction(c, x, a, b, c_addr, out, esi, n, fc, tau, sum_pos, sum_n, f8, s88)
}

/// `((lb + la) + (bb + aa))` summed over the axes: the off-diagonal term between two rows of the same two bodies.
fn coupling(a: &SolverBody, b: &SolverBody, l: &[f32], aa: &mut [f32], bb: &mut [f32], am: f32, bm: f32) -> f32 {
    let la: Vec<f32> = (0..3).map(|i| am * l[i]).collect();
    let lb: Vec<f32> = (0..3).map(|i| l[i] * bm).collect();
    for i in 0..3 {
        aa[i] *= a.f(0x30 + 4 * i);
        bb[i] *= b.f(0x30 + 4 * i);
    }
    let fin: Vec<f32> = (0..3).map(|i| (lb[i] + la[i]) + (bb[i] + aa[i])).collect();
    (fin[0] + fin[1]) + fin[2]
}

fn friction(c: &mut Constraint, x: &Context, a: &SolverBody, b: &SolverBody, c_addr: u32, out: &mut [u32], mut esi: usize, n: usize, fc: f32, tau: f32, sum_pos: [f32; 3], sum_n: [f32; 4], f8: f32, s88: f32) -> usize {
    let mut v88 = (f8 * s88) * fc;
    if !(0.0 < v88) {
        return esi;
    }
    let l2 = ((sum_n[0] * sum_n[0]) + (sum_n[1] * sum_n[1])) + (sum_n[2] * sum_n[2]);
    let t = (fc * fc) * l2;
    let first = [c.f(0x40), c.f(0x44), c.f(0x48)];
    let nrm: [f32; 3] = if t > 0.9999f32 {
        first
    } else if l2 > 0.1f32 {
        let s = if l2 == 0.0 { 0.0 } else { 1.0 / sqrt(l2) };
        [sum_n[0] * s, sum_n[1] * s, sum_n[2] * s]
    } else {
        let l2n = (first[2] * first[2]) + ((first[0] * first[0]) + (first[1] * first[1]));
        if l2n < 0.9f32 {
            v88 = 0.0;
            [0.0, 1.0, 0.0]
        } else {
            first
        }
    };
    let tangent = |ax: usize| {
        let t = AXES[ax & 3];
        [(t[1] * nrm[2]) - (t[2] * nrm[1]), (t[2] * nrm[0]) - (t[0] * nrm[2]), (t[0] * nrm[1]) - (t[1] * nrm[0])]
    };
    let len2 = |u: [f32; 3]| ((u[0] * u[0]) + (u[1] * u[1])) + (u[2] * u[2]);
    let mut axis = half(c, 0x12) as usize;
    let mut u = tangent(axis);
    if !(len2(u) > 0.1f32) {
        let av = [nrm[0].abs(), nrm[1].abs(), nrm[2].abs()];
        axis = if av[1] > av[0] {
            if av[2] > av[0] {
                0
            } else {
                2
            }
        } else if av[2] > av[1] {
            1
        } else {
            2
        };
        set_half(&mut c.0, 0x12, axis as u16);
        c.set(0x1c, 0.0);
        c.set(0x24, 0.0);
        u = tangent(axis);
    }
    let l = len2(u);
    let inv = if l == 0.0 { 0.0 } else { 1.0 / sqrt(l) };
    let u = [u[0] * inv, u[1] * inv, u[2] * inv];
    let v = [(u[2] * nrm[1]) - (u[1] * nrm[2]), (u[0] * nrm[2]) - (u[2] * nrm[0]), (u[1] * nrm[0]) - (u[0] * nrm[1])];
    let anchor = [sum_pos[0] * fc, sum_pos[1] * fc, sum_pos[2] * fc];

    let r0 = esi;
    let row = |base: usize, lin: [f32; 3], rhs: f32, out: &mut [u32]| -> f32 {
        for i in 0..3 {
            put(out, base + 4 * i, lin[i]);
        }
        let ja_w = cross(sub3(anchor, a), lin);
        let jb_w = cross(lin, sub3(anchor, b));
        let ja = if a.byte(1) != 0 { ja_w } else { frame2(a, ja_w) };
        let jb = if b.byte(1) != 0 { jb_w } else { frame2(b, jb_w) };
        for i in 0..3 {
            put(out, base + 0x10 + 4 * i, ja[i]);
            put(out, base + 0x20 + 4 * i, jb[i]);
        }
        let d = (inertia_sum(a, b, ja, jb) + (b.f(0x3c) + a.f(0x3c))) + EPS;
        put(out, base + 0x2c, d);
        put(out, base + 0x1c, tau / d);
        put(out, base + 0xc, rhs);
        d
    };
    let d1 = row(r0, v, c.f(0x1c) * x.f(0x24), out);
    let d2 = row(r0 + 0x30, u, c.f(0x24) * x.f(0x24), out);

    let l: Vec<f32> = (0..3).map(|i| get(out, r0 + 0x30 + 4 * i) * get(out, r0 + 4 * i)).collect();
    let mut aa: Vec<f32> = (0..3).map(|i| get(out, r0 + 0x10 + 4 * i) * get(out, r0 + 0x40 + 4 * i)).collect();
    let mut bb: Vec<f32> = (0..3).map(|i| get(out, r0 + 0x20 + 4 * i) * get(out, r0 + 0x50 + 4 * i)).collect();
    let e = coupling(a, b, &l, &mut aa, &mut bb, a.f(0x3c), b.f(0x3c));
    let inv = tau / ((d1 * d2) - (e * e));
    put(out, r0 + 0x2c, inv * d2);
    put(out, r0 + 0x5c, inv * d1);
    let off = inv * (-e);
    put(out, r0 + 0x60, off);
    let mu = x.f(0x18) * v88;
    put(out, r0 + 0x64, mu);
    out[(r0 + 0x68) / 4] = c_addr + 0x18;
    tag(out, r0, 0x15);
    esi = r0 + 0x70;
    if n <= 1 {
        return esi;
    }

    if c.0[0x10 / 4] & 4 != 0 {
        c.set(0x14, 0.0);
        for k in 0..n {
            let p = 0x30 + 32 * k;
            let dx = c.f(p) - anchor[0];
            let dy = c.f(p + 4) - anchor[1];
            let dz = c.f(p + 8) - anchor[2];
            let sum = sqrt(((dy * dy) + (dx * dx)) + (dz * dz)) + c.f(0x14);
            c.set(0x14, sum);
        }
        let avg = fc * c.f(0x14);
        c.set(0x14, avg);
        if avg < 9.999999974752427e-7f32 {
            return esi;
        }
        c.0[0x10 / 4] &= !4;
    }

    let inv_c14 = 1.0 / c.f(0x14);
    let ang_a = if a.byte(1) != 0 { nrm } else { frame2(a, nrm) };
    let neg = [-nrm[0], -nrm[1], -nrm[2]];
    let ang_b = if b.byte(1) != 0 { neg } else { frame1(b, neg) };
    let ecx = r0 + 0x60;
    for i in 0..3 {
        put(out, ecx + 4 * i, ang_a[i]);
        put(out, ecx + 0x10 + 4 * i, ang_b[i]);
    }
    put(out, ecx + 0xc, 0.0);
    put(out, ecx + 0x1c, 0.0);
    let s = |m: &SolverBody, j: [f32; 3], k: usize| m.f(0x30 + 4 * k) * (j[k] * j[k]);
    let t = |k: usize| s(b, ang_b, k) + s(a, ang_a, k);
    let den3 = ((t(1) + t(0)) + t(2)) + EPS;
    let inv3 = tau / den3;
    put(out, r0 + 0x7c, c.f(0x2c) * x.f(0x24));
    put(out, ecx + 0xc, inv3 * inv_c14);
    out[(r0 + 0x8c) / 4] = c_addr + 0x18;
    put(out, r0 + 0x80, off);
    put(out, r0 + 0x84, mu);
    put(out, r0 + 0x88, c.f(0x14));
    tag(out, r0, 0x16);
    r0 + 0x90
}


/// `min(max(t, 0), 1)` as the code compares it: a NaN passes through.
fn clamp01(t: f32) -> f32 {
    if t < 0.0 {
        0.0
    } else if 1.0 < t {
        1.0
    } else {
        t
    }
}

/// `0x65e520(row, atom)`: rebuilds the angular Jacobians and the effective mass of the row at byte `row` of `out` for point `k`, with the lever arm of body A scaled by the first
/// byte of the modifier atom and the one of body B by the second (both through the table of `0x665a10`, clamped to `[0, 1]`).
fn modifier_row(c: &Constraint, x: &Context, a: &SolverBody, b: &SolverBody, out: &mut [u32], row: usize, k: usize, ia: u8, ib: u8) {
    let pt = 0x30 + 32 * k;
    let pos = [c.f(pt), c.f(pt + 4), c.f(pt + 8)];
    let n = [c.f(pt + 0x10), c.f(pt + 0x14), c.f(pt + 0x18)];
    let (ra, rb) = (sub3(pos, a), sub3(pos, b));
    let (sa, sb) = (clamp01(FRICTION_DECODE[ia as usize]), clamp01(FRICTION_DECODE[ib as usize]));
    let r = [ra[0] * sa, ra[1] * sa, sa * ra[2]];
    let (px, py, pz) = ((r[1] * n[2]) - (r[2] * n[1]), (r[2] * n[0]) - (r[0] * n[2]), (r[0] * n[1]) - (r[1] * n[0]));
    let ja = if a.byte(1) != 0 {
        [px, py, pz]
    } else {
        [((a.f(0x70) * pz) + (a.f(0x60) * py)) + (a.f(0x50) * px), ((a.f(0x74) * pz) + (a.f(0x64) * py)) + (a.f(0x54) * px), (px * a.f(0x58)) + ((py * a.f(0x68)) + (pz * a.f(0x78)))]
    };
    let q = [rb[0] * sb, rb[1] * sb, sb * rb[2]];
    let (u, v, w) = ((n[1] * q[2]) - (n[2] * q[1]), (n[2] * q[0]) - (q[2] * n[0]), (q[1] * n[0]) - (q[0] * n[1]));
    let jb = if b.byte(1) != 0 {
        [u, v, w]
    } else {
        [((b.f(0x70) * w) + (b.f(0x60) * v)) + (b.f(0x50) * u), ((b.f(0x74) * w) + (b.f(0x64) * v)) + (b.f(0x54) * u), (u * b.f(0x58)) + ((v * b.f(0x68)) + (w * b.f(0x78)))]
    };
    for i in 0..3 {
        put(out, row + 0x10 + 4 * i, ja[i]);
        put(out, row + 0x20 + 4 * i, jb[i]);
    }
    let t = |i: usize| ((ja[i] * ja[i]) * a.f(0x30 + 4 * i)) + ((jb[i] * jb[i]) * b.f(0x30 + 4 * i));
    let d = (t(0) + (t(1) + (t(2) + (a.f(0x3c) + b.f(0x3c))))) + EPS;
    put(out, row + 0x2c, d);
    put(out, row + 0x1c, x.f(0x20) / d);
}

/// `0x65e760(constraint, context, stream, end)`: walks the leading single rows (types 0xf, 0x10) and flagged pairs (0x13, 0x14) after the 16-byte header, applies the
/// modifier atoms of the points (`atom(pointer)` returns the bytes `+4`, `+5`, `+6` of the atom a property record points to) and forms the 2 x 2 inverse of every pair again. It stops at
/// the first other type (0x11, 0x12 and the friction groups included). A property record whose atom pointer is null does not advance the record cursor.
pub fn postprocess(c: &Constraint, x: &Context, a: &SolverBody, b: &SolverBody, atom: &dyn Fn(u32) -> [u8; 3], out: &mut [u32], start: usize, end: usize) {
    let n = half(c, 4) as usize;
    let props = 0x30 + 32 * half(c, 6) as usize;
    let stride = (c.0[0xa / 4] >> 16) as u8 as usize;
    let mut m = vec![None::<(u8, u8)>; n.max(8)];
    let mut any = false;
    let mut pb = props + 8;
    for k in 0..n {
        let p = c.0[pb / 4];
        if p != 0 {
            let at = atom(p);
            if at[0] != 0 {
                m[k] = Some((at[1], at[2]));
                any = true;
            }
            pb += stride;
        }
    }
    if !any {
        return;
    }
    let mut row = start + 0x10;
    let mut idx = 0;
    while row < end {
        match (out[row / 4] & 0xff) as u8 as i8 as i32 {
            0xf | 0x10 => {
                if let Some((ia, ib)) = m.get(idx).copied().flatten() {
                    modifier_row(c, x, a, b, out, row, idx, ia, ib);
                }
                idx += 1;
                row += 0x30;
            }
            0x13 | 0x14 => {
                for j in 0..2 {
                    if let Some((ia, ib)) = m.get(idx).copied().flatten() {
                        modifier_row(c, x, a, b, out, row + 0x30 * j, idx, ia, ib);
                    }
                    idx += 1;
                }
                let l: Vec<f32> = (0..3).map(|i| get(out, row + 0x30 + 4 * i) * get(out, row + 4 * i)).collect();
                let aa: Vec<f32> = (0..3).map(|i| (get(out, row + 0x40 + 4 * i) * get(out, row + 0x10 + 4 * i)) * a.f(0x30 + 4 * i)).collect();
                let bb: Vec<f32> = (0..3).map(|i| (get(out, row + 0x50 + 4 * i) * get(out, row + 0x20 + 4 * i)) * b.f(0x30 + 4 * i)).collect();
                let la: Vec<f32> = (0..3).map(|i| a.f(0x3c) * l[i]).collect();
                let lb: Vec<f32> = (0..3).map(|i| l[i] * b.f(0x3c)).collect();
                let zt = (aa[2] + bb[2]) + (lb[2] + la[2]);
                let yt = (la[1] + lb[1]) + (aa[1] + bb[1]);
                let xt = (lb[0] + la[0]) + (aa[0] + bb[0]);
                let e = (zt + (yt + xt)) * 0.99f32;
                let (pd, cd) = (get(out, row + 0x2c), get(out, row + 0x5c));
                let inv = x.f(0x20) / ((cd * pd) - (e * e));
                put(out, row + 0x2c, cd * inv);
                put(out, row + 0x5c, pd * inv);
                put(out, row + 0x60, -(e * inv));
                row += 0x70;
            }
            _ => return,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::island::golden::{parse, Row};

    const C_ADDR: u32 = 0x2810_0000;
    const OUT_WORDS: usize = 0xA0 + 0x40;

    fn words<const N: usize>(i: &Row, key: &str) -> Words<N> {
        let mut w = Words([0u32; N]);
        for k in 0..N {
            w.0[k] = i[&format!("{key}.{k}")];
        }
        w
    }

    fn same(a: u32, b: u32) -> bool {
        a == b || (f32::from_bits(a).is_nan() && f32::from_bits(b).is_nan())
    }

    #[test]
    fn contact_builder_replays_the_executable() {
        let text = include_str!("../../../specs/data/vehicle-golden-jacobian-contact.tsv");
        let mut bad = 0;
        for (n, l) in text.lines().enumerate() {
            let (i, o) = parse(l);
            let mut c: Constraint = words(&i, "cin");
            let x: Context = words(&i, "xin");
            let a: SolverBody = words(&i, "ain");
            let b: SolverBody = words(&i, "bin");
            let mut out = vec![0xA5A5_A5A5u32; OUT_WORDS + 0x40];
            let cur = build(&mut c, &x, &a, &b, i["ihdr"] != 0, C_ADDR, &mut out, 0x40);
            for (k, want) in &o {
                let got = if k == "cur" {
                    cur as u32
                } else if let Some(off) = k.strip_prefix('c') {
                    c.0[usize::from_str_radix(off, 16).unwrap() / 4]
                } else {
                    out[usize::from_str_radix(&k[1..], 16).unwrap() / 4]
                };
                if !same(got, *want) {
                    bad += 1;
                    if bad < 30 {
                        eprintln!("row {n} {k}: got {got:08x} want {want:08x}");
                    }
                }
            }
        }
        assert_eq!(bad, 0);
    }

    #[test]
    fn postprocess_replays_the_executable() {
        let text = include_str!("../../../specs/data/vehicle-golden-jacobian-post.tsv");
        let mut bad = 0;
        for (n, l) in text.lines().enumerate() {
            let (i, o) = parse(l);
            let c: Constraint = words(&i, "cin");
            let x: Context = words(&i, "xin");
            let a: SolverBody = words(&i, "ain");
            let b: SolverBody = words(&i, "bin");
            let atoms: Vec<u32> = (0..32).map(|k| i[&format!("atm.{k}")]).collect();
            let atom = |p: u32| {
                let off = (p - 0x2870_0000) as usize;
                let w = atoms[off / 4 + 1];
                [w as u8, (w >> 8) as u8, (w >> 16) as u8]
            };
            let mut out: Vec<u32> = (0..0x60 + 0x40).map(|k| if k < 0x60 { i[&format!("sin.{k}")] } else { 0xA5A5_A5A5 }).collect();
            postprocess(&c, &x, &a, &b, &atom, &mut out, 0, i["send"] as usize);
            for (k, want) in &o {
                let got = out[usize::from_str_radix(&k[1..], 16).unwrap() / 4];
                if !same(got, *want) {
                    bad += 1;
                    if bad < 30 {
                        eprintln!("row {n} {k}: got {got:08x} want {want:08x}");
                    }
                }
            }
        }
        assert_eq!(bad, 0);
    }
}
