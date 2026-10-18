//! Effect of a powerplay on the physics world: the keyframed rigid bodies of an animated system follow their bone, and the areas of effect
//! push the dynamic bodies inside their box (docs/46 section 7).
use crate::library::Library;
use crate::pose::Affine;
use ss_driving::props::quat_from_m3;
use ss_level::collision::AreaOfEffect;
use ss_physics::math::M3;
use ss_physics::{v3, BodyDesc, BodyId, MotionType, Tf, World, V3, FIXED_DT};

pub fn tf_of(a: &Affine) -> Tf {
    let c = |i: usize| v3(a.rot[i][0], a.rot[i][1], a.rot[i][2]);
    Tf { pos: v3(a.t[0], a.t[1], a.t[2]), rot: quat_from_m3(&M3::from_cols(c(0), c(1), c(2))) }
}

fn v(p: [f32; 3]) -> V3 {
    v3(p[0], p[1], p[2])
}

/// A keyframed body and the bone that drives it.
#[derive(Debug, Clone)]
pub struct Link {
    pub body: BodyId,
    pub bone: usize,
    tf0: Tf,
    /// Bone matrix of the first pose, inverted.
    rest_inv: Affine,
    placement: Affine,
}

/// Adds the keyframed bodies of animated system `system` to `world`, bound to the bone named `joint_<leaf of the body name>`.
/// `pose0` is the palette at clip time 0 and `placement` the matrix that puts the skeleton in the world.
pub fn bind(world: &mut World, lib: &Library, system: usize, placement: Affine, pose0: &[Affine]) -> Vec<Link> {
    let sys = &lib.pack.systems[system];
    let Some(sk) = &sys.skeleton else { return Vec::new() };
    let mut out = Vec::new();
    for b in lib.pack.bodies.iter().filter(|b| b.system == sys.event_name) {
        let leaf = b.name.rsplit('|').next().unwrap_or("");
        let Some(bone) = sk.bones.iter().position(|n| n.strip_prefix("joint_") == Some(leaf)) else { continue };
        let Some(pb) = lib.bodies.iter().find(|p| p.name == b.name && p.tf.pos == v(b.position)) else { continue };
        let Some(shape) = pb.shape.clone() else { continue };
        let mut d = BodyDesc::new(shape, pb.tf, MotionType::Keyframed).material(pb.friction, pb.restitution);
        d.mass = 0.0;
        let id = world.add_body(d);
        out.push(Link { body: id, bone, tf0: pb.tf, rest_inv: pose0[bone].inverse(), placement });
    }
    out
}

impl Link {
    /// Target transform of the body for the palette `pose`: the motion of the bone since the first pose, taken in world axes.
    pub fn target(&self, pose: &[Affine]) -> Tf {
        let delta = pose[self.bone].after(&self.rest_inv);
        let w = self.placement.after(&delta).after(&self.placement.inverse());
        let m = tf_of(&w);
        Tf { pos: m.apply(self.tf0.pos), rot: m.rot.mul(self.tf0.rot).normalized() }
    }

    /// Drives the body to the pose by velocity, as a hard keyframe: the world integrates it in its next step.
    pub fn drive(&self, world: &mut World, pose: &[Affine]) {
        let t = self.target(pose);
        let cur = world.body(self.body).tf;
        let lin = (t.pos - cur.pos) * (1.0 / FIXED_DT);
        let q = t.rot.mul(cur.rot.conj());
        let s = if q.w < 0.0 { -2.0 } else { 2.0 };
        let ang = v3(q.x, q.y, q.z) * (s / FIXED_DT);
        world.set_velocity(self.body, lin, ang);
    }
}

/// Box of an area of effect with its impulses (`HavokAreaOfEffectExportUserData`).
#[derive(Debug, Clone)]
pub struct Area {
    pub center: V3,
    pub axes: [V3; 3],
    pub half: V3,
    pub center_impulse: f32,
    pub boundary_impulse: f32,
    pub delay: f32,
    pub duration: f32,
    pub looped: bool,
}

impl Area {
    pub fn from_data(a: &AreaOfEffect) -> Option<Area> {
        let b = a.body.as_ref()?;
        let h = b.box_half_extents?;
        Some(Area { center: v(b.position), axes: [v(b.rotation[0]), v(b.rotation[1]), v(b.rotation[2])], half: v(h), center_impulse: a.center_impulse, boundary_impulse: a.boundary_impulse, delay: a.delay, duration: a.duration, looped: a.looped })
    }

    /// Normalised distance from the centre in the box (0 centre, 1 boundary), `None` outside.
    pub fn depth(&self, p: V3) -> Option<f32> {
        let d = p - self.center;
        let l = [d.dot(self.axes[0]) / self.half.x, d.dot(self.axes[1]) / self.half.y, d.dot(self.axes[2]) / self.half.z];
        let r = l.iter().fold(0.0f32, |m, x| m.max(x.abs()));
        (r <= 1.0).then_some(r)
    }

    /// Radial impulse on every dynamic body inside the box, linear in the depth between the two impulses, along centre -> body (up when it is at the centre).
    /// The exe's tweaks (`Animations/AreaOfEffect/*`: impulse limit, impulse position on the car, extra impulse from inward velocity) are not applied [?].
    pub fn push(&self, world: &mut World, ids: &[BodyId]) -> usize {
        let mut n = 0;
        for &id in ids {
            let b = world.body(id);
            if !b.is_dynamic() {
                continue;
            }
            let p = b.tf.pos;
            let Some(r) = self.depth(p) else { continue };
            let dir = (p - self.center).norm_or(V3::Y);
            let mag = self.center_impulse + (self.boundary_impulse - self.center_impulse) * r;
            world.apply_impulse(id, dir * mag, p);
            n += 1;
        }
        n
    }
}
