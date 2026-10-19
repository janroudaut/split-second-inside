//! The island solver `0x6bf460(solverInfo, stream, accumulators, results)` of the exe (docs/25 sections 15.4 and 16.4): the schema interpreter of Havok 5.5's
//! `hkSolve`. x87 code at 24-bit precision: every operation rounds to `f32` in the operand order of the code (SSA lifted by `tools/vehicle/ssa.py`, control flow
//! read from the disassembly). Replayed bit for bit by `specs/data/vehicle-golden-solve-*.tsv`. Not wired into `World`.
//!
//! Ported here: the first pass over the accumulators, the sweep loop, the end-of-step pass of the three accumulator kinds (full, keyframed or fixed, character). The row
//! handlers are in [`rows`](self) as far as `rows_done` in docs/25 section 16.4 says.

use crate::hksolve_joint as joint;
use crate::island::{Acc, SolverInfo, RESET_VEC};

/// `0xd7a680`: four words no code of the exe writes (BSS, so zero **[inf]**), added to the linear velocities of the keyframed and character accumulators at the end of a
/// step in place of the gravity part.
pub const ZERO_VEC: [f32; 4] = [0.0; 4];

/// The status byte `ah` after `fcom a, b`: C0 when `a < b`, C3 when equal, C0 + C2 + C3 when unordered.
pub fn fcom(a: f32, b: f32) -> u8 {
    if a.is_nan() || b.is_nan() {
        0x45
    } else if a < b {
        0x01
    } else if a == b {
        0x40
    } else {
        0
    }
}

/// `jp` after `test ah, mask`: an even number of bits set.
pub fn jp(ah: u8, mask: u8) -> bool {
    (ah & mask).count_ones() % 2 == 0
}

/// Accumulator kinds, the byte at `+0`.
pub const KIND_FULL: u8 = 0;
pub const KIND_FIXED: u8 = 1;
pub const KIND_CHARACTER: u8 = 2;
pub const KIND_END: u8 = 3;

fn set4(a: &mut Acc, off: usize, v: [f32; 4]) {
    for k in 0..4 {
        a.set(off + 4 * k, v[k]);
    }
}

/// `|x| < 1e6` on the three first lanes of both velocities (a NaN fails); the fourth lanes are loaded and compared but left out by the final `and 0xe`.
fn sane(a: &Acc) -> bool {
    [0x10, 0x20].iter().all(|&o| (0..3).all(|k| a.f(o + 4 * k).abs() < 1.0e6))
}

/// The class limits of the end pass for kinds 0 and 2 (`0x6c5780` and `0x6c507d`), on the velocities `+0x10` / `+0x20`: the measure
/// `m_i = rec1 |w_i| + rec0 |v_i|` per lane (taken **before** the sanity test), insane velocities replaced by the reset vector, then when the three first measures are within
/// `si[0]` the velocities are cleared if they are within `rec3` as well and scaled by `rec2` otherwise (`rec` = `si + 0x64 + 28 class`, class = dword at `+4`).
fn class_limit(si: &SolverInfo, a: &mut Acc) {
    let rec = 0x64 + 28 * a.0[1] as usize;
    let (r0, r1, r2, r3) = (si.f(rec), si.f(rec + 4), si.f(rec + 8), si.f(rec + 12));
    let t = si.f(0);
    let m: Vec<f32> = (0..4).map(|k| (r1 * a.f(0x20 + 4 * k).abs()) + (r0 * a.f(0x10 + 4 * k).abs())).collect();
    if !sane(a) {
        set4(a, 0x10, RESET_VEC);
        set4(a, 0x20, RESET_VEC);
    }
    let within = |lim: f32| (0..3).all(|k| matches!(fcom(m[k], lim), 0x01 | 0x40));
    if within(t) {
        if within(r3) {
            set4(a, 0x10, [0.0; 4]);
            set4(a, 0x20, [0.0; 4]);
        } else {
            for o in [0x20, 0x10] {
                for k in 0..4 {
                    a.set(o + 4 * k, r2 * a.f(o + 4 * k));
                }
            }
        }
    }
}

/// The blend of the end pass (`0x6c5545`, `0x6c5c87`): `d = v - s`, `s += k d` on the eight lanes; on the last step the sums are scaled by `scale` and the velocities
/// become `d`, otherwise they become `d + s` (the linear ones plus `lin_add`).
fn blend(a: &mut Acc, k: f32, last: bool, scale: f32, lin_add: [f32; 4]) {
    let mut d = [0.0f32; 8];
    for i in 0..8 {
        let o = if i < 4 { 0x10 + 4 * i } else { 0x20 + 4 * (i - 4) };
        d[i] = a.f(o) - a.f(0x40 + 4 * i);
    }
    for i in 0..8 {
        let s = (k * d[i]) + a.f(0x40 + 4 * i);
        a.set(0x40 + 4 * i, if last { s * scale } else { s });
        let o = if i < 4 { 0x10 + 4 * i } else { 0x20 + 4 * (i - 4) };
        let v = if last { d[i] } else if i < 4 { (d[i] + s) + lin_add[i] } else { d[i] + s };
        a.set(o, v);
    }
}

/// `0x6bf460`. `accs[0]` is the zero accumulator of kind 1 that `0x6544f0` puts in front of the bodies, the last one has kind 3; `stream` holds the schema stream (empty
/// here: the first byte must be 0). Returns `true` like the exe (it returns 0 only when the gate `byte [0xd7bff8]` / `0x6e29b0(0)` fails, **[?]**).
/// Number of result floats an element of each type advances the cursor by (the byte table at `0xd2f590`; 255 for the types that never occur).
pub const RESULT_COUNT: [u8; 29] = [255, 255, 255, 255, 255, 1, 1, 1, 2, 3, 1, 1, 1, 2, 3, 1, 1, 1, 1, 2, 2, 3, 4, 0, 0, 255, 255, 255, 255];

fn ew(s: &[u8], p: usize, k: usize) -> u32 {
    u32::from_le_bytes([s[p + 4 * k], s[p + 4 * k + 1], s[p + 4 * k + 2], s[p + 4 * k + 3]])
}

pub(crate) fn ef(s: &[u8], p: usize, k: usize) -> f32 {
    f32::from_le_bytes([s[p + 4 * k], s[p + 4 * k + 1], s[p + 4 * k + 2], s[p + 4 * k + 3]])
}

fn add3(a: &mut Acc, off: usize, v: [f32; 3]) {
    for k in 0..3 {
        a.set(off + 4 * k, a.f(off + 4 * k) + v[k]);
    }
}

/// Residual of the row whose twelve words start at word `w0` of the element: `rhs - J (vA - vB) - angA wA - angB wB` summed per axis then over the axes.
fn residual(ca: &Acc, cb: &Acc, s: &[u8], p: usize, w0: usize) -> f32 {
    let e = |k| ef(s, p, w0 + k);
    let dv = [ca.f(0x10) - cb.f(0x10), ca.f(0x14) - cb.f(0x14), ca.f(0x18) - cb.f(0x18)];
    let t1 = [ca.f(0x20) * e(4), ca.f(0x24) * e(5), ca.f(0x28) * e(6)];
    let t2 = [e(8) * cb.f(0x20), cb.f(0x24) * e(9), cb.f(0x28) * e(10)];
    let t3 = [e(0) * dv[0], e(1) * dv[1], e(2) * dv[2]];
    let w: Vec<f32> = (0..3).map(|i| (t2[i] + t1[i]) + t3[i]).collect();
    e(3) - ((w[0] + w[1]) + w[2])
}

/// The impulse `lam` of the row at word `w0`: velocities of A plus and of B minus `J lam invMass`, angular ones plus `angular Jacobian * (lam invInertia)`.
fn apply(ca: &mut Acc, cb: &mut Acc, s: &[u8], p: usize, w0: usize, lam: f32) {
    let e = |k| ef(s, p, w0 + k);
    let pa = [0, 1, 2, 3].map(|k| lam * ca.f(0x30 + 4 * k));
    let pb = [0, 1, 2, 3].map(|k| lam * cb.f(0x30 + 4 * k));
    add3(ca, 0x10, [e(0) * pa[3], e(1) * pa[3], e(2) * pa[3]]);
    let lb = [e(0) * pb[3], e(1) * pb[3], e(2) * pb[3]];
    for k in 0..3 {
        cb.set(0x10 + 4 * k, cb.f(0x10 + 4 * k) - lb[k]);
    }
    add3(ca, 0x20, [e(4) * pa[0], e(5) * pa[1], e(6) * pa[2]]);
    add3(cb, 0x20, [e(8) * pb[0], e(9) * pb[1], e(10) * pb[2]]);
}

/// Element types 0x13 and 0x14 (`0x6bf61e` and the copy at `0x6c0077`, 0x70 bytes): two rows (words 0..11 and 12..23, as above, with word 7 / 19 the effective
/// inverse mass of the row alone and word 11 / 23 / 24 the diagonal and off-diagonal terms of the coupled 2 x 2 block). The coupled impulses
/// `(k11 r1 + k12 r2, k22 r2 + k12 r1)` are applied when both are positive; otherwise one row alone: row 1 when row 2 was the failing one, and in the other
/// case row 2 if its own impulse is positive (or NaN), else row 1 if its own impulse is positive.
fn row_pair(accs: &mut [Acc], (a, b): (usize, usize), s: &[u8], p: usize, res: &mut [f32], r: usize) {
    let (mut ca, mut cb) = (accs[a].clone(), accs[b].clone());
    let e = |k| ef(s, p, k);
    let (r1, r2) = (residual(&ca, &cb, s, p, 0), residual(&ca, &cb, s, p, 12));
    let l1u = (e(11) * r1) + (r2 * e(24));
    let l2u = (e(23) * r2) + (r1 * e(24));
    let skip = |l: f32| fcom(l, 0.0) & 0x41 != 0;
    let (mut one, mut two) = (None, None);
    let row1_alone = |r1: f32| {
        let l = r1 * e(7);
        if skip(l) { None } else { Some(l) }
    };
    if !skip(l1u) {
        if !skip(l2u) {
            one = Some(l1u);
            two = Some(l2u);
        } else {
            one = row1_alone(r1);
        }
    } else {
        let l2 = r2 * e(19);
        if jp(fcom(l2, 0.0), 0x41) {
            two = Some(l2);
        } else {
            one = row1_alone(r1);
        }
    }
    if let Some(l) = one {
        apply(&mut ca, &mut cb, s, p, 0, l);
        res[r] += l;
    }
    if let Some(l) = two {
        apply(&mut ca, &mut cb, s, p, 12, l);
        res[r + 1] += l;
    }
    accs[a] = ca;
    accs[b] = cb;
}

/// Element type 0x15 (`0x6c1aa3`, 0x70 bytes, 3 results): the two coupled rows of a friction block (words as for 0x13, `24` the off-diagonal term, `25` the friction
/// coefficient) with a circular cone: when `mu^2 < la^2 + lb^2` both impulses are scaled by `sqrt(mu^2 / (lb^2 + la^2))`, which is stored as the third result (1 otherwise).
fn row_friction2(accs: &mut [Acc], (a, b): (usize, usize), s: &[u8], p: usize, res: &mut [f32], r: usize) {
    let (mut ca, mut cb) = (accs[a].clone(), accs[b].clone());
    let e = |k| ef(s, p, k);
    let (r1, r2) = (residual(&ca, &cb, s, p, 0), residual(&ca, &cb, s, p, 12));
    let la = (e(11) * r1) + (r2 * e(24));
    let lb = (r2 * e(23)) + (r1 * e(24));
    let mu2 = e(25) * e(25);
    let sum = (lb * lb) + (la * la);
    let (l1, l2, k) = if jp(fcom(mu2, sum), 0x05) {
        (la, lb, 1.0)
    } else {
        let k = (mu2 / sum).sqrt();
        (k * la, k * lb, k)
    };
    apply(&mut ca, &mut cb, s, p, 0, l1);
    apply(&mut ca, &mut cb, s, p, 12, l2);
    res[r] += l1;
    res[r + 1] += l2;
    res[r + 2] = k;
    accs[a] = ca;
    accs[b] = cb;
}

/// Element type 0x16 (`0x6c11b0`, 0x90 bytes, 4 results): the friction block of 0x15 plus a third, angular row (words 24..26 and 28..30 its Jacobians, 27 its
/// effective inverse mass, 31 its right-hand side, 32 the coupling term, 33 the friction coefficient, 34 a factor of the third impulse). The cone is a sphere over the three impulses;
/// when `mu^2 < (l1^2 + l2^2) + l3^2` they are scaled by `(1 / sqrt(sum)) mu`, stored as the fourth result (1 otherwise).
fn row_friction3(accs: &mut [Acc], (a, b): (usize, usize), s: &[u8], p: usize, res: &mut [f32], r: usize) {
    let (mut ca, mut cb) = (accs[a].clone(), accs[b].clone());
    let e = |k| ef(s, p, k);
    let (r1, r2) = (residual(&ca, &cb, s, p, 0), residual(&ca, &cb, s, p, 12));
    let ax = (e(28) * cb.f(0x20)) + (ca.f(0x20) * e(24));
    let ay = (cb.f(0x24) * e(29)) + (ca.f(0x24) * e(25));
    let az = (cb.f(0x28) * e(30)) + (ca.f(0x28) * e(26));
    let r3 = e(31) - ((ax + ay) + az);
    let la = (e(11) * r1) + (r2 * e(32));
    let lb = (r2 * e(23)) + (r1 * e(32));
    let lt = e(27) * r3;
    let mu2 = e(33) * e(33);
    let sum = ((la * la) + (lb * lb)) + (lt * lt);
    let (l1, l2, l3, k) = if jp(fcom(mu2, sum), 0x05) {
        (la, lb, e(34) * lt, 1.0)
    } else {
        let k = (1.0 / sum.sqrt()) * e(33);
        (la * k, k * lb, e(34) * (lt * k), k)
    };
    apply(&mut ca, &mut cb, s, p, 0, l1);
    apply(&mut ca, &mut cb, s, p, 12, l2);
    let pa = [0, 1, 2].map(|i| l3 * ca.f(0x30 + 4 * i));
    let pb = [0, 1, 2].map(|i| l3 * cb.f(0x30 + 4 * i));
    add3(&mut ca, 0x20, [e(24) * pa[0], e(25) * pa[1], e(26) * pa[2]]);
    add3(&mut cb, 0x20, [e(28) * pb[0], e(29) * pb[1], e(30) * pb[2]]);
    res[r] += l1;
    res[r + 1] += l2;
    res[r + 2] += l3;
    res[r + 3] = k;
    accs[a] = ca;
    accs[b] = cb;
}

/// Element types 0xf and 0x10 (`0x6c06f1`, 0x30 bytes), and 0x11 and 0x12 (`0x6c0a40`, `bounded`): one row; nothing is applied when the residual is negative, and
/// for the bounded type the impulse is limited so that the accumulated one (the previous content of the result word) stays within word 11.
/// Words: `0..2` linear Jacobian (the type is in the low byte of word 0), `3` right-hand side, `4..6` angular Jacobian of A, `7` effective inverse mass,
/// `8..10` angular Jacobian of B, `11` upper bound.
fn row_normal(accs: &mut [Acc], (a, b): (usize, usize), s: &[u8], p: usize, res: &mut [f32], r: usize, bounded: bool) {
    let (mut ca, mut cb) = (accs[a].clone(), accs[b].clone());
    let e = |k| ef(s, p, k);
    let resid = residual(&ca, &cb, s, p, 0);
    if !(resid < 0.0) {
        let mut lam = resid * e(7);
        if bounded {
            let acc = res[r];
            if e(11) < acc + lam {
                lam = e(11) - acc;
            }
        }
        apply(&mut ca, &mut cb, s, p, 0, lam);
        res[r] += lam;
    }
    accs[a] = ca;
    accs[b] = cb;
}

/// One sweep over the stream (`0x6bf5e0`): a header (type 1) selects the pair of accumulators, the elements follow, type 0 ends the sweep.
fn sweep(si: &SolverInfo, step: usize, accs: &mut [Acc], stream: &[u8], res: &mut [f32]) {
    let (mut p, mut r) = (0usize, 0usize);
    let mut pair = (0usize, 0usize);
    if stream[0] == 0 {
        return;
    }
    loop {
        let ty = stream[p] as i8;
        match ty {
            0 => return,
            1 => {
                pair = (u16::from_le_bytes([stream[p + 4], stream[p + 5]]) as usize, u16::from_le_bytes([stream[p + 6], stream[p + 7]]) as usize);
                p += 0x10;
                continue;
            }
            2 => p += u32::from_le_bytes([stream[p + 4], stream[p + 5], stream[p + 6], stream[p + 7]]) as usize,
            3 => p += 0x10,
            0xf..=0x12 => {
                row_normal(accs, pair, stream, p, res, r, ty >= 0x11);
                p += 0x30;
                r += RESULT_COUNT[ty as usize] as usize;
            }
            0x13 | 0x14 => {
                row_pair(accs, pair, stream, p, res, r);
                p += 0x70;
                r += RESULT_COUNT[ty as usize] as usize;
            }
            0x15 => {
                row_friction2(accs, pair, stream, p, res, r);
                p += 0x70;
                r += RESULT_COUNT[ty as usize] as usize;
            }
            0x16 => {
                row_friction3(accs, pair, stream, p, res, r);
                p += 0x90;
                r += RESULT_COUNT[ty as usize] as usize;
            }
            5..=14 => {
                match ty {
                    5 => joint::row_5(accs, pair, stream, p, res, r, si),
                    6 => joint::row_6(accs, pair, stream, p, res, r, si),
                    7 => joint::row_7(accs, pair, stream, p, res, r, si),
                    8 => joint::row_8(accs, pair, stream, p, res, r, si),
                    9 => joint::row_9(accs, pair, stream, p, res, r, si),
                    10 => joint::row_10(accs, pair, stream, p, res, r, si),
                    11 => joint::row_11(accs, pair, stream, p, res, r, si),
                    12 => joint::row_12(accs, pair, stream, p, res, r, si),
                    13 => joint::row_13(accs, pair, stream, p, res, r, si),
                    _ => joint::row_14(accs, pair, stream, p, res, r, si),
                }
                p += crate::export::ELEMENT_SIZE[ty as usize] as usize;
                r += RESULT_COUNT[ty as usize] as usize;
            }
            23 => {
                for (k, off) in [0x30, 0x34, 0x38, 0x3c].into_iter().enumerate() {
                    accs[pair.0].set(off, ef(stream, p, k));
                    accs[pair.1].set(off, ef(stream, p, 4 + k));
                }
                p += 0x20;
            }
            24 => {
                let sel = if ew(stream, p, 4) != 0 { pair.1 } else { pair.0 };
                let sc = si.f(0x30) * step as f32;
                let w = [ef(stream, p, 0), ef(stream, p, 1), ef(stream, p, 2), ef(stream, p, 3)];
                let kick = [w[0] * sc, sc * w[1], w[2] * sc, sc * w[3]];
                let a = &mut accs[sel];
                for k in 0..4 {
                    a.set(0x10 + 4 * k, w[k] + a.f(0x10 + 4 * k));
                }
                for k in 0..4 {
                    a.set(0x10 + 4 * k, kick[k] + a.f(0x10 + 4 * k));
                }
                for k in 0..4 {
                    a.set(0x40 + 4 * k, kick[k] + a.f(0x40 + 4 * k));
                }
                p += 0x20;
            }
            _ => panic!("element type {ty:#x}: not ported"),
        }
    }
}

pub fn solve(si: &SolverInfo, accs: &mut [Acc], stream: &[u8], res: &mut [f32]) -> bool {
    let steps = si.0[0x114 / 4] as i32;
    let micro = si.0[0x118 / 4] as i32;
    let g = [si.f(0x10), si.f(0x14), si.f(0x18), si.f(0x1c)];
    for a in accs.iter_mut() {
        match a.byte(0) {
            KIND_FULL => {
                for k in 0..8 {
                    a.set(0x40 + 4 * k, 0.0);
                }
                for k in 0..4 {
                    a.set(0x10 + 4 * k, a.f(0x10 + 4 * k) + g[k]);
                }
            }
            KIND_END => break,
            _ => {
                for k in 0..8 {
                    a.set(0x40 + 4 * k, 0.0);
                }
            }
        }
    }
    if steps <= 0 {
        return true;
    }
    let scale = si.f(0x120) * si.f(0x40);
    let k = si.f(0x30);
    for step in 0..steps {
        for _ in 0..micro.max(1) {
            sweep(si, step as usize, accs, stream, res);
        }
        let last = step == steps - 1;
        for a in accs.iter_mut() {
            match a.byte(0) {
                KIND_FULL => {
                    class_limit(si, a);
                    blend(a, k, last, scale, g);
                }
                KIND_CHARACTER => {
                    class_limit(si, a);
                    blend(a, k, last, scale, ZERO_VEC);
                }
                KIND_END => break,
                _ => blend(a, k, last, scale, ZERO_VEC),
            }
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::island::golden::{parse, Row};

    const PAT: u32 = 0xA5A5_A5A5;

    /// Solver info and accumulators of a row of the golden files, as `golden_island._solver_env` writes them.
    /// Equal words, or two NaNs: the interpreter does not model the payload a NaN operand passes on (the type byte sits in the low bits of the first word of an element).
    fn same(a: u32, b: u32) -> bool {
        a == b || (f32::from_bits(a).is_nan() && f32::from_bits(b).is_nan())
    }

    pub(crate) fn image(i: &Row) -> (SolverInfo, Vec<Acc>) {
        let mut si = SolverInfo::filled(PAT);
        si.0[0x114 / 4] = i["isteps.0"];
        si.0[0x118 / 4] = i["isteps.1"];
        si.0[0] = i["fsi0"];
        for k in 0..4 {
            si.0[0x10 / 4 + k] = i[&format!("fsig.{k}")];
        }
        for (k, off) in [0x30, 0x40, 0x120].into_iter().enumerate() {
            si.0[off / 4] = i[&format!("fsik.{k}")];
        }
        for c in 0..4 {
            for k in 0..4 {
                si.0[(0x64 + 28 * c) / 4 + k] = i[&format!("frec.{}", 4 * c + k)];
            }
        }
        let n = i.get("nbody").map_or(2, |&n| n as usize);
        let mut accs = vec![Acc::filled(PAT); n + 2];
        accs[0].set_byte(0, 1);
        accs[n + 1].set_byte(0, 3);
        for b in 1..=n {
            let a = &mut accs[b];
            a.0[0] = (a.0[0] & !0xffff) | (i[&format!("ib{b}.0")] & 0xff) | (i[&format!("ib{b}.2")] << 8);
            a.0[1] = i[&format!("ib{b}.1")];
            for off in [0x10, 0x20] {
                for k in 0..4 {
                    a.0[off / 4 + k] = i[&format!("fb{b}_{off:x}.{k}")];
                }
            }
            for k in 0..8 {
                a.0[0x40 / 4 + k] = 0; // overwritten by the first pass; the golden file sets random sums
            }
            if let Some(inv) = i.get(&format!("finv{}.0", b - 1)) {
                a.0[0x30 / 4] = *inv;
                for k in 1..4 {
                    a.0[0x30 / 4 + k] = i[&format!("finv{}.{k}", b - 1)];
                }
            }
        }
        (si, accs)
    }

    #[test]
    fn skeleton_replays_the_executable() {
        let text = include_str!("../../../specs/data/vehicle-golden-solve-skeleton.tsv");
        let mut bad = 0;
        for (n, l) in text.lines().enumerate() {
            let (i, o) = parse(l);
            let (si, mut accs) = image(&i);
            assert!(solve(&si, &mut accs, &[0u8; 16], &mut []));
            for (k, want) in &o {
                if k == "ret" {
                    assert_eq!(*want, 1);
                    continue;
                }
                let (idx, off) = k[1..].split_once('_').unwrap();
                let got = accs[idx.parse::<usize>().unwrap()].0[usize::from_str_radix(off, 16).unwrap() / 4];
                if got != *want {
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
    fn rows_replay_the_executable() {
        replay_rows(include_str!("../../../specs/data/vehicle-golden-solve-rows.tsv"));
    }

    #[test]
    fn joint_rows_replay_the_executable() {
        replay_rows(include_str!("../../../specs/data/vehicle-golden-solve-joints.tsv"));
    }

    #[test]
    fn step_rows_replay_the_executable() {
        replay_rows(include_str!("../../../specs/data/vehicle-golden-solve-steps.tsv"));
    }

    fn replay_rows(text: &str) {
        let mut bad = 0;
        let mut applied = 0;
        for (n, l) in text.lines().enumerate() {
            let (i, o) = parse(l);
            let (si, mut accs) = image(&i);
            let mut stream = Vec::new();
            for w in (0..4).map(|k| i[&format!("hdr.{k}")]) {
                stream.extend(w.to_le_bytes());
            }
            for e in 0..i["nel"] {
                let mut k = 0;
                while let Some(w) = i.get(&format!("el{e}.{k}")) {
                    stream.extend(w.to_le_bytes());
                    k += 1;
                }
            }
            stream.extend([0u8; 16]);
            let mut res: Vec<f32> = (0..12).map(|k| f32::from_bits(i[&format!("fres.{k}")])).collect();
            assert!(solve(&si, &mut accs, &stream, &mut res));
            for (k, want) in &o {
                let got = if k == "ret" {
                    1
                } else if let Some(r) = k.strip_prefix('r') {
                    res[r.parse::<usize>().unwrap()].to_bits()
                } else {
                    let (idx, off) = k[1..].split_once('_').unwrap();
                    accs[idx.parse::<usize>().unwrap()].0[usize::from_str_radix(off, 16).unwrap() / 4]
                };
                if !same(got, *want) {
                    bad += 1;
                    if bad < 30 {
                        eprintln!("row {n} {k}: got {got:08x} want {want:08x}");
                    }
                }
            }
            applied += (res[0].to_bits() != i["fres.0"]) as u32;
        }
        eprintln!("rows with a first result changed: {applied} of {}", text.lines().count());
        assert_eq!(bad, 0);
    }
}
