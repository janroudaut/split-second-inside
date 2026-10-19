//! Pieces of the Havok island solve `0x6544f0` that run on a flat image of the bodies (docs/25 section 15.3): `0x6568f0` builds one 128-byte accumulator per body,
//! `0x656de0` writes the solver velocities back and integrates. Both are x87 code at 24-bit precision: every operation rounds to `f32`, in the operand order of the
//! code (SSA lifted by `tools/vehicle/ssa.py`). Replayed bit for bit by `specs/data/vehicle-golden-accumulators.tsv` and `vehicle-golden-integrate.tsv`.
//! Not wired into `World`.

use crate::motion_step::{quat_mul, quat_to_matrix, StepInfo, C0, C1, C2, C3, MAX_ROT, SANE};
use crate::tables::FRICTION_DECODE;

/// A little-endian word image of a memory block; the offsets are the executable's byte offsets.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Words<const N: usize>(pub [u32; N]);

impl<const N: usize> Words<N> {
    pub fn filled(w: u32) -> Self {
        Words([w; N])
    }
    pub fn f(&self, off: usize) -> f32 {
        f32::from_bits(self.0[off / 4])
    }
    pub fn set(&mut self, off: usize, v: f32) {
        self.0[off / 4] = v.to_bits();
    }
    pub fn byte(&self, off: usize) -> u8 {
        (self.0[off / 4] >> (8 * (off % 4))) as u8
    }
    pub fn set_byte(&mut self, off: usize, b: u8) {
        let s = 8 * (off % 4);
        let w = &mut self.0[off / 4];
        *w = (*w & !(0xff << s)) | ((b as u32) << s);
    }
}

/// Motion object of a body (`body + 0xd0`), `0x120` bytes.
pub type Motion = Words<72>;
/// One accumulator, `0x80` bytes: `+0` kind byte, `+1` flag byte, `+4` quantisation index, `+0x10` linear velocity, `+0x20` angular velocity (body frame),
/// `+0x30` inverse inertia diagonal and inverse mass, `+0x40` interpolated position and time, `+0x50` transposed rotation (3 x 4).
pub type Acc = Words<32>;

pub const ACC_FILL: u32 = 0xA5A5_A5A5;

/// `max(0, 1 - c dt)`; a NaN passes (`fcom` against 0, then `test ah, 5` + `jp`, or `test ah, 0x41` + `jne`).
fn factor(c: f32, dt: f32) -> f32 {
    let x = 1.0 - c * dt;
    if x < 0.0 {
        0.0
    } else {
        x
    }
}

/// `0x6568f0(timestep, entities, n, 0xd0, out)` for one body: jump table `0x656db0` over the motion type byte `[body+8]`. Types 0, 4, 5, 8 build a full
/// accumulator, 2 and 3 a sphere-inertia one (identity rotation), 9 a character one, 6 (keyframed) and 7 (fixed) copy the motion without damping,
/// 1 and anything above 9 write nothing. The damping `max(0, 1 - c dt)` is applied in place to the velocities of the motion for types 0 to 5, 8 and 9.
pub fn accumulate(s: &StepInfo, m: &mut Motion, a: &mut Acc) {
    let ty = m.byte(8);
    match ty {
        0 | 4 | 5 | 8 | 2 | 3 | 9 => {
            let f = factor(m.f(0xb4), s.dt);
            let g = factor(m.f(0xb8), s.dt);
            for o in [0xd0, 0xd4, 0xd8, 0xdc] {
                m.set(o, m.f(o) * f);
            }
            let full = matches!(ty, 0 | 4 | 5 | 8);
            for o in [0xe0, 0xe4, 0xe8, 0xec] {
                m.set(o, m.f(o) * g);
            }
            a.set_byte(0, if ty == 9 { 2 } else { 0 });
            for k in 0..4 {
                a.set(0x30 + 4 * k, m.f(0xc0 + 4 * k));
                a.set(0x10 + 4 * k, m.f(0xd0 + 4 * k));
            }
            let sx = (s.t0 - m.f(0x5c)) * m.f(0x6c);
            let u = 1.0 - sx;
            for k in 0..3 {
                a.set(0x40 + 4 * k, (m.f(0x50 + 4 * k) * u) + (m.f(0x60 + 4 * k) * sx));
            }
            a.set(0x4c, (sx * m.f(0x6c)) + (u * m.f(0x5c)));
            if full {
                let r = |i: usize| m.f(0x10 + 4 * i);
                // transposed rotation, lanes 3 of every row zero
                let t = [r(0), r(4), r(8), 0.0, r(1), r(5), r(9), 0.0, r(2), r(6), r(10), 0.0];
                for (k, v) in t.iter().enumerate() {
                    a.set(0x50 + 4 * k, *v);
                }
                let (a0, a1, a2) = (m.f(0xe0), m.f(0xe4), m.f(0xe8));
                let q = |i: usize| a.f(0x50 + 4 * i);
                let x = ((q(8) * a2) + (q(4) * a1)) + (q(0) * a0);
                let y = ((q(9) * a2) + (q(5) * a1)) + (q(1) * a0);
                let z = ((q(2) * a0) + (q(10) * a2)) + (q(6) * a1);
                a.set(0x20, x);
                a.set(0x24, y);
                a.set(0x28, z);
                a.set(0x2c, 0.0);
                a.set_byte(1, 0);
            } else {
                for k in 0..4 {
                    a.set(0x20 + 4 * k, m.f(0xe0 + 4 * k));
                }
                identity(a);
                a.set_byte(1, 1);
            }
            a.0[1] = m.byte(0xbe) as u32;
        }
        6 => {
            a.set_byte(0, 1);
            for k in 0..4 {
                a.set(0x30 + 4 * k, 0.0);
                a.set(0x40 + 4 * k, m.f(0x60 + 4 * k));
                a.set(0x20 + 4 * k, m.f(0xe0 + 4 * k));
                a.set(0x10 + 4 * k, m.f(0xd0 + 4 * k));
            }
            identity(a);
            a.set_byte(1, 1);
        }
        7 => {
            a.set_byte(0, 1);
            a.set_byte(1, 1);
            for o in (0x10..0x80).step_by(4) {
                a.set(o, 0.0);
            }
        }
        _ => {}
    }
}

fn identity(a: &mut Acc) {
    for k in 0..12 {
        a.set(0x50 + 4 * k, if k % 5 == 0 { 1.0 } else { 0.0 });
    }
}


/// The vector the exe loads when a velocity is not finite or exceeds `1e6`: words `0xd7a6d0..0xd7a6dc`, filled at start-up by the static initialiser `0xb77b20`
/// (a copy of the identity matrix at `0xd2ce40`, first row).
pub const RESET_VEC: [f32; 4] = [1.0, 0.0, 0.0, 0.0];

/// Solver info (`world + 0x1a0`): the deactivation classes at `+0x64 + 28 * class` (`+0x10 + 4 i` position threshold, `+0x18 + 2 i` high half of the quaternion
/// threshold), the bytes at `+0x125 + i` go to the history word.
pub type SolverInfo = Words<128>;

const QUANT: f32 = 0.0085937502; // 0xbf2594
const SCALE: f32 = 116.36363; // 0xbf4f70
const MAGIC: f32 = 196736.5; // 0xbf4f60

/// `0x6679f0(quaternion)`: four signed bytes, `(q * 116.36 + 196736.5)` read through the mantissa.
pub fn pack_quat(q: [f32; 4]) -> u32 {
    let a: Vec<u32> = q.iter().map(|x| ((x * SCALE) + MAGIC).to_bits()).collect();
    ((((a[3] & 0xffff_ffc0) << 8 | (a[2] & 0x3fc0)) << 8 | (a[1] & 0x3fc0)) << 2) | ((a[0] >> 6) & 0xff)
}

/// `0x65f850(out, matrix, v)`: `v` through the 3 x 3 block at `matrix`, columns in the operand order of the code (`z` of the result has another order).
fn rot(m: &Motion, v: [f32; 3]) -> [f32; 3] {
    let n = |o: usize| m.f(0x10 + o);
    [
        ((n(0x20) * v[2]) + (n(0x10) * v[1])) + (n(0x00) * v[0]),
        ((n(0x24) * v[2]) + (n(0x14) * v[1])) + (n(0x04) * v[0]),
        (n(0x08) * v[0]) + ((n(0x18) * v[1]) + (n(0x28) * v[2])),
    ]
}

fn get4(w: &[u32], off: usize) -> [f32; 4] {
    [0, 1, 2, 3].map(|k| f32::from_bits(w[off / 4 + k]))
}

fn put4<const N: usize>(w: &mut Words<N>, off: usize, v: [f32; 4]) {
    for k in 0..4 {
        w.set(off + 4 * k, v[k]);
    }
}

fn limit(i: u8) -> f32 {
    FRICTION_DECODE[i as usize]
}

/// `|x| < 1e6` for the three lanes, false for a NaN.
fn finite3(v: &[f32; 4]) -> bool {
    v[..3].iter().all(|x| x.abs() < SANE)
}

/// `0x656de0` for one body: velocities of the solver into the motion, position, quaternion, matrix and origin of the step, velocity clamps, deactivation counters.
/// Returns the deactivation level of the body (the exe returns the minimum over the island, initial `0x7fffffff`). `RESET_VEC` is `reset`.
pub fn integrate_one(si: &SolverInfo, s: &StepInfo, a: &Acc, m: &mut Motion, reset: [f32; 4]) -> i32 {
    let ty = m.byte(8);
    if !matches!(ty, 1 | 7) && ty <= 9 {
        let mut lw = [0.0f32; 3];
        let (v, r): ([f32; 4], [f32; 4]);
        let a4 = |o| get4(&a.0, o);
        match ty {
            0 | 4 | 8 => {
                if ty != 4 {
                    let l = [(1.0 / m.f(0xc0)) * a.f(0x20), a.f(0x24) * (1.0 / m.f(0xc4)), a.f(0x28) * (1.0 / m.f(0xc8))];
                    lw = rot(m, l);
                }
                put4(m, 0xd0, a4(0x10));
                let e = rot(m, [a.f(0x20), a.f(0x24), a.f(0x28)]);
                put4(m, 0xe0, [e[0], e[1], e[2], 0.0]);
                let w = rot(m, [a.f(0x50), a.f(0x54), a.f(0x58)]);
                v = a4(0x40);
                r = [w[0], w[1], w[2], 0.0];
            }
            5 => {
                put4(m, 0xd0, a4(0x40));
                put4(m, 0xe0, a4(0x50));
                let w = rot(m, [a.f(0x50), a.f(0x54), a.f(0x58)]);
                v = a4(0x40);
                r = [w[0], w[1], w[2], 0.0];
            }
            3 => {
                put4(m, 0xd0, a4(0x40));
                put4(m, 0xe0, a4(0x50));
                v = a4(0x40);
                r = a4(0x50);
            }
            2 | 9 => {
                put4(m, 0xd0, a4(0x10));
                put4(m, 0xe0, a4(0x20));
                v = a4(0x40);
                r = a4(0x50);
            }
            _ => {
                v = get4(&m.0, 0xd0);
                r = get4(&m.0, 0xe0);
            }
        }
        let (mut v, mut r) = if finite3(&v) && finite3(&r) { (v, r) } else { (reset, reset) };
        let pos = get4(&m.0, 0x60);
        put4(m, 0x50, pos);
        m.set(0x5c, s.t0);
        let sp = v;
        let speed2 = ((sp[2] * sp[2]) + (sp[1] * sp[1])) + (sp[0] * sp[0]);
        let lim = limit(m.byte(0xbc));
        if lim * lim < speed2 {
            let k = lim / speed2.sqrt();
            for x in &mut v {
                *x *= k;
            }
        }
        for i in 0..3 {
            m.set(0x60 + 4 * i, (v[i] * s.dt) + pos[i]);
        }
        m.set(0x6c, s.inv_dt);
        let q = get4(&m.0, 0x80);
        put4(m, 0x70, q);
        let h = s.dt * 0.5;
        let mut av = [r[0] * h, r[1] * h, r[2] * h];
        let mut f1 = (((av[2] * av[2]) + (av[1] * av[1])) + (av[0] * av[0])) * C0;
        let mut f2 = limit(m.byte(0xbd)) * s.dt;
        if MAX_ROT < f2 {
            f2 = MAX_ROT;
        }
        if f2 * f2 < f1 {
            let k = f2 / f1.sqrt();
            for x in &mut r {
                *x *= k;
            }
            for x in &mut av {
                *x *= k;
            }
            f1 = f2 * f2;
        }
        let f1sq = f1 * f1;
        let c = ((1.0 - f1 * C1) - f1sq * C2) - (f1sq * f1) * C3;
        let p = quat_mul([av[0], av[1], av[2], c], q);
        let n2 = (((p[3] * p[3]) + (p[2] * p[2])) + (p[1] * p[1])) + (p[0] * p[0]);
        let k = if n2 == 0.0 { 0.0 } else { 1.0 / n2.sqrt() };
        m.set(0xa0, av[0] * 2.0);
        m.set(0xa4, av[1] * 2.0);
        m.set(0xa8, av[2] * 2.0);
        m.set(0xac, f1.sqrt() * std::f32::consts::PI);
        let nq = [k * p[0], p[1] * k, p[2] * k, k * p[3]];
        put4(m, 0x80, nq);
        let rm = quat_to_matrix(nq);
        for (i, row) in rm.iter().enumerate() {
            put4(m, 0x10 + 0x10 * i, *row);
        }
        let (cx, cy, cz) = (m.f(0x90), m.f(0x94), m.f(0x98));
        let np = get4(&m.0, 0x60);
        for i in 0..3 {
            m.set(0x40 + 4 * i, np[i] - (((rm[2][i] * cz) + (rm[1][i] * cy)) + (rm[0][i] * cx)));
        }
        m.set(0x4c, np[3]);
        if ty == 8 {
            put4(m, 0xd0, a4(0x10));
            let n = |o: usize| m.f(0x10 + o);
            let bz = (((lw[1] * n(0x24)) + (lw[2] * n(0x28))) + (lw[0] * n(0x20))) * m.f(0xc8);
            let by = (((n(0x18) * lw[2]) + (n(0x14) * lw[1])) + (n(0x10) * lw[0])) * m.f(0xc4);
            let bx = (((n(0x04) * lw[1]) + (n(0x08) * lw[2])) + (lw[0] * n(0x00))) * m.f(0xc0);
            let e = rot(m, [bx, by, bz]);
            put4(m, 0xe0, [e[0], e[1], e[2], 0.0]);
        }
    }
    clamp_velocities(m, reset);
    deactivation(si, m)
}

fn clamp_velocities(m: &mut Motion, reset: [f32; 4]) {
    let d = get4(&m.0, 0xd0);
    let e = get4(&m.0, 0xe0);
    let lin2 = (d[2] * d[2]) + ((d[1] * d[1]) + (d[0] * d[0]));
    let ang2 = (e[2] * e[2]) + ((e[1] * e[1]) + (e[0] * e[0]));
    let ll = limit(m.byte(0xbc));
    let la = limit(m.byte(0xbd));
    if ll * ll < lin2 || lin2.is_nan() {
        let k = ll / lin2.sqrt();
        let nd = d.map(|x| x * k);
        put4(m, 0xd0, if lin2.is_nan() { reset } else { nd });
    }
    if la * la < ang2 || ang2.is_nan() {
        let k = la / ang2.sqrt();
        let ne = e.map(|x| x * k);
        put4(m, 0xe0, if k.is_nan() { reset } else { ne });
    }
}

/// Tail of `0x656de0`: the counter at `+9` picks a sample slot every 4 and 16 steps; the slot keeps the largest energy, the position and the packed quaternion of the
/// last reference, and a history word (`+0xa`, `+0xc`) that counts steps spent within the class thresholds. Result: the larger of the two counters.
fn deactivation(si: &SolverInfo, m: &mut Motion) -> i32 {
    let cnt = m.byte(9) as u32 + 1;
    m.set_byte(9, cnt as u8);
    let slot = if cnt & 3 != 0 {
        None
    } else if cnt & 0xf != 0 {
        Some(0)
    } else if cnt == 0x100 {
        m.set_byte(9, 0xff);
        None
    } else {
        m.set_byte(9, 0);
        Some(1)
    };
    if let Some(i) = slot {
        let thr = m.f(0xb0);
        let w = if 1.0 < thr { 1.0 } else { thr };
        let d = get4(&m.0, 0xd0);
        let e = get4(&m.0, 0xe0);
        let ang2 = (e[2] * e[2]) + ((e[1] * e[1]) + (e[0] * e[0]));
        let lin2 = (d[2] * d[2]) + ((d[1] * d[1]) + (d[0] * d[0]));
        let v2 = (w * (ang2 * w)) + lin2;
        let old = m.f(0xfc + 16 * i);
        m.set(0xfc + 16 * i, if old > v2 { old } else { v2 });
        let rec = 0x64 + 28 * m.byte(0xbe) as usize;
        let r = 0xf0 + 16 * i;
        let dx = m.f(r) - m.f(0x60);
        let dy = m.f(r + 4) - m.f(0x64);
        let dz = m.f(r + 8) - m.f(0x68);
        let moved = if (dx * dx) + ((dy * dy) + (dz * dz)) > si.f(rec + 0x10 + 4 * i) {
            true
        } else {
            let p = m.0[0x110 / 4 + i];
            let u = |k: u32| (((p >> (8 * k)) & 0xff) as i32 - 0x80) as f32 * QUANT;
            let q = |k: usize| m.f(0x80 + 4 * k);
            let (d0, d1, d2, d3) = (u(0) - q(0), u(1) - q(1), u(2) - q(2), u(3) - q(3));
            let hw = (si.0[(rec + 0x18 + 2 * i) / 4] >> (16 * (((rec + 0x18 + 2 * i) / 2) % 2))) & 0xffff;
            let sum = (((d1 * d1) + ((d2 * d2) + (d3 * d3))) + (d0 * d0)) > f32::from_bits(hw << 16);
            sum
        };
        let b = si.byte(0x125 + i) as u16;
        let wo = 0xa + 2 * i;
        let c = (m.byte(wo) & 0x7f) as u16;
        let word = if moved {
            let pos = get4(&m.0, 0x60);
            put4(m, r, [pos[0], pos[1], pos[2], 0.0]);
            let q = get4(&m.0, 0x80);
            m.0[0x110 / 4 + i] = pack_quat(q);
            (((b << 7) | c) << 7) as u16
        } else {
            let n = c - (c >> 6) + 1;
            n | (((b << 7) | c) << 7)
        };
        m.set_byte(wo, word as u8);
        m.set_byte(wo + 1, (word >> 8) as u8);
    }
    (m.byte(0xc) & 0x7f).max(m.byte(0xa) & 0x7f) as i32
}


/// Pose and velocities of one body, world frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BodyState {
    pub pos: [f32; 3],
    pub quat: [f32; 4],
    pub lin: [f32; 3],
    pub ang: [f32; 3],
}

/// `max(0, 1 - c dt)`, the damping the exe applies to the velocities before the solver adds the gravity (`0x6568f0`).
pub fn damping_factor(c: f32, dt: f32) -> f32 {
    factor(c, dt)
}

/// Integration of one dynamic body (motion type 4, the chassis) or keyframed body (type 6) by `0x656de0` with the solved velocities standing for both the final
/// and the averaged ones (the crate solves once per step, the exe averages 8 sub-steps). The deactivation bookkeeping is not carried between calls.
pub fn step_body(b: &BodyState, dt: f32, keyframed: bool) -> BodyState {
    let mut m = Motion::filled(0);
    m.set_byte(8, if keyframed { 6 } else { 4 });
    let rm = quat_to_matrix(b.quat);
    for (i, row) in rm.iter().enumerate() {
        put4(&mut m, 0x10 + 0x10 * i, *row);
    }
    put4(&mut m, 0x80, b.quat);
    put4(&mut m, 0x60, [b.pos[0], b.pos[1], b.pos[2], 0.0]);
    put4(&mut m, 0xd0, [b.lin[0], b.lin[1], b.lin[2], 0.0]);
    put4(&mut m, 0xe0, [b.ang[0], b.ang[1], b.ang[2], 0.0]);
    m.set_byte(0xbc, 127);
    m.set_byte(0xbd, 127);
    let s = StepInfo { t0: 0.0, t1: dt, dt, inv_dt: 1.0 / dt };
    let mut a = Acc::filled(0);
    if !keyframed {
        accumulate(&s, &mut m, &mut a);
        for k in 0..4 {
            a.0[0x40 / 4 + k] = a.0[0x10 / 4 + k];
            a.0[0x50 / 4 + k] = a.0[0x20 / 4 + k];
        }
    }
    integrate_one(&SolverInfo::filled(0), &s, &a, &mut m, RESET_VEC);
    let g = |o: usize| [m.f(o), m.f(o + 4), m.f(o + 8)];
    BodyState { pos: g(0x60), quat: get4(&m.0, 0x80), lin: g(0xd0), ang: g(0xe0) }
}

#[cfg(test)]
pub(crate) mod golden {
    use super::*;
    use std::collections::HashMap;

    pub type Row = HashMap<String, u32>;

    pub fn parse(l: &str) -> (Row, Row) {
        let kv = |s: &str| s.split_whitespace().map(|t| t.split_once('=').map(|(k, v)| (k.to_string(), u32::from_str_radix(v, 16).unwrap())).unwrap()).collect();
        let (i, o) = l.strip_prefix("in ").unwrap().split_once(" => ").unwrap();
        (kv(i), kv(o))
    }

    /// Input keys of the golden files: float vectors `<key>.<lane>` at the offsets of the motion image.
    pub const FIELDS: [(&str, usize, usize); 13] = [
        ("frot", 0x10, 12),
        ("forg", 0x40, 4),
        ("fprev", 0x50, 4),
        ("fpos", 0x60, 4),
        ("fpq", 0x70, 4),
        ("fquat", 0x80, 4),
        ("fcom", 0x90, 4),
        ("fb0", 0xb0, 1),
        ("fdamp", 0xb4, 2),
        ("fim", 0xc0, 4),
        ("fvel", 0xd0, 4),
        ("fang", 0xe0, 4),
        ("fstep", 0, 0),
    ];

    pub fn motion(i: &Row) -> (Motion, StepInfo) {
        let mut m = Motion::filled(0);
        for (k, off, n) in FIELDS {
            for l in 0..n {
                let key = if n == 1 { k.to_string() } else { format!("{k}.{l}") };
                m.0[off / 4 + l] = i[&key];
            }
        }
        m.0[2] = i["itype"];
        m.set_byte(0xbe, i["ibe"] as u8);
        if let Some(l) = i.get("ilimits") {
            m.set_byte(0xbc, *l as u8);
            m.set_byte(0xbd, (*l >> 8) as u8);
        }
        let st = |l: usize| f32::from_bits(i[&format!("fstep.{l}")]);
        (m, StepInfo { t0: st(0), t1: st(1), dt: st(2), inv_dt: st(3) })
    }
}

#[cfg(test)]
mod tests {
    use super::golden::*;
    use super::*;

    #[test]
    fn accumulators_replay_the_executable() {
        let text = include_str!("../../../specs/data/vehicle-golden-accumulators.tsv");
        let mut bad = 0;
        for (n, l) in text.lines().enumerate() {
            let (i, o) = parse(l);
            let (mut m, s) = motion(&i);
            let mut a = Acc::filled(ACC_FILL);
            accumulate(&s, &mut m, &mut a);
            for (k, want) in &o {
                let off = usize::from_str_radix(&k[1..], 16).unwrap_or(0);
                let got = match &k[..1] {
                    "a" => a.0[off / 4],
                    "m" => m.0[off / 4],
                    _ => continue,
                };
                if got != *want {
                    bad += 1;
                    if bad < 30 {
                        eprintln!("row {n} type {} {k}: got {got:08x} want {want:08x}", i["itype"]);
                    }
                }
            }
        }
        assert_eq!(bad, 0);
    }

    #[test]
    fn integrate_replays_the_executable() {
        let text = include_str!("../../../specs/data/vehicle-golden-integrate.tsv");
        let (mut bad, mut levels) = (0, std::collections::BTreeSet::new());
        for (n, l) in text.lines().enumerate() {
            let (i, o) = parse(l);
            let (mut m, st) = motion(&i);
            let mut a = Acc::filled(0);
            for (key, off) in [("facc10", 0x10), ("facc20", 0x20), ("facc40", 0x40), ("facc50", 0x50)] {
                for k in 0..4 {
                    a.0[off / 4 + k] = i[&format!("{key}.{k}")];
                }
            }
            for k in 0..2 {
                m.0[(0xa + 2 * k) / 4] &= !(0xffff << (8 * ((0xa + 2 * k) % 4)));
                m.0[(0xa + 2 * k) / 4] |= i[&format!("ihist.{k}")] << (8 * ((0xa + 2 * k) % 4));
                for j in 0..4 {
                    m.0[(0xf0 + 16 * k) / 4 + j] = i[&format!("fref{k}.{j}")];
                }
                m.0[0x110 / 4 + k] = i[&format!("iq.{k}")];
            }
            m.set_byte(9, i["icnt"] as u8);
            let mut si = SolverInfo::filled(0);
            let rec = 0x64 + 28 * i["ibe"] as usize;
            for k in 0..2 {
                si.0[(rec + 0x10 + 4 * k) / 4] = i[&format!("sipos.{k}")];
                let off = rec + 0x18 + 2 * k;
                si.0[off / 4] |= i[&format!("siq.{k}")] << (8 * (off % 4));
                si.set_byte(0x125 + k, i[&format!("sib.{k}")] as u8);
            }
            let ret = integrate_one(&si, &st, &a, &mut m, RESET_VEC);
            levels.insert(ret);
            for (k, want) in &o {
                let got = if k == "ret" { ret as u32 } else { m.0[usize::from_str_radix(&k[1..], 16).unwrap() / 4] };
                if got != *want {
                    bad += 1;
                    if bad < 40 {
                        eprintln!("row {n} type {} {k}: got {got:08x} want {want:08x}", i["itype"]);
                    }
                }
            }
        }
        eprintln!("levels seen {levels:?}");
        assert_eq!(bad, 0);
    }
}
