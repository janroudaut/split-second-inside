//! The fixed-step part of the slice: collision world of a level, a car on a start slot, per-tick controls.
use crate::ai::{Ai, AiOptions};
use crate::archives::{entry, Archives};
use crate::race::{Hud, Race, Track, DEFAULT_LAPS};
use crate::rewind::CarRewind;
use ss_driving::car::{frame_from_forward_up, Car, CarSpec, Controls, Report};
use ss_driving::level::{build, Level, LevelFiles};
use ss_driving::params_text::TextParams;
use ss_level::entities::Entities;
use ss_level::names::LevelFile;
use ss_physics::{v3, FIXED_DT, V3};

#[derive(Clone, Debug)]
pub struct Options {
    pub level: String,
    pub subtrack: char,
    /// `LightRigName` of the season event (docs/40 section 3.1); `None` is the quick-play default.
    pub light_rig: Option<String>,
    pub car: String,
    /// 1-based grid slot.
    pub slot: usize,
    /// Half-extent of the collision box kept around the slot, in metres; `None` keeps the whole level.
    pub crop: Option<f32>,
    /// Countdown, laps and the lap line (docs/41); off keeps the free-drive slice with the controls live from tick 0.
    pub race: bool,
    pub laps: u32,
    /// AI opponents on the other grid slots (docs/44); implies `race`. `None` keeps the player-only slice bit for bit.
    pub ai: Option<AiOptions>,
    /// Plays the level's start cinematic (`startline_p`, docs/27 section 9) before the countdown; needs `race`. Off keeps the replay
    /// timeline of the slice bit for bit.
    pub intro: bool,
    /// The original's rolling start (docs/38, docs/41 section 10): a 5.0 s scripted sequence instead of the locked 3-2-1 countdown, the
    /// cars launching 2.5 s before its end; needs `race`. Off keeps the countdown and every replay bit for bit.
    pub flying_start: bool,
    /// Camera of the player's car at the start (`--camera chase|bumper|bonnet`); the button cycles chase and bumper.
    pub camera: ss_camera::camera_set::PlayerCameraKind,
    /// Season `GameMode` name (docs/51): `Elimination` with `ai` runs the time-based elimination of its setup file and replaces the lap finish. Other names, and `None`,
    /// change nothing.
    pub game_mode: Option<String>,
    /// The seven generated times of a Time Trial (`ss_modes::timetrial::ai_times`, entry 0 unused); they place the lap in [`Sim::outcome`].
    pub time_trial: Option<[f32; 8]>,
    /// The seven generated scores of a Survival event (`ss_modes::survival::PlaceTables::generate`, entry 0 unused): with `game_mode` `Nemesis` they start the
    /// convoy run of `crate::survival` and place the human's score in [`Sim::outcome`].
    pub survival: Option<[f32; 8]>,
    /// The seven generated results of an Air Strike (scores) or Air Revenge (times) event, entry 0 unused: with `game_mode` `HelicopterSurvival` or `HelicopterRevenge`
    /// they start the helicopter run of `crate::heli` and place the human in [`Sim::outcome`].
    pub heli: Option<[f32; 8]>,
    /// The vehicle's crash machine runs for the human of a plain race, an Elimination or a Time Trial, and a wreck is respotted by the link search (docs/51 section 6.18).
    /// Off keeps every replay bit for bit; a Survival or helicopter event has its own wreck handling.
    pub wrecks: bool,
    /// With `wrecks`, the AI cars run the crash machine and the respot too (they all have the chassis contact callback either way). Off until the AI pace in bends is restored (docs/44 section 5f).
    pub ai_wrecks: bool,
    /// Board value stored for the season event before the race (`Career::stored_best`): arms the HUD's `TEXT_NEW_PERSONAL_BEST` message of the points modes.
    pub personal_best: Option<u64>,
}

impl Default for Options {
    fn default() -> Self {
        Options { level: "downtown".into(), subtrack: 'a', light_rig: None, car: "musclecar_12".into(), slot: 1, crop: None, race: false, laps: DEFAULT_LAPS, ai: None, intro: false, flying_start: false, camera: ss_camera::camera_set::PlayerCameraKind::Chase, game_mode: None, time_trial: None, survival: None, heli: None, wrecks: false, ai_wrecks: false, personal_best: None }
    }
}

/// State of the car after one tick, for the replay file.
#[derive(Clone, Debug)]
pub struct Tick {
    pub origin: V3,
    pub rot: [f32; 4],
    pub report: Report,
    /// The car was moved by a respawn or a replay: no interpolation towards this state.
    pub teleported: bool,
    pub replaying: bool,
}

/// Buttons of the driver as levels; the sim acts on the rising edge.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Buttons {
    pub rewind: bool,
    pub respawn: bool,
}

pub struct Sim {
    pub level: Level,
    pub car: Car,
    pub ticks: u64,
    pub start: (V3, ss_physics::Quat),
    pub track: Option<Track>,
    pub race: Option<Race>,
    pub ai: Option<Ai>,
    /// The elimination rules of the game mode (`Options::game_mode`), fed with the distances of the eight racers while the race runs.
    pub elimination: Option<ss_modes::Session>,
    pub time_trial: Option<[f32; 8]>,
    /// The Survival rules (docs/51 section 9), fed with the distance and speed of the human while the race runs.
    pub survival: Option<crate::survival::Run>,
    /// The Air Strike or Air Revenge run (docs/51 section 6.16), fed with the position and speed of the human while the race runs.
    pub heli: Option<crate::heli::Run>,
    /// The crash machine and the respot of the human outside Survival (`Options::wrecks`).
    pub wrecks: Option<crate::wrecks::Wrecks>,
    /// The human was eliminated: the car brakes where it stands.
    halted: bool,
    /// `Menu/Elimination/*` events owed to the human since the last [`Sim::take_sounds`].
    sounds: Vec<&'static str>,
    /// Tick at which the player's race ended.
    pub finished_at: Option<u64>,
    pub rewind: CarRewind,
    /// Animated systems standing before their powerplay starts ([`Sim::attach_rest`]).
    pub rest: Option<ss_powerplay::rest::Rest>,
    buttons: Buttons,
    last_report: Report,
    /// The controls the car was driven with on the last tick: the keyboard's, or the pilot's, the launch's or none.
    pub last_drive: Controls,
}

impl Sim {
    pub fn new(a: &Archives, o: &Options) -> Result<Sim, String> {
        Self::build(a, o, None)
    }

    /// As [`Sim::new`] with the powerplay systems standing in the world first (see [`Sim::attach_rest`]), so that the AI lane is checked against them.
    pub fn new_with_rest(a: &Archives, o: &Options, pps: &[&dyn ss_assets::ark::ArkSource], only: Option<&str>) -> Result<Sim, String> {
        Self::build(a, o, Some((pps, only)))
    }

    fn build(a: &Archives, o: &Options, rest: Option<(&[&dyn ss_assets::ark::ArkSource], Option<&str>)>) -> Result<Sim, String> {
        let cfg = entry(a.resident, &format!("vehicles/handling/configs/{}.params", o.car)).ok_or_else(|| format!("no car {}", o.car))?;
        let rdata = entry(a.resident, &format!("vehicles/handling/configs/{}.rdata", o.car));
        let params = TextParams::parse(&String::from_utf8_lossy(&cfg)).ok_or("car params")?;
        let spec = CarSpec::from_params(&params, rdata.as_deref());
        let lv = &o.level;
        let ents = entry(a.main, &LevelFile::Entities(o.subtrack).path(lv)).ok_or("no entities file")?;
        let ents = Entities::parse(&ents).map_err(|e| format!("entities: {e:?}"))?;
        let grid = ents.start_grid();
        let slot = grid.get(o.slot.saturating_sub(1)).ok_or("slot out of range")?;
        let p = slot.position;
        let world = entry(a.main, &LevelFile::Collision.path(lv));
        let track = entry(a.main, &LevelFile::TrackCollision(o.subtrack).path(lv));
        let props = entry(a.main, &LevelFile::RigidBodies(o.subtrack).path(lv));
        let files = LevelFiles { world: world.as_deref(), track: track.iter().map(Vec::as_slice).collect(), props: props.iter().map(Vec::as_slice).collect() };
        let crop = o.crop.map(|r| ([p[0] - r, p[1] - r, p[2] - r], [p[0] + r, p[1] + r, p[2] + r]));
        let mut level = build(&files, crop).map_err(|e| format!("collision: {e:?}"))?;
        let rest = rest.map(|(pps, only)| bind_rest(&mut level.world, a, o, pps, only)).transpose()?;
        let r = slot.rotation;
        let q = frame_from_forward_up(v3(r[0][0], r[0][1], r[0][2]), v3(r[1][0], r[1][1], r[1][2]));
        let ahead = std::env::var("SS_SPAWN_AHEAD").ok().and_then(|v| v.parse::<f32>().ok()).unwrap_or(0.0);
        let origin = v3(p[0] + r[0][0] * ahead, p[1] + r[0][1] * ahead, p[2] + r[0][2] * ahead);
        let mut car = Car::spawn(&mut level.world, spec, origin, q);
        let elimination = match (&o.game_mode, &o.ai) {
            (Some(m), Some(ao)) => entry(a.resident, &ss_modes::setup::file_of(m)).and_then(|b| ss_modes::Session::new(&ss_modes::Setup::parse(&String::from_utf8_lossy(&b)), ao.count + 1)),
            _ => None,
        };
        let survival = match (&o.game_mode, o.survival) {
            (Some(m), Some(scores)) => {
                let read = |p: &str| entry(a.resident, p).map(|b| ss_modes::Setup::parse(&String::from_utf8_lossy(&b)));
                let crash = entry(a.resident, "vehicles/crashstate/generic.params").map(|b| String::from_utf8_lossy(&b).into_owned());
                read(&ss_modes::setup::file_of(m)).zip(read("gamelogic/nemesis/trucktemplate.params")).map(|(s, t)| crate::survival::Run::new(s, t, scores, crash.as_deref()))
            }
            _ => None,
        };
        let heli = match (&o.game_mode, o.heli) {
            (Some(m), Some(scores)) => {
                let read = |p: &str| entry(a.resident, p).map(|b| ss_modes::Setup::parse(&String::from_utf8_lossy(&b)));
                let mode = match ss_modes::Kind::of_season_mode(m) {
                    Some(ss_modes::Kind::AirStrike) => Some(ss_modes::heli::Mode::Strike),
                    Some(ss_modes::Kind::AirRevenge) => Some(ss_modes::heli::Mode::Revenge),
                    _ => None,
                };
                mode.zip(read(&ss_modes::setup::file_of(m))).and_then(|(mode, s)| {
                    let template = read(&format!("gamelogic/nemesis/{}", s.get("Nemesis", "Selection0")?.to_ascii_lowercase()))?;
                    Some(crate::heli::Run::new(mode, &s, &template, scores))
                })
            }
            _ => None,
        };
        let laps = if elimination.is_some() || survival.is_some() || heli.is_some() { u32::MAX } else { o.laps };
        let (track, race) = if o.race || o.ai.is_some() { (Some(Track::load(a, lv, o.subtrack)?), Some(if o.flying_start { Race::flying(laps) } else { Race::new(laps) })) } else { (None, None) };
        let ai = match (&o.ai, &track) {
            (Some(ao), Some(t)) => Some(Ai::new(a, ao, lv, o.subtrack, laps, o.slot, &o.car, &car.spec, t, &mut level.world)?),
            _ => None,
        };
        let wrecks = if o.wrecks && race.is_some() && survival.is_none() && heli.is_none() {
            let times = entry(a.resident, &ss_modes::setup::file_of(o.game_mode.as_deref().unwrap_or("quickrace"))).map(|b| ss_modes::wreck::WreckTimes::from_setup(&ss_modes::Setup::parse(&String::from_utf8_lossy(&b))));
            let crash = entry(a.resident, "vehicles/crashstate/generic.params").map(|b| String::from_utf8_lossy(&b).into_owned());
            let lane = match &ai {
                Some(ai) => Some(ai.shared.lane.clone()),
                None => Ai::load_lane(a, lv, o.subtrack).ok(),
            };
            let statics = entry(a.resident, "gamelogic/racesetupstatic.params").map(|b| ss_modes::Setup::parse(&String::from_utf8_lossy(&b)));
            let gate = statics.as_ref().map(ss_modes::wreck::AiGateConfig::from_static);
            let wrong_way = statics.as_ref().map(ss_modes::wrongway::Config::from_static).unwrap_or_default();
            times.zip(gate).zip(crash).zip(lane).and_then(|(((t, g), c), l)| crate::wrecks::Wrecks::new(t, g, &c, l)).map(|mut w| {
                w.ai_wrecks = o.ai_wrecks;
                w.set_wrong_way(wrong_way);
                w
            })
        } else {
            None
        };
        if race.is_none() {
            car.enable_contacts(&mut level.world, &level.materials);
        }
        Ok(Sim { level, car, ticks: 0, start: (origin, q), track, race, ai, elimination, time_trial: o.time_trial, survival, heli, wrecks, halted: false, sounds: Vec::new(), finished_at: None, rewind: CarRewind::default(), rest, buttons: Buttons::default(), last_report: Report::default(), last_drive: Controls::default() })
    }

    /// Puts the animated systems of the powerplays in the world at the first pose of their clips, with their bodies (docs/46 section 6): those whose name contains
    /// `only` as they are authored (`Some("")` every one), or, with `None`, every one reduced to the bodies that carry the open racing line where the level has no ground (docs/46 section 6.2).
    /// Off by default: without it the world is the level's alone.
    pub fn attach_rest(&mut self, a: &Archives, pps: &[&dyn ss_assets::ark::ArkSource], o: &Options, only: Option<&str>) -> Result<(), String> {
        self.rest = Some(bind_rest(&mut self.level.world, a, o, pps, only)?);
        Ok(())
    }

    pub fn tick(&mut self, c: &Controls) -> Tick {
        self.tick_with(c, Buttons::default())
    }

    /// One fixed step: the race and the replay gate the controls, the rewind button and the respawn button act on their rising edge, then
    /// restore, physics, record (docs/26), then the race sees the new position.
    pub fn tick_with(&mut self, c: &Controls, b: Buttons) -> Tick {
        let pressed = Buttons { rewind: b.rewind && !self.buttons.rewind, respawn: b.respawn && !self.buttons.respawn };
        self.buttons = b;
        let mut teleported = false;
        let busy = self.rewind.replaying() || self.race.as_ref().is_some_and(Race::locked);
        if pressed.respawn && !busy {
            teleported = self.respawn();
        }
        if pressed.rewind && !busy {
            self.rewind.request();
        }
        let hand_back = self.rewind.hand_back_left > 0.0;
        if hand_back {
            self.rewind.hand_back_left -= FIXED_DT;
        }
        let wrecked = self.wrecks.as_ref().is_some_and(|w| w.wreck.rider.state != ss_modes::wreck::rider::ON_TRACK || crate::wrecks::Wrecks::crashing(&self.car));
        if let (Some(ai), false, false) = (&mut self.ai, busy, wrecked) {
            if let Some((o, q)) = ai.player_unstick(&self.level.world, &self.car) {
                self.car.respawn(&mut self.level.world, o, q);
                self.rewind.manager.restart();
                teleported = true;
            }
        }
        let player = match (&self.race, &self.track) {
            (Some(r), Some(t)) => (self.finished_at, r.distance(t)),
            _ => (None, 0.0),
        };
        let launching = self.race.as_ref().is_some_and(Race::launching);
        let drive = match &mut self.ai {
            _ if launching => Controls { throttle: 1.0, ..Controls::default() },
            _ if self.halted => Controls { brake: 1.0, handbrake: true, ..Controls::default() },
            _ if busy || hand_back => Controls::default(),
            Some(ai) if ai.player.is_some() => ai.player_controls(&self.level.world, &self.car, self.ticks, player.1).unwrap_or(*c),
            _ => *c,
        };
        self.last_drive = drive;
        let started = launching || self.race.as_ref().is_some_and(|r| r.phase != crate::race::Phase::Countdown);
        let tick = self.ticks;
        if let Some(sv) = &mut self.survival {
            sv.attach(&mut self.car, &mut self.level.world, &self.level.materials);
        }
        if let Some(wr) = &mut self.wrecks {
            wr.attach(&mut self.car, &mut self.level.world, self.ai.as_mut(), &self.level.materials);
        }
        let step = self.rewind.substep(&mut self.level.world, &mut self.car, |w, car| {
            w.step();
            let r = match (self.survival.as_mut().and_then(|s| s.rng.as_mut()), self.wrecks.as_mut()) {
                (Some(rng), _) => car.update_with_crash(w, &drive, &self.level.materials, FIXED_DT, rng),
                (None, Some(wr)) => car.update_with_crash(w, &drive, &self.level.materials, FIXED_DT, &mut wr.rng),
                (None, None) => car.update(w, &drive, &self.level.materials, FIXED_DT),
            };
            self.last_report = r;
            if let (Some(ai), Some(track)) = (&mut self.ai, &self.track) {
                ai.update(w, &self.level.materials, track, started, tick, player, car, self.wrecks.as_mut().map(|wr| &mut wr.rng));
            }
        });
        self.ticks += 1;
        teleported |= step.started;
        if let (Some(wr), Some(race)) = (&mut self.wrecks, &self.race) {
            if race.phase == crate::race::Phase::Racing && !step.replaying {
                let progress = self.track.as_ref().map(|t| (race.distance(t), t.circuit));
                if teleported {
                    wr.teleported();
                }
                wr.track_wrong_way(&self.car, &self.level.world, progress, FIXED_DT);
                let others: Vec<[f32; 3]> = self.ai.as_ref().map_or_else(Vec::new, |ai| ai.cars.iter().map(|c| {
                    let o = c.car.origin(&self.level.world);
                    [o.x, o.y, o.z]
                }).collect());
                if wr.update(&mut self.car, &mut self.level.world, &others, FIXED_DT) {
                    self.rewind.manager.restart();
                    teleported = true;
                    if let Some(ai) = &mut self.ai {
                        let o = self.car.origin(&self.level.world);
                        if let Some(p) = ai.player.as_mut() {
                            p.restart_at(&ai.shared, [o.x, o.y, o.z]);
                        }
                    }
                }
                if let Some(ai) = &mut self.ai {
                    wr.update_ai(ai, &mut self.level.world, &self.car, FIXED_DT);
                }
            }
        }
        let origin = self.car.origin(&self.level.world);
        if let (Some(race), Some(track)) = (&mut self.race, &self.track) {
            if teleported || step.ended {
                race.teleported();
            }
            if !step.replaying {
                race.update(track, [origin.x, origin.y, origin.z]);
            }
            if race.phase == crate::race::Phase::Finished && self.finished_at.is_none() {
                self.finished_at = Some(self.ticks);
            }
        }
        if let (Some(mode), Some(race), Some(track), Some(ai)) = (&mut self.elimination, &self.race, &self.track, &self.ai) {
            if race.phase == crate::race::Phase::Racing && !step.replaying {
                let distance: Vec<f32> = std::iter::once(race.distance(track)).chain(ai.cars.iter().map(|c| c.race.distance(track))).collect();
                let out = mode.out.len();
                mode.update(FIXED_DT, &distance);
                self.sounds.extend(mode.cue(0).map(ss_modes::sound::Cue::event));
                for &racer in &mode.out[out..] {
                    match racer {
                        0 => self.halted = true,
                        k => self.ai.as_mut().expect("elimination needs ai").cars[k - 1].halted = true,
                    }
                }
            }
        }
        let mut respot = false;
        let mut spot = None;
        if let (Some(sv), Some(race), Some(track)) = (&mut self.survival, &self.race, &self.track) {
            if race.phase == crate::race::Phase::Racing && !step.replaying {
                let crash = self.car.sim.f.state != ss_vehicle::sim::NORMAL_STATE;
                sv.update(&crate::survival::Feed { circuit: track.circuit, distance: race.distance(track), mph: self.last_report.speed_mph, crash, y: origin.y, dt: FIXED_DT });
                sv.tick_barrels(&mut self.level.world, &mut self.car, track);
                if let Some(ai) = &mut self.ai {
                    sv.tick_drones(ai, &mut self.level.world, track, race.distance(track), self.last_report.speed_mph);
                }
                respot = sv.respot_now;
                spot = sv.target();
                self.halted |= sv.over();
            }
        }
        if let (Some(h), Some(race), Some(track)) = (&mut self.heli, &self.race, &self.track) {
            if race.phase == crate::race::Phase::Racing && !step.replaying {
                let v = self.level.world.body(self.car.body).lin_vel;
                h.update(&crate::heli::Input { track, distance: race.distance(track), pos: [origin.x, origin.y, origin.z], vel: [v.x, v.y, v.z], mph: self.last_report.speed_mph, dt: FIXED_DT });
                respot |= h.respot_now;
                self.halted |= h.over();
            }
        }
        if respot {
            teleported |= match spot {
                Some((s, speed)) => self.respot_on_route(s, speed),
                None => self.respawn(),
            };
        }
        let q = self.level.world.body(self.car.body).tf.rot;
        Tick { origin, rot: [q.x, q.y, q.z, q.w], report: self.last_report.clone(), teleported, replaying: step.replaying }
    }

    /// The respot of the game logic (docs/51 section 6.17): the car stands `s` metres along the main route, facing the direction of travel and already moving at `speed` m/s
    /// (`0x8bfb80`: the velocity is the facing times the speed). The rewind history is cleared.
    pub fn respot_on_route(&mut self, s: f32, speed: f32) -> bool {
        let Some((p, d)) = self.track.as_ref().and_then(|t| t.at(s)) else { return false };
        let forward = v3(d[0], d[1], d[2]);
        let q = frame_from_forward_up(forward, v3(0.0, 1.0, 0.0));
        self.car.respawn(&mut self.level.world, v3(p[0], p[1] + crate::race::RESPAWN_HEIGHT, p[2]), q);
        self.level.world.set_velocity(self.car.body, forward * speed, V3::ZERO);
        self.rewind.manager.restart();
        if let (Some(race), Some(track)) = (&mut self.race, &self.track) {
            race.reseed(track, s);
        }
        true
    }

    /// Back to the last checkpoint of the lap: the car stands there, stopped, facing the direction of travel (`Car::respawn`). The rewind
    /// history is cleared: a replay never crosses the jump.
    pub fn respawn(&mut self) -> bool {
        let (Some(race), Some(track)) = (&self.race, &self.track) else { return false };
        let Some((p, t)) = race.respawn_point(track) else { return false };
        let forward = v3(t[0], t[1], t[2]);
        let q = frame_from_forward_up(forward, v3(0.0, 1.0, 0.0));
        self.car.respawn(&mut self.level.world, v3(p[0], p[1], p[2]), q);
        self.rewind.manager.restart();
        true
    }

    /// Poses of the Survival drones (AI cars) for the renderer; empty outside a Survival event.
    pub fn drone_poses(&self) -> Vec<crate::trucks::DronePose> {
        let (Some(_), Some(ai)) = (&self.survival, &self.ai) else { return Vec::new() };
        ai.cars
            .iter()
            .map(|c| {
                let t = self.level.world.body(c.car.body).tf;
                let s = &c.car.spec.settings.suspension;
                let wheels = std::array::from_fn(|k| {
                    let l = c.car.sim.susp.local[k];
                    let radius = if k < 2 { s.front_axle_wheel_radius } else { s.rear_axle_wheel_radius };
                    crate::visual::WheelPose { centre: [l[0], l[1] - c.car.sim.susp.length[k], l[2]], steer: 0.0, spin: c.car.sim.wheels[k].angle / radius }
                });
                crate::trucks::DronePose { model: crate::session::model_matrix([t.pos.x, t.pos.y, t.pos.z], [t.rot.x, t.rot.y, t.rot.z, t.rot.w]), wheels }
            })
            .collect()
    }

    /// Poses of the barrels in flight and whether each is red, for the renderer.
    pub fn barrel_poses(&self) -> Vec<(bool, [f32; 16])> {
        self.survival.as_ref().and_then(|s| s.barrels.as_ref()).map_or_else(Vec::new, |b| b.poses(&self.level.world))
    }

    /// Poses of the convoy's trucks on the main route of the circuit (`crate::trucks::pose`), or the helicopter's pose in an Air Strike or Air Revenge run; empty outside both.
    pub fn truck_poses(&self) -> Vec<[f32; 16]> {
        if let (Some(h), Some(track)) = (&self.heli, &self.track) {
            return h.pose(track).into_iter().collect();
        }
        let (Some(run), Some(track)) = (self.survival.as_ref().and_then(|s| s.run.as_ref()), &self.track) else { return Vec::new() };
        run.convoy.trucks.iter().filter_map(|t| track.at(t.s)).map(|(p, f)| crate::trucks::pose(p, f)).collect()
    }

    /// The sounds the game owes the human since the last call (event names of the front-end bank).
    pub fn take_sounds(&mut self) -> Vec<&'static str> {
        std::mem::take(&mut self.sounds)
    }

    /// Result of the race once the player has finished (`None` before, or without a race). `order` lists the racers by finish: the player's rank is
    /// fixed at the finish tick, the AI cars behind it follow in the standings at the time of the call. The scoring modes and the episode counters
    /// other than the time have no source in the sandbox: no score, zero counters.
    pub fn outcome(&self) -> Option<ss_career::Outcome> {
        if let Some(mode) = &self.elimination {
            return mode.finished(0).then(|| mode.outcome());
        }
        if let Some(sv) = &self.survival {
            return sv.run.as_ref().filter(|r| r.over()).map(|r| r.outcome(&sv.scores));
        }
        if let Some(h) = &self.heli {
            return h.outcome();
        }
        let (race, track) = (self.race.as_ref()?, self.track.as_ref()?);
        self.finished_at?;
        let time = race.hud(0, 1).race_time;
        let order = match (&self.ai, &self.time_trial) {
            (_, Some(t)) => ss_modes::timetrial::order(time, t),
            (Some(ai), _) => ai.standings(track, (self.finished_at, race.distance(track))).iter().map(|s| s.racer).collect(),
            _ => vec![0],
        };
        Some(ss_career::Outcome { order, time, score: -1, stats: [0; 7], scores: Vec::new() })
    }

    /// `(warning, vehicle in its normal state)` of the human's wrong-way flag (`cRespot` output `+0xd`), when the crash machine runs: what `0x4c56b0` reads.
    pub fn wrong_way(&self) -> Option<(bool, bool)> {
        let w = self.wrecks.as_ref()?;
        Some((w.wrong_way_warning(), !crate::wrecks::Wrecks::crashing(&self.car)))
    }

    /// Race distances of the racers, the human first, while an AI race runs: the input of the proximity messages (docs/43 section 10).
    pub fn racer_distances(&self) -> Option<Vec<f32>> {
        if self.survival.is_some() {
            return None;
        }
        let (race, track, ai) = (self.race.as_ref()?, self.track.as_ref()?, self.ai.as_ref()?);
        Some(std::iter::once(race.distance(track)).chain(ai.cars.iter().map(|c| c.race.distance(track))).collect())
    }

    pub fn speed_mph(&self) -> f32 {
        self.last_report.speed_mph
    }

    /// HUD data of the race (`None` without one); the place counts the AI cars when there are any.
    pub fn hud(&self) -> Option<Hud> {
        let (race, track) = (self.race.as_ref()?, self.track.as_ref()?);
        if let Some(mode) = &self.elimination {
            return Some(race.hud(mode.racers() - 1, mode.order().iter().position(|&r| r == 0)? as u32 + 1));
        }
        if let Some(sv) = &self.survival {
            return Some(race.hud(sv.scores.len() - 1, sv.place() as u32 + 1));
        }
        if let Some(h) = &self.heli {
            return Some(race.hud(h.scores.len() - 1, h.place() as u32 + 1));
        }
        if let Some(t) = &self.time_trial {
            return Some(race.hud(t.len() - 1, ss_modes::timetrial::place(race.hud(0, 1).race_time, t) as u32 + 1));
        }
        let Some(ai) = &self.ai else { return Some(race.hud(0, race.place(track, &[]))) };
        let place = ai.standings(track, (self.finished_at, race.distance(track))).iter().position(|s| s.racer == 0)? as u32 + 1;
        Some(race.hud(ai.cars.len(), place))
    }
}

/// Spacing of the samples taken along the racing line, and depth under the line beyond which the ground is not the road (metres).
const SAMPLE_M: f32 = 3.0;
pub const GAP_DEPTH_M: f32 = 1.5;

/// Centre-line segments of the links of the sections open at the start of the race.
pub fn open_racing_line(a: &Archives, level: &str, subtrack: char) -> Result<Vec<([f32; 3], [f32; 3])>, String> {
    let lane = Ai::load_lane(a, level, subtrack)?;
    Ok(lane.links.iter().filter(|l| lane.sections[l.section].extra[0] == 1.0f32.to_bits()).map(|l| (lane.nodes[l.start].pos, lane.nodes[l.end].pos)).collect())
}

/// Points of the open racing line with no ground within `GAP_DEPTH_M` under them in `world` (a ray from 4 m above to 12 m below, on the wheels' layer).
pub fn racing_line_gaps(world: &ss_physics::World, line: &[([f32; 3], [f32; 3])]) -> Vec<[f32; 3]> {
    let wheels = ss_physics::filter::info(ss_physics::filter::LAYER_CARWHEELS, 0);
    let mut out = Vec::new();
    for (p, q) in line {
        let len = ((q[0] - p[0]).powi(2) + (q[2] - p[2]).powi(2)).sqrt();
        let n = (len / SAMPLE_M).ceil().max(1.0) as usize;
        for k in 0..=n {
            let t = k as f32 / n as f32;
            let at = [p[0] + (q[0] - p[0]) * t, p[1] + (q[1] - p[1]) * t, p[2] + (q[2] - p[2]) * t];
            if world.cast_ray(v3(at[0], at[1] + 4.0, at[2]), v3(at[0], at[1] - 12.0, at[2]), wheels, None).is_none_or(|h| h.position.y < at[1] - GAP_DEPTH_M) {
                out.push(at);
            }
        }
    }
    out
}

fn bind_rest(world: &mut ss_physics::World, a: &Archives, o: &Options, pps: &[&dyn ss_assets::ark::ArkSource], only: Option<&str>) -> Result<ss_powerplay::rest::Rest, String> {
    let la = ss_level::description::LevelArchives { name: &o.level, main: a.main, stream: a.stream, powerplays: pps.to_vec(), resident: Some(a.resident) };
    let lib = ss_powerplay::library::Library::build(&la, o.subtrack)?;
    let needle = only.map(str::to_ascii_lowercase);
    let defs = (0..lib.defs.len()).filter(|&i| needle.as_ref().is_none_or(|n| lib.defs[i].name.to_ascii_lowercase().contains(n)));
    let gaps = if only.is_none() { Some(racing_line_gaps(world, &open_racing_line(a, &o.level, o.subtrack)?)) } else { None };
    let mut rest = ss_powerplay::rest::Rest::bind(world, &lib, defs);
    if let Some(g) = gaps {
        rest.keep_carrying(world, &g, GAP_DEPTH_M);
    }
    Ok(rest)
}
