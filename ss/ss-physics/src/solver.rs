//! Sequential-impulse solver over velocity rows: accumulated impulses, warm start, `delta = damping * m_eff * (target - jv - gamma * acc)`.
//! Resting normal rows carry a relative softness `min((1 - tau) / tau, 0.5)` (`Row::soft`); the reading of tau and damping is [inf], docs/25.
use crate::body::Body;
use crate::math::{M3, V3};

#[derive(Clone, Copy, Debug)]
pub struct Row {
    pub a: usize,
    pub b: usize,
    pub la: V3,
    pub aa: V3,
    pub lb: V3,
    pub ab: V3,
    /// Row must satisfy `jv >= target` (when `lo = 0`) or `jv = target` (equality, `lo = -inf`).
    pub target: f32,
    pub lo: f32,
    pub hi: f32,
    pub acc: f32,
    /// Friction rows: `(first normal row, row count, scale)`; the bound is `scale` times the sum of those rows' impulses.
    pub parent: Option<(usize, usize, f32)>,
    /// Relative softness (constraint force mixing): 0 = hard row.
    pub soft: f32,
    /// Inverse mass and inertia scales of bodies `a` and `b` for this row (`hkpResponseModifier::setInvMassScalingForContact`, exe `0xb0a950`).
    pub scale: [f32; 2],
    eff: f32,
    gamma: f32,
}

impl Row {
    pub fn new(a: usize, b: usize, la: V3, aa: V3, lb: V3, ab: V3, target: f32, lo: f32, hi: f32) -> Row {
        Row { a, b, la, aa, lb, ab, target, lo, hi, acc: 0.0, parent: None, soft: 0.0, scale: [1.0, 1.0], eff: 0.0, gamma: 0.0 }
    }
}

fn inv_inertia_world(b: &Body) -> M3 {
    if b.inv_mass == 0.0 {
        return M3 { m: [V3::ZERO; 3] };
    }
    let r = b.tf.rot.to_m3();
    let d = b.inv_inertia_local;
    let rd = M3::from_cols(r.col(0) * d.x, r.col(1) * d.y, r.col(2) * d.z);
    rd.mul_m(&r.transpose())
}

fn jv(r: &Row, bodies: &[Body]) -> f32 {
    let (a, b) = (&bodies[r.a], &bodies[r.b]);
    r.la.dot(a.lin_vel) + r.aa.dot(a.ang_vel) + r.lb.dot(b.lin_vel) + r.ab.dot(b.ang_vel)
}

fn apply(r: &Row, bodies: &mut [Body], iw: &[M3], l: f32) {
    let a = &mut bodies[r.a];
    a.lin_vel += r.la * (l * (a.inv_mass * r.scale[0]));
    a.ang_vel += iw[r.a].mul_v(r.aa) * (l * r.scale[0]);
    let b = &mut bodies[r.b];
    b.lin_vel += r.lb * (l * (b.inv_mass * r.scale[1]));
    b.ang_vel += iw[r.b].mul_v(r.ab) * (l * r.scale[1]);
}

/// Solves `rows` in order, `iterations` times. Rows keep their accumulated impulse (read it back for warm starting next step).
pub fn solve(bodies: &mut [Body], rows: &mut [Row], iterations: u32, omega: f32) {
    let iw: Vec<M3> = bodies.iter().map(inv_inertia_world).collect();
    for r in rows.iter_mut() {
        let (a, b) = (&bodies[r.a], &bodies[r.b]);
        let k = if r.scale == [1.0, 1.0] {
            a.inv_mass * r.la.len2() + r.aa.dot(iw[r.a].mul_v(r.aa)) + b.inv_mass * r.lb.len2() + r.ab.dot(iw[r.b].mul_v(r.ab))
        } else {
            r.scale[0] * (a.inv_mass * r.la.len2() + r.aa.dot(iw[r.a].mul_v(r.aa))) + r.scale[1] * (b.inv_mass * r.lb.len2() + r.ab.dot(iw[r.b].mul_v(r.ab)))
        };
        r.eff = if k > 1e-20 { 1.0 / (k * (1.0 + r.soft)) } else { 0.0 };
        r.gamma = k * r.soft;
    }
    for i in 0..rows.len() {
        let r = rows[i];
        if r.acc != 0.0 {
            apply(&r, bodies, &iw, r.acc);
        }
    }
    for _ in 0..iterations {
        for i in 0..rows.len() {
            let (lo, hi) = match rows[i].parent {
                Some((p, n, scale)) => {
                    let h = scale * rows[p..p + n].iter().map(|r| r.acc).sum::<f32>();
                    (-h, h)
                }
                None => (rows[i].lo, rows[i].hi),
            };
            let r = rows[i];
            let d = omega * r.eff * (r.target - jv(&r, bodies) - r.gamma * r.acc);
            let new = (r.acc + d).clamp(lo, hi);
            let delta = new - r.acc;
            rows[i].acc = new;
            if delta != 0.0 {
                apply(&r, bodies, &iw, delta);
            }
        }
    }
}
