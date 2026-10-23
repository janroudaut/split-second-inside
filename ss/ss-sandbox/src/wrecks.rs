//! The crash machine and the respot outside Survival (docs/51 section 6.18): a car's crash machine leaves state `0x1d`, the rider machine of `ss_modes::wreck` holds it until
//! the respot, and it is put back where the link search of `ss_ai::respot` says. The human is `Wrecks`, each AI car an `AiWreck`. Off unless `Options::wrecks` is set.
use crate::ai::Ai;
use ss_ai::curvature::{AiSpeed, Curvature};
use ss_ai::lane::Lane;
use ss_ai::Curve;
use ss_ai::respot::{self, Pick, Probe};
use ss_driving::car::{frame_from_forward_up, Car};
use ss_driving::chassis_feed::Materials;
use ss_driving::crash_params::CrashText;
use ss_modes::wrongway::{self, Follower, WrongWay};
use ss_modes::wreck::{arrival, camera, near_player, rider, AiGate, AiGateConfig, AiGateIn, ForcedConfig, ForcedIn, Frame, Mover, Other, Rider, RiderIn, Viewer, Wreck, WreckTimes};
use ss_physics::{filter, v3, BodyId, World, V3};
use ss_vehicle::crash_ctx::Lcg;
use ss_vehicle::crash_state::CrashConfig;
use std::sync::Arc;

/// `Vehicle/Respot/Time to disable collisions for` (`0xd486a4`, the exe's value: no file sets the key): the window of `veh+0x189c` the chassis filter already reads.
pub const NO_COLLISION_S: f32 = 0.25;
/// The corridor the exe keeps clear of other bodies around a respot (`0x449e50`): half width and half length in metres, and the half extents of a car added to them.
const CLEAR_HALF_WIDTH_M: f32 = 2.5;
const CLEAR_HALF_LENGTH_M: f32 = 25.0;
const CAR_HALF_M: [f32; 2] = [1.0, 2.5];
#[derive(Clone, Copy, Debug)]
pub struct Target {
    pub pick: Pick,
    /// Unit heading (towards the lane 50 m ahead) and speed in metres per second.
    pub heading: [f32; 3],
    pub speed: f32,
}

pub struct Wrecks {
    pub wreck: Wreck,
    pub lane: Lane,
    crash: Arc<CrashConfig>,
    /// The generator of the crash machine (`0xd48974`), shared by every car that runs it.
    pub rng: Lcg,
    attached: bool,
    /// The AI cars run the crash machine and the respot ([`Options::ai_wrecks`](crate::Options::ai_wrecks)).
    pub ai_wrecks: bool,
    /// The link the human was last tracked on in an open section (`cRespot+0x98`).
    pub last: Option<usize>,
    crash_at: Option<[f32; 3]>,
    pub target: Option<Target>,
    /// Respots done.
    pub respots: u32,
    /// Seconds since the human's last respot (`cRespot` output `+8`).
    since_respot_s: f32,
    gate: AiGateConfig,
    /// `CurvatureVsSpeed` (`0xd6b070`).
    curve: Curve,
    /// `cTrackLogic` output `+0xc` of the human (docs/51 section 6.19) and the tweaks that read it.
    pub wrong_way: WrongWay,
    pub wrong_way_cfg: wrongway::Config,
    follower: Option<Follower>,
    /// The human was just put back (the applier's `+0x49`): the next tick clears the wrong-way time and restarts the follower.
    placed: bool,
}

/// The crash machine and respot of one AI car: its rider machine, the gate of `0x43a450` and the place found when the respot starts.
#[derive(Debug, Default)]
pub struct AiWreck {
    pub rider: Rider,
    gate: AiGate,
    started: bool,
    pub last: Option<usize>,
    crash_at: Option<[f32; 3]>,
    target: Option<Target>,
    since_respot_s: f32,
    pub respots: u32,
}

impl AiWreck {
    /// The car is wrecked or being put back: its pilot does not drive on.
    pub fn busy(&self, car: &Car) -> bool {
        self.rider.state != rider::ON_TRACK || Wrecks::crashing(car)
    }
}

struct World3<'a> {
    world: &'a World,
    reject: BodyId,
    others: &'a [[f32; 3]],
}

impl Probe for World3<'_> {
    fn ground(&self, p: [f32; 3]) -> Option<(f32, [f32; 3])> {
        let wheels = filter::info(filter::LAYER_CARWHEELS, 0);
        let h = self.world.cast_ray(v3(p[0], p[1] + 2.5, p[2]), v3(p[0], p[1] - 15.0, p[2]), wheels, Some(self.reject))?;
        Some((h.position.y, [h.normal.x, h.normal.y, h.normal.z]))
    }

    /// No other car in the 5 m by 50 m corridor along the link, with the margin of a car **[inf]**: the exe casts the corners of that box against the shapes of every body within 50 m.
    fn clear(&self, _link: usize, p: [f32; 3], dir: [f32; 3]) -> bool {
        let n = (dir[0] * dir[0] + dir[2] * dir[2]).sqrt();
        if n == 0.0 {
            return true;
        }
        let (f, r) = ([dir[0] / n, dir[2] / n], [-dir[2] / n, dir[0] / n]);
        !self.others.iter().any(|q| {
            let d = [q[0] - p[0], q[2] - p[2]];
            (d[0] * f[0] + d[1] * f[1]).abs() < CLEAR_HALF_LENGTH_M + CAR_HALF_M[1] && (d[0] * r[0] + d[1] * r[1]).abs() < CLEAR_HALF_WIDTH_M + CAR_HALF_M[0]
        })
    }
}

/// The place `0x44b8c0` finds for car `own` (0 is the human, `1 + i` the AI car `i`) and the speed and heading it is put back with.
#[allow(clippy::too_many_arguments)]
fn find(lane: &Lane, world: &World, reject: BodyId, own: usize, last: Option<usize>, crash: [f32; 3], cars: &[[f32; 3]], times: &WreckTimes, ai_speed: Option<&AiSpeed>) -> Option<Target> {
    let others: Vec<[f32; 3]> = cars.iter().enumerate().filter(|&(k, _)| k != own).map(|(_, p)| *p).collect();
    let probe = World3 { world, reject, others: &others };
    let pick = respot::respot(lane, &probe, own, last, crash, cars)?;
    let heading = respot::heading(lane, pick.link, pick.pos)?;
    let speed = match ai_speed {
        Some(rule) => rule.speed(lane, pick.link, pick.pos),
        None => ss_modes::wreck::human_speed(times, lane.nodes[lane.links[pick.link].start].respot_speed, None).0,
    };
    Some(Target { pick, heading, speed })
}

/// The reset of the vehicle (`0x44b9b0`, `0x8bfb80`): the car stands `LIFT_M` above the spot along the ground normal, faces the heading, already moves at the speed and does not
/// collide for the window of `veh+0x189c`.
fn put_back(car: &mut Car, world: &mut World, t: &Target) {
    let up = v3(t.pick.normal[0], t.pick.normal[1], t.pick.normal[2]);
    let fwd = v3(t.heading[0], t.heading[1], t.heading[2]);
    let origin = v3(t.pick.pos[0], t.pick.pos[1], t.pick.pos[2]) + up * respot::LIFT_M;
    car.respawn(world, origin, frame_from_forward_up(fwd, up));
    let flat: V3 = fwd - up * fwd.dot(up);
    world.set_velocity(car.body, flat.normalized() * t.speed, V3::ZERO);
    car.sim.f.t189c = NO_COLLISION_S;
}

impl Wrecks {
    /// `crash`: the text of `vehicles/crashstate/generic.params`; `times`: the `WreckSequence` of the mode file; `gate`: `RaceSetupStatic` `Logic/Respot`; `lane`: the AI track.
    pub fn new(times: WreckTimes, gate: AiGateConfig, crash: &str, lane: Lane) -> Option<Wrecks> {
        let crash = Arc::new(CrashText::parse(crash)?.config().0);
        let cfg = ForcedConfig { wrong_way_s: 6.0, manual: false, wrong_way_disabled: false, debug_3a: false };
        let curve = Curve::new(gate.curve.clone(), gate.curve_max, gate.curve_scale);
        Some(Wrecks { wreck: Wreck::new(times, cfg), lane, crash, rng: Lcg::AT_START, attached: false, ai_wrecks: false, last: None, crash_at: None, target: None, respots: 0, since_respot_s: 0.0, gate, curve, wrong_way: WrongWay::default(), wrong_way_cfg: wrongway::Config::default(), follower: None, placed: false })
    }

    /// Starts the crash machine and the chassis listener of the human's car and of every AI car, once each.
    pub fn attach(&mut self, car: &mut Car, world: &mut World, ai: Option<&mut Ai>, materials: &Materials) {
        let mut cars: Vec<&mut Car> = Vec::new();
        if !self.attached {
            car.enable_crash(self.crash.clone());
            cars.push(car);
            self.attached = true;
        }
        let ai_wrecks = self.ai_wrecks;
        for c in ai.into_iter().flat_map(|a| a.cars.iter_mut()).filter(|c| c.car.contacts.is_none()) {
            if ai_wrecks {
                c.car.enable_crash(self.crash.clone());
                c.wreck = Some(AiWreck::default());
            }
            cars.push(&mut c.car);
        }
        if !cars.is_empty() {
            Car::enable_contacts_for(&mut cars, world, materials);
        }
    }

    /// `RaceSetupStatic` `Wrong way respot`: the forced respot reads the same two tweaks.
    pub fn set_wrong_way(&mut self, cfg: wrongway::Config) {
        self.wrong_way_cfg = cfg;
        self.wreck.cfg.wrong_way_s = cfg.respot_s;
        self.wreck.cfg.wrong_way_disabled = cfg.disabled;
    }

    /// `cTrackLogic` (`0x437ae0`) for the human: the link under the car, its forward axis and velocity and the follower's progress `(route distance, circuit)` feed the time
    /// driven against the link. Run each racing tick before [`Wrecks::update`].
    pub fn track_wrong_way(&mut self, car: &Car, world: &World, progress: Option<(f32, f32)>, dt: f32) {
        let o = car.origin(world);
        let pos = [o.x, o.y, o.z];
        let (near, far) = self.lane.search(pos, 10.0, 1.5, true);
        let link = near.or(far).filter(|&l| self.open(l)).or(self.last);
        let b = world.body(car.body);
        let (fwd, vel) = (b.tf.rot.rotate(v3(0.0, 0.0, 1.0)), b.lin_vel);
        let follower = progress.map(|(d, circuit)| {
            let d = d.rem_euclid(circuit);
            let f = self.follower.get_or_insert_with(|| Follower::new(circuit, d));
            if self.placed {
                f.reset(d);
            } else {
                f.step(d);
            }
            *f
        });
        let input = wrongway::Input {
            link: link.map(|l| (self.lane.nodes[self.lane.links[l].start].pos, self.lane.nodes[self.lane.links[l].end].pos)),
            forward: [fwd.x, fwd.y, fwd.z],
            velocity: [vel.x, vel.y, vel.z],
            idle: self.placed,
        };
        self.placed = false;
        self.wrong_way.step(dt, &input, follower.as_ref());
    }

    /// The car was put somewhere by something else than the respot (the respawn button, a rewind): the applier's `+0x49` of the same frame.
    pub fn teleported(&mut self) {
        self.placed = true;
    }

    /// `cRespot` output `+0xd` and the vehicle's normal state: what `0x4c56b0` reads.
    pub fn wrong_way_warning(&self) -> bool {
        self.wrong_way.warning(&self.wrong_way_cfg)
    }

    pub fn crashing(car: &Car) -> bool {
        car.sim.f.state != ss_vehicle::sim::NORMAL_STATE
    }

    fn open(&self, link: usize) -> bool {
        f32::from_bits(self.lane.sections[self.lane.links[link].section].extra[0]) >= respot::OPEN_AT
    }

    /// One racing tick for the human: remembers the link under the car, runs the camera, the rider and `cRespot`, searches the place when a respot starts, and puts the car
    /// there when the rider reaches PERFORM_RESPOT. `others` are the positions of the other racers. True when the car was moved.
    pub fn update(&mut self, car: &mut Car, world: &mut World, others: &[[f32; 3]], dt: f32) -> bool {
        let o = car.origin(world);
        let pos = [o.x, o.y, o.z];
        let crash = Self::crashing(car);
        self.since_respot_s += dt;
        if self.wreck.rider.state == rider::ON_TRACK && !crash {
            let (near, far) = self.lane.search(pos, 10.0, 1.5, true);
            if let Some(l) = near.or(far).filter(|&l| self.open(l)) {
                self.last = Some(l);
            }
        }
        if crash && self.crash_at.is_none() {
            self.crash_at = Some(pos);
        }
        let frame = Frame { dt, crash, racing: true, rank: 0, forced: ForcedIn { y: o.y, wrong_way_s: self.wrong_way.seconds, ..ForcedIn::default() }, lives_gate: false, lives_out: false };
        let out = self.wreck.update(&frame);
        if out.started {
            let mut cars = vec![pos];
            cars.extend_from_slice(others);
            self.target = find(&self.lane, world, car.body, 0, self.last, self.crash_at.unwrap_or(pos), &cars, &self.wreck.times, None);
            if self.target.is_none() {
                self.wreck.cancel_start();
            }
        }
        if !out.perform {
            return false;
        }
        let Some(t) = self.target.take() else { return false };
        put_back(car, world, &t);
        self.placed = true;
        self.crash_at = None;
        self.respots += 1;
        self.since_respot_s = 0.0;
        true
    }

    /// One racing tick for the AI cars: the same rider machine, the gate of `0x43a450` instead of the human's trigger, the same search and reset. The cars are visited in
    /// order, so that the one that is respotted first holds the others back for `RESPOT_SPACING_S`. The human is the one viewer of the `VehicleVisibility` queries.
    pub fn update_ai(&mut self, ai: &mut Ai, world: &mut World, human: &Car, dt: f32) {
        let h = human.origin(world);
        let hb = world.body(human.body);
        let (hv, hf) = (hb.lin_vel, hb.tf.rot.rotate(v3(0.0, 0.0, 1.0)));
        let viewers = [Viewer { pos: [h.x, h.y, h.z], vel: [hv.x, hv.y, hv.z], dir: [hf.x, hf.y, hf.z] }];
        let mut cars: Vec<[f32; 3]> = vec![[h.x, h.y, h.z]];
        let mut movers = vec![Mover { pos: cars[0], vel: viewers[0].vel, state: self.wreck.rider.state }];
        for c in &ai.cars {
            let o = c.car.origin(world);
            let v = world.body(c.car.body).lin_vel;
            cars.push([o.x, o.y, o.z]);
            movers.push(Mover { pos: [o.x, o.y, o.z], vel: [v.x, v.y, v.z], state: c.wreck.as_ref().map_or(rider::ON_TRACK, |w| w.rider.state) });
        }
        let mut others: Vec<Other> = vec![Other { state: self.wreck.rider.state, started: self.wreck.started(), since_respot_s: self.since_respot_s }];
        others.extend(ai.cars.iter().map(|c| c.wreck.as_ref().map_or(Other { state: rider::ON_TRACK, started: false, since_respot_s: f32::MAX }, |w| Other { state: w.rider.state, started: w.started, since_respot_s: w.since_respot_s })));
        let ai_shared = &ai.shared;
        for i in 0..ai.cars.len() {
            let c = &mut ai.cars[i];
            let Some(w) = c.wreck.as_mut() else { continue };
            let pos = cars[1 + i];
            let crash = Self::crashing(&c.car);
            w.since_respot_s += dt;
            if w.rider.state == rider::ON_TRACK && !crash {
                if let Some(l) = c.pilot.route().1.map(|p| p.link).filter(|&l| self.open(l)) {
                    w.last = Some(l);
                }
            }
            if crash && w.crash_at.is_none() {
                w.crash_at = Some(pos);
            }
            let here = arrival(&viewers, pos);
            w.rider.step(dt, &RiderIn { racing_word: 6, phase: 6, crash, started: w.started, human: false, ..RiderIn::default() });
            let fin = ForcedIn { y: pos[1], rider_state: w.rider.state, rider_performing: w.rider.performing, racing_word: 6, ..ForcedIn::default() };
            let (forced, _) = ss_modes::wreck::forced(&self.wreck.cfg, &fin);
            let timed_out = ss_modes::wreck::timed_out(&self.wreck.times, true, 1 + i as u32, w.rider.time, camera::Flags::of(camera::PLAYER, false));
            let mut found = None;
            let mut due = false;
            if w.rider.state != rider::NO_UPDATE && (w.rider.state == rider::CRASHING || forced) {
                if forced || timed_out {
                    let rule = AiSpeed { curvature: Curvature { dist: self.gate.curv_dist, weight: self.gate.curv_weight }, curve: &self.curve, top_mph: c.car.sim.cfg.high_speed_effects.m_high_speed_mph };
                    found = find(&self.lane, world, c.car.body, 1 + i, w.last, w.crash_at.unwrap_or(pos), &cars, &self.wreck.times, Some(&rule));
                }
                let (view, near) = found.map_or((10.0, false), |t| {
                    let near = near_player(&movers, 1 + i, t.pick.pos, t.heading, t.speed, self.gate.near_min_s, self.gate.near_arc);
                    (arrival(&viewers, t.pick.pos).view, near)
                });
                let others_of_me: Vec<Other> = others.iter().enumerate().filter(|&(k, _)| k != 1 + i).map(|(_, o)| *o).collect();
                let gate_in = AiGateIn {
                    take_down_or_rubber_neck: false,
                    others: &others_of_me,
                    ai: true,
                    timed_out,
                    victim: false,
                    in_view: here.approaching,
                    in_view_s: here.seconds,
                    view,
                    has_link: found.is_some(),
                    near_player: near,
                };
                due = w.gate.update(&self.gate, &gate_in, dt);
            }
            w.started = w.rider.state != rider::NO_UPDATE && (w.rider.state == rider::CRASHING || forced) && (forced || due) && found.is_some();
            if w.started {
                w.target = found;
            }
            if let Some(slot) = others.get_mut(1 + i) {
                *slot = Other { state: w.rider.state, started: w.started, since_respot_s: w.since_respot_s };
            }
            if w.rider.performing {
                if let Some(t) = w.target.take() {
                    put_back(&mut c.car, world, &t);
                    let o = c.car.origin(world);
                    c.pilot.restart_at(ai_shared, [o.x, o.y, o.z]);
                    c.race.teleported();
                    w.crash_at = None;
                    w.respots += 1;
                    w.since_respot_s = 0.0;
                }
            }
        }
    }
}
