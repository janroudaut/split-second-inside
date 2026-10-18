//! The integration the exe gives to an island without constraints, `0x655670(solverInfo, stepInfo, gravityDt, bodies, n, 0xd0)` ("TtSingleObj" in `0x6362f0`,
//! "StSingleObj" in the setup job `0x65a9d0`): gravity * dt added to the linear velocity (dynamic types), the damping `max(0, 1 - c dt)`, then the work of
//! `0x655040` with the sums in the order of this routine. x87 at 24-bit precision: every operation rounds to `f32`, in the operand order of the code.
//! Replayed bit for bit by `specs/data/vehicle-golden-singlestep.tsv`. Not modelled: motion type 8 (gyroscopic term) and the deactivation bookkeeping of the tail
//! (words `+0x09`, `+0x0a`, `+0x0c`, `+0xfc..+0x12c`, result = lowest deactivation level). Not wired into `World`: the matrix differs from `motion_step::step` in the last bits.

use crate::motion_step::{quat_mul, quat_to_matrix, Motion, StepInfo, C0, C1, C2, C3, MAX_ROT, SANE};
use crate::tables::FRICTION_DECODE;

/// Motion type byte at body `+0x08`, grouped by the jump table at `0x6568dc`: 0..=5 take gravity and damping, 9 damping only, 6 neither, 7 is skipped.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Dynamic,
    Character,
    Keyframed,
    Fixed,
}

impl Kind {
    pub fn from_type(t: u8) -> Option<Kind> {
        match t {
            0..=5 => Some(Kind::Dynamic),
            6 => Some(Kind::Keyframed),
            7 => Some(Kind::Fixed),
            9 => Some(Kind::Character),
            _ => None,
        }
    }
}

/// `max(0, 1 - c dt)` for both velocities; a NaN passes (`fcom` against 0 with `test ah, 5` + `jp`, and `test ah, 0x41` + `jne` for the angular one).
fn factor(c: f32, dt: f32) -> f32 {
    let x = 1.0 - c * dt;
    if x < 0.0 {
        0.0
    } else {
        x
    }
}

pub fn step(m: &mut Motion, s: &StepInfo, kind: Kind, gravity_dt: [f32; 4], damping: [f32; 2]) {
    if kind == Kind::Fixed {
        return;
    }
    if kind == Kind::Dynamic {
        for i in 0..4 {
            m.lin[i] = gravity_dt[i] + m.lin[i];
        }
    }
    if kind != Kind::Keyframed {
        let f = factor(damping[0], s.dt);
        for l in &mut m.lin {
            *l *= f;
        }
        let f = factor(damping[1], s.dt);
        for a in &mut m.ang {
            *a *= f;
        }
    }
    let sane = |v: &[f32; 4]| v[..3].iter().all(|x| x.abs() < SANE);
    if !(sane(&m.lin) && sane(&m.ang)) {
        m.lin = [0.0; 4];
        m.ang = [0.0; 4];
    }
    m.prev_pos = m.pos;
    m.prev_pos[3] = s.t0;
    let (vx, vy, vz) = (m.lin[0], m.lin[1], m.lin[2]);
    let speed2 = ((vz * vz) + (vy * vy)) + (vx * vx);
    let limit = FRICTION_DECODE[m.max_linear as usize];
    if limit * limit < speed2 {
        let k = limit / speed2.sqrt();
        for l in &mut m.lin {
            *l *= k;
        }
    }
    for i in 0..3 {
        m.pos[i] = (s.dt * m.lin[i]) + m.pos[i];
    }
    m.pos[3] = s.inv_dt;
    m.prev_quat = m.quat;

    let h = s.dt * 0.5;
    let mut a = [h * m.ang[0], m.ang[1] * h, m.ang[2] * h];
    let mut f1 = (((a[2] * a[2]) + (a[1] * a[1])) + (a[0] * a[0])) * C0;
    let mut f2 = FRICTION_DECODE[m.max_angular as usize] * s.dt;
    if MAX_ROT < f2 {
        f2 = MAX_ROT;
    }
    if f2 * f2 < f1 {
        let k = f2 / f1.sqrt();
        for l in &mut m.ang {
            *l *= k;
        }
        for x in &mut a {
            *x *= k;
        }
        f1 = f2 * f2;
    }
    let f1sq = f1 * f1;
    let c = ((1.0 - f1 * C1) - f1sq * C2) - (f1sq * f1) * C3;
    let r = quat_mul([a[0], a[1], a[2], c], m.prev_quat);
    let n2 = (((r[3] * r[3]) + (r[2] * r[2])) + (r[1] * r[1])) + (r[0] * r[0]);
    let k = if n2 == 0.0 { 0.0 } else { 1.0 / n2.sqrt() };
    m.swept = [a[0] * 2.0, a[1] * 2.0, a[2] * 2.0, f1.sqrt() * std::f32::consts::PI];
    m.quat = [k * r[0], r[1] * k, r[2] * k, k * r[3]];
    m.rotation = quat_to_matrix(m.quat);
    let (cx, cy, cz) = (m.com[0], m.com[1], m.com[2]);
    let q = &m.rotation;
    m.origin = [
        m.pos[0] - (((q[2][0] * cz) + (q[1][0] * cy)) + (q[0][0] * cx)),
        m.pos[1] - (((q[2][1] * cz) + (q[1][1] * cy)) + (q[0][1] * cx)),
        m.pos[2] - (((q[2][2] * cz) + (q[1][2] * cy)) + (q[0][2] * cx)),
        m.pos[3],
    ];
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn parse(l: &str) -> (HashMap<String, u32>, HashMap<String, u32>) {
        let kv = |s: &str| s.split_whitespace().map(|t| t.split_once('=').map(|(k, v)| (k.to_string(), u32::from_str_radix(v, 16).unwrap())).unwrap()).collect();
        let (i, o) = l.strip_prefix("in ").unwrap().split_once(" => ").unwrap();
        (kv(i), kv(o))
    }

    fn motion_of(i: &HashMap<String, u32>) -> (Motion, StepInfo) {
        let f = |k: &str| f32::from_bits(i[k]);
        let v4 = |k: &str| [f(&format!("{k}.0")), f(&format!("{k}.1")), f(&format!("{k}.2")), f(&format!("{k}.3"))];
        let st = v4("fstep");
        let m = Motion {
            rotation: [[0.0; 4]; 3],
            origin: [0.0; 4],
            prev_pos: [0.0; 4],
            pos: v4("fpos"),
            prev_quat: [0.0; 4],
            quat: v4("fquat"),
            com: [f("fcom.0"), f("fcom.1"), f("fcom.2"), 0.0],
            swept: [0.0; 4],
            max_linear: (i["ilimits"] & 0xff) as u8,
            max_angular: (i["ilimits"] >> 8) as u8,
            lin: v4("fvel"),
            ang: v4("fang"),
        };
        (m, StepInfo { t0: st[0], t1: st[1], dt: st[2], inv_dt: st[3] })
    }

    fn word(m: &Motion, off: u32) -> u32 {
        let w = |a: [f32; 4], k: u32| a[k as usize].to_bits();
        match off {
            0x10..=0x3f => m.rotation[((off - 0x10) / 16) as usize][(((off - 0x10) % 16) / 4) as usize].to_bits(),
            0x40..=0x4f => w(m.origin, (off - 0x40) / 4),
            0x50..=0x5f => w(m.prev_pos, (off - 0x50) / 4),
            0x60..=0x6f => w(m.pos, (off - 0x60) / 4),
            0x70..=0x7f => w(m.prev_quat, (off - 0x70) / 4),
            0x80..=0x8f => w(m.quat, (off - 0x80) / 4),
            0xa0..=0xaf => w(m.swept, (off - 0xa0) / 4),
            0xd0..=0xdf => w(m.lin, (off - 0xd0) / 4),
            _ => w(m.ang, (off - 0xe0) / 4),
        }
    }

    #[test]
    fn replays_the_executable() {
        let mut bad = 0;
        let text = include_str!("../../../specs/data/vehicle-golden-singlestep.tsv");
        for (n, l) in text.lines().enumerate() {
            let (i, o) = parse(l);
            let (mut m, s) = motion_of(&i);
            let f = |k: &str| f32::from_bits(i[k]);
            let g = [f("fgrav.0"), f("fgrav.1"), f("fgrav.2"), f("fgrav.3")];
            let kind = Kind::from_type(i["itype"] as u8).unwrap();
            step(&mut m, &s, kind, g, [f("fdamp.0"), f("fdamp.1")]);
            for (k, want) in &o {
                let off = u32::from_str_radix(&k[1..], 16).unwrap();
                if word(&m, off) != *want {
                    bad += 1;
                    if bad < 40 {
                        eprintln!("row {n} type {} {k}: got {:08x} want {want:08x}", i["itype"], word(&m, off));
                    }
                }
            }
        }
        assert_eq!(bad, 0);
    }

    /// Measured on the golden inputs of keyframed bodies (no gravity, no damping): the sums of the half-angle `f1` (`az^2 + ay^2` first, then `ax^2`) and of the
    /// quaternion norm (`w, z, y, x`) differ from `0x655040`, so `motion_step::step` and this routine part in the last bits of the quaternion, the matrix and the swept words.
    #[test]
    fn differs_from_the_discrete_step_in_the_last_bits() {
        let text = include_str!("../../../specs/data/vehicle-golden-singlestep.tsv");
        let (mut rows, mut differing) = (0, 0);
        for l in text.lines() {
            let (i, _) = parse(l);
            if Kind::from_type(i["itype"] as u8) != Some(Kind::Keyframed) {
                continue;
            }
            let (mut a, s) = motion_of(&i);
            let mut b = a;
            crate::motion_step::step(&mut a, &s);
            step(&mut b, &s, Kind::Keyframed, [0.0; 4], [0.0; 2]);
            rows += 1;
            differing += (0x10..=0x8c).chain(0xa0..=0xac).step_by(1).filter(|o| o % 4 == 0).any(|o| word(&a, o) != word(&b, o)) as u32;
        }
        eprintln!("keyframed rows {rows}, a word of the result differs in {differing}");
        assert!(rows > 20 && differing > 0);
    }
}
