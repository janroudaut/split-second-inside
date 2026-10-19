//! The solver-info block of the world constructor `0x62c5c0` (world `+0x1a0 .. +0x2c8`, docs/25 section 18): tau / damping ratios, the six deactivation-class records
//! at `+0x64 + 28 class`, the step counts. x87 code at 24-bit precision: every operation rounds to `f32` in the operand order of the code. Replayed bit for bit by
//! `specs/data/vehicle-golden-class-records.tsv`.

use crate::island::{SolverInfo, Words, ACC_FILL};
use crate::motion_step::StepInfo;

/// The words of the `hkpWorldCinfo` the block reads (byte offsets in the names).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CInfo {
    pub gravity: [f32; 3],
    pub c24: f32,
    pub tau: f32,
    pub damp: f32,
    pub iterations: i32,
    pub micro_steps: i32,
    pub ca8: f32,
    pub b84: u8,
    pub ba4: [u8; 3],
}

impl CInfo {
    /// The shipped game: gravity `(0, -16, 0)`, solver type 8 (tau 0.9, damping 1.1, 8 iterations of 1 micro-step), `+0xa8` as `0x634190` leaves it **[obs]**.
    pub fn shipped(gravity_y: f32) -> Self {
        CInfo { gravity: [0.0, gravity_y, 0.0], c24: f32::from_bits(0x7f7fffee), tau: 0.9, damp: 1.1, iterations: 8, micro_steps: 1, ca8: f32::from_bits(0x3ca3d70a), b84: 0, ba4: [0; 3] }
    }
}

fn hi16(x: f32) -> u32 {
    x.to_bits() >> 16
}

fn trunc16(h: u32) -> f32 {
    f32::from_bits((h & 0xffff) << 16)
}

/// The block, other words of the 0x200-byte image set to `fill`. The record of class `c` is at `+0x64 + 28 c`: `+0` weight of the linear speed, `+4` weight of the angular
/// speed, `+8` scale applied under the threshold, `+0xc` clear threshold, `+0x10` and `+0x14` squared position thresholds, `+0x18` two half-float quaternion thresholds.
pub fn build(c: &CInfo, fill: u32) -> SolverInfo {
    let mut si = SolverInfo::filled(fill);
    let (t, d) = (c.tau, c.damp);
    si.set(0, 1.0);
    si.set(4, t);
    let half_t = 0.5 * t;
    si.set(0xc, half_t);
    si.set(8, d);
    let d_over_t = d / t;
    si.set(0x50, d_over_t);
    si.set(0x58, d / half_t);
    let inv_d = 1.0 / d;
    let t_over_d = t * inv_d;
    si.set(0x54, t_over_d);
    si.set(0x5c, half_t * inv_d);
    for o in [0x30, 0x34, 0x38, 0x3c] {
        si.set(o, t_over_d);
    }
    for o in [0x40, 0x44, 0x48, 0x4c] {
        si.set(o, d_over_t);
    }
    si.set(0x60, c.c24);
    si.0[0x114 / 4] = c.iterations as u32;
    let inv_it = 1.0 / c.iterations as f32;
    si.set(0x120, inv_it);
    si.0[0x118 / 4] = c.micro_steps as u32;
    si.set(0x11c, 1.0 / c.micro_steps as f32);
    si.set_byte(0x124, c.b84);
    for k in 0..3 {
        si.set_byte(0x125 + k, c.ba4[k]);
    }
    let [gx, gy, gz] = c.gravity;
    let g2 = (gz * gz) + ((gy * gy) + (gx * gx));
    let mut gm = g2.sqrt();
    if gm == 0.0 {
        gm = 9.81f32;
    }
    let tenth = gm * 0.1;
    // (A, B): the bounds of class 0..5; the clear threshold of a class with A = 0 is the largest value.
    const AB: [(f32, f32); 6] = [(0.0, 1.1920929e-7), (0.0, 1.1920929e-7), (0.08, 0.01), (0.2, 0.017), (0.3, 0.02), (0.4, 0.025)];
    for (cl, &(a, b)) in AB.iter().enumerate() {
        let r = 0x64 + 28 * cl;
        let bgm = b * gm;
        let q = 1.0 / bgm;
        si.set(r + 8, 1.0 - (((q * a) * gm) * inv_it) * 0.016);
        si.set(r, q);
        si.set(r + 4, 1.0 / (bgm * tenth));
        let clear = if a <= 0.0 { f32::from_bits(0x7d7fffee) } else { (inv_it / a) * 0.016 };
        si.set(r + 0xc, clear);
        si.set(r + 0x10, c.ca8 * c.ca8);
        let q4 = 4.0 * c.ca8;
        si.set(r + 0x14, q4 * q4);
        let h2 = hi16(c.ca8 + c.ca8);
        let h8 = hi16(c.ca8 * 8.0);
        let a2 = trunc16(h2);
        let h2b = hi16(a2 * a2);
        let b2 = trunc16(h2b);
        let h8b = hi16(trunc16(h8) * b2);
        si.0[(r + 0x18) / 4] = (h2b & 0xffff) | (h8b << 16);
    }
    si
}

/// The part of the step prologue `0x6362f0` that fills the solver info (world `+0x2ac / +0x2b0`, the gravity per sub-step at `+0x10` and per step at `+0x20`).
pub fn prologue(si: &mut SolverInfo, gravity: [f32; 4], s: &StepInfo) {
    let sub = si.f(0x120) * s.dt;
    si.set(0x10c, sub);
    si.set(0x110, (si.0[0x114 / 4] as i32 as f32) * s.inv_dt);
    for k in 0..4 {
        si.set(0x10 + 4 * k, gravity[k] * sub);
        si.set(0x20 + 4 * k, s.dt * gravity[k]);
    }
}

/// The context handed to the Jacobian builders, `0x637d40(ctx, si, timestep)`: `+0` sub-step, `+4` micro-step, `+8` iterations / dt, `+0xc` dt, `+0x10` 1 / dt,
/// `+0x14` 1 / iterations, `+0x18` 1 / (iterations micro-steps), `+0x1c` (tau / damp) iterations / dt (the scale of a normal row's right-hand side), `+0x20` damp,
/// `+0x24` (tau / 2 damp) iterations / dt, `+0x40` tau, `+0x44` damp.
pub fn context(si: &SolverInfo, s: &StepInfo) -> Words<18> {
    let mut x = Words::<18>::filled(ACC_FILL);
    x.set(0, si.f(0x10c));
    x.set(4, si.f(0x11c) * si.f(0x10c));
    x.set(8, si.f(0x110));
    x.set(0xc, s.dt);
    x.set(0x10, s.inv_dt);
    x.set(0x14, si.f(0x120));
    x.set(0x18, si.f(0x120) * si.f(0x11c));
    x.set(0x1c, si.f(0x54) * si.f(0x110));
    x.set(0x20, si.f(8));
    x.set(0x24, si.f(0x5c) * si.f(0x110));
    x.set(0x40, si.f(4));
    x.set(0x44, si.f(8));
    x
}

/// Class of a body whose `+0xbe` byte the constructor `0x645fb0` of the motion leaves at its default **[obs]** (the rigid-body cinfo may overwrite it **[?]**).
pub const DEFAULT_CLASS: usize = 2;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::island::golden::parse;

    #[test]
    fn class_records_replay_the_executable() {
        let text = include_str!("../../../specs/data/vehicle-golden-class-records.tsv");
        let mut bad = 0;
        for (n, l) in text.lines().enumerate() {
            let (i, o) = parse(l);
            let f = |k: &str| f32::from_bits(i[k]);
            let c = CInfo {
                gravity: [f("ig.0"), f("ig.1"), f("ig.2")],
                c24: f("ic24"),
                tau: f("itd.0"),
                damp: f("itd.1"),
                iterations: i["iit.0"] as i32,
                micro_steps: i["iit.1"] as i32,
                ca8: f("ica8"),
                b84: i["ib.0"] as u8,
                ba4: [i["ib.1"] as u8, i["ib.2"] as u8, i["ib.3"] as u8],
            };
            let si = build(&c, ACC_FILL);
            for (k, want) in &o {
                let got = si.0[usize::from_str_radix(&k[1..], 16).unwrap() / 4];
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
    fn step_context_replays_the_executable() {
        let text = include_str!("../../../specs/data/vehicle-golden-step-context.tsv");
        let mut bad = 0;
        for (n, l) in text.lines().enumerate() {
            let (i, o) = parse(l);
            let f = |k: &str| f32::from_bits(i[k]);
            let mut si = SolverInfo::filled(ACC_FILL);
            si.0[0x114 / 4] = i["iit"];
            for (k, off) in [("fs4", 4), ("fs8", 8), ("fs54", 0x54), ("fs5c", 0x5c), ("fs11c", 0x11c), ("fs120", 0x120)] {
                si.0[off / 4] = i[k];
            }
            let s = StepInfo { t0: f("fts.0"), t1: f("fts.1"), dt: f("fts.2"), inv_dt: f("fts.3") };
            prologue(&mut si, [f("ig.0"), f("ig.1"), f("ig.2"), f("ig.3")], &s);
            let x = context(&si, &s);
            for (k, want) in &o {
                let off = usize::from_str_radix(&k[1..], 16).unwrap() / 4;
                let got = if k.starts_with('s') { si.0[off] } else { x.0[off] };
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
}
