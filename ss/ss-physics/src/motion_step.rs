//! The integration step of the exe, `0x655040(stepInfo, bodies, n, 0xd0)`: velocity sanity and clamps, position, the half-angle quaternion
//! (a cubic stands in for the cosine), swept-rotation words, rotation matrix and the origin of the frame. x87 code at 24-bit precision:
//! every product and sum rounds to `f32` in the operand order of the executable. Replayed bit for bit by `specs/data/vehicle-golden-motionstep.tsv`.

use crate::tables::FRICTION_DECODE;

/// The words of the motion object (`hkpMotion` + `0xd0` of the body) this step reads and writes; lane 3 is kept as in memory.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Motion {
    pub rotation: [[f32; 4]; 3],
    pub origin: [f32; 4],
    pub prev_pos: [f32; 4],
    pub pos: [f32; 4],
    pub prev_quat: [f32; 4],
    pub quat: [f32; 4],
    pub com: [f32; 4],
    pub swept: [f32; 4],
    /// bytes `+0xbc`, `+0xbd`: indices into the 256-entry table at `0xbf46d0` (maximum linear speed, maximum angular speed)
    pub max_linear: u8,
    pub max_angular: u8,
    pub lin: [f32; 4],
    pub ang: [f32; 4],
}

/// `t0, t1, dt, 1/dt`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StepInfo {
    pub t0: f32,
    pub t1: f32,
    pub dt: f32,
    pub inv_dt: f32,
}

pub(crate) const SANE: f32 = 1_000_000.0; // 0xd2cd70
pub(crate) const MAX_ROT: f32 = 0.9; // 0xba1c50
pub(crate) const C0: f32 = 0.4052847; // 0xbf25a4
pub(crate) const C1: f32 = 0.82294796; // 0xbf25a0
pub(crate) const C2: f32 = 0.130529; // 0xbf259c
pub(crate) const C3: f32 = 0.044408; // 0xbf2598

/// `0x61f960`: the quaternion product `a * b` in the operand order of the code.
pub fn quat_mul(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    [
        (((b[2] * a[1]) - (a[2] * b[1])) + (b[0] * a[3])) + (a[0] * b[3]),
        (((a[2] * b[0]) - (b[2] * a[0])) + (b[1] * a[3])) + (b[3] * a[1]),
        (((b[1] * a[0]) - (b[0] * a[1])) + (b[2] * a[3])) + (a[2] * b[3]),
        (a[3] * b[3]) - (((a[0] * b[0]) + (b[1] * a[1])) + (a[2] * b[2])),
    ]
}

/// `0x6674d0`: quaternion to the 3x4 matrix.
pub fn quat_to_matrix(q: [f32; 4]) -> [[f32; 4]; 3] {
    let (x, y, z, w) = (q[0], q[1], q[2], q[3]);
    let (tx, ty, tz) = (x * 2.0, y * 2.0, z * 2.0);
    let (xx, xy, xz) = (x * tx, x * ty, x * tz);
    let (yy, yz) = (y * ty, y * tz);
    let zz = z * tz;
    let (xw, yw, zw) = (tx * w, ty * w, tz * w);
    [
        [1.0 - (zz + yy), zw + xy, xz - yw, 0.0],
        [xy - zw, 1.0 - (zz + xx), xw + yz, 0.0],
        [xz + yw, yz - xw, 1.0 - (xx + yy), 0.0],
    ]
}

/// Index of the default maximum speeds in the quantised table: the construction info holds 200.0 (`0xba62c0`) at `+0xa4` and `+0xa8` and the body
/// constructor quantises them with `0x665a10` (first entry at or above the value) into the bytes `+0xb4`, `+0xb5` that `0x6314e0` copies to `+0xbc`, `+0xbd`.
pub const DEFAULT_MAX_SPEED_INDEX: u8 = 127;

/// One step. The quantised limit of the table is `FRICTION_DECODE[index]` (the same table serves friction and speed limits).
pub fn step(m: &mut Motion, s: &StepInfo) {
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
        m.pos[i] = (m.lin[i] * s.dt) + m.pos[i];
    }
    m.pos[3] = s.inv_dt;
    m.prev_quat = m.quat;

    let h = s.dt * 0.5;
    let mut a = [h * m.ang[0], m.ang[1] * h, m.ang[2] * h];
    let mut f1 = (((a[0] * a[0]) + (a[2] * a[2])) + (a[1] * a[1])) * C0;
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
    let n2 = (((r[0] * r[0]) + (r[3] * r[3])) + (r[2] * r[2])) + (r[1] * r[1]);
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

    #[test]
    fn replays_the_executable() {
        let mut bad = 0;
        let text = include_str!("../../../specs/data/vehicle-golden-motionstep.tsv");
        for (n, l) in text.lines().enumerate() {
            let (i, o) = parse(l);
            let f = |k: &str| f32::from_bits(i[k]);
            let v4 = |k: &str| [f(&format!("{k}.0")), f(&format!("{k}.1")), f(&format!("{k}.2")), f(&format!("{k}.3"))];
            let pos = v4("fpos");
            let com = [f("fcom.0"), f("fcom.1"), f("fcom.2"), 0.0];
            let st = v4("fstep");
            let mut m = Motion {
                rotation: [[0.0; 4]; 3],
                origin: [0.0; 4],
                prev_pos: [0.0; 4],
                pos,
                prev_quat: [0.0; 4],
                quat: v4("fquat"),
                com,
                swept: [0.0; 4],
                max_linear: (i["ilimits"] & 0xff) as u8,
                max_angular: (i["ilimits"] >> 8) as u8,
                lin: v4("fvel"),
                ang: v4("fang"),
            };
            step(&mut m, &StepInfo { t0: st[0], t1: st[1], dt: st[2], inv_dt: st[3] });
            let got = |off: u32| -> u32 {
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
            };
            for (k, want) in &o {
                let off = u32::from_str_radix(&k[1..], 16).unwrap();
                if got(off) != *want {
                    bad += 1;
                    if bad < 400 {
                        eprintln!("row {n} {k}: got {:08x} want {want:08x}", got(off));
                    }
                }
            }
        }
        assert_eq!(bad, 0);
    }
}

#[cfg(test)]
mod deviation {
    use super::*;
    use crate::math::{v3, Quat};

    /// The exe's half-angle sine tracks the exact one; what the first-order integrator `Quat::integrate` (used before the port of `0x655040`) differs by, per 1/60 s step, from the exe
    /// for a spinning body: the angle of the relative rotation.
    #[test]
    fn first_order_integrator_error() {
        let q0 = Quat { x: 0.0, y: 0.0, z: 0.0, w: 1.0 };
        for w in [0.5f32, 3.0, 10.0, 30.0, 100.0] {
            let dt = 1.0 / 60.0;
            let mut m = Motion { rotation: [[0.0; 4]; 3], origin: [0.0; 4], prev_pos: [0.0; 4], pos: [0.0; 4], prev_quat: [0.0; 4], quat: [0.0, 0.0, 0.0, 1.0], com: [0.0; 4], swept: [0.0; 4], max_linear: 127, max_angular: 127, lin: [0.0; 4], ang: [w, 0.0, 0.0, 0.0] };
            step(&mut m, &StepInfo { t0: 0.0, t1: dt, dt, inv_dt: 60.0 });
            let old = q0.integrate(v3(w, 0.0, 0.0), dt);
            let exact = (w * dt * 0.5).sin();
            assert!((m.quat[0] - exact).abs() < 1e-4 * w.max(1.0).sqrt(), "w {w}: exe {} exact {exact}", m.quat[0]);
            if w >= 30.0 {
                assert!((old.x - exact).abs() > 1e-3, "the first-order integrator is off by more than 1e-3 from {w} rad/s");
            }
        }
    }
}
