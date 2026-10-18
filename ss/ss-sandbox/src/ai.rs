//! AI cars of the slice (docs/30, docs/44): extra `ss-driving` cars on the same physics world, on the other start slots, driven by the
//! transcribed control chain of `ss-ai` toward an aim point on the AI track. Off unless `Options::ai` is set.
use crate::archives::{entry, Archives};
use crate::race::{Phase, Race, Track};
use ss_ai::control::{DriveInput, Driver};
use ss_ai::difficulty;
use ss_ai::follow::{Follower, Line};
use ss_driving::car::{frame_from_forward_up, Car, CarSpec, Controls};
use ss_level::entities::Entities;
use ss_level::names::LevelFile;
use ss_level::track::{parse_checkpoints, parse_lip};
use ss_physics::{v3, Quat, World, FIXED_DT, V3};

/// m/s to mph, the speed unit of the vehicle report; the control offsets (10 / -10 / -30) are read in it **[inf]**.
const MPH_PER_MPS: f32 = 2.236_936_3;
/// Positive AI steering is a turn to the right in the exe's frame; the sign of the car's input is measured by `tests/ai.rs`.
pub const STEER_SIGN: f32 = 1.0;

#[derive(Clone, Debug)]
pub struct AiOptions {
    /// Opponents on the grid slots other than the player's.
    pub count: usize,
    /// Index into `ss_ai::difficulty::FILES`.
    pub file: usize,
    /// Skill of every AI, `[0, 1]` (the profile term of the DCB, docs/30 section 4; 0.8 is Medium).
    pub skill: f32,
    /// The player's car is driven by the same pilot (an AI-only race).
    pub drive_player: bool,
}

impl Default for AiOptions {
    fn default() -> Self {
        AiOptions { count: 7, file: 0, skill: 0.8, drive_player: false }
    }
}

/// Driver, aim-point follower and the steering memory of one car.
#[derive(Clone, Debug, Default)]
pub struct Pilot {
    driver: Driver,
    follower: Follower,
    prev_steer: f32,
    stuck: u32,
    /// Times the pilot was put back on the line.
    pub respawns: u32,
}

/// Ticks below `STUCK_MPH` before the pilot is put back on the line (the exe has a respawn action for AI cars, its trigger is unread) **[inf]**.
const STUCK_TICKS: u32 = 180;
const STUCK_MPH: f32 = 3.0;
/// The respawn point lies this far ahead on the line, so that an obstacle on the line is skipped.
const RESPAWN_AHEAD: f32 = 15.0;

impl Pilot {
    pub fn controls(&mut self, world: &World, car: &Car, line: &Line, speed_factor: f32) -> Controls {
        let b = world.body(car.body);
        let o = car.origin(world);
        let fwd = b.tf.rot.rotate(v3(0.0, 0.0, 1.0));
        let speed = b.lin_vel.len() * MPH_PER_MPS;
        let input = DriveInput {
            dt: FIXED_DT,
            pos: [o.x, o.z],
            heading: [fwd.x, fwd.z],
            yaw_rate: b.ang_vel.y,
            speed,
            forward: b.lin_vel.dot(fwd),
            speed_limit: 1.0e4,
            is_human: false,
            flag_169c: false,
        };
        let target = self.follower.target(line, input.pos, b.lin_vel.len(), speed_factor, MPH_PER_MPS);
        let c = self.driver.drive(&input, &target, self.prev_steer);
        self.prev_steer = c.steer;
        self.stuck = if speed < STUCK_MPH { self.stuck + 1 } else { 0 };
        Controls { steer: STEER_SIGN * c.steer, throttle: c.throttle, brake: c.brake, handbrake: false }
    }
}

impl Pilot {
    /// Origin and orientation to put a stuck car back on the line, once per `STUCK_TICKS`.
    pub fn unstick(&mut self, world: &World, car: &Car, line: &Line) -> Option<(V3, Quat)> {
        if self.stuck < STUCK_TICKS {
            return None;
        }
        self.stuck = 0;
        self.respawns += 1;
        let s = self.follower.progress + RESPAWN_AHEAD;
        let (p, q) = (line.at(s), line.at(s + 5.0));
        Some((v3(p[0], car.origin(world).y + 0.5, p[1]), frame_from_forward_up(v3(q[0] - p[0], 0.0, q[1] - p[1]), v3(0.0, 1.0, 0.0))))
    }
}

pub struct AiCar {
    pub slot: usize,
    pub car: Car,
    pub race: Race,
    pub pilot: Pilot,
    pub finished_at: Option<u64>,
}

pub struct Ai {
    pub cars: Vec<AiCar>,
    pub line: Line,
    pub speed_factor: f32,
    pub player: Option<Pilot>,
}

/// Racers of `standings`: 0 is the player, `1 + i` is `cars[i]`.
pub struct Standing {
    pub racer: usize,
    pub finished_at: Option<u64>,
    pub distance: f32,
}

impl Ai {
    /// The pilot's line: from the node of the lap line, the first outgoing link of each node until the loop closes.
    pub fn load_line(a: &Archives, level: &str, subtrack: char) -> Result<Line, String> {
        let get = |f: LevelFile| entry(a.main, &f.path(level)).ok_or_else(|| format!("missing track file {f:?}"));
        let cp = parse_checkpoints(&get(LevelFile::TrackCheckpoints(subtrack))?).map_err(|e| format!("checkpoints: {e:?}"))?.remove(0);
        let lip = parse_lip(&get(LevelFile::TrackLip(subtrack))?).map_err(|e| format!("lip: {e:?}"))?;
        let start = lip.nodes.iter().position(|n| n.out_links.contains(&cp.link)).ok_or("no node starts the lap link")?;
        let (mut pts, mut at) = (Vec::new(), start);
        loop {
            let n = &lip.nodes[at];
            pts.push([n.position[0], n.position[2]]);
            let Some(next) = n.out_links.first().and_then(|&l| lip.links.get(l as usize)).map(|l| l.end_node as usize) else { return Err("the line ends".into()) };
            if next == start || pts.len() > lip.nodes.len() {
                break;
            }
            at = next;
        }
        Ok(Line::smooth(&pts, 3.0))
    }

    #[allow(clippy::too_many_arguments)]
    pub fn new(a: &Archives, o: &AiOptions, level: &str, subtrack: char, laps: u32, player_slot: usize, spec: &CarSpec, world: &mut World) -> Result<Ai, String> {
        let stem = ss_ai::difficulty::FILES.get(o.file).ok_or("difficulty file out of range")?;
        let text = entry(a.resident, &format!("gamelogic/difficultymodifiers/{stem}.params")).ok_or("no difficulty file")?;
        let setting = difficulty::load(&text.iter().map(|&c| c as char).collect::<String>()).setting;
        let ents = Entities::parse(&entry(a.main, &LevelFile::Entities(subtrack).path(level)).ok_or("no entities file")?).map_err(|e| format!("entities: {e:?}"))?;
        let grid = ents.start_grid();
        let mut cars = Vec::new();
        for (k, slot) in grid.iter().enumerate().filter(|(k, _)| k + 1 != player_slot).take(o.count) {
            let (p, r) = (slot.position, slot.rotation);
            let q = frame_from_forward_up(v3(r[0][0], r[0][1], r[0][2]), v3(r[1][0], r[1][1], r[1][2]));
            cars.push(AiCar { slot: k + 1, car: Car::spawn(world, spec.clone(), v3(p[0], p[1], p[2]), q), race: Race::new(laps), pilot: Pilot::default(), finished_at: None });
        }
        Ok(Ai { cars, line: Self::load_line(a, level, subtrack)?, speed_factor: setting.speed_multiplier_at(o.skill), player: o.drive_player.then(Pilot::default) })
    }

    /// One tick of every AI car, after the world step; `go` is false during the countdown.
    pub fn update(&mut self, world: &mut World, materials: &dyn ss_driving::car::MaterialMap, track: &Track, go: bool, tick: u64) {
        for c in &mut self.cars {
            let racing = go && c.race.phase == Phase::Racing;
            if racing {
                if let Some((p, q)) = c.pilot.unstick(world, &c.car, &self.line) {
                    c.car.respawn(world, p, q);
                    c.race.teleported();
                }
            }
            let drive = if racing { c.pilot.controls(world, &c.car, &self.line, self.speed_factor) } else { Controls::default() };
            c.car.update(world, &drive, materials, FIXED_DT);
            let o = c.car.origin(world);
            c.race.update(track, [o.x, o.y, o.z]);
            if c.race.phase == Phase::Finished && c.finished_at.is_none() {
                c.finished_at = Some(tick);
            }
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
