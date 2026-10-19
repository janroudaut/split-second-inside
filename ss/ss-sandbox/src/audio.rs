//! The sound feed of the slice (docs/42 section 5): turns the car and race state of a tick into an [`ss_audio::feed::Feed`].
//! The engine RPM is computed here from the car's Tonic gear tables (resident archive), so the player only needs the feed.
use crate::archives::{entry, Archives};
use crate::session::Session;
use ss_audio::engine::{EngineModel, GearTable};
use ss_audio::feed::{Cue, Feed, Impact, ImpactKind};
use ss_audio::grain::{GrainEngine, Tuning};
use ss_audio::spatial::Listener;
use ss_audio::events::EventBank;
use ss_audio_formats::EngineStates;

/// Speed change of the car body in one tick (m/s) above which it counts as an impact. **[inf]**: the original asks the chassis callback
/// (`0x8c7570`, event records) and starts its sound emitter from the filter (`0x8c67f0`); the slice does not route contacts to the callback.
pub const IMPACT_DV: f32 = 3.0;
/// Fall speed (m/s) when the wheels touch down again above which a landing is heard. **[inf]**
pub const LANDING_VY: f32 = 3.0;
/// Sideways speed (mph) where the tyres start to slip and where they are fully slipping. **[inf]**
pub const SLIP_MPH: (f32, f32) = (3.0, 23.0);

/// The Tonic bank of a car, as bytes of `Audio/Tonic/_OutputFiles/<AudioFile>.tonic` (44.1 kHz) or `.tonic2` (21 kHz, split screen).
#[derive(Clone)]
pub struct TonicFile {
    pub path: String,
    pub bytes: Vec<u8>,
}

pub struct Feeder {
    model: EngineModel,
    /// `None` when the archive has no bank for the car: the stand-in engine stays.
    pub tonic: Option<TonicFile>,
    pub tuning: Tuning,
    slot: ss_audio::state::slot::Slot,
    swooshes: ss_audio::world::SwooshTracker,
    prev_vel: Option<[f32; 3]>,
    airborne: u32,
    /// Which engine files fed the gear table, for the report.
    pub sources: Vec<String>,
    last_vy: f32,
    ai_touching: Vec<bool>,
    wheel_recs: [ss_audio::tyre::Rec; 4],
}

/// FMOD projects of `resident.ark` the director plays events from (`audio/release/<dir>/<project>.fev` and `.fsb`, docs/42 section 7): car collisions
/// and landings, the scrape loop, the swooshes, the menu clicks and the generic power plays.
pub const EVENT_PROJECTS: [&str; 8] = ["collision/collision", "scrapes/scrapes", "surface/surface", "genericpowerplays/generic_lfe", "swooshes/swooshes", "menu/menu", "collision/collisioneffects", "genericpowerplays/genericpowerplays"];

/// The event bank of [`EVENT_PROJECTS`]; the projects the archive lacks are skipped (the returned notes say which).
pub fn event_bank(resident: &dyn ss_assets::ark::ArkSource) -> (EventBank, Vec<String>) {
    let mut bank = EventBank::new();
    let mut notes = Vec::new();
    for p in EVENT_PROJECTS {
        let stem = p.rsplit('/').next().unwrap_or(p);
        let (fev, fsb) = (entry(resident, &format!("audio/release/{p}.fev")), entry(resident, &format!("audio/release/{p}.fsb")));
        match (fev, fsb) {
            (Some(f), Some(b)) => match bank.add_project(&f).and_then(|_| bank.add_bank(stem, b)) {
                Ok(()) => {}
                Err(e) => notes.push(format!("{p}: {e}")),
            },
            _ => notes.push(format!("{p}: not in resident.ark")),
        }
    }
    (bank, notes)
}

/// The AI cars' recordings (docs/42 section 9) and the event bank that plays them: `names` are picked as `0x7f30c0` does for `count` AI cars against
/// the human car's `AudioFile`, and the projects `audio/release/vehicles/cpu/<name>` are added to `bank`. Missing projects are notes; their cars stay silent.
pub fn add_ai_engines(bank: &mut EventBank, a: &Archives, human_car: &str, count: usize, rng: &mut u32) -> (Vec<String>, Vec<String>) {
    let human = audio_file_cased(a, human_car);
    let humans: Vec<&str> = human.as_deref().into_iter().collect();
    let names: Vec<String> = ss_audio::ai_engine::pick_names(rng, &humans, count).into_iter().map(str::to_owned).collect();
    let mut notes = Vec::new();
    for n in &names {
        let stem = n.to_ascii_lowercase();
        let (fev, fsb) = (entry(a.resident, &format!("audio/release/vehicles/cpu/{stem}.fev")), entry(a.resident, &format!("audio/release/vehicles/cpu/{stem}.fsb")));
        match (fev, fsb) {
            (Some(f), Some(b)) => {
                if let Err(e) = bank.add_project(&f).and_then(|_| bank.add_bank(&stem, b)) {
                    notes.push(format!("{n}: {e}"));
                }
            }
            _ => notes.push(format!("{n}: not in resident.ark")),
        }
    }
    (names, notes)
}

/// `Audio/Tonic/_CartypeSpecific/<Type>_States.xml` of a car: the type is the car name up to its number (`musclecar` is `Muscle`).
pub fn car_type(car: &str) -> &str {
    match car.split('_').next().unwrap_or("") {
        "musclecar" | "muscle" | "muscle2" => "muscle",
        "hypercar" | "hypercar2" => "hypercar",
        "truck" | "truck2" => "truck",
        _ => "supercar",
    }
}

fn bundle_files(xml: &str) -> Vec<String> {
    xml.split("Filename=\"").skip(1).filter_map(|s| s.split('"').next()).map(|f| f.trim_start_matches("../").to_ascii_lowercase()).collect()
}

/// `AudioFile` of `car` in `vehicles/vehicledatabase.xml` (`Truck_06` for `Musclecar_12`): the name `0x83b540` puts in both
/// `_OutputFiles/%s.tonic` and `_StateEngine/%s.xml`. Case-insensitive, lower case.
pub fn audio_file(a: &Archives, car: &str) -> Option<String> {
    audio_file_cased(a, car).map(|n| n.to_ascii_lowercase())
}

/// `AudioFile` as the database spells it (`Truck_06`): the original compares it byte for byte with the AI recordings' names.
pub fn audio_file_cased(a: &Archives, car: &str) -> Option<String> {
    let db = entry(a.resident, "vehicles/vehicledatabase.xml")?;
    let db = String::from_utf8_lossy(&db);
    let tag = format!("id=\"{}\"", car.to_ascii_lowercase());
    let row = db.lines().find(|l| l.to_ascii_lowercase().contains(&tag))?;
    row.split("AudioFile=\"").nth(1)?.split('"').next().map(str::to_owned)
}

/// The car's bank: `.tonic` or, for the split-screen layout, `.tonic2`.
pub fn tonic_file(a: &Archives, car: &str, split_screen: bool) -> Option<TonicFile> {
    let name = audio_file(a, car)?;
    let path = format!("audio/tonic/_outputfiles/{name}.{}", if split_screen { "tonic2" } else { "tonic" });
    entry(a.resident, &path).map(|bytes| TonicFile { path, bytes })
}

/// Settings of the car's bundle, later files overriding earlier ones: `_StateEngine/<AudioFile>.xml` lists them; without it the shared
/// `Engine_States.xml` and the type file are used.
pub fn engine_settings(a: &Archives, car: &str) -> (Vec<(String, f32)>, Vec<String>) {
    let base = "audio/tonic/";
    let short = audio_file(a, car).unwrap_or_else(|| car.replacen("musclecar", "muscle", 1).to_ascii_lowercase());
    let listed = entry(a.resident, &format!("{base}_stateengine/{short}.xml")).map(|b| bundle_files(&String::from_utf8_lossy(&b)));
    let files: Vec<String> = listed.unwrap_or_else(|| vec!["_cartypespecific/engine_states.xml".into(), format!("_cartypespecific/{}_states.xml", car_type(car))]);
    let mut settings = Vec::new();
    let mut used = Vec::new();
    for f in files {
        let path = format!("{base}{f}");
        let Some(bytes) = entry(a.resident, &path) else { continue };
        let text: String = bytes.iter().map(|&c| c as char).collect();
        if let Ok(es) = EngineStates::parse(&text) {
            settings.extend(es.states.iter().flat_map(|s| s.float_parameters.iter().map(|p| (p.name.clone(), p.value))));
            used.push(path);
        }
    }
    (settings, used)
}

/// Surface speed of a wheel in mph: (spin + extra spin) times the rim factor 1 and the literal `0xbb7cc4`, as in `0x8ceba0`.
fn wheel_mph(spin: f32, extra_spin: f32) -> f32 {
    (spin + extra_spin) * 2.2374146
}

/// Miles per hour per m/s, the literal `0xbb7cc4` (docs/42 section 8.3).
const MPH_PER_MS: f32 = 2.2374146;

/// Centre distance below which an opponent counts as touching the player's car **[inf]** (a car is about 4.5 m by 2 m).
const CAR_CONTACT_M: f32 = 3.0;

impl Feeder {
    pub fn new(a: &Archives, car: &str) -> Feeder {
        Feeder::with_layout(a, car, false)
    }

    /// `split_screen` selects the 21 kHz banks the original loads when two players share the screen.
    pub fn with_layout(a: &Archives, car: &str, split_screen: bool) -> Feeder {
        let (settings, sources) = engine_settings(a, car);
        let get = |n: &str| settings.iter().rev().find(|(k, _)| k == n).map(|x| x.1);
        let table = GearTable::from_settings(get).unwrap_or_else(fallback_table);
        let tuning = Tuning::from_settings(get);
        let slot = ss_audio::state::slot::Slot::parse(get);
        Feeder { model: EngineModel::new(table), tonic: tonic_file(a, car, split_screen), tuning, slot, swooshes: Default::default(), ai_touching: Vec::new(), wheel_recs: Default::default(), prev_vel: None, airborne: 0, sources, last_vy: 0.0 }
    }

    /// The granular engine of the car at `out_rate`, or `None` (no bank, unreadable bank) so that the caller keeps the stand-in.
    pub fn grain_engine(&self, out_rate: u32) -> Option<GrainEngine> {
        let f = self.tonic.as_ref()?;
        let mut e = GrainEngine::from_tonic_bytes(&f.bytes, out_rate)?;
        e.tuning = self.tuning.clone();
        Some(e)
    }

    /// Loads the level's swoosh boxes (`audio/locales/<level>/<level>_audio_swooshes.xml`); the car then starts their events when it passes them.
    pub fn with_level(mut self, a: &Archives, level: &str) -> Feeder {
        let xml = entry(a.resident, &format!("audio/locales/{level}/{level}_audio_swooshes.xml")).map(|b| b.iter().map(|&c| c as char).collect::<String>());
        self.swooshes = ss_audio::world::SwooshTracker::new(xml.map(|x| ss_audio::world::parse_swooshes(&x)).unwrap_or_default());
        self
    }

    /// The state engine of the car (docs/42 section 8) for [`ss_audio::game::GameAudio::use_state_engine`].
    pub fn state_engine(&self) -> ss_audio::state::update::Engine {
        ss_audio::state::update::Engine::new(self.slot.clone())
    }

    /// The tyre sound state of the two sides (`0x8ceba0` per wheel, then the left pair 0/2 and the right pair 1/3 of `0x4bc300`). **[inf]** the
    /// vehicle fields behind the ratio and the speed arguments are not traced: ratio 1, speed term 0; the `Speed` parameter is the car's speed.
    fn tyres(&mut self, s: &Session) -> [ss_audio::feed::Tyre; 2] {
        use ss_audio::tyre::{side, Args, WheelIn};
        let v = &s.sim.car.sim;
        let mph = s.last.as_ref().map_or(0.0, |t| t.report.speed_mph);
        for (k, w) in v.wheels.iter().enumerate() {
            let input = WheelIn { spin: w.spin, slip_ratio: w.slip_ratio, slip_speed: w.slip_speed, lateral_speed: w.lateral_speed, extra_spin: w.extra_spin, saturated: w.saturated, grounded: w.grounded, radius: 1.0 };
            self.wheel_recs[k].update(&input, &Args { a3: 1.0, a4: 1.0, a5: 0.0, dt: ss_game::clock::STEP, quiet: false, a8: mph });
        }
        // table 0xd11ac8: the wheel's material type (veh+0x18e0, `susp.material`) to the event surface id; every other material is tarmac **[inf]** (the
        // key is the dword at the record's +0xc40, taken to be the material because 4, 8, 10, 11 and 12 fit the water, sand and gravel materials)
        let surface = |wheel: usize| -> u8 {
            match v.susp.material[wheel] {
                4 => 4,
                0xc | 0xa => 2,
                0xb | 8 => 3,
                _ => 1,
            }
        };
        let make = |a: usize, b: usize| {
            let sd = side(&self.wheel_recs[a], &self.wheel_recs[b]);
            ss_audio::feed::Tyre { surface: surface(a), peel: sd.peel, skid: sd.skid, wheelspin: sd.wheelspin, lockup: sd.lockup, speed: mph.abs().min(150.0), grip: sd.grip }
        };
        [make(0, 2), make(1, 3)]
    }

    /// [inf] The AI cars that lie on their side or roof (the up axis tilted past 53 degrees) count as rolling; the slice has no take-downs.
    fn ai_fx(s: &Session) -> Vec<ss_audio::feed::AiFx> {
        let Some(ai) = s.sim.ai.as_ref() else { return Vec::new() };
        let w = &s.sim.level.world;
        ai.cars
            .iter()
            .map(|c| {
                let b = w.body(c.car.body);
                let up = b.tf.rot.rotate(ss_physics::v3(0.0, 1.0, 0.0)).y;
                ss_audio::feed::AiFx { rolling: up < 0.6, takedown: false, pos: [b.tf.pos.x, b.tf.pos.y, b.tf.pos.z], speed_mph: b.lin_vel.len() * MPH_PER_MS, speed_sum: b.lin_vel.x.abs() + b.lin_vel.y.abs() + b.lin_vel.z.abs() }
            })
            .collect()
    }

    /// [inf] The slice has no car-car contacts (the bodies pass through each other), so the class-1 contact of the original's audio controller is
    /// made from the opponents: one `CarHit` when an opponent's centre comes within [`CAR_CONTACT_M`] of the player's, closing speed and tangential
    /// speed taken from the relative velocity along and across the line between the centres; it re-arms beyond twice that distance.
    fn car_contacts(&mut self, s: &Session) -> Vec<Impact> {
        let Some(ai) = s.sim.ai.as_ref() else { return Vec::new() };
        let w = &s.sim.level.world;
        let me = w.body(s.sim.car.body);
        self.ai_touching.resize(ai.cars.len(), false);
        let mut out = Vec::new();
        for (c, touching) in ai.cars.iter().zip(self.ai_touching.iter_mut()) {
            let other = w.body(c.car.body);
            let d = other.tf.pos - me.tf.pos;
            let dist = d.len();
            if *touching {
                *touching = dist < 2.0 * CAR_CONTACT_M;
            } else if dist < CAR_CONTACT_M {
                *touching = true;
                let n = d * (1.0 / dist.max(1e-3));
                let rel = me.lin_vel - other.lin_vel;
                let closing = rel.dot(n);
                let across = (rel - n * closing).len();
                let [x, y, z, w_] = s.last.as_ref().map_or([0.0, 0.0, 0.0, 1.0], |t| t.rot);
                let right = [1.0 - 2.0 * (y * y + z * z), 2.0 * (x * y + z * w_), 2.0 * (x * z - y * w_)];
                let pan = -(n.x * right[0] + n.y * right[1] + n.z * right[2]);
                if closing > 0.0 {
                    out.push(Impact { kind: ImpactKind::CarHit, strength: closing, slip: across, pan: pan.clamp(-1.0, 1.0) });
                }
            }
        }
        out
    }

    /// `throttle` is the driver's input of this tick; `cues` are the powerplay audio entries started since the last feed.
    pub fn feed(&mut self, s: &Session, throttle: f32, cues: Vec<Cue>) -> Option<Feed> {
        let t = s.last.as_ref()?;
        let sim = &s.sim;
        let v = sim.level.world.body(sim.car.body).lin_vel;
        let vel = [v.x, v.y, v.z];
        let r = &t.report;
        let mut impacts = Vec::new();
        if t.teleported || t.replaying {
            self.prev_vel = None;
            self.airborne = 0;
        } else if let Some(p) = self.prev_vel {
            let dv = [vel[0] - p[0], vel[1] - p[1], vel[2] - p[2]];
            let mag = (dv[0] * dv[0] + dv[1] * dv[1] + dv[2] * dv[2]).sqrt();
            let [x, y, z, w] = t.rot;
            let right = [1.0 - 2.0 * (y * y + z * z), 2.0 * (x * y + z * w), 2.0 * (x * z - y * w)];
            let pan = if mag > 1e-3 { -(dv[0] * right[0] + dv[1] * right[1] + dv[2] * right[2]) / mag } else { 0.0 };
            if self.airborne > 10 && r.wheels_on_ground >= 2 && -self.last_vy > LANDING_VY {
                impacts.push(Impact { kind: ImpactKind::Landing, strength: -self.last_vy, slip: 0.0, pan: 0.0 });
            } else if mag > IMPACT_DV {
                // [inf] normal = direction of the speed change; the tangential speed is what the car carried along the wall
                let n = [dv[0] / mag, dv[1] / mag, dv[2] / mag];
                let along = p[0] * n[0] + p[1] * n[1] + p[2] * n[2];
                let t = [p[0] - along * n[0], p[1] - along * n[1], p[2] - along * n[2]];
                let slip = (t[0] * t[0] + t[1] * t[1] + t[2] * t[2]).sqrt();
                let kind = ImpactKind::Hit;
                impacts.push(Impact { kind, strength: mag, slip, pan: pan.clamp(-1.0, 1.0) });
            }
        }
        impacts.extend(self.car_contacts(s));
        self.airborne = if r.wheels_on_ground == 0 { self.airborne + 1 } else { 0 };
        self.last_vy = vel[1];
        self.prev_vel = Some(vel);
        let e = self.model.update(r.speed_mph, throttle, ss_game::clock::STEP);
        let lateral = (r.speed_mph * r.speed_mph - r.forward_mph * r.forward_mph).max(0.0).sqrt();
        let cam = &s.chase.camera;
        let hud = sim.hud();
        let (countdown, racing, finished, lap, laps, place) = match &hud {
            Some(h) => (h.countdown.map(|c| c as u8), sim.race.as_ref().is_some_and(|r| r.phase == crate::race::Phase::Racing), h.finished, h.lap as u8, h.laps as u8, h.position as u8),
            None => (None, false, false, 1, 1, 1),
        };
        let lap_progress = match (&sim.race, &sim.track) {
            (Some(race), Some(track)) if race.crossed_start => (race.progress / track.circuit).clamp(0.0, 1.0),
            _ => 0.0,
        };
        Some(Feed {
            dt: ss_game::clock::STEP,
            rpm: e.rpm,
            load: e.load,
            speed_mph: r.speed_mph,
            skid: ((lateral - SLIP_MPH.0) / (SLIP_MPH.1 - SLIP_MPH.0)).clamp(0.0, 1.0),
            wheels_down: r.wheels_on_ground as u8,
            listener: Listener { pos: cam.pos, right: cam.basis[0], vel: [0.0; 3] },
            listener_forward: cam.basis[2],
            countdown,
            racing,
            finished,
            lap,
            laps,
            lap_progress,
            place,
            car_pos: [t.origin.x, t.origin.y, t.origin.z],
            gas: throttle,
            brake: sim.car.sim.input.p18,
            steer: sim.car.sim.input.steer,
            reverse: r.forward_mph < -1.0,
            tyres: self.tyres(s),
            ai_cars: Self::ai_fx(s),
            wheel_min: sim.car.sim.wheels.iter().map(|w| wheel_mph(w.spin, w.extra_spin)).fold(200.0, f32::min),
            wheel_max: sim.car.sim.wheels.iter().map(|w| wheel_mph(w.spin, w.extra_spin)).fold(0.0, f32::max),
            camera: match s.chase.kind {
                ss_camera::camera_set::PlayerCameraKind::Chase => 0,
                ss_camera::camera_set::PlayerCameraKind::Bumper => 1,
                ss_camera::camera_set::PlayerCameraKind::Bonnet => 2,
            },
            impacts,
            cues,
            events: self.swooshes.update([t.origin.x, t.origin.y, t.origin.z], r.speed_mph * 0.44704),
        })
    }
}

/// Every `sound_name` of the audio entries of a powerplay library (the keys of [`ss_audio::game::SoundSet::named`], hashed with `name_id`).
pub fn powerplay_sound_names(lib: &ss_powerplay::library::Library) -> Vec<String> {
    let mut v: Vec<String> = lib.timelines.values().flat_map(|t| t.effects.iter().filter(|e| e.kind == 8)).flat_map(|e| e.extra.iter().filter(|n| n.name == "Audio")).filter_map(|n| n.attr("sound_name").map(str::to_owned)).collect();
    v.sort();
    v.dedup();
    v
}

/// `Supercar_States.xml` numbers (docs/42 section 1.4), used when a car's bundle cannot be read.
fn fallback_table() -> GearTable {
    let g = |lo, hi, sl, sh| ss_audio::engine::Gear { rpm_low_entry: lo, rpm_high_exit: hi, speed_low: sl, speed_high: sh };
    GearTable { gears: vec![g(1000.0, 5950.0, 0.0, 40.0), g(4100.0, 5900.0, 40.0, 80.0), g(4300.0, 5900.0, 80.0, 110.0), g(4700.0, 5900.0, 110.0, 400.0)], idle_rpm: 1000.0, limiter_rpm: 6000.0, slew_rpm_per_s: 6000.0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn car_names_map_to_tonic_types() {
        assert_eq!((car_type("musclecar_12"), car_type("supercar_04"), car_type("truck_03"), car_type("hypercar2_07")), ("muscle", "supercar", "truck", "hypercar"));
    }

    #[test]
    fn bundle_lists_its_files() {
        let x = r#"<Bundle><File1 Filename="../_CarTypeSpecific/Engine_States.xml"/><File3 Filename="../_CarSpecific/Muscle_14_Specific.xml"/></Bundle>"#;
        assert_eq!(bundle_files(x), ["_cartypespecific/engine_states.xml", "_carspecific/muscle_14_specific.xml"]);
    }
}
