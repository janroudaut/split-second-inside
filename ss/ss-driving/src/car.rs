//! A car on the rigid-body world: body creation from the chassis settings (`0x8cfa70`), the origin / centre-of-mass adapter
//! that lets `ss_vehicle::sim::VehicleSim` drive the `ss-physics` body, and the two ray jobs the vehicle manager casts between the
//! Havok step and the update.
use ss_physics::body::BodyDesc;
use ss_physics::config::NOMINAL_GRAVITY;
use ss_physics::filter::{info, LAYER_CARWHEELS, LAYER_CAR_VS_ENV_SKIN};
use ss_physics::math::M3;
use ss_physics::query::{PhantomId, RejectBody};
use ss_physics::shape::Child;
use ss_physics::{v3, Aabb, BodyId, Quat, Shape, Tf, World, V3};
use ss_vehicle::ground::ClearanceRay;
use ss_vehicle::interface::{CarBody, InertiaView, RigidBodyCommands, RigidBodyView};
use ss_vehicle::sim::{NoHooks, VehicleSim};
use ss_vehicle::suspension::{OwnerMotion, RayHit, DEFAULT_MATERIAL};
use ss_vehicle::VehicleSettings;

/// Length of the long ray job (literal `0xc35238`). [obs]
pub const CLEARANCE_RAY_LENGTH: f32 = 50.0;
/// Height of the chassis box bottom above the origin plane. **[?]** The Musclecar rests with its origin about at the ground, so the box has to start above it.
pub const CHASSIS_CLEARANCE: f32 = 0.25;

#[derive(Clone, Debug)]
pub struct CarSpec {
    pub settings: VehicleSettings,
    pub mass: f32,
    /// `Chassis/COM`, car frame.
    pub com: V3,
    /// Principal inertia, car axes, from `0x8cfa70`: `scale * m / 12 * (L^2 + H^2, W^2 + L^2, W^2 + H^2)`. [obs]
    pub inertia: V3,
    /// Chassis collision box: the shape of the original is built elsewhere and was not read. [?] The inertia dimensions are used, with the box
    /// bottom `CHASSIS_CLEARANCE` above the origin plane.
    pub half: V3,
    /// Wheel centres in the car frame (`<car>.rdata`, front +x, front -x, rear +x, rear -x).
    pub hubs: [[f32; 4]; 4],
}

impl CarSpec {
    /// Loads the settings, then repairs `Steering/TimeSteeringToSensitivity`: the 71 files carry its samples and `TimeMax` but not
    /// the scale row, so the loader leaves an empty curve and the steering would never move. Scale 1.0 (the registered range is
    /// [0, 1]) is **[inf]**; the constructor value of absent settings is open (chapter 6b question 4).
    /// The wheel centres come from the car's `.rdata` (see [`wheel_centres`]); without it they are derived from the hard points.
    pub fn from_params(p: &dyn ss_vehicle::Params, rdata: Option<&[u8]>) -> CarSpec {
        let mut s = VehicleSettings::load(p);
        if s.steering.time_steering_to_sensitivity.samples().is_empty()
            && let (Some(samples), Some(x_max)) = (p.array("Steering", "TimeSteeringToSensitivity"), p.float("Steering", "TimeSteeringToSensitivity_TimeMax"))
        {
            s.steering.time_steering_to_sensitivity = ss_vehicle::Curve::new(samples, x_max, 1.0);
        }
        let hubs = rdata.and_then(wheel_centres).unwrap_or_else(|| centres_from_hard_points(&s));
        CarSpec::from_settings(s, hubs)
    }

    pub fn from_settings(s: VehicleSettings, hubs: [[f32; 4]; 4]) -> CarSpec {
        let c = &s.chassis;
        let (l, w, h) = (c.chassis_length_for_inertia, c.chassis_width_for_inertia, c.chassis_height_for_inertia);
        let k = c.inertia_scale * c.mass * (1.0 / 12.0);
        CarSpec {
            mass: c.mass,
            com: v3(c.com[0], c.com[1], c.com[2]),
            inertia: v3(k * (l * l + h * h), k * (w * w + l * l), k * (w * w + h * h)),
            half: v3(w * 0.5, h * 0.5, l * 0.5),
            hubs,
            settings: s,
        }
    }
}

/// `<car>.rdata` (read by `0x8da170`): `u32 1`, `u32 4`, then the four wheel centres as three floats each.
pub fn wheel_centres(d: &[u8]) -> Option<[[f32; 4]; 4]> {
    let word = |i: usize| d.get(4 * i..4 * i + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
    if word(0)? != 1 || word(1)? != 4 {
        return None;
    }
    let f = |i: usize| word(i).map(f32::from_bits);
    let mut out = [[0.0; 4]; 4];
    for (k, o) in out.iter_mut().enumerate() {
        *o = [f(2 + 3 * k)?, f(3 + 3 * k)?, f(4 + 3 * k)?, 0.0];
    }
    Some(out)
}

/// Wheel centres from the registered axle hard points when the car has no `.rdata`.
pub fn centres_from_hard_points(s: &VehicleSettings) -> [[f32; 4]; 4] {
    let (f, r) = (s.suspension.front_axle_hard_point, s.suspension.rear_axle_hard_point);
    [[f[0].abs(), f[1], f[2], 0.0], [-f[0].abs(), f[1], f[2], 0.0], [r[0].abs(), r[1], r[2], 0.0], [-r[0].abs(), r[1], r[2], 0.0]]
}

/// Car frame (lateral, up, forward) from a forward direction and an up hint; right-handed.
pub fn frame_from_forward_up(forward: V3, up: V3) -> Quat {
    let f = forward.normalized();
    let lat = up.cross(f).normalized();
    let u = f.cross(lat);
    crate::props::quat_from_m3(&M3::from_cols(lat, u, f))
}

/// The driver's inputs of one substep, in the units of the input state at `veh+0x500`.
#[derive(Clone, Copy, Debug, Default)]
pub struct Controls {
    /// -1..1
    pub steer: f32,
    /// 0..1 (`+0x38`, read as the gas)
    pub throttle: f32,
    /// 0..1 (`+0x18`, read as the brake pedal)
    pub brake: f32,
    /// byte `+0x4c`, the handbrake-like sticky stop
    pub handbrake: bool,
}

/// Material type (`cHavokMeshMaterial.type`) of a triangle of a world body; bodies without a table report [`DEFAULT_MATERIAL`].
pub trait MaterialMap {
    fn material_type(&self, body: BodyId, triangle: u32) -> u32;
}

impl MaterialMap for () {
    fn material_type(&self, _: BodyId, _: u32) -> u32 {
        DEFAULT_MATERIAL
    }
}

/// Over a [`World`]: the `RigidBodyView` / `RigidBodyCommands` / `InertiaView` of the vehicle code. `ss-physics` positions the body at its
/// centre of mass; the origin of the original (`+0x110`) is `com - R * Chassis/COM`.
pub struct BodyAdapter<'a> {
    pub world: &'a mut World,
    pub id: BodyId,
    pub com_local: V3,
}

fn v4(v: V3) -> [f32; 4] {
    [v.x, v.y, v.z, 0.0]
}

fn p3(a: [f32; 4]) -> V3 {
    v3(a[0], a[1], a[2])
}

impl RigidBodyView for BodyAdapter<'_> {
    fn mass(&self) -> f32 {
        self.world.body(self.id).mass()
    }
    fn origin(&self) -> [f32; 3] {
        let b = self.world.body(self.id);
        let o = b.tf.pos - b.tf.rot.rotate(self.com_local);
        [o.x, o.y, o.z]
    }
    fn center_of_mass(&self) -> [f32; 3] {
        let p = self.world.body(self.id).tf.pos;
        [p.x, p.y, p.z]
    }
    fn orientation(&self) -> [f32; 4] {
        let q = self.world.body(self.id).tf.rot;
        [q.x, q.y, q.z, q.w]
    }
    fn rotation_columns(&self) -> [[f32; 4]; 3] {
        let m = self.world.body(self.id).tf.rot.to_m3();
        [v4(m.col(0)), v4(m.col(1)), v4(m.col(2))]
    }
    fn linear_velocity(&self) -> [f32; 4] {
        v4(self.world.body(self.id).lin_vel)
    }
    fn angular_velocity(&self) -> [f32; 4] {
        v4(self.world.body(self.id).ang_vel)
    }
}

impl RigidBodyCommands for BodyAdapter<'_> {
    fn set_linear_velocity(&mut self, v: [f32; 4]) {
        let w = self.world.body(self.id).ang_vel;
        self.world.set_velocity(self.id, p3(v), w);
    }
    fn set_angular_velocity(&mut self, w: [f32; 4]) {
        let v = self.world.body(self.id).lin_vel;
        self.world.set_velocity(self.id, v, p3(w));
    }
    fn apply_impulse(&mut self, impulse: [f32; 4]) {
        let at = self.world.body(self.id).tf.pos;
        self.world.apply_impulse(self.id, p3(impulse), at);
    }
    fn apply_force_at_point(&mut self, dt: f32, force: [f32; 4], point: [f32; 4]) {
        self.world.apply_impulse(self.id, p3(force) * dt, p3(point));
    }
    fn apply_force(&mut self, dt: f32, force: [f32; 4]) {
        let at = self.world.body(self.id).tf.pos;
        self.world.apply_impulse(self.id, p3(force) * dt, at);
    }
    fn apply_torque(&mut self, dt: f32, torque: [f32; 4]) {
        let b = self.world.body(self.id);
        let (v, w) = (b.lin_vel, b.ang_vel + b.inv_inertia_mul(p3(torque) * dt));
        self.world.set_velocity(self.id, v, w);
    }
    fn set_position(&mut self, p: [f32; 4]) {
        let mut tf = self.world.body(self.id).tf;
        tf.pos = p3(p) + tf.rot.rotate(self.com_local);
        self.world.set_transform(self.id, tf);
    }
    fn set_orientation(&mut self, q: [f32; 4]) {
        let mut tf = self.world.body(self.id).tf;
        let origin = tf.pos - tf.rot.rotate(self.com_local);
        tf.rot = Quat { x: q[0], y: q[1], z: q[2], w: q[3] }.normalized();
        tf.pos = origin + tf.rot.rotate(self.com_local);
        self.world.set_transform(self.id, tf);
    }
}

impl InertiaView for BodyAdapter<'_> {
    /// `R D R^T`, one row per basis vector (the tensor is symmetric).
    fn inverse_inertia_world(&self) -> [[f32; 4]; 3] {
        let b = self.world.body(self.id);
        [v4(b.inv_inertia_mul(v3(1.0, 0.0, 0.0))), v4(b.inv_inertia_mul(v3(0.0, 1.0, 0.0))), v4(b.inv_inertia_mul(v3(0.0, 0.0, 1.0)))]
    }
    fn inverse_mass(&self) -> f32 {
        self.world.body(self.id).inv_mass
    }
}

impl CarBody for BodyAdapter<'_> {
    /// `0x8bdef0` without the wheels: the sim wraps the body and adds the spin increments itself.
    fn force_and_spin(&mut self, v: [f32; 4], dt: f32) {
        let m = self.world.body(self.id).mass();
        self.apply_force(dt, [v[0] * m, v[1] * m, v[2] * m, m * v[3]]);
    }
}

/// What one update did, for tests and tools.
#[derive(Clone, Debug, Default)]
pub struct Report {
    /// the suspension ray of wheel k found the ground
    pub hits: [bool; 4],
    pub grounded: [bool; 4],
    pub wheels_on_ground: u32,
    /// suspension length of each wheel after the update
    pub lengths: [f32; 4],
    pub speed_mph: f32,
    pub forward_mph: f32,
    pub steer_angle: f32,
    pub ground_state: u32,
}

pub struct Car {
    pub spec: CarSpec,
    pub body: BodyId,
    pub phantom: PhantomId,
    pub sim: VehicleSim,
}

impl Car {
    /// Places the car with its origin at `origin` and the frame `rot`.
    pub fn spawn(world: &mut World, spec: CarSpec, origin: V3, rot: Quat) -> Car {
        let centre = v3(0.0, CHASSIS_CLEARANCE + spec.half.y, 0.0);
        let shape = Shape::Compound(vec![Child { tf: Tf::at(centre - spec.com), shape: Shape::Box { half: spec.half } }]);
        let c = &spec.settings.chassis;
        // friction and restitution 1.0 are the cinfo words stored at +0xdc / +0xe0 of the creation code [inf: field names]
        let mut desc = BodyDesc::dynamic(shape, Tf { pos: origin + rot.rotate(spec.com), rot }, spec.mass).material(1.0, 1.0).layer(info(LAYER_CAR_VS_ENV_SKIN, 0)).damping(c.linear_damping, c.angular_damping).continuous();
        desc.inertia = Some(spec.inertia);
        let body = world.add_body(desc);
        world.set_undo_gravity(body, Some(NOMINAL_GRAVITY));
        let mut sim = VehicleSim::with_hooks(spec.settings.clone(), NoHooks);
        sim.place(&BodyAdapter { world, id: body, com_local: spec.com }, spec.hubs);
        let phantom = world.add_phantom(aabb_of(sim.phantom_box), info(LAYER_CARWHEELS, 0), Some(Box::new(RejectBody(body))));
        world.update_phantoms();
        Car { spec, body, phantom, sim }
    }

    pub fn origin(&self, world: &World) -> V3 {
        let b = world.body(self.body);
        b.tf.pos - b.tf.rot.rotate(self.spec.com)
    }

    /// `0x8c0a20`: the suspension rays, from the starts and to the ends the previous update left in the holder, against the bodies the
    /// phantom reports (the chassis is rejected by its listener). Material types come from `materials`.
    pub fn cast_suspension_rays(&self, world: &World, materials: &dyn MaterialMap) -> [Option<RayHit>; 4] {
        let overlaps = world.phantom_overlaps(self.phantom);
        std::array::from_fn(|k| {
            let (s, e) = (self.sim.susp.start[k], self.sim.susp.end[k]);
            let h = world.cast_ray_among(overlaps.iter().copied(), v3(s[0], s[1], s[2]), v3(e[0], e[1], e[2]), info(LAYER_CARWHEELS, 0), None)?;
            let b = world.body(h.body);
            let mut keys = [u32::MAX; 8];
            keys[0] = h.key;
            Some(RayHit {
                fraction: h.fraction,
                normal: v4(h.normal),
                keys,
                filter_info: b.filter_info,
                material: materials.material_type(h.body, h.key),
                owner: OwnerMotion { com: [b.tf.pos.x, b.tf.pos.y, b.tf.pos.z], linear: [b.lin_vel.x, b.lin_vel.y, b.lin_vel.z], angular: [b.ang_vel.x, b.ang_vel.y, b.ang_vel.z] },
            })
        })
    }

    /// `0x8c0bf0`: for each wheel whose suspension ray found nothing, a [`CLEARANCE_RAY_LENGTH`] ray from the hub against the whole world; the entries of the
    /// other wheels keep their previous contents, and nothing is built outside the normal driving state.
    pub fn cast_clearance_rays(&mut self, world: &World, hits: &[Option<RayHit>; 4]) {
        if self.sim.f.state != ss_vehicle::sim::NORMAL_STATE {
            return;
        }
        for k in 0..4 {
            if hits[k].is_some() {
                continue;
            }
            let (st, d, len) = (self.sim.susp.start[k], self.sim.susp.dir[k], self.sim.susp.length[k]);
            let from = [(d[0] * len) + st[0], (d[1] * len) + st[1], (d[2] * len) + st[2], (d[3] * len) + st[3]];
            let to = [(d[0] * CLEARANCE_RAY_LENGTH) + from[0], (d[1] * CLEARANCE_RAY_LENGTH) + from[1], (d[2] * CLEARANCE_RAY_LENGTH) + from[2], (d[3] * CLEARANCE_RAY_LENGTH) + from[3]];
            let hit = world.cast_ray(v3(from[0], from[1], from[2]), v3(to[0], to[1], to[2]), info(LAYER_CARWHEELS, 0), Some(self.body)).map(|h| h.fraction);
            self.sim.clearance_rays[k] = ClearanceRay { from, to, hit };
        }
    }

    /// One substep after the Havok step (chapter 6b section 10): the two ray jobs, then the update `0x8c1450`.
    pub fn update(&mut self, world: &mut World, controls: &Controls, materials: &dyn MaterialMap, dt: f32) -> Report {
        let hits = self.cast_suspension_rays(world, materials);
        self.cast_clearance_rays(world, &hits);
        let i = &mut self.sim.input;
        i.steer = controls.steer;
        i.p38 = controls.throttle;
        i.p18 = controls.brake;
        i.flag_4c = controls.handbrake;
        let mut ad = BodyAdapter { world: &mut *world, id: self.body, com_local: self.spec.com };
        self.sim.step(&mut ad, &hits, dt, false);
        world.set_phantom_aabb(self.phantom, aabb_of(self.sim.phantom_box));
        let (v, fwd) = (world.body(self.body).lin_vel, world.body(self.body).tf.rot.rotate(v3(0.0, 0.0, 1.0)));
        Report {
            hits: std::array::from_fn(|k| hits[k].is_some()),
            grounded: self.sim.susp.grounded,
            wheels_on_ground: self.sim.susp.wheels_on_ground,
            lengths: self.sim.susp.length,
            speed_mph: ss_vehicle::kinematics::speed_mph_before([v.x, v.y, v.z]),
            forward_mph: ss_vehicle::kinematics::forward_speed_mph([fwd.x, fwd.y, fwd.z], [v.x, v.y, v.z]),
            steer_angle: self.sim.steering.angle,
            ground_state: self.sim.ground.state,
        }
    }

    /// Slot `slot` of an `ss-rewind` vehicle frame (position xyz, orientation quaternion x y z w); the flag word is left to the caller.
    pub fn capture(&self, world: &World, slot: usize, frame: &mut ss_rewind::vehicle::VehicleFrame) {
        let o = self.origin(world);
        let q = world.body(self.body).tf.rot;
        frame.pos[slot] = [o.x, o.y, o.z];
        frame.quat[slot] = [q.x, q.y, q.z, q.w];
    }
}

fn aabb_of(b: ([f32; 4], [f32; 4])) -> Aabb {
    Aabb::new(v3(b.0[0], b.0[1], b.0[2]), v3(b.1[0], b.1[1], b.1[2]))
}
