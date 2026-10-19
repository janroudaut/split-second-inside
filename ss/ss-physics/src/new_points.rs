//! `0x65bbd0(world, context, constraint)` of the Havok island solve (docs/25 section 18): the first time a contact point is seen (property flag bit 0) its approach speed
//! along the normal sets the property record's impulse scale (`+0`), restitution offset (`+4`) and state (`+0x10`). x87 code at 24-bit precision, operand order of the code
//! (SSA lifted by `tools/vehicle/ssa.py`). Replayed bit for bit by `specs/data/vehicle-golden-new-points.tsv`. The listener calls (`0x63db00`, `0x63d0d0`, `0x63e4a0`) and the
//! bounce routine `0x65eb50` are not modelled.

use crate::jacobian::Constraint;

/// The fields of a solver body the routine reads: linear and angular velocity (`body +0x1a0`, `+0x1b0`), inverse mass (`+0x19c`), position (`accumulator +0x40`).
#[derive(Clone, Copy, Debug, Default)]
pub struct Side {
    pub vel: [f32; 3],
    pub ang: [f32; 3],
    pub inv_mass: f32,
    pub pos: [f32; 3],
}

const RESTITUTION_UNIT: f32 = 0.0078125;
const IMPULSE_FACTOR: f32 = -0.2;
const OFFSET_FACTOR: f32 = -1.3;
const EPS_MASS: f32 = 1.0e-10;
const BOUNCE_RESTITUTION: f32 = 0.3;

/// Velocity of the body at the lever arm `r` (x, y, z lanes in the order of the code).
fn point_velocity(s: &Side, r: [f32; 3]) -> [f32; 3] {
    let [rx, ry, rz] = r;
    let [wx, wy, wz] = s.ang;
    [((rz * wy) - (ry * wz)) + s.vel[0], ((rx * wz) - (rz * wx)) + s.vel[1], ((ry * wx) - (rx * wy)) + s.vel[2]]
}

/// Returns `true` when a point took the bounce branch (approach faster than `-resting` and restitution above 0.3): it sets the scale to 0 and the state to the distance, and the exe
/// calls `0x65eb50` there (not modelled **[?]**). `resting` is `contactRestingVelocity` (`hkpWorld` solver info, HK_REAL_MAX as shipped **[obs]**: never taken).
pub fn new_points(c: &mut Constraint, dt: f32, a: &Side, b: &Side, resting: f32) -> bool {
    let n = (c.0[1] & 0xffff) as usize;
    let cap = (c.0[1] >> 16) as usize;
    let stride = c.byte(0xa) as usize;
    let mut bounce = false;
    for k in 0..n {
        let pt = 0x30 + 32 * k;
        let pr = 0x30 + 32 * cap + stride * k;
        if c.byte(pr + 0xf) & 1 == 0 {
            continue;
        }
        let p = [c.f(pt), c.f(pt + 4), c.f(pt + 8)];
        let nm = [c.f(pt + 0x10), c.f(pt + 0x14), c.f(pt + 0x18)];
        let ra = [p[0] - a.pos[0], p[1] - a.pos[1], p[2] - a.pos[2]];
        let rb = [p[0] - b.pos[0], p[1] - b.pos[1], p[2] - b.pos[2]];
        let (va, vb) = (point_velocity(a, ra), point_velocity(b, rb));
        let d = [va[0] - vb[0], va[1] - vb[1], va[2] - vb[2]];
        let vn = (d[1] * nm[1]) + ((d[2] * nm[2]) + (d[0] * nm[0]));
        let rs = c.byte(pr + 0xd) as f32;
        let e = rs * RESTITUTION_UNIT;
        let approaching = vn < -resting;
        if approaching && BOUNCE_RESTITUTION < e {
            bounce = true;
            c.set(pr, 0.0);
            c.set(pr + 0x10, c.f(pt + 0x1c));
        } else {
            c.set(pr, ((e + 1.0) * (1.0 / ((b.inv_mass + a.inv_mass) + EPS_MASS))) * vn * IMPULSE_FACTOR);
            let off = ((vn * (rs * dt)) * RESTITUTION_UNIT) * OFFSET_FACTOR;
            c.set(pr + 4, off);
            c.set(pr + 0x10, off + c.f(pt + 0x1c));
        }
        let f = c.byte(pr + 0xf) & 0xfe;
        c.set_byte(pr + 0xf, f);
    }
    bounce
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::island::golden::parse;

    #[test]
    fn new_points_replay_the_executable() {
        let text = include_str!("../../../specs/data/vehicle-golden-new-points.tsv");
        let (mut bad, mut bounces) = (0, 0);
        for (n, l) in text.lines().enumerate() {
            let (i, o) = parse(l);
            let f = |k: &str| f32::from_bits(i[k]);
            let side = |s: &str| Side {
                vel: [f(&format!("fv{s}.0")), f(&format!("fv{s}.1")), f(&format!("fv{s}.2"))],
                ang: [f(&format!("fw{s}.0")), f(&format!("fw{s}.1")), f(&format!("fw{s}.2"))],
                inv_mass: f(&format!("fim{s}")),
                pos: [f(&format!("fp{s}.0")), f(&format!("fp{s}.1")), f(&format!("fp{s}.2"))],
            };
            let cnt = i["n"] as usize;
            let mut c = Constraint::filled(0xA5A5_A5A5);
            c.0[1] = cnt as u32 | 4 << 16;
            c.set_byte(0xa, 0x14);
            for k in 0..cnt {
                for j in 0..3 {
                    c.set(0x30 + 32 * k + 4 * j, f(&format!("fpt{k}.{j}")));
                    c.set(0x40 + 32 * k + 4 * j, f(&format!("fnm{k}.{j}")));
                }
                c.set(0x4c + 32 * k, f(&format!("fd{k}")));
                let pr = 0x30 + 32 * 4 + 0x14 * k;
                for j in 0..4 {
                    c.set_byte(pr + 0xc + j, i[&format!("ipr{k}.{j}")] as u8);
                }
            }
            if new_points(&mut c, f("fdt"), &side("a"), &side("b"), f("fthr")) {
                bounces += 1;
            }
            for (k, want) in &o {
                let got = if k == "ent12" {
                    i["ient12"] & 0xfe
                } else {
                    let (p, off) = k[1..].split_once('_').unwrap();
                    c.0[(0x30 + 32 * 4 + 0x14 * p.parse::<usize>().unwrap() + usize::from_str_radix(off, 16).unwrap()) / 4]
                };
                if got != *want {
                    bad += 1;
                    if bad < 30 {
                        eprintln!("row {n} {k}: got {got:08x} want {want:08x}");
                    }
                }
            }
        }
        eprintln!("bounce rows {bounces}");
        assert_eq!(bad, 0);
    }
}
