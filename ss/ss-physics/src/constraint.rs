//! Constraints. The game adds two `hkpConstraintData` subclasses, `cConeAndTwistConstraintData` and `cUniversalJointData`
//! (12-slot vtables, built by `0xad82f0` / `0xad8920`, docs/review/05 section 13). Their parameter layouts are not decoded [?],
//! so the models here are the textbook ragdoll joints those names describe: a ball-and-socket plus a cone limit and twist limits,
//! or plus one perpendicular-axes row. Every joint is a velocity row set rebuilt each step from the current poses.
use crate::body::Body;
use crate::math::V3;
use crate::solver::Row;

#[derive(Clone, Copy, Debug)]
pub struct ConeTwist {
    pub pivot_a: V3,
    pub pivot_b: V3,
    pub twist_a: V3,
    pub twist_b: V3,
    pub ref_a: V3,
    pub ref_b: V3,
    pub cos_cone: f32,
    pub sin_twist_min: f32,
    pub sin_twist_max: f32,
}

impl ConeTwist {
    /// Angles in radians. `twist_*` are unit axes in each body's frame. The twist angle is measured between `ref_a` and
    /// `ref_b` (perpendicular to the twist axes); by default `any_perp` of each axis. Twist limits must lie in [-90, 90] degrees.
    pub fn new(pivot_a: V3, pivot_b: V3, twist_a: V3, twist_b: V3, cone_half_angle: f32, twist_min: f32, twist_max: f32) -> ConeTwist {
        ConeTwist {
            pivot_a,
            pivot_b,
            twist_a,
            twist_b,
            ref_a: twist_a.any_perp(),
            ref_b: twist_b.any_perp(),
            cos_cone: cone_half_angle.cos(),
            sin_twist_min: twist_min.sin(),
            sin_twist_max: twist_max.sin(),
        }
    }
    pub fn with_refs(mut self, ref_a: V3, ref_b: V3) -> ConeTwist {
        self.ref_a = ref_a;
        self.ref_b = ref_b;
        self
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Universal {
    pub pivot_a: V3,
    pub pivot_b: V3,
    /// Unit rotation axes, fixed in each body; the joint keeps them perpendicular.
    pub axis_a: V3,
    pub axis_b: V3,
}

#[derive(Clone, Copy, Debug)]
pub enum ConstraintKind {
    BallAndSocket { pivot_a: V3, pivot_b: V3 },
    ConeAndTwist(ConeTwist),
    Universal(Universal),
}

#[derive(Clone, Copy, Debug)]
pub struct Constraint {
    pub a: usize,
    pub b: usize,
    pub kind: ConstraintKind,
}

const FREE: (f32, f32) = (f32::NEG_INFINITY, f32::INFINITY);

/// Feedback velocity for a limit `c >= 0`: speculative when satisfied, `tau`-scaled recovery when violated.
fn limit_target(c: f32, tau: f32, dt: f32) -> f32 {
    -(if c < 0.0 { tau * c } else { c }) / dt
}

impl Constraint {
    pub fn build_rows(&self, bodies: &[Body], dt: f32, tau: f32, rows: &mut Vec<Row>) {
        let (ba, bb) = (&bodies[self.a], &bodies[self.b]);
        let (pa, pb) = match self.kind {
            ConstraintKind::BallAndSocket { pivot_a, pivot_b } => (pivot_a, pivot_b),
            ConstraintKind::ConeAndTwist(c) => (c.pivot_a, c.pivot_b),
            ConstraintKind::Universal(u) => (u.pivot_a, u.pivot_b),
        };
        let (wa, wb) = (ba.tf.apply(pa), bb.tf.apply(pb));
        let (ra, rb) = (wa - ba.tf.pos, wb - bb.tf.pos);
        let e = wb - wa;
        for (i, axis) in [V3::X, V3::Y, V3::Z].into_iter().enumerate() {
            rows.push(Row::new(self.a, self.b, -axis, -ra.cross(axis), axis, rb.cross(axis), -tau * e.get(i) / dt, FREE.0, FREE.1));
        }
        match self.kind {
            ConstraintKind::BallAndSocket { .. } => {}
            ConstraintKind::Universal(u) => {
                let (xa, xb) = (ba.tf.rot.rotate(u.axis_a), bb.tf.rot.rotate(u.axis_b));
                let j = xa.cross(xb);
                rows.push(Row::new(self.a, self.b, V3::ZERO, j, V3::ZERO, -j, -tau * xa.dot(xb) / dt, FREE.0, FREE.1));
            }
            ConstraintKind::ConeAndTwist(c) => {
                let (ta, tb) = (ba.tf.rot.rotate(c.twist_a), bb.tf.rot.rotate(c.twist_b));
                let j = ta.cross(tb);
                rows.push(Row::new(self.a, self.b, V3::ZERO, j, V3::ZERO, -j, limit_target(ta.dot(tb) - c.cos_cone, tau, dt), 0.0, f32::INFINITY));
                let (ra_, rb_) = (ba.tf.rot.rotate(c.ref_a), bb.tf.rot.rotate(c.ref_b));
                let s = ra_.cross(rb_).dot(ta);
                rows.push(Row::new(self.a, self.b, V3::ZERO, ta, V3::ZERO, -ta, limit_target(c.sin_twist_max - s, tau, dt), 0.0, f32::INFINITY));
                rows.push(Row::new(self.a, self.b, V3::ZERO, -ta, V3::ZERO, ta, limit_target(s - c.sin_twist_min, tau, dt), 0.0, f32::INFINITY));
            }
        }
    }
}
