//! The export pass `0x6dd940(solverInfo, results, stream, accumulators)` (the jump stub `0x6df540`) of the Havok island solve (docs/25 section 18): after the sweeps it walks the
//! stream again and, per row, stores the accumulated impulse and a residual (`rhs scale - J (averaged velocities) iterations sub-step`) where the builder pointed: the
//! property records of the contacts (header word 2, stride in header byte 1) or the friction cache of the constraint (element word 26 or 35). Replayed bit for bit by
//! `specs/data/vehicle-golden-export-rows.tsv` for the contact element types 0xf to 0x16. x87 code at 24-bit precision, operand order of the code (SSA lifted by `tools/vehicle/ssa.py`).

use crate::hksolve::RESULT_COUNT;
use crate::island::{Acc, SolverInfo};

/// Element sizes (`0xd2f570`).
pub const ELEMENT_SIZE: [u8; 29] = [16, 16, 16, 16, 255, 48, 64, 64, 64, 80, 64, 32, 48, 48, 64, 48, 48, 48, 48, 112, 112, 112, 144, 32, 32, 255, 255, 255, 255];

fn ew(s: &[u8], p: usize, k: usize) -> u32 {
    u32::from_le_bytes([s[p + 4 * k], s[p + 4 * k + 1], s[p + 4 * k + 2], s[p + 4 * k + 3]])
}

fn ef(s: &[u8], p: usize, k: usize) -> f32 {
    f32::from_bits(ew(s, p, k))
}

/// `J (vA - vB)` over the averaged velocities (`+0x40` linear, `+0x50` angular) of the row whose words start at `w0`, lanes summed `(y + x) + z`.
fn jv(a: &Acc, b: &Acc, s: &[u8], p: usize, w0: usize) -> f32 {
    let e = |k| ef(s, p, w0 + k);
    let lane = |l: usize| (e(l) * (a.f(0x40 + 4 * l) - b.f(0x40 + 4 * l))) + ((e(8 + l) * b.f(0x50 + 4 * l)) + (a.f(0x50 + 4 * l) * e(4 + l)));
    (lane(1) + lane(0)) + lane(2)
}

/// The angular-only row (words `w0 + 0..2` of A, `w0 + 4..6` of B), lanes summed in the order `x, y, z`.
fn jv_ang(a: &Acc, b: &Acc, s: &[u8], p: usize, wa: usize, wb: usize) -> f32 {
    let lane = |l: usize| (b.f(0x50 + 4 * l) * ef(s, p, wb + l)) + (a.f(0x50 + 4 * l) * ef(s, p, wa + l));
    (lane(0) + lane(1)) + lane(2)
}

/// Returns the events (`(header word 3, property pointer)`) of the rows that reached 0.99 of their impulse limit. `store(address, value)` writes one `f32` at a pointer the builder
/// stored in the stream.
pub fn export(si: &SolverInfo, accs: &[Acc], stream: &[u8], res: &[f32], store: &mut dyn FnMut(u32, f32)) -> Vec<(u32, u32)> {
    let mut buf = stream.to_vec();
    let stream = &mut buf;
    let sub = si.f(0x10c);
    let scale_n = si.f(0x50) * sub;
    let scale_f = si.f(0x58) * sub;
    let itdt = (si.0[0x114 / 4] as i32 as f32) * sub;
    let mut events = Vec::new();
    let (mut p, mut r) = (0usize, 0usize);
    let (mut a, mut b) = (0usize, 0usize);
    let (mut out, mut stride, mut hdr3) = (0u32, 0u32, 0u32);
    loop {
        let ty = stream[p] as i8;
        match ty {
            0 => break,
            1 => {
                stride = stream[p + 1] as u32;
                a = u16::from_le_bytes([stream[p + 4], stream[p + 5]]) as usize;
                b = u16::from_le_bytes([stream[p + 6], stream[p + 7]]) as usize;
                out = ew(stream, p, 2);
                hdr3 = ew(stream, p, 3);
                p += 0x10;
                if out == 0 {
                    while stream[p] as i8 > 4 && (stream[p] as i8) < 0x19 {
                        let t = stream[p] as usize;
                        r += RESULT_COUNT[t] as usize;
                        p += ELEMENT_SIZE[t] as usize;
                    }
                }
            }
            2 => p += ew(stream, p, 1) as usize,
            3 => {
                out = out.wrapping_add((stream[p + 4] as u32).wrapping_mul(stride));
                p += 0x10;
            }
            0xf..=0x12 => {
                let (ca, cb) = (&accs[a], &accs[b]);
                if ty >= 0x11 && ef(stream, p, 11) * 0.99f32 < res[r] {
                    // The event record lands at `stream + 0x10 + 16 n`: for the first one that is the row being exported (its words 0..3 are read afterwards).
                    let q = 0x10 + 16 * events.len();
                    stream[q..q + 4].copy_from_slice(&0u32.to_le_bytes());
                    stream[q + 4..q + 8].copy_from_slice(&hdr3.to_le_bytes());
                    stream[q + 8..q + 12].copy_from_slice(&out.to_le_bytes());
                    events.push((hdr3, out));
                }
                let rhs = ef(stream, p, 3);
                let sum = jv(ca, cb, stream, p, 0);
                store(out, res[r]);
                store(out + 4, (rhs * scale_n) - (sum * itdt));
                out += stride;
                r += 1;
                p += 0x30;
            }
            0x13 | 0x14 => {
                let (ca, cb) = (&accs[a], &accs[b]);
                for row in 0..2 {
                    let w0 = 12 * row;
                    let sum = jv(ca, cb, stream, p, w0);
                    store(out, res[r + row]);
                    store(out + 4, (ef(stream, p, w0 + 3) * scale_n) - (sum * itdt));
                    out += stride;
                }
                r += 2;
                p += 0x70;
            }
            0x15 => {
                let (ca, cb) = (&accs[a], &accs[b]);
                let ptr = ew(stream, p, 26);
                let t1 = (ef(stream, p, 3) * scale_f) - (jv(ca, cb, stream, p, 0) * itdt);
                let t2 = (ef(stream, p, 15) * scale_f) - (jv(ca, cb, stream, p, 12) * itdt);
                store(ptr, res[r]);
                store(ptr + 4, t1 * res[r + 2]);
                store(ptr + 8, res[r + 1]);
                store(ptr + 0xc, res[r + 2] * t2);
                r += 3;
                p += 0x70;
            }
            0x16 => {
                let (ca, cb) = (&accs[a], &accs[b]);
                let ptr = ew(stream, p, 35);
                let k = res[r + 3];
                let t1 = (ef(stream, p, 3) * scale_f) - (jv(ca, cb, stream, p, 0) * itdt);
                let t2 = (ef(stream, p, 15) * scale_f) - (jv(ca, cb, stream, p, 12) * itdt);
                let t3 = ((ef(stream, p, 31) * scale_f) - (jv_ang(ca, cb, stream, p, 24, 28) * itdt)) * k;
                store(ptr, res[r]);
                store(ptr + 4, t1 * k);
                store(ptr + 8, res[r + 1]);
                store(ptr + 0xc, t2 * k);
                store(ptr + 0x10, res[r + 2]);
                store(ptr + 0x14, k * t3);
                r += 4;
                p += 0x90;
            }
            _ => panic!("export: element type {ty:#x} not ported"),
        }
    }
    events
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::island::golden::parse;
    use std::collections::BTreeMap;

    const OUTP: u32 = 0x2790_0000;
    const OUTF: u32 = 0x27A0_0000;

    #[test]
    fn export_replays_the_executable() {
        let text = include_str!("../../../specs/data/vehicle-golden-export-rows.tsv");
        let (mut bad, mut events) = (0, 0);
        for (n, l) in text.lines().enumerate() {
            let (i, o) = parse(l);
            let mut si = SolverInfo::filled(0xA5A5_A5A5);
            for (k, off) in [("fs50", 0x50), ("fs58", 0x58), ("fs10c", 0x10c), ("iit", 0x114)] {
                si.0[off / 4] = i[k];
            }
            let mut accs = vec![crate::island::Acc::filled(0xA5A5_A5A5); 4];
            accs[3].set_byte(0, 3);
            for b in 1..=2 {
                for (key, off, cnt) in [(format!("fb{b}_10"), 0x10, 4), (format!("fb{b}_20"), 0x20, 4), (format!("finv{b}"), 0x30, 4), (format!("fpos{b}"), 0x40, 4), (format!("frot{b}"), 0x50, 12)] {
                    for k in 0..cnt {
                        accs[b].0[off / 4 + k] = i[&format!("{key}.{k}")];
                    }
                }
            }
            let mut stream = Vec::new();
            for k in 0..4 {
                stream.extend(i[&format!("hdr.{k}")].to_le_bytes());
            }
            for e in 0..i["nel"] {
                let mut k = 0;
                while let Some(w) = i.get(&format!("el{e}.{k}")) {
                    stream.extend(w.to_le_bytes());
                    k += 1;
                }
            }
            stream.extend([0u8; 16]);
            let res: Vec<f32> = (0..16).map(|k| f32::from_bits(i[&format!("fres.{k}")])).collect();
            let mut mem: BTreeMap<u32, u32> = BTreeMap::new();
            let ev = export(&si, &accs, &stream, &res, &mut |a, v| {
                mem.insert(a, v.to_bits());
            });
            events += ev.len();
            for (k, want) in &o {
                let got = match &k[..1] {
                    "w" => mem.get(&(OUTP + u32::from_str_radix(&k[1..], 16).unwrap())).copied().unwrap_or(0xA5A5_A5A5),
                    "g" => mem.get(&(OUTF + u32::from_str_radix(&k[1..], 16).unwrap())).copied().unwrap_or(0xA5A5_A5A5),
                    "e" => {
                        if k == "e00" {
                            ev.len() as u32
                        } else {
                            continue;
                        }
                    }
                    _ => continue,
                };
                let ok = got == *want || (f32::from_bits(got).is_nan() && f32::from_bits(*want).is_nan());
                if !ok {
                    bad += 1;
                    if bad < 30 {
                        eprintln!("row {n} {k}: got {got:08x} want {want:08x}");
                    }
                }
            }
        }
        eprintln!("events {events}");
        assert_eq!(bad, 0);
    }
}
