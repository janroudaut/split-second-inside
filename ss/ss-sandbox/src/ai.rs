//! AI cars of the slice (docs/30, docs/44): extra `ss-driving` cars on the same physics world, on the other start slots, driven by the transcribed
//! chain of `ss-ai`: route planner (`planner`), predicted-path follower (`racing`), control chain (`control`) and rubber banding (`skill`).
//! Off unless `Options::ai` is set.
//!
//! The AI runs once per frame of 2 fixed steps, after the physics (docs/review/08 section 3): the controls it produces stay on for the next
//! two steps. The shared random object of the engine (`0xd11b64`, the `car+0x58` pointer of every AI input record) is one `Rng` of the `Ai`.
use crate::archives::{entry, Archives};
use crate::race::{Phase, Race, Track};
use ss_ai::control::{DriveInput, DriveTarget, Driver};
use ss_ai::difficulty;
use ss_ai::difficulty_gen::DifficultySetting;
use ss_ai::lane::{Lane, Position};
use ss_ai::obstacle::{Around, Body, Rival};
use ss_ai::percar::PerCarTable;
use ss_ai::planner::{CarInput, Planner, Replan, Rng};
use ss_ai::racing::{CarState, FollowParams, Follower, LineBand, StartLane, TurnSpeeds};
use ss_ai::skill::{self, DriverScript, Frame, Neighbour};
use ss_driving::car::{frame_from_forward_up, Car, CarSpec, Controls, CHASSIS_CLEARANCE};
use ss_level::entities::Entities;
use ss_level::names::LevelFile;
use ss_level::track::parse_lip;
use ss_physics::{v3, Quat, World, FIXED_DT, V3};

/// m/s to mph, the speed unit of the vehicle report (`veh+0x17fc * 0xbb7cc4`); the AI works in mph.
const MPH_PER_MPS: f32 = 2.236_936_3;
/// Positive AI steering is a turn to the right in the exe's frame; the sign of the car's input is measured by `tests/ai.rs`.
pub const STEER_SIGN: f32 = 1.0;
/// Fixed steps per AI frame: the AI runs once per frame of two steps (chapter 8 section 3) **[inf]**.
pub const STEP_TICKS: u64 = 2;
/// `HighSpeedEffects/mHighSpeedMPH`, the value of `car+0x160c` (vehicle report `+0xf54` = `*[veh+0x830]`, `0x8c29d0`).
const SPEED_LIMIT_MPH: f32 = 100.0;
/// `GameplayParameters/AI Skills/Skill update buffer distance` of `gameplayparameters.params` (the exe fallback is 20 m).
const SKILL_BUFFER_M: f32 = 200.0;

#[derive(Clone, Debug)]
pub struct AiOptions {
    /// Opponents on the grid slots other than the player's.
    pub count: usize,
    /// Index into `ss_ai::difficulty::FILES`.
    pub file: usize,
    /// Initial skill of every AI, `[0, 1]` (the profile term of the DCB, docs/30 section 4; 0.8 is Medium).
    pub skill: f32,
    /// The player's car is driven by the same pilot (an AI-only race); it stays the reference human of the rubber banding.
    pub drive_player: bool,
    /// Rubber banding on the player's place (`0x5276b0`); off: every AI keeps `skill`.
    pub rubber_band: bool,
    /// Close the optional branches that have no ground in the physics world (`Ai::close_groundless_branches`).
    pub close_groundless: bool,
    /// `RaceSetupOverlay/AI/Distance to keep the lane at the start of the race` (metres of track): 200 in 17 of the 21 overlay files, 140 and 100 in
    /// the others, 0 without overlay. While a car has covered less the look-ahead stays on its own lane **[inf: the overlay of a plain race]**.
    pub keep_lane_m: f32,
    /// The destination speed is the follower's (`0x5204c0`) as the control chain `0x524ac0` reads it, with no further skill scaling (docs/44 section 6c);
    /// off: it is also scaled by the speed-multiplier curve, the stand-in of the earlier sandbox.
    pub exe_target_speed: bool,
    /// Vehicle ids of the AI cars in slot order (`ai_vehicles::roster`): each runs the `AIPhysicsFile` of its vehicle and the turn speeds of its `percarinfo` row. Slots past
    /// the list keep the player's car.
    pub cars: Vec<String>,
}

impl Default for AiOptions {
    fn default() -> Self {
        AiOptions { count: 7, file: 0, skill: 0.8, drive_player: false, rubber_band: true, close_groundless: true, keep_lane_m: 200.0, exe_target_speed: false, cars: Vec::new() }
    }
}

/// Values every pilot of a race shares.
pub struct Shared {
    pub lane: Lane,
    /// Sections closed by `close_groundless_branches`.
    pub closed: Vec<usize>,
    pub rng: Rng,
    params: FollowParams,
    turn: TurnSpeeds,
    band: LineBand,
    replan: Replan,
    start: StartLane,
    setting: DifficultySetting,
    cfg: skill::Config,
    rubber_band: bool,
    exe_target_speed: bool,
}

/// One AI driver: planner, follower, steering memory and the controls of the current frame.
#[derive(Clone, Debug, Default)]
pub struct Pilot {
    driver: Driver,
    planner: Planner,
    own_rng: Rng,
    follower: Follower,
    prev_steer: f32,
    controls: Controls,
    /// Seconds without moving 2 m from `sample` (the stuck monitor `0x52d3e0`, state 1) and the position the distance is measured from.
    idle_s: f32,
    sample: Option<[f32; 3]>,
    /// Set by `think` when the car is below the lane by more than `FALL_M` **[inf]**.
    fell: bool,
    /// Turn speeds of this driver's vehicle; the race's when the car is the player's.
    turn: Option<TurnSpeeds>,
    /// Skill of the driver (rubber-banded when the option is on).
    pub skill: f32,
    /// Destination speed in mph that replaces the follower's (the Survival drones, `0x4f2a70` writes it to `veh+0x21c`).
    pub speed_override: Option<f32>,
    script: Option<DriverScript>,
    /// Times the pilot was put back on the lane.
    pub respawns: u32,
    /// Target and desired offset of the last frame, for diagnostics.
    pub last: Option<(ss_ai::racing::Target, f32)>,
}

/// The stuck monitor (`0x52d3e0` state 1, test `0x52d1f0`): the car has not moved `sqrt(4)` m from its last sample for longer than this
/// (`0xbc4434`) and the respawn action (`0x52b090`) fires. The states for a zero-weight section and the wrong way read car fields
/// (`+0x1624`, `+0x1628`) and a parameter object (`0xd6acd8`) that are not modelled.
const STUCK_S: f32 = 2.0;
const MOVED_M2: f32 = 4.0;
/// A car this far below the lane has fallen out of the world: put back on the lane **[inf]**.
const FALL_M: f32 = 25.0;
/// The respawn point lies this far ahead on the lane.
const RESPAWN_AHEAD: f32 = 15.0;

/// What the pilot needs to know about the race for the rubber banding of its car.
#[derive(Clone, Copy, Debug)]
pub struct RaceView {
    pub my_place: i32,
    pub ref_place: i32,
    pub my_progress_m: f32,
    pub ref_progress_m: f32,
    pub laps_completed: i32,
    pub lap_fraction: f32,
    pub lap_count: i32,
    pub lap_length_m: f32,
    pub elapsed_s: f32,
}

impl Pilot {
    pub fn new(skill: f32, script: Option<DriverScript>) -> Pilot {
        Pilot { planner: Planner::new(), skill, script, ..Default::default() }
    }

    /// One AI frame for the car: rubber banding, planner, follower, control chain. Returns the controls for the next two steps. `progress` is the
    /// distance the car has covered along the track (`car+0x1608`).
    pub fn think(&mut self, sh: &mut Shared, world: &World, car: &Car, view: Option<&RaceView>, around: &Around, progress: f32) -> Controls {
        if let (Some(script), Some(v), true) = (&mut self.script, view, sh.rubber_band) {
            let frame = Frame {
                reference: Some(Neighbour { my_place: v.my_place, ref_place: v.ref_place, my_progress_m: v.my_progress_m, ref_progress_m: v.ref_progress_m }),
                laps_completed: v.laps_completed,
                lap_fraction: v.lap_fraction,
                lap_count: v.lap_count,
                lap_length_m: v.lap_length_m,
                progress_m: v.my_progress_m,
                elapsed_s: v.elapsed_s,
            };
            self.skill = script.tick(&frame, &sh.cfg).skill;
        }
        let b = world.body(car.body);
        let o = car.origin(world);
        let fwd = b.tf.rot.rotate(v3(0.0, 0.0, 1.0));
        let speed = b.lin_vel.len() * MPH_PER_MPS;
        let input = CarInput {
            dt: STEP_TICKS as f32 * FIXED_DT,
            pos: [o.x, o.y, o.z],
            vel: [b.lin_vel.x, b.lin_vel.y, b.lin_vel.z],
            heading: [fwd.x, fwd.y, fwd.z],
            skill: self.skill,
            flag_169d: false,
            flag_16a0: false,
        };
        if self.planner.route.is_empty() {
            self.planner.init(&sh.lane, input.pos, &mut self.own_rng);
        }
        let desired = self.planner.valid_position(&sh.lane).map_or(0.0, |p| sh.lane.desired_offset(p));
        self.planner.update(&sh.lane, &input, &mut sh.rng, sh.replan);
        let (lo, hi) = chassis_box(car);
        let state = CarState {
            pos: input.pos,
            heading: input.heading,
            speed,
            skill: self.skill,
            speed_limit: SPEED_LIMIT_MPH,
            travelled: progress,
            start: sh.start,
            human: false,
            flag_169f: false,
            box_x: [lo[0], hi[0]],
            box_z: [lo[2], hi[2]],
        };
        let cp = self.planner.valid_position(&sh.lane);
        let t = self.follower.update(&sh.lane, &self.planner.route, cp, &state, &sh.params, self.turn.unwrap_or(sh.turn), sh.band, desired, around);
        self.last = Some((t, desired));
        let drive_in = DriveInput {
            dt: input.dt,
            pos: [o.x, o.z],
            heading: [fwd.x, fwd.z],
            yaw_rate: b.ang_vel.y,
            speed,
            forward: b.lin_vel.dot(fwd),
            speed_limit: SPEED_LIMIT_MPH,
            is_human: false,
            flag_169c: false,
        };
        let target = DriveTarget { pos: [t.aim[0], t.aim[2]], dest_speed: self.speed_override.unwrap_or(if sh.exe_target_speed { t.speed } else { t.speed * sh.setting.speed_multiplier_at(self.skill) }), controls_override: None };
        let c = self.driver.drive(&drive_in, &target, self.prev_steer);
        self.prev_steer = c.steer;
        let at = input.pos;
        let sample = *self.sample.get_or_insert(at);
        let d2 = (at[1] - sample[1]) * (at[1] - sample[1]) + (at[0] - sample[0]) * (at[0] - sample[0]) + (at[2] - sample[2]) * (at[2] - sample[2]);
        if d2 >= MOVED_M2 {
            self.sample = Some(at);
            self.idle_s = 0.0;
        } else {
            self.idle_s += input.dt;
        }
        self.fell = cp.is_some_and(|p| sh.lane.world(p)[1] - at[1] > FALL_M);
        self.controls = Controls { steer: STEER_SIGN * c.steer, throttle: c.throttle, brake: c.brake, handbrake: false };
        self.controls
    }

    /// The pilot starts over on the lane at `p` after a respot: planner, follower and steering memory are fresh (as after [`Pilot::unstick`]).
    pub fn restart_at(&mut self, sh: &Shared, p: [f32; 3]) {
        self.idle_s = 0.0;
        self.sample = None;
        self.fell = false;
        self.planner = Planner::new();
        self.follower = Follower::default();
        self.prev_steer = 0.0;
        self.planner.init(&sh.lane, p, &mut self.own_rng);
    }

    /// Origin and orientation to put a stuck car back on the racing line `RESPAWN_AHEAD` metres further along its route, once per
    /// `STUCK_FRAMES`; the planner starts over there.
    pub fn unstick(&mut self, sh: &Shared, world: &World, car: &Car) -> Option<(V3, Quat)> {
        if self.idle_s <= STUCK_S && !self.fell {
            return None;
        }
        self.idle_s = 0.0;
        self.sample = None;
        self.fell = false;
        self.respawns += 1;
        let lane = &sh.lane;
        let mut at = self.planner.valid_position(lane)?.clone();
        lane.set_offset(&mut at, 1.0, 0.0);
        let route = self.planner.route.clone();
        lane.advance(&mut at, RESPAWN_AHEAD, &route);
        let p = lane.world(&at);
        let mut ahead = at.clone();
        lane.advance(&mut ahead, 5.0, &route);
        let q = lane.world(&ahead);
        let y = car.origin(world).y.max(p[1] + 0.5);
        self.planner = Planner::new();
        self.follower = Follower::default();
        self.prev_steer = 0.0;
        self.planner.init(lane, [p[0], y, p[2]], &mut self.own_rng);
        Some((v3(p[0], y, p[2]), frame_from_forward_up(v3(q[0] - p[0], 0.0, q[2] - p[2]), v3(0.0, 1.0, 0.0))))
    }
}

/// The local box of the chassis shape in the body frame (the compound child of `Car::spawn`), as `getAabb` of the shape returns it.
fn chassis_box(car: &Car) -> ([f32; 3], [f32; 3]) {
    let c = v3(0.0, CHASSIS_CLEARANCE + car.spec.half.y, 0.0) - car.spec.com;
    let (lo, hi) = (c - car.spec.half, c + car.spec.half);
    ([lo.x, lo.y, lo.z], [hi.x, hi.y, hi.z])
}

/// A car as the neighbour code of the follower sees its body: origin, rotation columns, local box.
fn body_of(world: &World, car: &Car, id: u32) -> Body {
    let b = world.body(car.body);
    let col = |v: V3| {
        let r = b.tf.rot.rotate(v);
        [r.x, r.y, r.z]
    };
    let (min, max) = chassis_box(car);
    Body { id, pos: [b.tf.pos.x, b.tf.pos.y, b.tf.pos.z], axes: [col(v3(1.0, 0.0, 0.0)), col(v3(0.0, 1.0, 0.0)), col(v3(0.0, 0.0, 1.0))], min, max }
}

pub struct AiCar {
    pub slot: usize,
    pub car: Car,
    pub race: Race,
    pub pilot: Pilot,
    pub finished_at: Option<u64>,
    /// Eliminated (docs/51 section 4.4): the car brakes where it stands.
    pub halted: bool,
    /// The crash machine and the respot of this car (`Options::wrecks`, docs/51 section 6.18).
    pub wreck: Option<crate::wrecks::AiWreck>,
}

pub struct Ai {
    pub cars: Vec<AiCar>,
    pub shared: Shared,
    pub player: Option<Pilot>,
    circuit: f32,
    /// The blackboard entries of the racers by index (0 is the player), as of the end of the last AI frame **[inf]**.
    rivals: Vec<Option<Rival>>,
}

/// Racers of `standings`: 0 is the player, `1 + i` is `cars[i]`.
pub struct Standing {
    pub racer: usize,
    pub finished_at: Option<u64>,
    pub distance: f32,
}

impl Ai {
    /// The lane of a subtrack at the start of a race: every section open, then the initial state of the routes of `track.nis` (`0x49d350`: the
    /// word 0 of the section extra becomes 1.0 for a route whose flag is set and 0.0 otherwise).
    pub fn load_lane(a: &Archives, level: &str, subtrack: char) -> Result<Lane, String> {
        let get = |f: LevelFile| entry(a.main, &f.path(level)).ok_or_else(|| format!("missing track file {f:?}"));
        let lip = parse_lip(&get(LevelFile::TrackLip(subtrack))?).map_err(|e| format!("lip: {e:?}"))?;
        let mut lane = crate::lane::lane_from_lip(&lip);
        for s in &mut lane.sections {
            s.extra[0] = 1.0f32.to_bits();
        }
        for r in ss_level::track::parse_nis(&get(LevelFile::TrackNis(subtrack))?).map_err(|e| format!("nis: {e:?}"))? {
            if let Some(s) = lane.sections.get_mut(r.id as usize) {
                s.extra[0] = if r.flag { 1.0f32 } else { 0.0 }.to_bits();
            }
        }
        Ok(lane)
    }

    /// Sections of an optional branch (the section before it forks) whose links mostly have no ground in the physics world are closed, so
    /// that the planner keeps to the sibling branch. The exe closes them by script (`0x49d260`): the hkPPs bodies that carry the missing
    /// road (bridges and ramps of the powerplays) have shapes `ss-driving` does not read **[inf]**. Returns the sections closed.
    pub fn close_groundless_branches(lane: &mut Lane, world: &World) -> Vec<usize> {
        let info = ss_physics::filter::info(ss_physics::filter::LAYER_CARWHEELS, 0);
        let mut gap = vec![0usize; lane.sections.len()];
        let mut count = vec![0usize; lane.sections.len()];
        for l in &lane.links {
            let n = &lane.nodes[l.start];
            count[l.section] += 1;
            if world.cast_ray(v3(n.pos[0], n.pos[1] + 6.0, n.pos[2]), v3(n.pos[0], n.pos[1] - 12.0, n.pos[2]), info, None).is_none() {
                gap[l.section] += 1;
            }
        }
        let groundless = |s: usize| gap[s] >= 3 && gap[s] * 10 >= count[s] * 3;
        let mut closed = Vec::new();
        for s in 0..lane.sections.len() {
            let optional = groundless(s)
                && lane.sections[s].prev.iter().any(|&p| lane.sections[p].next.len() > 1 && lane.sections[p].next.iter().any(|&q| q != s && !groundless(q) && lane.sections[q].extra[0] == 1.0f32.to_bits()));
            if optional && lane.sections[s].extra[0] == 1.0f32.to_bits() {
                closed.push(s);
            }
        }
        for &s in &closed {
            lane.sections[s].extra[0] = 0.0f32.to_bits();
        }
        closed
    }

    #[allow(clippy::too_many_arguments)]
    pub fn new(a: &Archives, o: &AiOptions, level: &str, subtrack: char, laps: u32, player_slot: usize, car_name: &str, spec: &CarSpec, track: &Track, world: &mut World) -> Result<Ai, String> {
        let stem = ss_ai::difficulty::FILES.get(o.file).ok_or("difficulty file out of range")?;
        let text = entry(a.resident, &format!("gamelogic/difficultymodifiers/{stem}.params")).ok_or("no difficulty file")?;
        let setting = difficulty::load(&text.iter().map(|&c| c as char).collect::<String>()).setting;
        let percar = entry(a.resident, "ssai/percarinfo.params").map(|t| PerCarTable::parse(&t.iter().map(|&c| c as char).collect::<String>()));
        let turn = percar
            .as_ref()
            .and_then(|t| t.get(car_name))
            .map_or_else(TurnSpeeds::default, |c| TurnSpeeds([c.max_speed_radius_20m, c.max_speed_radius_40m, c.max_speed_radius_60m]));
        let ents = Entities::parse(&entry(a.main, &LevelFile::Entities(subtrack).path(level)).ok_or("no entities file")?).map_err(|e| format!("entities: {e:?}"))?;
        let grid = ents.start_grid();
        let script = |i: usize| {
            setting.gap_to_player(i).map(|(initial, fin)| DriverScript { initial_distance_m: initial, final_distance_m: fin, base_skill: o.skill, progress: 0.0, forced: None })
        };
        let mut cars = Vec::new();
        for (k, slot) in grid.iter().enumerate().filter(|(k, _)| k + 1 != player_slot).take(o.count) {
            let (p, r) = (slot.position, slot.rotation);
            let q = frame_from_forward_up(v3(r[0][0], r[0][1], r[0][2]), v3(r[1][0], r[1][1], r[1][2]));
            let mut pilot = Pilot::new(o.skill, script(cars.len()));
            let own = o.cars.get(cars.len()).and_then(|id| Some((id, crate::ai_vehicles::ai_spec(a.resident, id)?.0)));
            if let Some((id, _)) = &own {
                pilot.turn = percar.as_ref().and_then(|t| t.get(id)).map(|c| TurnSpeeds([c.max_speed_radius_20m, c.max_speed_radius_40m, c.max_speed_radius_60m]));
            }
            let spec = own.map_or_else(|| spec.clone(), |x| x.1);
            cars.push(AiCar { slot: k + 1, car: Car::spawn(world, spec, v3(p[0], p[1], p[2]), q), race: Race::new(laps), pilot, finished_at: None, halted: false, wreck: None });
        }
        let cfg = skill::Config { block: setting.clone(), amplitudes: Default::default(), buffer_m: SKILL_BUFFER_M, human_skill: 1.0 };
        let mut lane = Self::load_lane(a, level, subtrack)?;
        let closed = if o.close_groundless { Self::close_groundless_branches(&mut lane, world) } else { Vec::new() };
        let shared = Shared {
            lane,
            closed,
            rng: Rng::default(),
            params: FollowParams::default(),
            turn,
            band: LineBand { skill0: setting.max_line_offset_skill0, skill1: setting.max_line_offset_skill1 },
            replan: Replan { skill0: setting.reevaluate_after_powerplay_skill0, skill1: setting.reevaluate_after_powerplay_skill1 },
            start: StartLane { distance: o.keep_lane_m, mode: 0 },
            setting,
            cfg,
            rubber_band: o.rubber_band,
            exe_target_speed: o.exe_target_speed,
        };
        let rivals = vec![Some(Rival::default()); 1 + cars.len()];
        Ok(Ai { cars, shared, player: o.drive_player.then(|| Pilot::new(o.skill, None)), circuit: track.circuit, rivals })
    }

    fn view(&self, race: &Race, mine: f32, my_place: i32, ref_place: i32, ref_progress: f32, ticks_since_go: u32) -> RaceView {
        let laps_done = race.laps_done as i32;
        RaceView {
            my_place,
            ref_place,
            my_progress_m: mine,
            ref_progress_m: ref_progress,
            laps_completed: laps_done,
            lap_fraction: ((mine - laps_done as f32 * self.circuit) / self.circuit).max(0.0),
            lap_count: race.laps as i32,
            lap_length_m: self.circuit,
            elapsed_s: ticks_since_go as f32 / 60.0,
        }
    }

    /// The bodies of every racer but `me` (0 is the player's car, `1 + i` is `cars[i]`).
    fn bodies(&self, world: &World, player: &Car, me: usize) -> Vec<Body> {
        std::iter::once(player).chain(self.cars.iter().map(|c| &c.car)).enumerate().filter(|&(k, _)| k != me).map(|(k, c)| body_of(world, c, k as u32)).collect()
    }

    /// Controls of the player's car when an AI drives it; recomputed once per AI frame. `distance` is the player's distance along the track.
    pub fn player_controls(&mut self, world: &World, car: &Car, tick: u64, distance: f32) -> Option<Controls> {
        self.player.as_ref()?;
        if tick % STEP_TICKS != 0 {
            return self.player.as_ref().map(|p| p.controls);
        }
        let bodies = self.bodies(world, car, 0);
        let around = Around { bodies: &bodies, rivals: &self.rivals, index: 0 };
        Some(self.player.as_mut()?.think(&mut self.shared, world, car, None, &around, distance))
    }

    /// The player's pilot is stuck: where to put the car (see `Pilot::unstick`).
    pub fn player_unstick(&mut self, world: &World, car: &Car) -> Option<(V3, Quat)> {
        self.player.as_mut()?.unstick(&self.shared, world, car)
    }

    /// One tick of every AI car, after the world step; `go` is false during the countdown. `player` is the player's finish tick and distance.
    #[allow(clippy::too_many_arguments)]
    pub fn update(&mut self, world: &mut World, materials: &dyn ss_driving::car::MaterialMap, track: &Track, go: bool, tick: u64, player: (Option<u64>, f32), player_car: &Car, mut crash: Option<&mut ss_vehicle::crash_ctx::Lcg>) {
        let frame = go && tick % STEP_TICKS == 0;
        let standings = frame.then(|| self.standings(track, player));
        for i in 0..self.cars.len() {
            // A car that finished keeps driving the lane (the exe's AI has no finish state in the driving context).
            let racing = go;
            if racing && frame {
                let view = standings.as_ref().map(|s| {
                    let place = |r: usize| s.iter().position(|x| x.racer == r).unwrap_or(0) as i32 + 1;
                    let c = &self.cars[i];
                    self.view(&c.race, c.race.distance(track), place(i + 1), place(0), player.1, c.race.race_ticks)
                });
                let c = &mut self.cars[i];
                let wrecked = c.wreck.as_ref().is_some_and(|w| w.busy(&c.car));
                if let Some((p, q)) = (!wrecked).then(|| c.pilot.unstick(&self.shared, world, &c.car)).flatten() {
                    c.car.respawn(world, p, q);
                    c.race.teleported();
                }
                let bodies = self.bodies(world, player_car, i + 1);
                let around = Around { bodies: &bodies, rivals: &self.rivals, index: i + 1 };
                let c = &mut self.cars[i];
                let progress = c.race.distance(track);
                c.pilot.think(&mut self.shared, world, &c.car, view.as_ref(), &around, progress);
            }
            let c = &mut self.cars[i];
            c.car.sim.f.v548 = self.shared.setting.engine_speed_factor(c.pilot.skill, false, false, None);
            let drive = match (racing, c.halted) {
                (_, true) => Controls { brake: 1.0, handbrake: true, ..Controls::default() },
                (true, _) => c.pilot.controls,
                _ => Controls::default(),
            };
            match (c.wreck.is_some(), crash.as_deref_mut()) {
                (true, Some(rng)) => c.car.update_with_crash(world, &drive, materials, FIXED_DT, rng),
                _ => c.car.update(world, &drive, materials, FIXED_DT),
            };
            let o = c.car.origin(world);
            c.race.update(track, [o.x, o.y, o.z]);
            if c.race.phase == Phase::Finished && c.finished_at.is_none() {
                c.finished_at = Some(tick);
            }
        }
        if frame {
            let desired = |p: &Pilot| p.last.map_or(0.0, |(_, d)| d);
            let mine = Rival { progress: player.1, desired: self.player.as_ref().map_or(0.0, desired) };
            self.rivals = std::iter::once(Some(mine)).chain(self.cars.iter().map(|c| Some(Rival { progress: c.race.distance(track), desired: desired(&c.pilot) }))).collect();
        }
    }

    /// Ranking of the player (racer 0, `player` = its finish tick and distance) and the AI cars: finishers by finish tick, then the others by distance.
    pub fn standings(&self, track: &Track, player: (Option<u64>, f32)) -> Vec<Standing> {
        let mut v = vec![Standing { racer: 0, finished_at: player.0, distance: player.1 }];
        v.extend(self.cars.iter().enumerate().map(|(i, c)| Standing { racer: i + 1, finished_at: c.finished_at, distance: c.race.distance(track) }));
        v.sort_by(|a, b| match (a.finished_at, b.finished_at) {
            (Some(x), Some(y)) => x.cmp(&y),
            (Some(_), None) => std::cmp::Ordering::Less,
            (None, Some(_)) => std::cmp::Ordering::Greater,
            _ => b.distance.total_cmp(&a.distance),
        });
        v
    }
}

impl Pilot {
    /// Route of the planner and lane position, for diagnostics.
    pub fn idle(&self) -> (f32, bool) {
        (self.idle_s, self.fell)
    }

    pub fn controls(&self) -> Controls {
        self.controls
    }

    pub fn follower(&self) -> &Follower {
        &self.follower
    }

    pub fn route(&self) -> (&[usize], Option<&Position>) {
        (&self.planner.route, self.planner.position())
    }
}
