//! A car on the rigid-body world: body creation from the chassis settings (`0x8cfa70`), the origin / centre-of-mass adapter
//! that lets `ss_vehicle::sim::VehicleSim` drive the `ss-physics` body, and the two ray jobs the vehicle manager casts between the
//! Havok step and the update.
use ss_physics::body::BodyDesc;
use ss_physics::config::NOMINAL_GRAVITY;
use ss_physics::filter::{info, LAYER_CARWHEELS, LAYER_CAR_VS_ENV_SKIN};
use std::sync::Arc;

/// `CRASH_STATE_RAYCASTS` (docs/review/05 section 5): the layer of the corner-test rays of the mode machine.
pub const LAYER_CRASH_STATE_RAYCASTS: u32 = 14;
use ss_physics::math::M3;
use ss_physics::query::{PhantomId, RejectBody};
use ss_physics::shape::Child;
use ss_physics::{v3, Aabb, BodyId, Quat, Shape, Tf, World, V3};
use ss_vehicle::crash_ctx::{CornerWorld, Lcg};
use ss_vehicle::crash_machine::CrashBody;
use ss_vehicle::crash_state::CrashConfig;
use ss_vehicle::crash_step::{CrashMode, ModeEnv};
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
    /// Wheel centres in the car frame (`<car>.rdata`, front +x, front -x, rear +x, rear -x); `None` for the 29 car names without that file (the AI variants and `Default`).
    pub hubs: Option<[[f32; 4]; 4]>,
}

impl CarSpec {
    /// Loads the settings, then repairs `Steering/TimeSteeringToSensitivity`: the 71 files carry its samples and `TimeMax` but not
    /// the scale row, so the loader leaves an empty curve and the steering would never move. Scale 1.0 (the registered range is
    /// [0, 1]) is **[inf]**; the constructor value of absent settings is open (chapter 6b question 4).
    /// The wheel centres come from the car's `.rdata` (see [`wheel_centres`]); 39 of the 68 car names have one, the others keep the
    /// constructor values.
    pub fn from_params(p: &dyn ss_vehicle::Params, rdata: Option<&[u8]>) -> CarSpec {
        let mut s = VehicleSettings::load(p);
        if s.steering.time_steering_to_sensitivity.samples().is_empty()
            && let (Some(samples), Some(x_max)) = (p.array("Steering", "TimeSteeringToSensitivity"), p.float("Steering", "TimeSteeringToSensitivity_TimeMax"))
        {
            s.steering.time_steering_to_sensitivity = ss_vehicle::Curve::new(samples, x_max, 1.0);
        }
        CarSpec::from_settings(s, rdata.and_then(wheel_centres))
    }

    pub fn from_settings(s: VehicleSettings, hubs: Option<[[f32; 4]; 4]>) -> CarSpec {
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

/// The corner-test phantom of the mode machine: rays on layer `CRASH_STATE_RAYCASTS`, the car's own body rejected.
impl CornerWorld for BodyAdapter<'_> {
    fn set_aabb(&self, _lo: [f32; 4], _hi: [f32; 4]) {}
    fn cast(&self, from: [f32; 4], to: [f32; 4]) -> Option<[f32; 3]> {
        let h = self.world.cast_ray(v3(from[0], from[1], from[2]), v3(to[0], to[1], to[2]), info(LAYER_CRASH_STATE_RAYCASTS, 0), Some(self.id))?;
        Some([h.normal.x, h.normal.y, h.normal.z])
    }
}

impl CrashBody for BodyAdapter<'_> {
    /// `0x8228a0(3)`: the world box of the body's shape.
    fn shape_bounds(&self) -> ([f32; 3], [f32; 3]) {
        let a = self.world.body(self.id).aabb();
        ([a.min.x, a.min.y, a.min.z], [a.max.x, a.max.y, a.max.z])
    }
    fn inverse_inertia_diagonal(&self) -> [f32; 3] {
        let i = self.world.body(self.id).inv_inertia_local;
        [i.x, i.y, i.z]
    }
    fn set_damping(&mut self, linear: f32, angular: f32) {
        let b = self.world.body_mut(self.id);
        b.linear_damping = linear;
        b.angular_damping = angular;
    }
    /// `0x630f40`: the origin stays where it is, the centre of mass moves to `c` in the body frame.
    fn set_center_of_mass_local(&mut self, c: [f32; 4]) {
        if p3(c) == self.com_local {
            return;
        }
        let mut tf = self.world.body(self.id).tf;
        let origin = tf.pos - tf.rot.rotate(self.com_local);
        self.com_local = p3(c);
        tf.pos = origin + tf.rot.rotate(self.com_local);
        self.world.set_transform(self.id, tf);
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
    /// new and removed contacts of the car body (see [`Car::enable_contacts`])
    pub contacts: Option<crate::chassis_feed::Queue>,
    /// layer-table types of the impacts synthesised from the continuous collision in the last update (their "removal" comes one update later)
    toi_types: Vec<u32>,
    /// Run the chassis filter and response on the impacts resolved by continuous collision, as Havok's added-callbacks would. Off: with the car as a single
    /// box the wall rule rejects the nose-face point and a 62 mph wall hit no longer starts the crash motion (docs/36 section 11).
    pub filter_toi_impacts: bool,
    /// linear and angular velocity at the end of the previous update: what the callback sees before the solver changes them
    prev_motion: (V3, V3),
    pub spec: CarSpec,
    /// centre of mass in the car frame (`Chassis/COM`, moved by the mode machine)
    pub com_local: V3,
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
        let com_local = spec.com;
        Car { contacts: None, toi_types: Vec::new(), filter_toi_impacts: false, prev_motion: (V3::ZERO, V3::ZERO), spec, com_local, body, phantom, sim }
    }

    pub fn origin(&self, world: &World) -> V3 {
        let b = world.body(self.body);
        b.tf.pos - b.tf.rot.rotate(self.com_local)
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

    /// Starts the mode state machine (`veh+0x670`) with the shared crash-state object.
    pub fn enable_crash(&mut self, config: Arc<CrashConfig>) {
        self.sim.crash = Some(CrashMode::new(config));
    }

    /// Routes the contacts of the car body to the chassis collision callback (`ss_vehicle::chassis_callback`) at the start of each update, and
    /// lets the filter `0x8c67f0` and the response `0x8c6e10` decide on every new contact point (`ss_driving::chassis_feed`). Replaces the world's listener.
    pub fn enable_contacts(&mut self, world: &mut World, materials: &crate::chassis_feed::Materials) {
        Car::enable_contacts_for(&mut [self], world, materials);
    }

    /// [`Car::enable_contacts`] for several cars at once: the world holds one listener, so a second call would leave the first car without its callback.
    pub fn enable_contacts_for(cars: &mut [&mut Car], world: &mut World, materials: &crate::chassis_feed::Materials) {
        let mut chain = Vec::with_capacity(cars.len());
        for car in cars.iter_mut() {
            let queue = crate::chassis_feed::Queue::default();
            if let Ok(mut s) = queue.lock() {
                s.snap.materials = materials.clone();
            }
            chain.push(crate::chassis_feed::ChassisListener { car: car.body, queue: queue.clone() });
            car.contacts = Some(queue);
        }
        world.set_listener(Some(Box::new(crate::chassis_feed::ChassisListeners(chain))));
        for car in cars.iter() {
            car.refresh_listener(world);
        }
    }

    /// The spark records the chassis filter queued since the last call (`0x8da8b0`), for the effects and sound feeds.
    pub fn take_sparks(&self) -> Vec<ss_vehicle::chassis_filter::SparkRecord> {
        self.contacts.as_ref().and_then(|q| q.lock().ok().map(|mut s| std::mem::take(&mut s.sparks))).unwrap_or_default()
    }

    /// The callback on every queued contact, newest first in `sim.events` as the original's list. **[inf]** the Havok contact record is rebuilt
    /// from the physics event: the direction points towards body A (`-normal`), `p0` / `p1` are the point velocities of A and B before the solve
    /// (the car's from the previous update), the gate byte is 1 and `+0xa8` stays at its initial -1; the property record the callback edits is dropped.
    fn feed_contacts(&mut self, world: &World, materials: &dyn MaterialMap) {
        use ss_vehicle::chassis_callback::{Body, Contact};
        use ss_vehicle::contact::OtherBody;
        let Some(q) = self.contacts.clone() else { return };
        let (added, mut removed, kicks) = match q.lock() {
            Ok(mut s) => (std::mem::take(&mut s.added), std::mem::take(&mut s.removed), std::mem::take(&mut s.kicks)),
            Err(_) => return,
        };
        // a synthesised impact lives one update
        removed.extend(std::mem::take(&mut self.toi_types));
        for ty in removed {
            ss_vehicle::chassis_response::reaction(ty, &mut self.sim.f);
        }
        if kicks > 0 {
            self.sim.f.t189c = 0.25;
        }
        let mut hits: Vec<_> = added;
        // The continuous collision (TOI) resolves the impact without a manifold, so the listener never sees it: synthesise the event from the
        // sweep. **[inf]** the point is the car's box face towards the other body, the impulse is not known.
        let car_tf = world.body(self.body).tf;
        for t in world.toi_events().iter().filter(|t| t.body_a == self.body || t.body_b == self.body) {
            let car_is_a = t.body_a == self.body;
            let to_other = if car_is_a { t.normal } else { -t.normal };
            let r = car_tf.rot.to_m3();
            let h = self.spec.half;
            let reach = h.x * to_other.dot(r.col(0)).abs() + h.y * to_other.dot(r.col(1)).abs() + h.z * to_other.dot(r.col(2)).abs();
            let (la, lb) = (ss_physics::filter::layer(world.body(t.body_a).filter_info), ss_physics::filter::layer(world.body(t.body_b).filter_info));
            let ty = ss_physics::tables::COLLISION_TYPE[la as usize][lb as usize];
            self.toi_types.push(ty as u32);
            let mut ev = ss_physics::contact::ContactEvent {
                body_a: t.body_a,
                body_b: t.body_b,
                user_a: 0,
                user_b: 0,
                layer_a: la,
                layer_b: lb,
                collision_type: ty,
                position: car_tf.pos + to_other * reach,
                normal: t.normal,
                dist: 0.0,
                key_a: 0,
                key_b: 0,
                friction: 0.0,
                restitution: 0.0,
                reject: false,
                mass: [world.body(t.body_a).mass(), world.body(t.body_b).mass()],
                motion: [world.body(t.body_a).motion, world.body(t.body_b).motion],
                inv_mass_scale: [1.0, 1.0],
                impulse: 0.0,
            };
            // Havok reports the impacts of continuous collision through the same added-callbacks; see `filter_toi_impacts`
            let gate = match q.lock() {
                Ok(mut s) if self.filter_toi_impacts => {
                    let g = crate::chassis_feed::judge(&mut s, self.body, &mut ev, DEFAULT_MATERIAL);
                    if std::mem::take(&mut s.kicks) > 0 {
                        self.sim.f.t189c = 0.25;
                    }
                    g
                }
                _ => true,
            };
            hits.push((ev, gate));
        }
        for (e, gate) in hits {
            let car_is_a = e.body_a == self.body;
            let other_id = if car_is_a { e.body_b } else { e.body_a };
            let (cb, ob) = (world.body(self.body), world.body(other_id));
            let com = cb.tf.pos;
            let origin = self.origin(world);
            let cols = cb.tf.rot.to_m3();
            let m = [v4(cols.col(0)), v4(cols.col(1)), v4(cols.col(2)), [origin.x, origin.y, origin.z, 0.0]];
            let chassis = Body { addr: 1, chassis: true, m, f134: com.y, ..Default::default() };
            let ocols = ob.tf.rot.to_m3();
            let other_key = if car_is_a { e.key_b } else { e.key_a };
            let other = Body { addr: 2, m: [v4(ocols.col(0)), v4(ocols.col(1)), v4(ocols.col(2)), [ob.tf.pos.x, ob.tf.pos.y, ob.tf.pos.z, 0.0]], material: materials.material_type(other_id, other_key), ..Default::default() };
            let car_v = self.prev_motion.0 + self.prev_motion.1.cross(e.position - com);
            let other_v = ob.lin_vel + ob.ang_vel.cross(e.position - ob.tf.pos);
            let (va, vb) = if car_is_a { (car_v, other_v) } else { (other_v, car_v) };
            let c = Contact {
                dir: v4(-e.normal),
                p0: v4(va),
                p1: v4(vb),
                vel: v4(e.position),
                f80: e.impulse,
                id_a: e.key_a,
                id_b: e.key_b,
                layer_a: e.layer_a,
                layer_b: e.layer_b,
                gate: gate as u8,
                w_a8: u32::MAX,
            };
            let (mut a, mut b) = if car_is_a { (chassis, other) } else { (other, chassis) };
            let o = OtherBody { origin: [ob.tf.pos.x, ob.tf.pos.y, ob.tf.pos.z], col0: [ocols.col(0).x, ocols.col(0).y, ocols.col(0).z], velocity: [ob.lin_vel.x, ob.lin_vel.y, ob.lin_vel.z], user: None };
            self.sim.on_chassis_contact(e.collision_type as u32, &c, &mut a, &mut b, o, 0, &mut [0.0; 8]);
        }
    }

    /// The numbers the listener's filter and response read of the car, taken after each update.
    fn refresh_listener(&self, world: &World) {
        use ss_vehicle::chassis_filter::{crashed, FilterVeh};
        use ss_vehicle::chassis_response::RespVeh;
        let Some(q) = &self.contacts else { return };
        let f = &self.sim.f;
        let ch = &self.sim.cfg.chassis;
        let b = world.body(self.body);
        let cols = b.tf.rot.to_m3();
        let o = self.origin(world);
        let (grip, crash_restitution) = match &self.sim.crash {
            Some(c) => (c.state.f(0x58), c.config.f(ss_vehicle::crash_state::RECORDS + ss_vehicle::crash_state::RECORD_SIZE * f.state.min(0x1d) as usize + 0x94)),
            None => (0.0, 0.0),
        };
        let resp = RespVeh {
            state: f.state,
            ground_state: self.sim.ground.state,
            category: f.v4,
            flag_1758: f.flag_1758,
            flag_1759: f.flag_1759,
            b1868: f.b1868,
            grip,
            mass: b.mass(),
            scales: [
                ch.inverse_mass_scale_if_demolition_boss_vs_drone,
                ch.inverse_mass_scale_if_standard_vs_drone,
                ch.inverse_mass_scale_if_standard_vs_crashed_drone,
                ch.inverse_mass_scale_if_drone_vs_demolition_boss,
                ch.inverse_mass_scale_if_drone_vs_standard,
                ch.inverse_mass_scale_if_crashed_drone_vs_standard,
                ch.make_shunted_cars_lighter_on_collisions_by_this_amount,
                ch.make_this_car_lighter_on_collisions_by_this_amount_if_it_is_ai,
                ch.make_remote_cars_lighter_on_collisions_by_this_amount,
            ],
            crash_restitution,
            up: self.sim.snap.cols[1],
        };
        let filter = FilterVeh {
            state: f.state,
            ground_state: self.sim.ground.state,
            b1867: f.mode.b1867,
            crashed: crashed(f.state, f.has_game_object, f.race_table_byte),
            push_enabled: f.push_enabled,
            kick_timer: f.t189c,
            speed: self.sim.snap.speed,
            mode3: f.mode_is_3,
        };
        if let Ok(mut s) = q.lock() {
            s.snap.resp = resp;
            s.snap.filter = filter;
            s.snap.frame = [v4(cols.col(0)), v4(cols.col(1)), v4(cols.col(2)), [o.x, o.y, o.z, 0.0]];
        }
    }

    /// The state reset of the respawn (`0x8c9270`, called from `0x8bd0a0` and the manager's reset): the mode machine goes back to normal driving
    /// with its timers cleared. Nothing else ends a crash motion; the dispatcher `0x8cd730` has no exit (docs/review/06b section 13.10).
    pub fn reset_mode(&mut self) {
        if let Some(c) = self.sim.crash.as_mut() {
            c.state.reset();
        }
        self.sim.f.state = ss_vehicle::sim::NORMAL_STATE;
        self.sim.f.grip_scale = 1.0;
    }

    /// The crash triggers the vehicle reset `0x8bd0a0` clears (`veh+0x185c`, `+0x1860`, `+0x1864..0x1867`, `+0x186a`, `+0x1874`, `+0x1878`): left set, a flip puts the car
    /// back in a crash state on the tick after its respot.
    fn clear_crash_triggers(&mut self) {
        let f = &mut self.sim.f;
        f.flag_185c = false;
        let m = &mut f.mode;
        (m.b1864, m.b1865, m.b1866, m.b1867, m.b1878, m.b186a, m.other_vehicle, m.event) = (false, false, false, false, false, false, false, None);
    }

    /// Puts the stopped car with its origin at `origin` and the frame `rot`: velocities cleared, rays re-placed, mode machine reset (`reset_mode`).
    pub fn respawn(&mut self, world: &mut World, origin: V3, rot: Quat) {
        let (id, com) = (self.body, self.spec.com);
        self.com_local = com;
        world.set_transform(id, Tf { pos: origin + rot.rotate(com), rot });
        world.set_velocity(id, V3::ZERO, V3::ZERO);
        self.sim.place(&BodyAdapter { world, id, com_local: com }, self.spec.hubs);
        self.prev_motion = (V3::ZERO, V3::ZERO);
        self.toi_types.clear();
        self.reset_mode();
        self.clear_crash_triggers();
        world.set_phantom_aabb(self.phantom, aabb_of(self.sim.phantom_box));
    }

    /// [`Car::update`] with the mode state machine running (needs [`Car::enable_crash`]); `rng` is the generator at `0xd48974`.
    pub fn update_with_crash(&mut self, world: &mut World, controls: &Controls, materials: &dyn MaterialMap, dt: f32, rng: &mut Lcg) -> Report {
        self.run(world, controls, materials, dt, Some(rng))
    }

    /// One substep after the Havok step (chapter 6b section 10): the two ray jobs, then the update `0x8c1450`.
    pub fn update(&mut self, world: &mut World, controls: &Controls, materials: &dyn MaterialMap, dt: f32) -> Report {
        self.run(world, controls, materials, dt, None)
    }

    fn run(&mut self, world: &mut World, controls: &Controls, materials: &dyn MaterialMap, dt: f32, rng: Option<&mut Lcg>) -> Report {
        self.feed_contacts(world, materials);
        let hits = self.cast_suspension_rays(world, materials);
        self.cast_clearance_rays(world, &hits);
        let i = &mut self.sim.input;
        i.steer = controls.steer;
        i.p38 = controls.throttle;
        i.p18 = controls.brake;
        i.flag_4c = controls.handbrake;
        let mut ad = BodyAdapter { world: &mut *world, id: self.body, com_local: self.com_local };
        match rng {
            Some(rng) if self.sim.crash.is_some() => {
                let mut env = ModeEnv { rng, other: None };
                self.sim.step_with_mode(&mut ad, &hits, dt, false, &mut env);
            }
            _ => {
                self.sim.step(&mut ad, &hits, dt, false);
            }
        }
        self.com_local = ad.com_local;
        self.prev_motion = (world.body(self.body).lin_vel, world.body(self.body).ang_vel);
        self.refresh_listener(world);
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
