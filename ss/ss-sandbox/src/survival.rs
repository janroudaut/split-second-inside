//! A Survival (`Nemesis`) event on the sim (docs/51 sections 6.14 and 6.16): the rules of `ss_modes::run::Survival` fed with what the car does. The trucks are points on the
//! circuit (`ss_modes::convoy`). A wreck is the vehicle's crash machine leaving state `0x1d`; the rider state, the camera that holds the car and the respot are
//! `ss_modes::wreck`, and the car is put back behind the truck the pass rule expects next.
use ss_driving::car::Car;
use ss_driving::chassis_feed::Materials;
use ss_driving::crash_params::CrashText;
use ss_modes::run::{Frame, Survival};
use ss_modes::survival::place_of;
use ss_modes::barrels::{self, Barrel, Blast, Config as BarrelConfig, Thrower, ThrowIn};
use ss_modes::convoy::wrap;
use ss_modes::wreck::{self, ForcedConfig, ForcedIn, Wreck, WreckTimes};
use ss_modes::Setup;
use ss_physics::{filter, v3, BodyDesc, BodyId, Quat, Shape, Tf, World, FIXED_DT};
use ss_vehicle::crash_ctx::Lcg;
use std::sync::Arc;

/// Metres behind the truck that the respot puts the car (`0x43a6a0`, the constant `0xba7e94`).
pub const BEHIND_M: f32 = 80.0;

/// What the car did on one racing tick.
#[derive(Clone, Copy, Debug)]
pub struct Feed {
    pub circuit: f32,
    pub distance: f32,
    pub mph: f32,
    /// The crash machine of the car is out of normal driving (`veh+0x67c != 0x1d`).
    pub crash: bool,
    /// Height of the car (`input 0 + 8`).
    pub y: f32,
    pub dt: f32,
}

/// Half height and radius of a barrel body and its mass **[inf]**: the model of `truckbarrel_physics` is about a drum, its rigid body is in `backed.hk` (not read).
const BARREL_HALF_HEIGHT: f32 = 0.45;
const BARREL_RADIUS: f32 = 0.3;
const BARREL_MASS: f32 = 20.0;
/// A barrel is dropped from the world after this long, whatever its fuse **[inf]**.
const BARREL_MAX_AGE_S: f32 = 30.0;

struct Live {
    body: BodyId,
    barrel: Barrel,
    age: f32,
}

/// The barrels thrown by the convoy (docs/51 section 6.20): one `Thrower` per truck, the live barrels as debris bodies in the physics world.
pub struct Barrels {
    cfg: BarrelConfig,
    throwers: Vec<Thrower>,
    live: Vec<Live>,
    rng: Lcg,
    level_at_sudden_death: Option<i32>,
    /// Barrels thrown, touched by the car and exploded since the start, and the wrecks their explosions caused.
    pub thrown: u32,
    pub touched: u32,
    pub exploded: u32,
    pub wrecks: u32,
    /// Blasts of the last tick (position, red): for the effects layer.
    pub blasts: Vec<([f32; 3], bool)>,
}

impl Barrels {
    fn new(cfg: BarrelConfig, trucks: usize) -> Barrels {
        Barrels { throwers: (0..trucks).map(|_| Thrower::new(&cfg)).collect(), cfg, live: Vec::new(), rng: Lcg::AT_START, level_at_sudden_death: None, thrown: 0, touched: 0, exploded: 0, wrecks: 0, blasts: Vec::new() }
    }

    pub fn alive(&self) -> usize {
        self.live.len()
    }

    /// Pool of each live barrel and its pose, for the renderer: `true` for the red (instant kill) pool.
    pub fn poses(&self, world: &World) -> Vec<(bool, [f32; 16])> {
        self.live
            .iter()
            .map(|l| {
                let t = world.body(l.body).tf;
                (self.cfg.pools[l.barrel.pool].instant_kill, crate::session::model_matrix([t.pos.x, t.pos.y, t.pos.z], [t.rot.x, t.rot.y, t.rot.z, t.rot.w]))
            })
            .collect()
    }
}

/// One Survival drone (`cNemesisDemolitionAIComponent`): the truck it tracks (`this+0x9c`, -1 before the first choice) and the clock of its respot test (`this+0x6c`).
#[derive(Clone, Copy, Debug)]
struct Drone {
    truck: i32,
    clock: f32,
    pub respots: u32,
}

/// Distances of `0x4f2a70` (`0xd15fb4`, `0xd15fb0`, `0xbc4a50`, `0xd15fac`) and its speed factors (`0xd15fa0`, `0xd15fa4`, `0xd15fa8`).
const DRONE_NEAR_M: f32 = 50.0;
const DRONE_FAR_M: f32 = 80.0;
const DRONE_HUMAN_M: f32 = 90.0;
const DRONE_TRUCK_M: f32 = -50.0;
const DRONE_FACTORS: [f32; 3] = [1.1, 1.15, 0.85];

/// The mode of a drone (`0x4f2a70`): `d_track` and `d_next` are its distances ahead of the truck it tracks and of that truck's successor on the circuit, `d_human` ahead of the human.
/// 0 follows the human at 1.1 times his speed, 1 the tracked truck at 1.15, 2 the truck at 0.85.
pub fn drone_mode(d_prev: f32, d_human: f32, d_truck: f32) -> usize {
    let mut mode = 1;
    if DRONE_NEAR_M > d_prev {
        mode = 0;
    }
    if d_prev > DRONE_FAR_M {
        mode = 2;
    }
    if DRONE_HUMAN_M > d_human {
        mode = 0;
    }
    if d_truck > DRONE_TRUCK_M {
        mode = 2;
    }
    mode
}

pub fn drone_speed(mode: usize, human_mph: f32, truck_mph: f32) -> f32 {
    DRONE_FACTORS[mode] * if mode == 0 { human_mph } else { truck_mph }
}

pub struct Run {
    drones: Vec<Drone>,
    drones_placed: bool,
    pub run: Option<Survival>,
    /// The barrels, built with the run when the template has the `Sequential` mechanic and `barrels_enabled` is set.
    pub barrels: Option<Barrels>,
    /// Off keeps the trucks harmless (the state before docs/51 section 6.20), for the before/after measurements.
    pub barrels_enabled: bool,
    last: Option<Feed>,
    setup: Setup,
    template: Setup,
    /// The seven generated scores of the track overlay (`mode::options`); entry 0 is the human's slot.
    pub scores: [f32; 8],
    wreck: Wreck,
    crash: Option<Arc<ss_vehicle::crash_state::CrashConfig>>,
    /// The generator of the crash machine (`0xd48974`), present once the car runs it.
    pub rng: Option<Lcg>,
    /// Where the respot in progress puts the car: metres along the main route and the speed, fixed when it started.
    target: Option<(f32, f32)>,
    /// The rider is in PERFORM_RESPOT on this tick: the sim puts the car at [`Run::target`].
    pub respot_now: bool,
}

impl Run {
    /// `crash`: the text of `vehicles/crashstate/generic.params`; without it the car does not run the crash machine and no wreck is seen.
    pub fn new(setup: Setup, template: Setup, scores: [f32; 8], crash: Option<&str>) -> Run {
        let wreck = Wreck::new(WreckTimes::from_setup(&setup), ForcedConfig { wrong_way_s: 6.0, manual: false, wrong_way_disabled: false, debug_3a: false });
        let crash = crash.and_then(CrashText::parse).map(|t| Arc::new(t.config().0));
        Run { drones: Vec::new(), drones_placed: false, run: None, barrels: None, barrels_enabled: true, last: None, setup, template, scores, wreck, crash, rng: None, target: None, respot_now: false }
    }

    /// The human's rider has left the track (a wreck, then the respot): the edge posts `WRECKED` and clears the multiplier pips (`0x4c43f0`, messages `0x21` and `0x79`).
    pub fn human_down(&self) -> bool {
        self.wreck.rider.state != wreck::rider::ON_TRACK
    }

    /// Starts the crash machine of `car` once (idempotent); false when the run has no crash file.
    pub fn attach(&mut self, car: &mut Car, world: &mut World, materials: &Materials) -> bool {
        let Some(cfg) = self.crash.clone() else { return false };
        if self.rng.is_none() {
            car.enable_crash(cfg);
            car.enable_contacts(world, materials);
            self.rng = Some(Lcg::AT_START);
        }
        true
    }

    /// The respot in progress: metres along the main route (where the car stands after it) and the speed in metres per second.
    pub fn target(&self) -> Option<(f32, f32)> {
        self.target
    }

    /// The truck the pass rule expects next is the one the respot goes behind (`0x43a6a0`, single player: `(passes + 1) mod trucks`).
    fn respot_target(&self) -> Option<(f32, f32)> {
        let run = self.run.as_ref()?;
        let n = run.convoy.trucks.len() as i32;
        let next = run.convoy.trucks.get((run.convoy.last + 1).rem_euclid(n.max(1)) as usize)?;
        Some(((next.s - BEHIND_M).rem_euclid(run.convoy.circuit), self.wreck.times.rolling_speed()))
    }

    /// One racing tick; `circuit` and `distance` place the convoy on the first call.
    pub fn update(&mut self, f: &Feed) {
        self.respot_now = false;
        if self.run.is_none() {
            let starts: Vec<f32> = (0..8).filter_map(|k| self.setup.num("Nemesis/Demolition", &format!("{k} Initial distance from racing line"))).collect();
            self.run = Survival::new(&self.setup, &self.template, f.circuit, f.distance, &starts);
            self.barrels = BarrelConfig::from_template(&self.template).zip(self.run.as_ref()).filter(|_| self.barrels_enabled).map(|(c, r)| Barrels::new(c, r.convoy.trucks.len()));
        }
        self.last = Some(*f);
        if self.run.is_none() || self.over() {
            return;
        }
        let (rank, out_of_lives) = (self.place() as u32, self.run.as_ref().is_some_and(|r| r.lives.out_of_lives));
        let out = self.wreck.update(&wreck::Frame { dt: f.dt, crash: f.crash, racing: true, rank, forced: ForcedIn { y: f.y, ..ForcedIn::default() }, lives_gate: true, lives_out: out_of_lives });
        if out.started {
            self.target = self.respot_target();
        }
        self.respot_now = out.perform;
        let run = self.run.as_mut().expect("built above");
        run.update(&Frame { dt: f.dt, distance: f.distance, speed_mph: f.mph, state: out.state, respot_busy: self.wreck.wrong_way, racing: true });
    }

    /// One racing tick of the barrels, after [`Run::update`]: the trucks throw (`ss_modes::barrels::Thrower`), the live barrels fall in the world, a touch of the car cuts their fuse
    /// and an explosion wrecks or shoves the car (`Blast`). `track` places the trucks; the car is wrecked through the explosion input of the crash machine (`veh+0x1878`, `0x187c`).
    pub fn tick_barrels(&mut self, world: &mut World, car: &mut Car, track: &crate::race::Track) {
        let (Some(run), Some(b), Some(feed)) = (self.run.as_ref(), self.barrels.as_mut(), self.last) else { return };
        let (level, sd) = (run.level(), run.lives.sudden_death);
        let over = run.over();
        let human_down = self.wreck.rider.state != wreck::rider::ON_TRACK;
        let o = car.origin(world);
        let car_pos = [o.x, o.y, o.z];
        b.blasts.clear();
        if sd && b.level_at_sudden_death.is_none() {
            b.level_at_sudden_death = Some(level);
        }
        let gained = sd && b.level_at_sudden_death.is_some_and(|l| level > l);
        if !over {
            for (j, truck) in run.convoy.trucks.iter().enumerate() {
                let Some((pos, fwd)) = track.at(truck.s) else { continue };
                let gap = wrap(feed.circuit, truck.s - feed.distance);
                let d = (0..3).map(|a| (pos[a] - car_pos[a]).powi(2)).sum::<f32>().sqrt();
                let input = ThrowIn { dt: FIXED_DT, level, sudden_death: sd, gained_since_sudden_death: gained, gap_m: Some(gap), human_down, truck_pos: pos, distance: d };
                let Some(rel) = b.throwers[j].step(&b.cfg, &input) else { continue };
                let spec = &b.cfg.pools[rel.pool];
                let m = crate::trucks::pose(pos, fwd);
                let drop = b.cfg.drop;
                let at: [f32; 3] = std::array::from_fn(|a| pos[a] + m[a] * drop[0] + m[4 + a] * drop[1] + m[8 + a] * drop[2]);
                let to_truck = {
                    let v: [f32; 3] = std::array::from_fn(|a| pos[a] - car_pos[a]);
                    let n = v.iter().map(|x| x * x).sum::<f32>().sqrt().max(1e-6);
                    v.map(|x| x / n)
                };
                let rng = &mut b.rng;
                let l = barrels::launch(spec, rel, fwd, to_truck, d, &mut |x| rng.next(x));
                let desc = BodyDesc::dynamic(Shape::Cylinder { half_height: BARREL_HALF_HEIGHT, radius: BARREL_RADIUS }, Tf { pos: v3(at[0], at[1], at[2]), rot: Quat::IDENTITY }, BARREL_MASS).layer(filter::info(filter::LAYER_DEBRIS, 0));
                let body = world.add_body(desc);
                world.set_velocity(body, v3(l.velocity[0], l.velocity[1], l.velocity[2]), v3(l.spin[0], l.spin[1], l.spin[2]));
                b.live.push(Live { body, barrel: Barrel::new(rel.pool, l.fuse), age: 0.0 });
                b.thrown += 1;
            }
        }
        let rot = world.body(car.body).tf.rot;
        let h = car.spec.half;
        let centre = o + rot.rotate(v3(0.0, ss_driving::car::CHASSIS_CLEARANCE + h.y, 0.0));
        let normal = car.sim.f.state == ss_vehicle::crash_state::NORMAL && !human_down;
        let mut keep = Vec::with_capacity(b.live.len());
        for mut l in std::mem::take(&mut b.live) {
            l.age += FIXED_DT;
            let t = world.body(l.body).tf;
            let local = rot.conj().rotate(t.pos - centre);
            let spec = &b.cfg.pools[l.barrel.pool];
            if !l.barrel.touched && local.x.abs() <= h.x + BARREL_RADIUS && local.y.abs() <= h.y + BARREL_HALF_HEIGHT && local.z.abs() <= h.z + BARREL_RADIUS {
                l.barrel.touch(spec);
                b.touched += 1;
            }
            if l.barrel.step(FIXED_DT) {
                let blast = Blast::of(spec);
                let at = [t.pos.x, t.pos.y, t.pos.z];
                let d = (t.pos - centre).len();
                b.exploded += 1;
                b.blasts.push((at, spec.instant_kill));
                if normal && blast.crashes(d) {
                    car.sim.f.mode.b1878 = true;
                    car.sim.f.mode.v187c = at;
                    b.wrecks += 1;
                } else if normal && blast.push(d) > 0.0 {
                    let away = centre - t.pos;
                    let flat = v3(away.x, 0.0, away.z);
                    let n = flat.len().max(1e-3);
                    car.sim.area.direction = [flat.x / n, 0.3, flat.z / n, 0.0];
                    car.sim.area.strength = blast.push(d);
                    car.sim.area.impulse_time = 0.2;
                }
                world.remove_body(l.body);
            } else if l.age > BARREL_MAX_AGE_S || t.pos.y < o.y - 200.0 {
                world.remove_body(l.body);
            } else {
                keep.push(l);
            }
        }
        b.live = keep;
    }

    /// Respots of the drones since the start.
    pub fn drone_respots(&self) -> u32 {
        self.drones.iter().map(|d| d.respots).sum()
    }

    /// One racing tick of the seven drones (docs/51 section 6.21): the first call stands them `Initial distance from racing line` of `Selection8..14` ahead of the human, then each
    /// follows the lane at the speed `0x4f2a70` chooses and is put back near its truck by `0x4f3a80` when it is more than 100 m behind the human or 500 m ahead.
    pub fn tick_drones(&mut self, ai: &mut crate::ai::Ai, world: &mut World, track: &crate::race::Track, human: f32, mph: f32) {
        let Some(run) = self.run.as_ref() else { return };
        let n = run.convoy.trucks.len() as i32;
        if n == 0 || ai.cars.is_empty() {
            return;
        }
        let len = track.circuit;
        let truck_s = |k: i32| run.convoy.trucks[k.rem_euclid(n) as usize].s;
        let put = |c: &mut crate::ai::AiCar, s: f32, speed: f32, world: &mut World| {
            let Some((p, d)) = track.at(s) else { return };
            let fwd = v3(d[0], d[1], d[2]);
            let q = ss_driving::car::frame_from_forward_up(fwd, v3(0.0, 1.0, 0.0));
            c.car.respawn(world, v3(p[0], p[1] + crate::race::RESPAWN_HEIGHT, p[2]), q);
            world.set_velocity(c.car.body, fwd * speed, ss_physics::V3::ZERO);
            c.race.reseed(track, s);
        };
        if !self.drones_placed {
            self.drones_placed = true;
            self.drones = vec![Drone { truck: -1, clock: 2.0, respots: 0 }; ai.cars.len()];
            for (i, c) in ai.cars.iter_mut().enumerate() {
                let start = self.setup.num("Nemesis/Demolition", &format!("{} Initial distance from racing line", 8 + i)).unwrap_or(300.0);
                put(c, human + start, 0.0, world);
                let o = c.car.origin(world);
                c.pilot.restart_at(&ai.shared, [o.x, o.y, o.z]);
            }
        }
        let ahead_of_human = |k: i32| wrap(len, truck_s(k) - human);
        let nearest = (0..n).filter(|&k| ahead_of_human(k) > 0.0).min_by(|&a, &b| ahead_of_human(a).total_cmp(&ahead_of_human(b)));
        for (i, c) in ai.cars.iter_mut().enumerate() {
            let own = c.race.distance(track);
            let d = &mut self.drones[i];
            if let Some(nearest) = nearest {
                if d.truck < 0 || (d.truck - nearest).rem_euclid(n) > 2 {
                    d.truck = (nearest + 1 + (i as i32 % 2)).rem_euclid(n);
                }
            }
            if d.truck < 0 {
                continue;
            }
            let (b, a) = (d.truck, (d.truck - 1).rem_euclid(n));
            let (d_prev, d_human, d_truck) = (wrap(len, own - truck_s(a)), wrap(len, own - human), wrap(len, own - truck_s(b)));
            let mode = drone_mode(d_prev, d_human, d_truck);
            let truck_mph = run.convoy.trucks[b as usize].v / ss_modes::convoy::MPH;
            c.pilot.speed_override = Some(drone_speed(mode, mph, truck_mph));
            d.clock -= FIXED_DT;
            if d.clock <= 0.0 {
                d.clock = 2.0;
                if -d_human > 100.0 || d_human > 500.0 {
                    d.respots += 1;
                    put(c, truck_s(b) - 100.0 - 12.0 * i as f32, truck_mph * ss_modes::convoy::MPH, world);
                    let o = c.car.origin(world);
                    c.pilot.restart_at(&ai.shared, [o.x, o.y, o.z]);
                }
            }
        }
    }

    pub fn state(&self) -> u32 {
        self.wreck.rider.state
    }

    /// The camera mode id the respot reads (`ss_modes::wreck::camera`).
    pub fn camera_mode(&self) -> u32 {
        self.wreck.camera.mode
    }

    /// 0-based place of the human among the generated scores right now.
    pub fn place(&self) -> usize {
        self.run.as_ref().map_or(7, |r| place_of(r.score, &self.scores))
    }

    pub fn over(&self) -> bool {
        self.run.as_ref().is_some_and(Survival::over)
    }
}
