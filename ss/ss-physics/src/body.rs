//! Rigid bodies (`hkpRigidBody`): motion types, material, damping, filter info.
use crate::config::Family;
use crate::math::{v3, Aabb, Quat, Tf, V3};
use crate::shape::Shape;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct BodyId(pub u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MotionType {
    Fixed,
    Dynamic,
    /// Moves with its own velocity, infinite mass (the game's motion type 6, docs/review/05 7.3 [inf]).
    Keyframed,
}

#[derive(Clone, Debug)]
pub struct BodyDesc {
    pub shape: Shape,
    pub tf: Tf,
    pub motion: MotionType,
    pub mass: f32,
    pub friction: f32,
    pub restitution: f32,
    /// Havok's `hkpRigidBodyCinfo` defaults: 0.0 linear, 0.05 angular (public Havok headers, not measured in the exe [?]).
    pub linear_damping: f32,
    pub angular_damping: f32,
    pub filter_info: u32,
    /// Opaque owner id for the game layer (the exe keeps the owner kind in the object `body+0xc`, docs/review/05 6.1).
    pub user_data: u32,
    /// Continuous collision (TOI) for this body.
    pub continuous: bool,
    pub inertia: Option<V3>,
}

impl BodyDesc {
    pub fn new(shape: Shape, tf: Tf, motion: MotionType) -> BodyDesc {
        BodyDesc { shape, tf, motion, mass: 1.0, friction: 0.5, restitution: 0.4, linear_damping: 0.0, angular_damping: 0.05, filter_info: 0, user_data: 0, continuous: false, inertia: None }
    }
    pub fn fixed(shape: Shape, tf: Tf) -> BodyDesc {
        BodyDesc::new(shape, tf, MotionType::Fixed)
    }
    pub fn dynamic(shape: Shape, tf: Tf, mass: f32) -> BodyDesc {
        BodyDesc { mass, ..BodyDesc::new(shape, tf, MotionType::Dynamic) }
    }
    pub fn material(mut self, friction: f32, restitution: f32) -> BodyDesc {
        self.friction = friction;
        self.restitution = restitution;
        self
    }
    pub fn layer(mut self, info: u32) -> BodyDesc {
        self.filter_info = info;
        self
    }
    pub fn family(mut self, f: Family) -> BodyDesc {
        self.friction = f.friction;
        self.restitution = f.restitution;
        self.linear_damping = f.linear_damping;
        self.angular_damping = f.angular_damping;
        if let Some(m) = f.mass {
            self.mass = m;
        }
        self
    }
    pub fn continuous(mut self) -> BodyDesc {
        self.continuous = true;
        self
    }
    pub fn user(mut self, u: u32) -> BodyDesc {
        self.user_data = u;
        self
    }
    pub fn damping(mut self, linear: f32, angular: f32) -> BodyDesc {
        self.linear_damping = linear;
        self.angular_damping = angular;
        self
    }
}

#[derive(Clone, Debug)]
pub struct Body {
    pub shape: Shape,
    pub tf: Tf,
    pub motion: MotionType,
    pub lin_vel: V3,
    pub ang_vel: V3,
    pub inv_mass: f32,
    pub inv_inertia_local: V3,
    pub friction: f32,
    pub restitution: f32,
    pub linear_damping: f32,
    pub angular_damping: f32,
    pub filter_info: u32,
    pub user_data: u32,
    pub continuous: bool,
    pub active: bool,
    pub(crate) force: V3,
    pub(crate) torque: V3,
    pub(crate) undo_gravity: Option<f32>,
    pub(crate) still_time: f32,
    pub(crate) radius: f32,
    pub(crate) toi_history: crate::toi::ToiHistory,
}

impl Body {
    pub(crate) fn new(d: BodyDesc) -> Body {
        let dynamic = d.motion == MotionType::Dynamic;
        let (inv_mass, inv_i) = if dynamic {
            let i = d.inertia.unwrap_or_else(|| d.shape.inertia_diag(d.mass));
            (1.0 / d.mass, v3(1.0 / i.x, 1.0 / i.y, 1.0 / i.z))
        } else {
            (0.0, V3::ZERO)
        };
        let e = d.shape.local_aabb().extent();
        Body {
            radius: e.len(),
            shape: d.shape,
            tf: d.tf,
            motion: d.motion,
            lin_vel: V3::ZERO,
            ang_vel: V3::ZERO,
            inv_mass,
            inv_inertia_local: inv_i,
            friction: d.friction,
            restitution: d.restitution,
            linear_damping: d.linear_damping,
            angular_damping: d.angular_damping,
            filter_info: d.filter_info,
            user_data: d.user_data,
            continuous: d.continuous,
            active: true,
            force: V3::ZERO,
            torque: V3::ZERO,
            undo_gravity: None,
            still_time: 0.0,
            toi_history: Default::default(),
        }
    }
    pub fn is_dynamic(&self) -> bool {
        self.motion == MotionType::Dynamic
    }
    pub fn mass(&self) -> f32 {
        if self.inv_mass > 0.0 { 1.0 / self.inv_mass } else { 0.0 }
    }
    pub fn aabb(&self) -> Aabb {
        self.shape.aabb(&self.tf)
    }
    /// World-space inverse inertia applied to `v`.
    pub fn inv_inertia_mul(&self, v: V3) -> V3 {
        let r = self.tf.rot.to_m3();
        r.mul_v(r.tmul_v(v).mul_elem(self.inv_inertia_local))
    }
    pub fn velocity_at(&self, p: V3) -> V3 {
        self.lin_vel + self.ang_vel.cross(p - self.tf.pos)
    }
    pub fn rot(&self) -> Quat {
        self.tf.rot
    }
}
