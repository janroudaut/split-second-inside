//! The per-substep vehicle update `0x8c1450` assembled from the ported components, in the order of the 27 steps of
//! docs/review/06b section 5, over the rigid-body boundary of [`crate::interface`].
//!
//! Everything is sequential and deterministic: each motion-slot write takes effect at once and later steps read the
//! live body (as the original reads `body+0x1a0` again), while the kinematic snapshot (`veh+0x175c..`) is captured once
//! at step 3. Pieces that are not ported yet are named by address in [`Hooks`] and do nothing by default; the fields
//! they would write are plain data in [`Fields`] that a caller (or a test) may set.

use crate::aero;
use crate::area_effect::AreaEffect;
use crate::draft::Draft;
use crate::greased_wall::{self, GreasedWallInputs};
use crate::hung_up::{HungUp, HungUpInputs};
use crate::body_roll::BodyRollState;
use crate::brake::{self, Brake};
use crate::catchup::{Catchup, CatchupTweaks};
use crate::collision::{AoeEvent, CollisionInputs, CollisionState, CollisionTweaks};
use crate::drift::{DriftArgs, DriftState};
use crate::drive::{self, DriveInputs, DriveTweaks};
use crate::engine::{self, EngineState};
use crate::gates;
use crate::ground::{AirTweaks, ClearanceRay, Ground};
use crate::high_speed::HighSpeed;
use crate::in_air::{self, InAirTweaks};
use crate::input_timer::{InputTimer, SignedInputTimer};
use crate::interface::{CarBody, InertiaView, RigidBodyCommands, RigidBodyView};
use crate::kinematics;
use crate::low_speed::{self, LowSpeed};
use crate::rest::{Rest, RestAction, RestInputs};
use crate::settings::VehicleSettings;
use crate::snapshot::{Snapshot, WheelContacts};
use crate::steering::{BodyView, NudgeContext, SteeringInput, SteeringState, SteeringTweaks};
use crate::suspension::{RayHit, SuspensionInputs, SuspensionState};
use crate::steering::wheel_increments;
use crate::tyre::{axis_angle_quat, effective_mass, quat_mul, Wheel, WheelParams};
use crate::weight_transfer::{self, WeightTransfer};

/// `veh+0x67c` value of normal driving.
pub const NORMAL_STATE: u32 = 0x1d;
const GRIP_STICK_FACTOR: f32 = 5.0; // literal 0xbc17a8
const ROLL_BANK_LIMIT: f32 = 0.1; // `veh+0x1898` threshold of the in-air step
const CRASH_NUDGE_TIME: f32 = 1.0; // `NudgingIntoCrash/001`
/// Initial value of the event timers `veh+0x84/0x88/0x8c/0x90` ("nothing happened recently"); the constructor value is **[?]**
/// (`0x8bc810` zeroes them, the 99999.0 sentinel is the one of the draft state machine `0xd48c08`).
const NO_EVENT: f32 = 99999.0;

/// Input state at `veh+0x500` (constructor `0x8d41b0`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct InputState {
    /// `+0x00` steering, signed, with its timer at `+0x04`
    pub steer: f32,
    pub steer_timer: SignedInputTimer,
    /// `+0x18` (read as the brake pedal), `+0x28`, `+0x38` (read as the gas) with the timers at `+0x1c`, `+0x2c`, `+0x3c` **[inf]**
    pub p18: f32,
    pub p28: f32,
    pub p38: f32,
    pub timers: [InputTimer; 3],
    /// `+0x4c`
    pub flag_4c: bool,
}

/// One wheel ray of the substep: the geometry the update reads (`veh+0x340 + 16k`, `+0x420`, `+0x400`, `+0x460`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RaySample {
    pub origin: [f32; 4],
    pub dir: [f32; 4],
    pub length: f32,
    pub normal: [f32; 4],
    /// `veh+0x18a6 + k`: the wheel touches the ground
    pub grounded: bool,
    /// surface type of the hit (rejected by the wheel gate when 11)
    pub surface: i32,
    /// per-wheel handling-modifier float (`veh+0x7a4 + 4k`) and the gate value (`HandlingModifiers + 4 + 4k`)
    pub modifier: f32,
    pub gate_value: f32,
}

/// Vehicle fields that are read by the update and whose writers are outside the ported set (each with the address
/// of the writer when known). Defaults are the constructor values (0).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fields {
    /// `veh+0x67c`: mode state (`0x1d` normal driving)
    pub state: u32,
    /// `veh+0x30`, `veh+0x31`: world and car hit bytes (chassis collision callback, docs/19)
    pub world_hit: bool,
    pub car_hit: bool,
    /// `veh+0x4`
    pub v4: u32,
    /// `veh+0x188c != 0` (the game object that owns the car) and the race-wide table byte that `0x8bf170` reads through it **[?]**
    pub has_game_object: bool,
    pub race_table_byte: u8,
    /// `veh+0x6a4`: grip scale (`+0x34` of the mode-state object; the dispatcher only writes it outside state `0x1d`)
    pub grip_scale: f32,
    /// `veh+0x54c` (cuts the engine), `veh+0x548` (divisor of the engine's wheel speed), `veh+0x1924` (skid-assist flag source)
    pub flag_54c: bool,
    pub v548: f32,
    pub v1924: f32,
    /// `veh+0x1758`, `veh+0x1759`, `veh+0x1858` (controller queries and the catch-up amount of the manager)
    pub flag_1758: bool,
    pub flag_1759: bool,
    pub catchup_amount: f32,
    pub catchup_enabled: bool,
    /// ground normal `veh+0x1834..0x1840` used by the grounded stick force **[?]**
    pub ground_normal: [f32; 4],
    /// contact data of the substep (`veh+0x64`, `+0x74`, `+0x38..+0x50`, `+0x60`)
    pub hit_point: [f32; 3],
    pub hit_normal: [f32; 3],
    pub nudge: NudgeContext,
    /// `veh+0x2c`, `veh+0x84`, `veh+0x88`, `veh+0x8c`, `veh+0x90`, `veh+0x38`, `veh+0x3c`, `veh+0x18`, `veh+0x189c`
    pub update_count: u32,
    pub t84: f32,
    pub t88: f32,
    pub t8c: f32,
    pub t90: f32,
    pub v18: f32,
    pub t189c: f32,
    /// byte `veh+0x1868`: set by a car-car contact while a car is not in normal driving (chassis callback, docs/review/06b section 13.10)
    pub b1868: bool,
    /// the four counters `veh+0x1c..0x28` (positive: a hit happened, clears the timers)
    pub counters: [i32; 4],
    /// `veh+0x1c` as the signed counter read by the drive routine
    pub counter_1c: i32,
    /// `veh+0x1754` slot, `veh+0x1860/0x185c`, `0x8beae0`, `0x791be0 == 3`
    pub slot: u32,
    pub scripted: bool,
    pub mode_is_3: bool,
    pub flag_185c: bool,
    /// `veh+0x1990`, `veh+0x1934`, `veh+0x1938`, `veh+0x18a5`
    pub update_counter: u32,
    pub t1934: f32,
    pub t1938: f32,
    pub b18a5: bool,
    /// wheelbase and track `veh+0x4f0`, `veh+0x4f4`
    pub wheelbase: f32,
    pub track: f32,
    /// `veh+8`: enables the graphical-penetration push of the suspension unit (constructor argument, **[?]** which cars)
    pub push_enabled: bool,
    /// `veh+0x7a4 + 4k`: handling-modifier float of each wheel (`0x8d1ce0`), also the gate value of `0x8d1890`
    pub modifiers: [f32; 4],
    /// the fields of `0x8c0e30`
    pub mode: crate::crash_step::ModeFields,
}

impl Default for Fields {
    fn default() -> Self {
        Self {
            state: NORMAL_STATE,
            world_hit: false,
            car_hit: false,
            v4: 0,
            has_game_object: false,
            race_table_byte: 0,
            grip_scale: 1.0,
            flag_54c: false,
            v548: 1.0,
            v1924: 0.0,
            flag_1758: false,
            flag_1759: false,
            catchup_amount: 0.0,
            catchup_enabled: false,
            ground_normal: [0.0, 1.0, 0.0, 0.0],
            hit_point: [0.0; 3],
            hit_normal: [0.0; 3],
            nudge: NudgeContext::default(),
            update_count: 0,
            t84: NO_EVENT,
            t88: NO_EVENT,
            t8c: NO_EVENT,
            t90: NO_EVENT,
            v18: 0.0,
            t189c: 0.0,
            b1868: false,
            counters: [0; 4],
            counter_1c: 0,
            slot: 0,
            scripted: false,
            mode_is_3: false,
            flag_185c: false,
            update_counter: 0,
            t1934: 0.0,
            t1938: 0.0,
            b18a5: false,
            wheelbase: 2.5,
            track: 1.6,
            push_enabled: false,
            modifiers: [0.0; 4],
            mode: Default::default(),
        }
    }
}

/// Pieces of the update that are not ported. Each default does nothing; the address names the original function.
#[allow(unused_variables)]
pub trait Hooks {
    /// `0x8bf520`: the contact-event processing (step 3, after the snapshot, before `0x8bf170`).
    fn after_ground_state(&mut self, f: &mut Fields) {}
    /// `0x8c0e30` -> `0x8cd730`: the mode state machine (docs/review/06b section 7.2); may change `f.state`.
    fn mode_machine(&mut self, f: &mut Fields, wheels: &mut [Wheel; 4]) {}
}

/// Hooks that do nothing.
#[derive(Clone, Copy, Debug, Default)]
pub struct NoHooks;
impl Hooks for NoHooks {}

/// The body seen by the routines that call `0x8bdef0`: the force goes to the body, the four spin increments to the wheels.
struct Wheeled<'a, B: CarBody> {
    body: &'a mut B,
    wheels: &'a mut [Wheel; 4],
}

impl<B: CarBody> RigidBodyView for Wheeled<'_, B> {
    fn mass(&self) -> f32 {
        self.body.mass()
    }
    fn origin(&self) -> [f32; 3] {
        self.body.origin()
    }
    fn center_of_mass(&self) -> [f32; 3] {
        self.body.center_of_mass()
    }
    fn orientation(&self) -> [f32; 4] {
        self.body.orientation()
    }
    fn rotation_columns(&self) -> [[f32; 4]; 3] {
        self.body.rotation_columns()
    }
    fn linear_velocity(&self) -> [f32; 4] {
        self.body.linear_velocity()
    }
    fn angular_velocity(&self) -> [f32; 4] {
        self.body.angular_velocity()
    }
    fn motion_type(&self) -> u8 {
        self.body.motion_type()
    }
}

impl<B: CarBody> RigidBodyCommands for Wheeled<'_, B> {
    fn set_linear_velocity(&mut self, v: [f32; 4]) {
        self.body.set_linear_velocity(v)
    }
    fn set_angular_velocity(&mut self, w: [f32; 4]) {
        self.body.set_angular_velocity(w)
    }
    fn apply_impulse(&mut self, i: [f32; 4]) {
        self.body.apply_impulse(i)
    }
    fn apply_force_at_point(&mut self, dt: f32, f: [f32; 4], p: [f32; 4]) {
        self.body.apply_force_at_point(dt, f, p)
    }
    fn apply_force(&mut self, dt: f32, f: [f32; 4]) {
        self.body.apply_force(dt, f)
    }
    fn apply_torque(&mut self, dt: f32, t: [f32; 4]) {
        self.body.apply_torque(dt, t)
    }
    fn set_position(&mut self, p: [f32; 4]) {
        self.body.set_position(p)
    }
    fn set_orientation(&mut self, q: [f32; 4]) {
        self.body.set_orientation(q)
    }
    fn apply_point_impulse(&mut self, i: [f32; 4], p: [f32; 4]) {
        self.body.apply_point_impulse(i, p)
    }
}

impl<B: CarBody> InertiaView for Wheeled<'_, B> {
    fn inverse_inertia_world(&self) -> [[f32; 4]; 3] {
        self.body.inverse_inertia_world()
    }
    fn inverse_mass(&self) -> f32 {
        self.body.inverse_mass()
    }
}

impl<B: CarBody> crate::crash_ctx::CornerWorld for Wheeled<'_, B> {
    fn set_aabb(&self, lo: [f32; 4], hi: [f32; 4]) {
        self.body.set_aabb(lo, hi)
    }
    fn cast(&self, from: [f32; 4], to: [f32; 4]) -> Option<[f32; 3]> {
        self.body.cast(from, to)
    }
}

impl<B: CarBody> crate::crash_machine::CrashBody for Wheeled<'_, B> {
    fn shape_bounds(&self) -> ([f32; 3], [f32; 3]) {
        self.body.shape_bounds()
    }
    fn inverse_inertia_diagonal(&self) -> [f32; 3] {
        self.body.inverse_inertia_diagonal()
    }
    fn set_center_of_mass_local(&mut self, c: [f32; 4]) {
        self.body.set_center_of_mass_local(c)
    }
    fn set_damping(&mut self, linear: f32, angular: f32) {
        self.body.set_damping(linear, angular)
    }
    fn linear_impulse(&mut self, i: [f32; 4]) {
        self.body.linear_impulse(i)
    }
    fn angular_impulse(&mut self, f: [f32; 4]) {
        self.body.angular_impulse(f)
    }
}

impl<B: CarBody> CarBody for Wheeled<'_, B> {
    /// `0x8bdef0`: force `v * mass` over `dt`, then each wheel's spin gains `((dir . v) / E0) * dt`, the front pair with the rolling
    /// direction of wheel 0 and the rear pair with that of wheel 2.
    fn force_and_spin(&mut self, v: [f32; 4], dt: f32) {
        let m = self.body.mass();
        self.body.apply_force(dt, [v[0] * m, v[1] * m, v[2] * m, m * v[3]]);
        let (f, r) = (self.wheels[0].dir_long, self.wheels[2].dir_long);
        let inc = wheel_increments([f[0], f[1], f[2]], [r[0], r[1], r[2]], v, [crate::wheel::SETTINGS_E0; 4], dt);
        for k in 0..4 {
            self.wheels[k].spin = inc[k] + self.wheels[k].spin;
        }
    }
}

/// What a substep asks of the world besides the body commands.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct StepOutput {
    pub aoe: Option<AoeEvent>,
    pub rest: Option<RestAction>,
}

/// Components and settings of one vehicle.
#[derive(Clone, Debug)]
pub struct VehicleSim<H: Hooks = NoHooks> {
    pub cfg: VehicleSettings,
    pub front: WheelParams,
    pub rear: WheelParams,
    pub wheels: [Wheel; 4],
    pub f: Fields,
    pub engine: EngineState,
    pub input: InputState,
    pub ground: Ground,
    pub weight: WeightTransfer,
    pub brake: Brake,
    pub steering: SteeringState,
    pub drift: DriftState,
    pub body_roll: BodyRollState,
    pub low_speed: LowSpeed,
    pub high_speed: HighSpeed,
    pub catchup: Catchup,
    pub collision: CollisionState,
    pub rest: Rest,
    /// pose saved when the rest freeze starts (`veh+0x1950`, `veh+0x1960`)
    pub frozen_pose: ([f32; 3], [f32; 4]),
    pub air: AirTweaks,
    pub in_air: InAirTweaks,
    pub catchup_tweaks: CatchupTweaks,
    pub hung_up: HungUp,
    pub draft: Draft,
    pub area: AreaEffect,
    pub susp: SuspensionState,
    pub snap: Snapshot,
    /// long wheel rays of the substep (`veh+0x190c`), filled by the world adapter before [`VehicleSim::step`]
    pub clearance_rays: [ClearanceRay; 4],
    /// box of the wheel-ray phantom after the last step
    pub phantom_box: ([f32; 4], [f32; 4]),
    pub steering_tweaks: SteeringTweaksCopy,
    pub drive_tweaks: DriveTweaks,
    pub collision_tweaks: CollisionTweaks,
    /// the mode state machine (`veh+0x670`); `None` keeps the car in normal driving unless a [`Hooks::mode_machine`] changes the state
    pub crash: Option<crate::crash_step::CrashMode>,
    /// the contact events of the substep (`veh+0x10`, filled by the chassis collision callback) and what `0x8bf520` made of them
    pub events: Vec<crate::contact::ContactEvent>,
    pub contact: crate::contact::ContactFields,
    pub hooks: H,
}

/// [`SteeringTweaks`] is not `Clone`; the sim keeps the one value it has.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SteeringTweaksCopy {
    pub high_speed_throttle_angle: f32,
}

impl VehicleSim<NoHooks> {
    pub fn new(cfg: VehicleSettings) -> Self {
        Self::with_hooks(cfg, NoHooks)
    }
}

fn abs(x: f32) -> f32 {
    if 0.0 > x { -0.0 - x } else { x }
}

impl<H: Hooks> VehicleSim<H> {
    pub fn with_hooks(cfg: VehicleSettings, hooks: H) -> Self {
        let front = WheelParams::from(&cfg.front_wheels);
        let rear = WheelParams::from(&cfg.rear_wheels);
        Self {
            cfg,
            front,
            rear,
            wheels: [Wheel::default(); 4],
            f: Fields::default(),
            engine: EngineState::default(),
            input: InputState::default(),
            ground: Ground::default(),
            weight: WeightTransfer::default(),
            brake: Brake::default(),
            steering: SteeringState::default(),
            drift: DriftState::default(),
            body_roll: BodyRollState::default(),
            low_speed: LowSpeed::default(),
            high_speed: HighSpeed::default(),
            catchup: Catchup::default(),
            collision: CollisionState::default(),
            rest: Rest::default(),
            frozen_pose: ([0.0; 3], [0.0, 0.0, 0.0, 1.0]),
            air: AirTweaks::default(),
            in_air: InAirTweaks::default(),
            catchup_tweaks: CatchupTweaks::default(),
            hung_up: HungUp::default(),
            draft: Draft::default(),
            area: AreaEffect::default(),
            susp: SuspensionState::default(),
            snap: Snapshot::default(),
            clearance_rays: [ClearanceRay::default(); 4],
            phantom_box: ([0.0; 4], [0.0; 4]),
            steering_tweaks: SteeringTweaksCopy::default(),
            drive_tweaks: DriveTweaks::default(),
            collision_tweaks: CollisionTweaks::default(),
            crash: None,
            events: Vec::new(),
            contact: crate::contact::ContactFields::default(),
            hooks,
        }
    }

    fn mid_points(rays: &[RaySample; 4]) -> ([f32; 4], [f32; 4], [[f32; 4]; 4]) {
        let p: [[f32; 4]; 4] = std::array::from_fn(|k| {
            let r = &rays[k];
            [(r.dir[0] * r.length) + r.origin[0], (r.dir[1] * r.length) + r.origin[1], (r.dir[2] * r.length) + r.origin[2], (r.dir[3] * r.length) + r.origin[3]]
        });
        let mid = |a: [f32; 4], b: [f32; 4]| [(a[0] + b[0]) * 0.5, (a[1] + b[1]) * 0.5, (a[2] + b[2]) * 0.5, (a[3] + b[3]) * 0.5];
        (mid(p[0], p[1]), mid(p[2], p[3]), p)
    }

    /// Wheel centres in the body frame (`<car>.rdata`, order front +x, front -x, rear +x, rear -x; `None` keeps the constructor values of the cars without that file) and the first ray set-up
    /// (`0x8c50d0`, `0x8c5af0`): wheelbase, track, ray starts and ends from the body's current frame.
    pub fn place(&mut self, body: &impl RigidBodyView, centres: Option<[[f32; 4]; 4]>) {
        match centres {
            Some(c) => self.susp.set_hubs(&self.cfg.suspension, c),
            None => self.susp.set_default_hubs(),
        }
        self.f.wheelbase = self.susp.wheelbase;
        self.f.track = self.susp.track;
        self.susp.prepare(&self.cfg.suspension, &crate::suspension::Frame::of(body));
        self.phantom_box = self.susp.aabb();
    }

    /// The ray block as the update reads it (`veh+0x340..`), from the suspension unit and the handling modifiers.
    pub fn ray_samples(&self) -> [RaySample; 4] {
        std::array::from_fn(|k| RaySample {
            origin: self.susp.start[k],
            dir: self.susp.dir[k],
            length: self.susp.length[k],
            normal: self.susp.normal[k],
            grounded: self.susp.grounded[k],
            surface: self.susp.surface[k],
            modifier: self.f.modifiers[k],
            gate_value: self.f.modifiers[k],
        })
    }

    /// One call of `0x8c1450(veh, dt, catchup_enabled, flag)`; `hits` are the results of the suspension rays cast between the Havok
    /// step and this update (`0x8c0a20`), `self.clearance_rays` those of the long rays.
    pub fn step<B: CarBody>(&mut self, body: &mut B, hits: &[Option<RayHit>; 4], dt: f32, flag: bool) -> StepOutput {
        let mut rays = self.ray_samples();
        self.step_inner(body, Some(hits), &mut rays, dt, flag, None)
    }

    /// [`VehicleSim::step`] with the mode state machine running at step 5 (needs `self.crash`).
    pub fn step_with_mode<B: CarBody>(&mut self, body: &mut B, hits: &[Option<RayHit>; 4], dt: f32, flag: bool, env: &mut crate::crash_step::ModeEnv) -> StepOutput {
        let mut rays = self.ray_samples();
        self.step_inner(body, Some(hits), &mut rays, dt, flag, Some(env))
    }

    /// The update with the suspension unit switched off: `rays` is the ray block, read and written by the caller (tests and tools).
    pub fn step_with_rays<B: CarBody>(&mut self, body: &mut B, rays: &mut [RaySample; 4], dt: f32, flag: bool) -> StepOutput {
        self.step_inner(body, None, rays, dt, flag, None)
    }

    fn step_inner<B: CarBody>(&mut self, body: &mut B, hits: Option<&[Option<RayHit>; 4]>, rays: &mut [RaySample; 4], dt: f32, flag: bool, env: Option<&mut crate::crash_step::ModeEnv>) -> StepOutput {
        let mut out = StepOutput::default();
        // 1
        self.f.b18a5 = flag;
        self.f.update_counter += 1;
        self.f.t1934 += dt;
        self.f.t1938 += dt;
        // 2
        let cols = body.rotation_columns();
        let v = body.linear_velocity();
        let col2 = [cols[2][0], cols[2][1], cols[2][2]];
        let mut fwd_mph = kinematics::forward_speed_mph(col2, [v[0], v[1], v[2]]);
        let mut speed_mph = kinematics::speed_mph_before([v[0], v[1], v[2]]);
        // 3
        let speed_mps = if hits.is_some() {
            self.ground.wheels_on_ground = self.susp.wheels_on_ground;
            let wc = WheelContacts { grounded: self.susp.grounded, dir: self.susp.dir, normal: self.susp.normal, wheels_on_ground: self.susp.wheels_on_ground };
            self.snap.capture(body, &wc, &mut self.ground, &self.air);
            let g = self.snap.frame[1];
            self.f.ground_normal = [g[0], g[1], g[2], 0.0];
            self.snap.speed
        } else {
            self.ground.wheels_on_ground = rays.iter().filter(|r| r.grounded).count() as u32;
            let speed_mps = (v[2] * v[2] + (v[1] * v[1] + v[0] * v[0])).sqrt();
            self.ground.step_state(&self.air, speed_mps);
            speed_mps
        };
        self.hooks.after_ground_state(&mut self.f);
        {
            let c = &mut self.contact;
            c.world_hit = self.f.world_hit;
            c.car_hit = self.f.car_hit;
            c.counter = self.f.counter_1c;
            c.update_count = self.f.update_count;
            let env = crate::contact::ContactEnv {
                tweak_off: false,
                tweak_keep_count: false,
                cols: body.rotation_columns(),
                wheels_on_ground: self.ground.wheels_on_ground,
                area_active: self.area.timer > 0.0,
                state: self.f.state,
            };
            let mut omega = self.snap.angular;
            crate::contact::process_events(&self.cfg.collision, &self.cfg.chassis, &env, c, &mut self.events, self.snap.cols, &mut omega, self.f.counters[2], body);
            self.snap.angular = omega;
            self.f.world_hit = c.world_hit;
            self.f.car_hit = c.car_hit;
            self.f.update_count = c.update_count;
            self.f.mode.event = c.recent.map(|i| self.events[i]);
        }
        crate::dicking_about::update(
            &crate::dicking_about::DickingInputs {
                ground_state: self.ground.state,
                scripted: self.f.state == 0x1a,
                has_game_object: self.f.has_game_object,
                race_table_byte: self.f.race_table_byte,
                time_since_hit: self.f.t8c,
                wheels_on_ground: self.ground.wheels_on_ground,
                speed: speed_mps,
                dt,
            },
            body,
        );
        self.hung_up.update(&HungUpInputs {
            front_power: self.cfg.engine.front_wheel_power,
            rear_power: self.cfg.engine.rear_wheel_power,
            grounded: std::array::from_fn(|k| rays[k].grounded),
            speed: speed_mps,
            ground_state: self.ground.state,
            flag: self.f.b18a5,
            dt,
        });
        // 4
        let normal = self.f.state == NORMAL_STATE;
        if !normal {
            self.input.steer_timer.reset();
            for t in &mut self.input.timers {
                t.reset();
            }
        }
        // 5
        if let (Some(cm), Some(env)) = (self.crash.as_mut(), env) {
            self.f.mode.high_speed_mph = self.cfg.high_speed_effects.m_high_speed_mph;
            crate::crash_step::mode_step(cm, &mut self.f, &mut self.ground.state, self.ground.wheels_on_ground, self.ground.air_time, &self.snap, &mut self.area, &self.cfg.chassis, body, env, dt);
        } else {
            self.hooks.mode_machine(&mut self.f, &mut self.wheels);
        }
        let normal = self.f.state == NORMAL_STATE;
        self.events.clear();
        // 7
        if !normal {
            let v = body.linear_velocity();
            fwd_mph = kinematics::forward_speed_mph(col2, [v[0], v[1], v[2]]);
            speed_mph = kinematics::speed_mph_after([v[0], v[1], v[2]]);
        }
        // 8
        let enabled: [bool; 4] = std::array::from_fn(|k| rays[k].grounded);
        let values: [f32; 4] = std::array::from_fn(|k| rays[k].gate_value);
        let surface: [i32; 4] = std::array::from_fn(|k| rays[k].surface);
        let ok = gates::wheels_usable(enabled, values, surface);
        // 9
        if ok && (self.ground.state == 1 || self.ground.state == 3) {
            let c0 = body.rotation_columns()[0];
            body.apply_force(dt, kinematics::lateral_gravity_force(body.mass(), c0));
        }
        // 10
        let (front_mid, rear_mid, _points) = Self::mid_points(rays);
        // 11
        if !self.f.flag_1759 {
            self.area.update(&self.cfg.area_of_effect, self.input.steer, self.input.p38, self.f.counter_1c, &mut self.drift, body, dt);
            if self.f.catchup_enabled {
                self.catchup.update(&self.catchup_tweaks, speed_mph, self.f.catchup_amount);
            }
        }
        // 12
        self.input.steer_timer.update(self.input.steer, dt);
        self.input.timers[0].update(self.input.p18, dt);
        self.input.timers[1].update(self.input.p28, dt);
        self.input.timers[2].update(self.input.p38, dt);
        // 13
        let c = body.rotation_columns();
        let f = aero::force(&self.cfg.aero_dynamics, &self.catchup, self.f.catchup_enabled, speed_mph, self.ground.state == 4, body.mass(), c[1], c[2]);
        body.apply_force(dt, f);
        // 14
        self.engine.cut = self.f.flag_54c;
        if self.f.flag_54c {
            self.engine.reversing = false;
        }
        self.engine.speed_scale = self.f.v548;
        // 15
        let view = BodyView {
            center_of_mass: body.center_of_mass(),
            linear_velocity: [body.linear_velocity()[0], body.linear_velocity()[1], body.linear_velocity()[2]],
            angular_velocity: [body.angular_velocity()[0], body.angular_velocity()[1], body.angular_velocity()[2]],
            col0: c[0],
            col1: c[1],
            col2: c[2],
            mass: body.mass(),
        };
        let sin = SteeringInput {
            steer: self.input.steer,
            time_sensitivity: self.input.steer_timer.timer.pressed_time,
            time_drag: self.input.steer_timer.same_sign_time,
            throttle: self.input.p38,
        };
        let skip_drag = self.drift.timer > 0.0 || self.ground.state == 4;
        let tw = SteeringTweaks { high_speed_throttle_angle: self.steering_tweaks.high_speed_throttle_angle };
        let so = self.steering.update(
            &self.cfg.steering,
            &tw,
            [front_mid[0], front_mid[1], front_mid[2]],
            &view,
            &sin,
            &self.f.nudge,
            speed_mph,
            self.engine.extra_grip,
            skip_drag,
            dt,
        );
        {
            let mut cb = Wheeled { body: &mut *body, wheels: &mut self.wheels };
            if let Some(n) = so.nudge {
                let (v, w, o) = (cb.linear_velocity(), cb.angular_velocity(), cb.origin());
                let c = cb.rotation_columns();
                cb.set_linear_velocity([n.velocity[0] + v[0], n.velocity[1] + v[1], n.velocity[2] + v[2], n.velocity[3] + v[3]]);
                cb.set_angular_velocity([n.angular_velocity[0] + w[0], n.angular_velocity[1] + w[1], n.angular_velocity[2] + w[2], n.angular_velocity[3] + w[3]]);
                // ponytail: the w lane of the origin is not readable through the trait; 0 is passed
                cb.set_position([n.position[0] + o[0], n.position[1] + o[1], n.position[2] + o[2], 0.0]);
                let q = quat_mul(cb.orientation(), axis_angle_quat(c[1], n.rotation_about_col1));
                cb.set_orientation(q);
            }
            if let Some(d) = so.drag_vector {
                cb.force_and_spin(d, dt);
            }
        }
        // 16
        let v1724 = -self.steering.angle;
        let wt = &self.weight;
        let roll_in = signed_max(wt.lateral_term, wt.lateral_acceleration);
        let pitch_in = signed_max(wt.longitudinal_term, wt.longitudinal_acceleration);
        self.body_roll.update(&self.cfg.body_roll, roll_in, pitch_in, self.drift.timer > 0.0, dt);
        // 17
        if let Some(h) = hits {
            let inputs = SuspensionInputs {
                dt,
                airborne_state: matches!(self.ground.state, 2 | 4),
                normal_state: normal,
                push_enabled: self.f.push_enabled,
                push_tweak: true,
                roll_matrix: self.body_roll.matrix,
            };
            let o = self.susp.update(&self.cfg.suspension, body, h, &inputs);
            if let Some(p) = o.push {
                body.set_position(p);
            }
            self.phantom_box = o.aabb;
            self.f.modifiers = crate::handling::modifiers(&self.cfg.handling_modifiers, self.susp.surface, self.susp.grounded);
            *rays = self.ray_samples();
        }
        let neg_14c = -0.0 - self.drift.timer;
        let ei = engine::gather(
            body,
            [rear_mid[0], rear_mid[1], rear_mid[2]],
            [self.wheels[3].spin, self.wheels[2].spin],
            [self.wheels[3].slip_speed, self.wheels[2].slip_speed],
            crate::wheel::SETTINGS_E0,
            [self.input.steer, self.input.p18, self.input.p38],
            self.drift.timer,
            self.ground.all_wheels_time,
            self.f.t8c,
            self.f.v1924,
            normal,
            dt,
        );
        self.engine.update(&self.cfg.engine, &ei, body);
        self.draft.update(dt);
        // 18
        let b = body.rotation_columns();
        let bw = body.angular_velocity();
        let bi = brake::Inputs {
            steering: self.input.steer,
            pedal_a: self.input.p18,
            pedal_b: self.input.p38,
            flag_4c: self.input.flag_4c,
            use_pedal_b: self.engine.reversing,
            speed_mph,
            forward_mph: fwd_mph,
            linear_velocity: body.linear_velocity(),
            angular_velocity: [bw[0], bw[1], bw[2]],
            col1: b[1],
            dt,
        };
        let bo = self.brake.update(&self.cfg.brake, &bi);
        if let Some(v) = bo.set_linear_velocity {
            body.set_linear_velocity(v);
        }
        if let Some(t) = bo.torque {
            body.apply_torque(dt, t);
        }
        // 19
        let gate = if 0.0 > neg_14c { 0.0 } else { neg_14c };
        let wi = weight_transfer::Inputs {
            velocity: body.linear_velocity(),
            col0: [b[0][0], b[0][1], b[0][2]],
            col2: [b[2][0], b[2][1], b[2][2]],
            mass: body.mass(),
            steering: self.input.steer,
            brake: self.input.p38,
            steering_same_sign_time: self.input.steer_timer.same_sign_time,
            wheelbase: self.f.wheelbase,
            track: self.f.track,
            gate,
            dt,
        };
        self.weight.update(&self.cfg.weight_transfer, &wi);
        // 20
        let area_flag = gates::area_active(self.area.kick_time);
        let area_factor = gates::area_speed_maintain(self.cfg.area_of_effect.forced_drift_speed_maintain, self.area.kick_time);
        let da = DriftArgs {
            area_flag,
            area_factor,
            grounded_driving: normal && !self.engine.reversing,
            steer: self.input.steer,
            brake: self.input.p18,
            gas: self.input.p38,
            rear_lat_slip: [self.wheels[2].lateral_speed, self.wheels[3].lateral_speed],
            veh_564: self.steering.skid_angle,
            wheels_on_ground: self.ground.wheels_on_ground,
            veh_8c: self.f.t8c,
            all_wheels_time: self.ground.all_wheels_time,
            dt,
        };
        let fx = self.drift.update(&self.cfg.drift, &da, body);
        if let Some(m) = fx.maintain_vector {
            Wheeled { body: &mut *body, wheels: &mut self.wheels }.force_and_spin(m, dt);
        }
        if let Some(r) = fx.rear_spin {
            let inc = (r / crate::wheel::SETTINGS_E0) * dt;
            self.wheels[2].spin = inc + self.wheels[2].spin;
            self.wheels[3].spin = inc + self.wheels[3].spin;
        }
        // 21
        let di = DriveInputs {
            wheels_on_ground: self.ground.wheels_on_ground,
            rear_power: self.cfg.engine.rear_wheel_power,
            front_power: self.cfg.engine.front_wheel_power,
            e108: self.engine.accel,
            e10c: self.engine.hammer_torque,
            e110: self.engine.traction,
            v134: self.drift.unit,
            brake_rear: self.brake.rear,
            brake_front: self.brake.front,
            counter: self.f.counter_1c,
            world_hit: self.f.world_hit,
            car_hit: self.f.car_hit,
            steer_neg: v1724,
            skid: self.steering.skid_angle,
            grip_scale: self.f.grip_scale,
            modifiers: std::array::from_fn(|k| rays[k].modifier),
            origins: std::array::from_fn(|k| rays[k].origin),
            dirs: std::array::from_fn(|k| rays[k].dir),
            lengths: std::array::from_fn(|k| rays[k].length),
            normals: std::array::from_fn(|k| rays[k].normal),
            loads: self.weight.loads,
            grounded: std::array::from_fn(|k| rays[k].grounded),
            b12d: self.engine.reversing,
            dt,
        };
        drive::run(&mut self.wheels, &self.front, &self.rear, body, &di, &self.drive_tweaks);
        self.ground.update_timers(dt);
        if let Some(h) = hits {
            let su = &self.cfg.suspension;
            self.ground.update_clearance(std::array::from_fn(|k| h[k].is_some()), &self.clearance_rays, [su.front_axle_wheel_radius, su.rear_axle_wheel_radius]);
        }
        let gw = GreasedWallInputs {
            speed: speed_mps,
            steer: self.input.steer,
            gas: self.input.p38,
            brake: self.input.p18,
            counter: self.f.counter_1c,
            wheels_on_ground: self.ground.wheels_on_ground,
            ground_normal: [self.f.ground_normal[0], self.f.ground_normal[1], self.f.ground_normal[2]],
            dt,
        };
        greased_wall::update(&self.cfg.chassis, &gw, body);
        self.high_speed.update(&self.cfg.high_speed_effects, speed_mps, dt);
        // 22
        let lo = low_speed::Inputs {
            speed_mph,
            gas: self.input.p38,
            rear_power: self.cfg.engine.rear_wheel_power,
            front_power: self.cfg.engine.front_wheel_power,
            wheel_off_ground: self.ground.wheels_on_ground < 4,
            flag_54c: self.f.flag_54c,
            dt,
        };
        let ws = self.low_speed.update(&lo);
        self.wheels[2].extra_spin = ws.rear;
        self.wheels[3].extra_spin = ws.rear;
        self.wheels[0].extra_spin = ws.front;
        self.wheels[1].extra_spin = ws.front;
        let ci = CollisionInputs {
            normal_state: normal,
            wheels_on_ground: self.ground.wheels_on_ground,
            world_hit: self.f.world_hit,
            car_hit: self.f.car_hit,
            fwd_mph,
            gate,
            veh_150: self.drift.timer_copy,
            time_car: self.f.t88,
            time_world: self.f.t90,
            time_84: self.f.t84,
            steer_neg: v1724,
            rear_mid: [rear_mid[0], rear_mid[1], rear_mid[2]],
            front_mid: [front_mid[0], front_mid[1], front_mid[2]],
            flag_1758: self.f.flag_1758,
            update_count: self.f.update_count,
            veh_4: self.f.v4,
            hit_point: self.f.hit_point,
            hit_normal: self.f.hit_normal,
            position: if hits.is_some() { self.snap.position } else { body.origin() },
            column0: if hits.is_some() { self.snap.cols[0] } else { self.snapshot_col0(body) },
            speed_mps,
            slot: self.f.slot,
            mode_is_3: self.f.mode_is_3,
            scripted: self.f.scripted,
            catchup_enabled: self.f.catchup_enabled,
            catchup_friction: self.catchup.friction_multiplier,
            dt,
        };
        let co = {
            let mut cb = Wheeled { body: &mut *body, wheels: &mut self.wheels };
            self.collision.update(&self.cfg.collision, &self.collision_tweaks, &ci, &mut cb)
        };
        out.aoe = co.aoe;
        if let Some(v) = co.veh_138 {
            self.drift.yaw_rate = v;
        }
        if co.veh_14c_cleared {
            self.drift.timer = 0.0;
        }
        if co.flag_185c_set {
            self.f.flag_185c = true;
        }
        // 23
        if self.f.t189c > 0.0 {
            self.f.t189c -= dt;
        }
        self.f.update_count += 1;
        self.f.t8c += dt;
        self.f.t88 += dt;
        self.f.t90 += dt;
        self.f.t84 += dt;
        self.f.nudge.time_a += dt;
        self.f.nudge.time_b += dt;
        if self.f.t84 > CRASH_NUDGE_TIME {
            self.f.v18 = -1.0;
        }
        for (k, c) in self.f.counters.iter().enumerate() {
            if *c > 0 {
                match k {
                    0 => self.f.t8c = 0.0,
                    1 => self.f.t90 = 0.0,
                    2 => self.f.t84 = 0.0,
                    _ => self.f.t88 = 0.0,
                }
            }
        }
        // 24..27
        if normal {
            if self.ground.wheels_on_ground != 0 {
                // 25
                let (_, _, points) = Self::mid_points(rays);
                let g = self.f.ground_normal;
                for p in points {
                    let m = effective_mass(body, p, g);
                    let k = -(m * GRIP_STICK_FACTOR);
                    body.apply_force_at_point(dt, [g[0] * k, g[1] * k, g[2] * k, g[3] * k], p);
                }
                let c2 = body.rotation_columns()[2];
                if let Some(w) = kinematics::limit_roll_rate(c2, body.angular_velocity()) {
                    body.set_angular_velocity(w);
                }
            } else if self.ground.air_time_major >= ROLL_BANK_LIMIT {
                // 26
                let c = body.rotation_columns();
                let v = body.linear_velocity();
                let b = in_air::Body { col0: c[0], col1: c[1], col2: c[2], linear_velocity: [v[0], v[1], v[2]], angular_velocity: body.angular_velocity() };
                if let Some(w) = in_air::stabilise(&self.in_air, self.ground.air_time_major, &b) {
                    body.set_angular_velocity(w);
                }
            }
            // 27
            let (l, a) = (body.linear_velocity(), body.angular_velocity());
            let ri = RestInputs {
                linear: [l[0], l[1], l[2]],
                angular: [a[0], a[1], a[2]],
                input_538: self.input.p38,
                input_518: self.input.p18,
                ground_state: self.ground.state,
                flag_54c: self.f.flag_54c,
                dt,
            };
            let act = self.rest.update(&ri);
            match act {
                RestAction::Freeze | RestAction::Hold => {
                    body.set_linear_velocity([0.0; 4]);
                    body.set_angular_velocity([0.0; 4]);
                    if act == RestAction::Freeze {
                        self.frozen_pose = (body.origin(), body.orientation());
                    } else {
                        let (p, q) = self.frozen_pose;
                        body.set_position([p[0], p[1], p[2], 0.0]);
                        body.set_orientation(q);
                    }
                    for w in &mut self.wheels {
                        w.spin = 0.0;
                    }
                }
                _ => {}
            }
            out.rest = Some(act);
        }
        out
    }

    /// The rotation-column-0 snapshot of `veh+0x177c` (captured at step 3; here read from the live body, see Hooks).
    fn snapshot_col0<B: CarBody>(&self, body: &B) -> [f32; 3] {
        let c = body.rotation_columns()[0];
        [c[0], c[1], c[2]]
    }
}

/// `sign(a) * max(|b|, |a|)` of step 16 (the larger of the weight-transfer term and the acceleration, with the sign of `a`).
fn signed_max(term: f32, a: f32) -> f32 {
    let m = if abs(term) > abs(a) { abs(term) } else { abs(a) };
    if 0.0 > a { -0.0 - m } else { m }
}


#[cfg(test)]
mod tests {
    use super::*;
    use crate::interface::SimpleBody;

    fn grounded_rays() -> [RaySample; 4] {
        [RaySample { grounded: true, gate_value: 1.0, ..Default::default() }; 4]
    }

    fn sim() -> VehicleSim {
        // empty curves give zero grip; the adhesive limits and the inertia must be positive or the friction circle divides 0 / 0
        let mut s = VehicleSim::new(VehicleSettings::default());
        for p in [&mut s.front, &mut s.rear] {
            p.long_adhesive_limit = 1.0;
            p.lat_adhesive_limit = 1.0;
            p.inertia = 10.0;
        }
        s
    }

    #[test]
    fn lateral_gravity_then_the_four_grip_sticks_move_the_velocity_by_hand_computed_amounts() {
        // unit mass body, col0 = (0.6, 0.8, 0), ground state 1 (lateral gravity applies), all rays at the centre of mass,
        // ground normal +y: gravity force (m * col0.y * 9.81) * col0 = (4.7088, 6.2784) -> v = (0.47088, 0.62784)
        // sticky stop of the idle brake at speed 0: f = 0.9 * 0.995 = 0.8955, v keeps 0.1045 of its tangential part
        // then 4 wheels: effective mass 1 along +y at r = 0, F = -5 -> dv.y = -0.5 each
        let mut s = sim();
        s.ground.state = 1;
        let mut b = SimpleBody { columns: [[0.6, 0.8, 0.0, 0.0], [-0.8, 0.6, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0]], ..Default::default() };
        s.step_with_rays(&mut b, &mut grounded_rays(), 0.1, false);
        assert!((b.velocity[0] - 0.47088 * 0.1045).abs() < 1e-5, "{:?}", b.velocity);
        // the first update clamps an upward velocity to 0 (`veh+0x2c == 0`) before the grip sticks add -2
        assert!((b.velocity[1] + 2.0).abs() < 1e-6, "{:?}", b.velocity);
        assert_eq!(b.velocity[2], 0.0);
    }

    #[test]
    fn a_still_idle_car_is_frozen_after_three_seconds_and_stays_frozen() {
        // no ground in the test: switch the grip sticks off (they would accelerate the body downwards)
        let mut s = sim();
        s.f.ground_normal = [0.0; 4];
        let mut b = SimpleBody::default();
        b.velocity = [0.01, 0.0, 0.01, 0.0];
        let mut frozen_at = None;
        for n in 0..400 {
            let o = s.step_with_rays(&mut b, &mut grounded_rays(), 1.0 / 60.0, false);
            if o.rest == Some(RestAction::Freeze) && frozen_at.is_none() {
                frozen_at = Some(n);
            }
        }
        let n = frozen_at.expect("never frozen");
        // the idle timer starts at the first update and must exceed 3.0 s: 180 additions of 1/60 in single precision
        assert!((178..=182).contains(&n), "frozen at update {n}");
        assert!(s.rest.frozen);
        assert_eq!((b.velocity, b.angular), ([0.0; 4], [0.0; 4]));
    }

    #[test]
    fn two_runs_with_the_same_inputs_are_bit_identical() {
        let run = || {
            let mut s = sim();
            s.input.steer = 0.4;
            s.input.p38 = 1.0;
            let mut b = SimpleBody { velocity: [0.5, 0.0, 20.0, 0.0], inverse_mass: 0.001, inverse_inertia: [0.0005; 3], ..Default::default() };
            for _ in 0..120 {
                s.step_with_rays(&mut b, &mut grounded_rays(), 1.0 / 60.0, false);
            }
            (b.velocity.map(f32::to_bits), b.angular.map(f32::to_bits), s.wheels[0].spin.to_bits(), s.ground.state)
        };
        assert_eq!(run(), run());
    }

    #[test]
    fn airborne_car_in_normal_state_gets_the_in_air_stabilisation_after_the_start_time() {
        // no wheel down for 0.5 s at 22 mph (the major air timer only runs above 5 mph); the stabiliser tilts a level car by the 5 degree
        // alignment about column 0 once the second air timer reaches 0.1 s
        let mut s = sim();
        let mut b = SimpleBody { velocity: [0.0, 0.0, 10.0, 0.0], ..Default::default() };
        let mut tilted = false;
        for _ in 0..30 {
            s.step_with_rays(&mut b, &mut [RaySample::default(); 4], 1.0 / 60.0, false);
            tilted |= b.angular[0] != 0.0;
        }
        assert!(tilted && s.ground.air_time_major > 0.1);
    }

    #[test]
    fn full_gas_turns_the_rear_wheels_through_engine_and_drive() {
        // acceleration curve 10 -> engine term 10 * 0.44694445 = 4.4694445; drive = (0 + 4.469) * traction 1 * rear power 1;
        // the rear wheels gain (inertia + effective mass) * drive * dt: positive and equal on both sides
        let mut s = sim();
        s.cfg.engine.acceleration_vs_speed = crate::Curve::new(vec![10.0, 10.0], 100.0, 1.0);
        s.cfg.engine.rear_wheel_power = 1.0;
        s.input.p38 = 1.0;
        s.f.ground_normal = [0.0; 4];
        let mut b = SimpleBody::default();
        s.step_with_rays(&mut b, &mut grounded_rays(), 1.0 / 60.0, false);
        assert!((s.engine.accel - 4.4694445).abs() < 1e-5 && s.engine.traction == 1.0);
        assert!(s.wheels[2].spin > 0.0 && s.wheels[2].spin == s.wheels[3].spin, "{} {}", s.wheels[2].spin, s.wheels[3].spin);
        assert_eq!(s.wheels[0].spin, 0.0);
    }

    #[test]
    fn force_and_spin_gives_every_wheel_the_dot_of_its_axle_direction_times_dt() {
        // unit mass: force (0, 3, 2) over 0.5 s -> velocity (0, 1.5, 1); front direction (0, 0, 1): 2 * 0.5 = 1 for wheels 0 and 1;
        // rear direction (0, 1, 0): 3 * 0.5 = 1.5 for wheels 2 and 3
        let mut wheels = [Wheel::default(); 4];
        wheels[2].dir_long = [0.0, 1.0, 0.0, 0.0];
        let mut b = SimpleBody::default();
        Wheeled { body: &mut b, wheels: &mut wheels }.force_and_spin([0.0, 3.0, 2.0, 0.0], 0.5);
        assert_eq!(wheels.map(|w| w.spin), [1.0, 1.0, 1.5, 1.5]);
        assert_eq!(b.velocity, [0.0, 1.5, 1.0, 0.0]);
    }
}
