//! Powerplays in a race of AI cars (docs/46 section 5.12, docs/44 section 5c): the decision chain of the exe run on the drivers of a [`Sim`], without
//! drawing. The drivers fire through `0x4360f0` and the AI action, their power bars fill from the scoring sources (drifting, jumping, drafting), and
//! the effects of the timelines (keyframed bodies, areas of effect) act on the shared physics world. Off unless a caller builds it: a [`Sim`] alone is
//! unchanged.
use crate::archives::{entry, Archives};
use crate::sim::{Options, Sim};
use ss_assets::ark::ArkSource;
use ss_level::description::LevelArchives;
use ss_physics::BodyId;
use ss_powerplay::ai::{AiLogic, Chances};
use ss_powerplay::bar::{Bar, Input, Scoring};
use ss_powerplay::decision::Decider;
use ss_powerplay::effects::Powerplays;
use ss_powerplay::library::Library;
use ss_powerplay::trigger::Vehicle;
use std::sync::Arc;

/// m/s to mph.
const MPH: f32 = 2.236_936_3;

#[derive(Clone, Debug, PartialEq)]
pub struct Fire {
    pub tick: u64,
    pub racer: usize,
    pub powerplay: String,
    pub level: i32,
    /// World position of the definition.
    pub site: [f32; 3],
}

/// The overlay file of the level (`RaceSetupOverlay/AI/PowerplayChances`) whose entries best fit the powerplays of `lib` (entries that name a powerplay minus
/// entries that name none; two files tie on the airport and the first is taken **[inf]**), and the race setup of a plain race (`Type = Race`) with its
/// `RaceSetup/Scoring` group. A powerplay is named by its `NiceName`, or by the last part of its path when it has none.
pub fn setup_texts(resident: &dyn ArkSource, lib: &Library) -> (Option<String>, Option<String>) {
    let names: std::collections::HashSet<String> = lib.defs.iter().map(|d| if d.nice_name.is_empty() { d.name.rsplit('\\').next().unwrap_or("") } else { &d.nice_name }.to_ascii_lowercase()).collect();
    let (mut best, mut best_score, mut race) = (None, i64::MIN, None);
    for e in resident.entries() {
        if !(3000..95000).contains(&e.size) || !resident.head(e, 14).is_some_and(|h| h.starts_with(b"!directory: /")) {
            continue;
        }
        let Some(b) = resident.read(e) else { continue };
        let t: String = b.iter().map(|&c| c as char).collect();
        if t.contains("/RaceSetupOverlay/AI/PowerplayChances") {
            let groups = t.lines().filter_map(|l| l.strip_prefix("/RaceSetupOverlay/AI/PowerplayChances/")).filter_map(|l| l.trim_end().strip_suffix(':'));
            let (mut hit, mut miss) = (0i64, 0i64);
            for g in groups {
                if names.contains(&g.to_ascii_lowercase()) { hit += 1 } else { miss += 1 }
            }
            if hit - miss > best_score {
                best_score = hit - miss;
                best = Some(t);
            }
        } else if race.is_none() && t.contains("/RaceSetup/Scoring/Drifting") && t.contains("Type = Race;") {
            race = Some(t);
        }
    }
    (best, race)
}

/// The drivers of a race as the decision sees them: bars, scoring sources and the AI gain; shared by the headless run ([`PpRace`]) and the layer that draws.
pub struct Drivers {
    pub bars: Vec<Bar>,
    pub scoring: Scoring,
    pub fires: Vec<Fire>,
    laps: u32,
    prev: Vec<[f32; 3]>,
    gain: ss_ai::difficulty_gen::DifficultySetting,
}

/// The AI starter, the scoring tweaks and the difficulty block of a race of `lib` (docs/46 section 5.12).
pub fn ai_setup(a: &Archives, lib: &Library, ai_file: usize) -> Result<(AiLogic, Scoring, ss_ai::difficulty_gen::DifficultySetting), String> {
    let (overlay, race) = setup_texts(a.resident, lib);
    let stem = ss_ai::difficulty::FILES.get(ai_file).ok_or("difficulty file out of range")?;
    let text = entry(a.resident, &format!("gamelogic/difficultymodifiers/{stem}.params")).ok_or("no difficulty file")?;
    let setting = ss_ai::difficulty::load(&text.iter().map(|&c| c as char).collect::<String>()).setting;
    let chances = overlay.as_deref().map(Chances::parse).unwrap_or_default();
    Ok((AiLogic::new(setting.clone(), chances), race.as_deref().map(Scoring::from_params).unwrap_or_default(), setting))
}

impl Drivers {
    pub fn new(scoring: Scoring, gain: ss_ai::difficulty_gen::DifficultySetting, laps: u32, racers: usize) -> Drivers {
        Drivers { bars: vec![Bar::default(); racers], scoring, fires: Vec::new(), laps, prev: Vec::new(), gain }
    }

    pub fn vehicles(&self, sim: &Sim) -> Vec<Vehicle> {
        let (Some(ai), Some(track), Some(race)) = (&sim.ai, &sim.track, &sim.race) else { return Vec::new() };
        let total = track.circuit * self.laps as f32;
        let mut out = Vec::new();
        let mut one = |index: usize, car: &ss_driving::car::Car, dist: f32, skill: f32, done: bool| {
            let o = car.origin(&sim.level.world);
            let v = sim.level.world.body(car.body).lin_vel;
            out.push(Vehicle {
                index,
                position: [o.x, o.y, o.z],
                player: index == 0,
                power: self.bars[index].power,
                speed: (v.x * v.x + v.y * v.y + v.z * v.z).sqrt(),
                progress: Some(dist),
                skill,
                race_fraction: (dist / total).clamp(0.0, 1.0),
                finished: done,
                ..Default::default()
            });
        };
        one(0, &sim.car, race.distance(track), ai.player.as_ref().map_or(0.0, |p| p.skill), sim.finished_at.is_some());
        for (i, c) in ai.cars.iter().enumerate() {
            one(i + 1, &c.car, c.race.distance(track), c.pilot.skill, c.finished_at.is_some());
        }
        out
    }

    fn fill_bars(&mut self, sim: &Sim, cars: &[Vehicle]) {
        let Some(ai) = &sim.ai else { return };
        let rig = std::iter::once(&sim.car).chain(ai.cars.iter().map(|c| &c.car));
        let half = self.scoring.draft.half_cone_deg.to_radians().cos();
        let prev = std::mem::take(&mut self.prev);
        for (i, car) in rig.enumerate() {
            let b = sim.level.world.body(car.body);
            let (v, fwd) = (b.lin_vel, b.tf.rot.rotate(ss_physics::v3(0.0, 0.0, 1.0)));
            let (hv, hf) = ((v.x * v.x + v.z * v.z).sqrt(), (fwd.x * fwd.x + fwd.z * fwd.z).sqrt().max(1e-6));
            let along = if hv > 1.0 { ((v.x * fwd.x + v.z * fwd.z) / (hv * hf)).clamp(-1.0, 1.0) } else { 1.0 };
            let slip = if along > 0.0 { along.acos().to_degrees() } else { 0.0 };
            let me = &cars[i];
            let draft = cars
                .iter()
                .filter(|o| o.index != i && o.progress > me.progress)
                .filter_map(|o| {
                    let d = [o.position[0] - me.position[0], o.position[2] - me.position[2]];
                    let dist = (d[0] * d[0] + d[1] * d[1]).sqrt();
                    let cos = (d[0] * fwd.x + d[1] * fwd.z) / (dist.max(1e-6) * hf);
                    (cos >= half && dist <= self.scoring.draft.distance.1).then_some(dist)
                })
                .fold(None, |m: Option<f32>, d| Some(m.map_or(d, |x| x.min(d))));
            let moved = prev.get(i).map_or(0.0, |p| ((me.position[0] - p[0]).powi(2) + (me.position[1] - p[1]).powi(2) + (me.position[2] - p[2]).powi(2)).sqrt());
            let input = Input { dt: ss_physics::FIXED_DT, speed_mph: me.speed * MPH, slip_deg: slip, airborne: car.sim.susp.wheels_on_ground == 0, draft_distance: draft, moved_m: moved };
            let mut g = self.bars[i].step(&self.scoring, &input);
            if i > 0 {
                let s = &self.gain;
                let f = me.skill.clamp(0.0, 1.0);
                g *= ((s.powerbar_gain_skill1 - s.powerbar_gain_skill0) * f + s.powerbar_gain_skill0) * ((s.powerbar_gain_end - s.powerbar_gain_start) * me.race_fraction + s.powerbar_gain_start);
            }
            self.bars[i].add(g);
        }
        self.prev = cars.iter().map(|c| c.position).collect();
    }

    /// Before the powerplay step: fills the bars, hands the engine's shared generator to the AI starter. `None` without AI cars.
    pub fn prepare(&mut self, sim: &mut Sim, decider: &mut Decider) -> Option<(Vec<Vehicle>, Vec<BodyId>)> {
        let cars = self.vehicles(sim);
        if cars.is_empty() {
            return None;
        }
        self.fill_bars(sim, &cars);
        let cars: Vec<Vehicle> = cars.into_iter().enumerate().map(|(i, v)| Vehicle { power: self.bars[i].power, ..v }).collect();
        let dynamic = std::iter::once(sim.car.body).chain(sim.ai.iter().flat_map(|a| a.cars.iter().map(|c| c.car.body))).collect();
        if let (Some(ai), Some(l)) = (&mut decider.ai, &sim.ai) {
            ai.rng = l.shared.rng.clone();
        }
        Some((cars, dynamic))
    }

    /// After the step: the generator goes back, the requests are paid, the starts are logged, the standing systems of started timelines are released.
    pub fn finish(&mut self, sim: &mut Sim, pp: &Powerplays, fired: &[ss_powerplay::trigger::Fired], pieces: &[ss_powerplay::runner::Piece]) {
        if let (Some(ai), Some(l)) = (&pp.decider.ai, &mut sim.ai) {
            l.shared.rng = ai.rng.clone();
        }
        for (driver, cost) in &pp.decider.spent_by {
            self.bars[*driver].spend(*cost);
        }
        for f in fired {
            let def = &pp.lib.defs[f.def];
            let driver = pp.decider.owner_of(f.def).unwrap_or(0);
            self.fires.push(Fire { tick: sim.ticks, racer: driver, powerplay: def.name.rsplit('\\').next().unwrap_or("").to_owned(), level: def.power_level, site: def.world[3] });
        }
        if let Some(rest) = &mut sim.rest {
            for p in pieces {
                rest.release(&mut sim.level.world, &p.model);
            }
        }
    }
}

pub struct PpRace {
    pub pp: Powerplays,
    pub drivers: Drivers,
}

impl PpRace {
    /// `ai_file` is the index into `ss_ai::difficulty::FILES` the sim was built with.
    pub fn new(sim: &Sim, a: &Archives, pps: &[&dyn ArkSource], o: &Options, ai_file: usize) -> Result<PpRace, String> {
        let la = LevelArchives { name: &o.level, main: a.main, stream: a.stream, powerplays: pps.to_vec(), resident: Some(a.resident) };
        let lib = Arc::new(Library::build(&la, o.subtrack)?);
        let (logic, scoring, setting) = ai_setup(a, &lib, ai_file)?;
        let mut pp = Powerplays::new(lib);
        let ai = sim.ai.as_ref().ok_or("the sim has no AI")?;
        pp.decider.lane = Some(Arc::new(ai.shared.lane.clone()));
        pp.decider.ai = Some(logic);
        Ok(PpRace { pp, drivers: Drivers::new(scoring, setting, o.laps, ai.cars.len() + 1) })
    }

    /// One fixed step after `sim.tick`: bars, decision, timelines and their effects on the world.
    pub fn tick(&mut self, sim: &mut Sim) -> ss_powerplay::effects::Output {
        let Some((cars, dynamic)) = self.drivers.prepare(sim, &mut self.pp.decider) else { return Default::default() };
        let out = self.pp.step(&mut sim.level.world, &cars, &dynamic);
        self.drivers.finish(sim, &self.pp, &out.fired, &out.pieces);
        out
    }
}
