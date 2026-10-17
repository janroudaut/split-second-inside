//! A car on the rigid-body world: body creation from the chassis settings (`0x8cfa70`), the origin / centre-of-mass
//! adapter, the wheel rays with the chassis reject listener, and the post-step update that turns `ss-vehicle` outputs
//! into body commands.
use ss_physics::body::BodyDesc;
use ss_physics::config::NOMINAL_GRAVITY;
use ss_physics::filter::{info, LAYER_CARWHEELS, LAYER_CAR_VS_ENV_SKIN};
use ss_physics::math::M3;
use ss_physics::query::{PhantomId, RejectBody};
use ss_physics::shape::Child;
use ss_physics::{v3, Aabb, BodyId, Quat, Shape, Tf, World, V3};
use ss_vehicle::catchup::Catchup;
use ss_vehicle::interface::{Command, RigidBodyCommands, RigidBodyView, WheelRay, WheelRayCaster};
use ss_vehicle::input_timer::SignedInputTimer;
use ss_vehicle::rest::{Rest, RestAction, RestInputs};
use ss_vehicle::steering::{BodyView, NudgeContext, SteeringInput, SteeringState, SteeringTweaks};
use ss_vehicle::{aero, kinematics, VehicleSettings};

use crate::wheels::{WheelCtx, WheelForceModel};

/// Ray length beyond the start point (literal `0xc35238`). [obs]
pub const RAY_LENGTH: f32 = 50.0;
/// Height of the chassis box bottom above the origin plane. **[?]** The Musclecar rests with its origin about at the ground, so the box has to start above it.
pub const CHASSIS_CLEARANCE: f32 = 0.25;
/// `MGF/CarWheelRaycasts/RejectWheelRaycastWithNonVerticalSurfacesCosLimit`, read by `0x8c5c60`. [obs] value
pub const WHEEL_RAY_COS_LIMIT: f32 = 0.35;

#[derive(Clone, Debug)]
pub struct WheelSpec {
    /// Hard point in the car frame (origin, x lateral, y up, z forward).
    pub hub: V3,
    pub radius: f32,
    pub spring_length: f32,
    /// `Min/MaxSuspensionLength`; **[inf]** metres of hub travel below the hard point (the rest length `hub.y - radius` of the
    /// Musclecar, 0.438, lies between its 0.3 and 0.5).
    pub min_length: f32,
    pub max_length: f32,
    pub front: bool,
}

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
    pub wheels: [WheelSpec; 4],
}

impl CarSpec {
    /// Loads the settings, then repairs `Steering/TimeSteeringToSensitivity`: the 71 files carry its samples and `TimeMax` but not
    /// the scale row, so the loader leaves an empty curve and the steering would never move. Scale 1.0 (the registered range is
    /// [0, 1]) is **[inf]**; the constructor value of absent settings is open (chapter 6b question 4).
    pub fn from_params(p: &dyn ss_vehicle::Params) -> CarSpec {
        let mut s = VehicleSettings::load(p);
        if s.steering.time_steering_to_sensitivity.samples().is_empty()
            && let (Some(samples), Some(x_max)) = (p.array("Steering", "TimeSteeringToSensitivity"), p.float("Steering", "TimeSteeringToSensitivity_TimeMax"))
        {
            s.steering.time_steering_to_sensitivity = ss_vehicle::Curve::new(samples, x_max, 1.0);
        }
        CarSpec::from_settings(s)
    }

    /// Wheel order: front +x, front -x, rear +x, rear -x.
    pub fn from_settings(s: VehicleSettings) -> CarSpec {
        let c = &s.chassis;
        let (l, w, h) = (c.chassis_length_for_inertia, c.chassis_width_for_inertia, c.chassis_height_for_inertia);
        let k = c.inertia_scale * c.mass * (1.0 / 12.0);
        let su = &s.suspension;
        let wheel = |hp: [f32; 3], sign: f32, radius, spring_length, (min_length, max_length), front| WheelSpec { hub: v3(sign * hp[0].abs(), hp[1], hp[2]), radius, spring_length, min_length, max_length, front };
        let (f, r) = (su.front_axle_hard_point, su.rear_axle_hard_point);
        let wheels = [
            wheel(f, 1.0, su.front_axle_wheel_radius, su.front_axle_suspension_spring_length, (su.front_axle_min_suspension_length, su.front_axle_max_suspension_length), true),
            wheel(f, -1.0, su.front_axle_wheel_radius, su.front_axle_suspension_spring_length, (su.front_axle_min_suspension_length, su.front_axle_max_suspension_length), true),
            wheel(r, 1.0, su.rear_axle_wheel_radius, su.rear_axle_suspension_spring_length, (su.rear_axle_min_suspension_length, su.rear_axle_max_suspension_length), false),
            wheel(r, -1.0, su.rear_axle_wheel_radius, su.rear_axle_suspension_spring_length, (su.rear_axle_min_suspension_length, su.rear_axle_max_suspension_length), false),
        ];
        CarSpec {
            mass: c.mass,
            com: v3(c.com[0], c.com[1], c.com[2]),
            inertia: v3(k * (l * l + h * h), k * (w * w + l * l), k * (w * w + h * h)),
            half: v3(w * 0.5, h * 0.5, l * 0.5),
            wheels,
            settings: s,
        }
    }
}

/// Car frame (lateral, up, forward) from a forward direction and an up hint; right-handed.
pub fn frame_from_forward_up(forward: V3, up: V3) -> Quat {
    let f = forward.normalized();
    let lat = up.cross(f).normalized();
    let u = f.cross(lat);
    crate::props::quat_from_m3(&M3::from_cols(lat, u, f))
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Controls {
    /// -1..1
    pub steer: f32,
    /// 0..1
    pub throttle: f32,
}

/// Over a [`World`]: the `RigidBodyView` / `RigidBodyCommands` of the vehicle code. `ss-physics` positions the body at its centre of mass;
/// the origin of the original (`+0x110`) is `com - R * Chassis/COM`.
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

/// Wheel rays against the bodies the car's phantom reports (the chassis is rejected by the listener).
pub struct PhantomRays<'a> {
    pub world: &'a World,
    pub bodies: Vec<BodyId>,
}

impl WheelRayCaster for PhantomRays<'_> {
    fn cast(&self, from: [f32; 3], to: [f32; 3], _ignore_own_chassis: bool) -> Option<WheelRay> {
        let (f, t) = (v3(from[0], from[1], from[2]), v3(to[0], to[1], to[2]));
        let h = self.world.cast_ray_among(self.bodies.iter().copied(), f, t, info(LAYER_CARWHEELS, 0), None)?;
        Some(WheelRay { from, to, hit: true, fraction: h.fraction, normal: [h.normal.x, h.normal.y, h.normal.z], surface_type: 0 })
    }
}

/// What one update did, for tests and tools.
#[derive(Clone, Debug, Default)]
pub struct Report {
    pub rays: [Option<WheelRay>; 4],
    pub in_contact: [bool; 4],
    pub speed_mph: f32,
    pub forward_mph: f32,
    pub steer_angle: f32,
    pub commands: Vec<Command>,
}

pub struct Car {
    pub spec: CarSpec,
    pub body: BodyId,
    pub phantom: PhantomId,
    pub steering: SteeringState,
    /// Hold times of the steering input; which timer field feeds `SteeringInput` is [inf] (chapter 6b section 5 step 12).
    pub steer_timer: SignedInputTimer,
    pub rest: Rest,
    saved_pose: Option<(V3, Quat)>,
    previous_hub_dist: [f32; 4],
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
        let phantom = world.add_phantom(world.aabb_of(body), info(LAYER_CARWHEELS, 0), Some(Box::new(RejectBody(body))));
        Car { spec, body, phantom, steering: SteeringState::default(), steer_timer: SignedInputTimer::default(), rest: Rest::default(), saved_pose: None, previous_hub_dist: [0.0; 4] }
    }

    fn adapter<'a>(&self, world: &'a mut World) -> BodyAdapter<'a> {
        BodyAdapter { world, id: self.body, com_local: self.spec.com }
    }

    pub fn origin(&self, world: &World) -> V3 {
        let b = world.body(self.body);
        b.tf.pos - b.tf.rot.rotate(self.spec.com)
    }

    /// Rays of the four wheels from the hard points along the car's down axis; hits whose normal is further than the cos limit from the
    /// car's up axis are dropped (`0x8c5c60`). **[?]** the start point (`origin + dir * len`, chapter 6b section 7) is taken at the hard point.
    pub fn cast_rays(&self, world: &mut World) -> [Option<WheelRay>; 4] {
        let tf = world.body(self.body).tf;
        let origin = self.origin(world);
        let down = tf.rot.rotate(v3(0.0, -1.0, 0.0));
        let ends: Vec<(V3, V3)> = self.spec.wheels.iter().map(|w| {
            let from = origin + tf.rot.rotate(w.hub);
            (from, from + down * RAY_LENGTH)
        }).collect();
        let bb = ends.iter().fold(world.aabb_of(self.body), |a, (f, t)| a.union(&Aabb::new(f.min(*t), f.max(*t))));
        world.set_phantom_aabb(self.phantom, bb);
        world.update_phantoms();
        let rays = PhantomRays { bodies: world.phantom_overlaps(self.phantom), world };
        let mut out = [None; 4];
        for (k, (f, t)) in ends.iter().enumerate() {
            out[k] = rays.cast([f.x, f.y, f.z], [t.x, t.y, t.z], true).filter(|r| -down.dot(v3(r.normal[0], r.normal[1], r.normal[2])) >= WHEEL_RAY_COS_LIMIT);
        }
        out
    }

    /// The post-step part of one substep (chapter 6b section 10: Havok step, wheel rays, car update).
    pub fn update(&mut self, world: &mut World, controls: &Controls, model: &mut dyn WheelForceModel, dt: f32) -> Report {
        let rays = self.cast_rays(world);
        let b = world.body(self.body);
        let (mass, vel, ang, tf) = (b.mass(), b.lin_vel, b.ang_vel, b.tf);
        let m = tf.rot.to_m3();
        let cols = [v4(m.col(0)), v4(m.col(1)), v4(m.col(2))];
        let (com, origin) = (tf.pos, tf.pos - tf.rot.rotate(self.spec.com));
        let com = [com.x, com.y, com.z];
        let (fwd, up) = (p3(cols[2]), p3(cols[1]));
        let down = -up;
        let speed_mph = kinematics::speed_mph_before([vel.x, vel.y, vel.z]);
        let forward_mph = kinematics::forward_speed_mph([fwd.x, fwd.y, fwd.z], [vel.x, vel.y, vel.z]);
        let hubs: Vec<V3> = self.spec.wheels.iter().map(|w| origin + tf.rot.rotate(w.hub)).collect();
        let cfg = &self.spec.settings;

        let front_mid = (hubs[0] + hubs[1]) * 0.5;
        let body_view = BodyView { center_of_mass: com, linear_velocity: [vel.x, vel.y, vel.z], angular_velocity: [ang.x, ang.y, ang.z], col0: cols[0], col1: cols[1], col2: cols[2], mass };
        self.steer_timer.update(controls.steer, dt);
        let input = SteeringInput { steer: controls.steer, throttle: controls.throttle, time_sensitivity: self.steer_timer.timer.pressed_time, time_drag: self.steer_timer.same_sign_time };
        let steered = self.steering.update(&cfg.steering, &SteeringTweaks::default(), [front_mid.x, front_mid.y, front_mid.z], &body_view, &input, &NudgeContext::default(), speed_mph, 0.0, false, dt);
        let angle = self.steering.angle;

        let mut cmds = Vec::new();
        let all_down = rays.iter().all(|r| r.is_some());
        cmds.push(Command::Force { dt, force: aero::force(&cfg.aero_dynamics, &Catchup::default(), false, speed_mph, false, mass, cols[1], cols[2]) });
        if all_down {
            cmds.push(Command::Force { dt, force: kinematics::lateral_gravity_force(mass, cols[0]) });
        }
        if let Some(d) = steered.drag_vector {
            cmds.push(Command::Force { dt, force: ss_vehicle::steering::drag_force(d, mass) });
        }
        let mut in_contact = [false; 4];
        for (k, w) in self.spec.wheels.iter().enumerate() {
            let Some(ray) = rays[k] else { continue };
            let dist = ray.fraction * RAY_LENGTH;
            let ctx = WheelCtx {
                index: k,
                spec: w,
                settings: cfg,
                ray,
                hub: hubs[k],
                distance: dist,
                distance_rate: (dist - self.previous_hub_dist[k]) / dt,
                velocity: vel + ang.cross(hubs[k] + down * dist - tf.pos),
                forward: fwd,
                up,
                lateral: p3(cols[0]),
                steer_angle: if w.front { angle } else { 0.0 },
                controls: *controls,
                forward_mph,
                mass,
                dt,
            };
            let before = cmds.len();
            model.wheel_forces(&ctx, &mut cmds);
            in_contact[k] = cmds.len() > before;
            self.previous_hub_dist[k] = dist;
        }
        let mut ad = self.adapter(world);
        for c in &cmds {
            c.apply(&mut ad);
        }
        if rays.iter().any(|r| r.is_some()) {
            let w = ad.angular_velocity();
            if let Some(w2) = kinematics::limit_roll_rate(ad.rotation_columns()[2], w) {
                ad.set_angular_velocity(w2);
            }
        }
        let (b, origin) = (ad.world.body(ad.id), self.origin(ad.world));
        let (lin, angv, rot) = (b.lin_vel, b.ang_vel, b.tf.rot);
        let grounded = in_contact.iter().all(|&c| c);
        // inputs 0x538 / 0x518 of the original are taken as throttle and 0 (no brake pedal yet) [inf]
        let action = self.rest.update(&RestInputs { linear: [lin.x, lin.y, lin.z], angular: [angv.x, angv.y, angv.z], input_538: controls.throttle, input_518: 0.0, ground_state: if grounded { 1 } else { 3 }, flag_54c: false, dt });
        let mut ad = self.adapter(world);
        match action {
            RestAction::Freeze => {
                self.saved_pose = Some((origin, rot));
                ad.set_linear_velocity([0.0; 4]);
                ad.set_angular_velocity([0.0; 4]);
            }
            RestAction::Hold => {
                ad.set_linear_velocity([0.0; 4]);
                ad.set_angular_velocity([0.0; 4]);
                if let Some((p, q)) = self.saved_pose {
                    ad.set_position(v4(p));
                    ad.set_orientation([q.x, q.y, q.z, q.w]);
                }
            }
            RestAction::Release => self.saved_pose = None,
            RestAction::None => {}
        }
        Report { rays, in_contact, speed_mph, forward_mph, steer_angle: angle, commands: cmds }
    }

    /// Slot `slot` of an `ss-rewind` vehicle frame (position xyz, orientation quaternion x y z w); the flag word is left to the caller.
    pub fn capture(&self, world: &World, slot: usize, frame: &mut ss_rewind::vehicle::VehicleFrame) {
        let o = self.origin(world);
        let q = world.body(self.body).tf.rot;
        frame.pos[slot] = [o.x, o.y, o.z];
        frame.quat[slot] = [q.x, q.y, q.z, q.w];
    }
}
