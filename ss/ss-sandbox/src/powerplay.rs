//! Powerplays in the slice (docs/46 section 8): a layer that runs the powerplay system of the subtrack on the physics world of the sim and
//! draws the animated models. Off by default: without it the replay files are unchanged.
use crate::archives::Archives;
use crate::textures::Textures;
use ss_assets::ark::{find, ArkSource};
use ss_assets::model::{Model, StreamLoc};
use ss_level::description::LevelArchives;
use ss_materials::Library as Materials;
use ss_physics::{BodyId, World};
use ss_powerplay::effects::Powerplays;
use ss_powerplay::library::{timeline_path, Library};
use ss_powerplay::pose::Affine;
use ss_powerplay::trigger::Vehicle;
use ss_scene::{Camera, Scene};
use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;

/// m/s per mph.
const MPH: f32 = 0.44704;

struct Draw {
    scene: Scene,
    /// Bones of the animated system: the matrix texture has three texels per bone.
    bones: usize,
    model: [f32; 16],
    visible: bool,
}

/// Three texels per bone, the rows of its 3x4 matrix: `dp4(row, (p, 1))` is one component of the skinned position (the vertex shader of the animated models).
fn rows(palette: &[Affine], bones: usize) -> Vec<[f32; 4]> {
    (0..bones)
        .flat_map(|b| {
            let m = palette.get(b).copied().unwrap_or(Affine::IDENTITY);
            (0..3).map(move |k| [m.rot[0][k], m.rot[1][k], m.rot[2][k], m.t[k]])
        })
        .collect()
}

/// How the offscreen frames look at the powerplay: the tick it starts and the camera around its site.
#[derive(Clone, Copy, Debug)]
pub struct View {
    pub at_tick: u64,
    pub yaw: f32,
    /// 0 keeps the car's own camera.
    pub dist: f32,
    pub height: f32,
}

/// A pre model of the info file: shown from the start, replaced for good once a timeline entry draws the same model.
struct Placed {
    draw: Draw,
    model: String,
}

pub struct Layer {
    pub pp: Powerplays,
    draws: HashMap<String, Draw>,
    /// Draw keys of each model path: a static pre or post model is stored once per light rig (`<stem><k>.model`), the rig of the race being `k`.
    parts: HashMap<String, Vec<String>>,
    /// Pre models of `<level>_powerplayInfo.dat` at the site of the definition (subtrack bit set), one scene per record.
    placed: Vec<Placed>,
    swapped: BTreeSet<String>,
    /// Definition run by [`Layer::trigger`].
    pub def: usize,
    pub site: [f32; 3],
    pub started: bool,
    pub missing_models: Vec<String>,
    /// Particle entries of the timelines (docs/48 section 7); on with `SS_FX`.
    pub fx: Option<crate::fx::PpFx>,
    /// Audio entries (kind 8) that became active in the last [`Layer::tick`]; drained by the sound feed.
    pub audio: Vec<ss_audio::feed::Cue>,
    /// `SS_PP_DRIVE=<tick>` (offscreen): from that tick a car sits in the trigger volume of the definition, so the powerplay starts through the decision chain; before it the car is 500 m away.
    pub drive: Option<u64>,
    /// Systems standing before their powerplay starts (docs/46 section 9), with the draw of each; a model whose timeline plays is released.
    rest: Option<(ss_powerplay::rest::Rest, Vec<(String, Draw)>, bool)>,
    /// Open racing line the standing bodies must carry (every powerplay stands, `Sim::attach_rest` with `None`).
    rest_line: Option<Vec<([f32; 3], [f32; 3])>>,
    /// Only the standing systems: no trigger, no timeline (a race that wants the deck and not the powerplays).
    pub passive: bool,
    /// A race of AI cars whose drivers fire the powerplays themselves ([`Layer::enable_race`], docs/46 section 5.12).
    pub drivers: Option<crate::pp_race::Drivers>,
    /// Requests of the last tick that became timelines.
    pub last_fired: Vec<ss_powerplay::trigger::Fired>,
}

fn find_any(pps: &[&dyn ArkSource], path: &str) -> bool {
    let h = ss_level::names::hash(path);
    pps.iter().any(|p| find(p.entries(), h).is_some_and(|e| e.stored > 0))
}

#[allow(clippy::too_many_arguments)]
async fn load_draw(device: &wgpu::Device, queue: &wgpu::Queue, pps: &[&dyn ArkSource], tex: &Textures<'_>, mats: &mut HashMap<usize, Materials>, lib: &Library, path: &str) -> Option<Draw> {
    let h = ss_level::names::hash(path);
    let (ai, e) = pps.iter().enumerate().find_map(|(i, p)| find(p.entries(), h).filter(|e| e.stored > 0).map(|e| (i, e)))?;
    let d = pps[ai].read(e)?;
    let m = Model::parse(&d).ok()?;
    let StreamLoc::Internal(s) = m.stream_loc(&d) else { return None };
    let lib_m = mats.entry(ai).or_insert_with(|| Materials::from_ark(pps[ai]));
    let mut scene = Scene::new(device, queue);
    let bones = lib.system_for_model(path).and_then(|i| lib.pack.systems[i].skeleton.as_ref()).map_or(0, |k| k.bones.len());
    if bones > 0 {
        scene.set_deform_points(device, queue, &vec![[0.0; 4]; 3 * bones]);
    }
    scene.set_engine_constant("gbuffer_MotionID", &[[1.0, 0.0, 0.0, 0.0]]);
    scene.set_engine_constant("sslighting_reflectionConstants", &[[1.0, 1.0, 0.0, 0.0]]);
    let rep = scene.add_model_textured(device, Some((queue, tex)), &m, &d[s..], &[lib_m], 1).await;
    if rep.draws == 0 {
        return None;
    }
    scene.finish();
    scene.no_cull = true;
    Some(Draw { scene, bones, model: ss_scene::scene::IDENTITY, visible: false })
}

fn models_of(lib: &Library, timeline: &str, out: &mut BTreeSet<String>, seen: &mut BTreeSet<String>) {
    if !seen.insert(timeline.to_owned()) {
        return;
    }
    let Some(tl) = lib.timelines.get(timeline) else { return };
    for e in &tl.effects {
        match e.kind {
            5 => {
                out.insert(ss_level::names::model_path(&e.name));
            }
            4 => models_of(lib, &timeline_path(&e.name), out, seen),
            _ => {}
        }
    }
}

/// The `Audio` node of a started audio entry: event path in `sound_name`, radii of the 3D law, position of the entry.
pub fn audio_cue(lib: &Library, e: &ss_powerplay::runner::Event) -> Option<ss_audio::feed::Cue> {
    let ss_powerplay::runner::Event::Start { kind: 8, timeline, entry, placement, .. } = e else { return None };
    let node = lib.timelines.get(timeline)?.effects.get(*entry)?.extra.iter().find(|n| n.name == "Audio")?;
    let num = |k: &str| node.attr(k).and_then(|v| v.parse::<f32>().ok());
    Some(ss_audio::feed::Cue { name_id: ss_audio::feed::name_id(node.attr("sound_name")?), pos: placement.t, inner: num("inner_radius")?, outer: num("outer_radius")? })
}

impl Layer {
    /// Names of the definitions of `subtrack` that have timelines: what [`Layer::load`] can be asked for.
    pub fn names(a: &Archives<'_>, pps: &[&dyn ArkSource], level: &str, subtrack: char) -> Result<Vec<String>, String> {
        let la = LevelArchives { name: level, main: a.main, stream: a.stream, powerplays: pps.to_vec(), resident: Some(a.resident) };
        let lib = Library::build(&la, subtrack)?;
        Ok(lib.defs.iter().filter(|d| !d.timelines.is_empty()).map(|d| d.name.clone()).collect())
    }

    /// Loads the library of `subtrack` and the models of the first definition whose name contains `only`.
    pub async fn load(device: &wgpu::Device, queue: &wgpu::Queue, a: &Archives<'_>, pps: &[&dyn ArkSource], level: &str, subtrack: char, only: &str) -> Result<Layer, String> {
        let la = LevelArchives { name: level, main: a.main, stream: a.stream, powerplays: pps.to_vec(), resident: Some(a.resident) };
        let lib = Arc::new(Library::build(&la, subtrack)?);
        let needle = only.to_ascii_lowercase();
        let def = lib.defs.iter().position(|d| d.name.to_ascii_lowercase().contains(&needle) && !d.timelines.is_empty()).ok_or_else(|| format!("no powerplay named like {only:?} in {level} {subtrack}"))?;
        let (mut paths, mut seen) = (BTreeSet::new(), BTreeSet::new());
        for t in &lib.defs[def].timelines {
            models_of(&lib, &timeline_path(&t.name), &mut paths, &mut seen);
        }
        let tex = Textures::new(a);
        let rig = crate::rig::Rig::index_for(a, level, subtrack.to_ascii_uppercase()).unwrap_or(0);
        let mut mats: HashMap<usize, Materials> = HashMap::new();
        let mut draws = HashMap::new();
        let mut missing = Vec::new();
        let mut parts: HashMap<String, Vec<String>> = HashMap::new();
        let total = paths.len();
        for (n, path) in paths.into_iter().enumerate() {
            crate::progress::say(&format!("powerplay models {n}/{total}"));
            crate::progress::yield_now().await;
            let stem = path.strip_suffix(".model").unwrap_or(&path);
            let found: Vec<String> = [path.clone(), format!("{stem}{rig}.model")].into_iter().filter(|p| find_any(pps, p)).take(1).collect();
            if found.is_empty() {
                missing.push(path);
                continue;
            }
            for key in found {
                let Some(draw) = load_draw(device, queue, pps, &tex, &mut mats, &lib, &key).await else { continue };
                parts.entry(path.clone()).or_default().push(key.clone());
                draws.insert(key, draw);
            }
        }
        let w = lib.defs[def].world[3];
        let mut placed = Vec::new();
        for m in la.file(&ss_level::names::LevelFile::PowerplayInfo).and_then(|b| ss_level::powerplay::parse_info(&b).ok()).unwrap_or_default() {
            let at_site = (0..3).all(|k| (m.position[k] - w[k]).abs() < 1.0);
            if !m.pre || !at_site || m.subtrack_mask >> (subtrack as u32 - 'a' as u32) & 1 == 0 {
                continue;
            }
            let stem = format!("powerplays/animations/{level}/pre/{}", m.stem().to_ascii_lowercase());
            for k in [format!("{stem}.model"), format!("{stem}{rig}.model")].into_iter().filter(|p| find_any(pps, p)).take(1) {
                let Some(mut draw) = load_draw(device, queue, pps, &tex, &mut mats, &lib, &k).await else { continue };
                let r = m.rotation;
                draw.model = [r[0][0], r[0][1], r[0][2], 0.0, r[1][0], r[1][1], r[1][2], 0.0, r[2][0], r[2][1], r[2][2], 0.0, m.position[0], m.position[1], m.position[2], 1.0];
                placed.push(Placed { draw, model: format!("{stem}.model") });
            }
        }
        let mut pp = Powerplays::new(lib);
        pp.decider.switches.always_triggerable = true;
        Ok(Layer { pp, draws, parts, placed, swapped: BTreeSet::new(), def, site: w, started: false, missing_models: missing, audio: Vec::new(), drive: std::env::var("SS_PP_DRIVE").ok().and_then(|v| v.parse().ok()), rest: None, rest_line: None, passive: false, drivers: None, last_fired: Vec::new(), fx: if crate::fx::Fx::from_env() { crate::fx::PpFx::new(a, crate::fx::light_of(a, level, subtrack)) } else { None } })
    }

    /// Stands the animated systems of the powerplays (all, or those whose name contains `only`) in the race: drawn at the first pose of their clips, their
    /// bodies added to the world at the first tick, released when their timeline plays (docs/46 section 9).
    pub async fn load_rest(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, a: &Archives<'_>, pps: &[&dyn ArkSource], level: &str, subtrack: char, only: Option<&str>) {
        let lib = self.pp.lib.clone();
        let needle = only.map(str::to_ascii_lowercase);
        let rest = ss_powerplay::rest::Rest::pieces(&lib, (0..lib.defs.len()).filter(|&i| needle.as_ref().is_none_or(|n| lib.defs[i].name.to_ascii_lowercase().contains(n))));
        let tex = Textures::new(a);
        let rig = crate::rig::Rig::index_for(a, level, subtrack.to_ascii_uppercase()).unwrap_or(0);
        let mut mats: HashMap<usize, Materials> = HashMap::new();
        let mut draws = Vec::new();
        for p in &rest.pieces {
            let stem = p.model.strip_suffix(".model").unwrap_or(&p.model);
            let Some(key) = [p.model.clone(), format!("{stem}{rig}.model")].into_iter().find(|k| find_any(pps, k)) else { continue };
            let Some(mut draw) = load_draw(device, queue, pps, &tex, &mut mats, &lib, &key).await else { continue };
            draw.model = p.placement.to_row_major_4x4();
            if draw.bones > 0 {
                draw.scene.write_deform_points(queue, &rows(&p.palette, draw.bones));
            }
            draw.visible = true;
            draws.push((p.model.clone(), draw));
        }
        self.rest_line = only.is_none().then(|| crate::sim::open_racing_line(a, level, subtrack).unwrap_or_default());
        self.rest = Some((rest, draws, false));
    }

    pub fn draws_len(&self) -> usize {
        self.draws.len()
    }

    /// The scripted car of `SS_PP_DRIVE` at `tick`: out of reach, then inside the first trigger volume that names the definition.
    pub fn driven_vehicle(&self, tick: u64) -> Option<Vehicle> {
        let t0 = self.drive?;
        let lib = &self.pp.lib;
        let id = lib.defs[self.def].id_crc;
        let ph = self.pp.triggers.phantoms.iter().find(|p| lib.triggers[p.trigger].powerplay_id_crc == id)?;
        let away = if tick >= t0 { 0.0 } else { 500.0 };
        Some(Vehicle { index: 0, position: [ph.center[0] + away, ph.center[1], ph.center[2]], player: true, power: 100.0, l1: true, l2: true, ..Default::default() })
    }

    /// Starts the chosen powerplay as a trigger would (the debug key).
    pub fn trigger(&mut self) {
        if !self.started {
            self.pp.runner.start(self.def, &[]);
            self.started = true;
        }
    }

    /// One fixed tick on `world`; the animated models are posed for the render that follows.
    pub fn tick(&mut self, queue: &wgpu::Queue, world: &mut World, vehicles: &[Vehicle], dynamic: &[BodyId]) {
        if self.passive {
            if let Some((rest, _, added)) = self.rest.as_mut().filter(|r| !r.2) {
                let gaps = self.rest_line.as_ref().map(|l| crate::sim::racing_line_gaps(world, l));
                rest.add_bodies(world, &self.pp.lib);
                if let Some(g) = gaps {
                    rest.keep_carrying(world, &g, crate::sim::GAP_DEPTH_M);
                }
                *added = true;
            }
            return;
        }
        let out = self.pp.step(world, vehicles, dynamic);
        self.last_fired = out.fired.clone();
        if std::env::var_os("SS_PP_LOG").is_some() {
            for f in &out.fired {
                let t = &self.pp.lib.triggers[f.trigger];
                eprintln!("tick {}: trigger {} starts {} ({} timelines named)", self.pp.runner.ticks, t.id, self.pp.lib.defs[f.def].name, t.timelines.len());
            }
        }
        if let Some(f) = &mut self.fx {
            f.events(&out.events);
            f.step();
        }
        self.audio.extend(out.events.iter().filter_map(|e| audio_cue(&self.pp.lib, e)));
        for d in self.draws.values_mut() {
            d.visible = false;
        }
        self.swapped.extend(out.pieces.iter().map(|p| p.model.clone()));
        if let Some((rest, draws, added)) = &mut self.rest {
            if !*added {
                let gaps = self.rest_line.as_ref().map(|l| crate::sim::racing_line_gaps(world, l));
                rest.add_bodies(world, &self.pp.lib);
                if let Some(g) = gaps {
                    rest.keep_carrying(world, &g, crate::sim::GAP_DEPTH_M);
                }
                *added = true;
            }
            for p in &out.pieces {
                rest.release(world, &p.model);
                draws.retain(|(m, _)| *m != p.model);
            }
        }
        for p in &mut self.placed {
            p.draw.visible = !self.swapped.contains(&p.model);
        }
        for p in out.pieces.iter().filter(|p| p.visible) {
            let Some(keys) = self.parts.get(&p.model) else { continue };
            for k in keys {
                let Some(d) = self.draws.get_mut(k) else { continue };
                d.visible = true;
                d.model = p.placement.to_row_major_4x4();
                if !p.skin.is_empty() && d.bones > 0 {
                    d.scene.write_deform_points(queue, &rows(&p.skin, d.bones));
                }
            }
        }
    }

    /// Makes the layer the powerplay system of a race of AI cars: the drivers fire through the AI starter, their bars fill from the scoring sources,
    /// and [`Layer::tick_race`] replaces [`Layer::tick`]. The camera follows the site of the last powerplay that started.
    pub fn enable_race(&mut self, a: &Archives<'_>, ai_file: usize, laps: u32, sim: &mut crate::sim::Sim) -> Result<(), String> {
        let (logic, scoring, setting) = crate::pp_race::ai_setup(a, &self.pp.lib, ai_file)?;
        let ai = sim.ai.as_mut().ok_or("the sim has no AI cars")?;
        if let Some((state, mult)) = std::env::var("SS_PP_SEED").ok().and_then(|v| v.split_once(',').and_then(|(a, b)| Some((a.trim().parse().ok()?, b.trim().parse().ok()?)))) {
            ai.shared.rng.state = state;
            ai.shared.rng.mult = mult;
        }
        self.pp.decider.lane = Some(Arc::new(ai.shared.lane.clone()));
        self.pp.decider.switches.always_triggerable = false;
        self.pp.decider.ai = Some(logic);
        self.drivers = Some(crate::pp_race::Drivers::new(scoring, setting, laps, ai.cars.len() + 1));
        Ok(())
    }

    pub fn tick_race(&mut self, queue: &wgpu::Queue, sim: &mut crate::sim::Sim) {
        let Some(mut d) = self.drivers.take() else { return };
        if let Some((cars, dynamic)) = d.prepare(sim, &mut self.pp.decider) {
            self.tick(queue, &mut sim.level.world, &cars, &dynamic);
            let fired = self.last_fired.clone();
            d.finish(sim, &self.pp, &fired, &[]);
            if let Some(f) = fired.last() {
                self.def = f.def;
                self.site = self.pp.lib.defs[f.def].world[3];
            }
        }
        self.drivers = Some(d);
    }

    /// Feeds the packing constant of the rig's lighting stage to every model of the layer (the layer is loaded before the rig is known to it).
    pub fn set_packing(&self, k: f32) {
        for d in self.draws.values().chain(self.placed.iter().map(|p| &p.draw)).chain(self.rest.iter().flat_map(|r| r.1.iter().map(|x| &x.1))) {
            d.scene.set_engine_constant("sslighting_reflectionConstants", &[[k, 1.0, 0.0, 0.0]]);
        }
    }

    pub fn set_constants1(&self, v: &[[f32; 4]; 1]) {
        for d in self.draws.values().chain(self.placed.iter().map(|p| &p.draw)).chain(self.rest.iter().flat_map(|r| r.1.iter().map(|x| &x.1))) {
            d.scene.set_engine_constant("sslighting_constants1", v);
        }
    }

    pub fn place(&self, queue: &wgpu::Queue, cam: &Camera) {
        for d in self.draws.values().chain(self.placed.iter().map(|p| &p.draw)).chain(self.rest.iter().flat_map(|r| r.1.iter().map(|x| &x.1))).filter(|d| d.visible) {
            d.scene.set_camera_model(queue, cam, &d.model);
        }
    }

    pub fn scenes<'a>(&'a self, cam: &'a Camera) -> impl Iterator<Item = (&'a Scene, &'a Camera)> {
        self.draws.values().chain(self.placed.iter().map(|p| &p.draw)).chain(self.rest.iter().flat_map(|r| r.1.iter().map(|x| &x.1))).filter(|d| d.visible).map(move |d| (&d.scene, cam))
    }

    /// The player's car as the decision sees it. Stand-ins: the race has no power bar and no trigger buttons yet, so the bar is full and both buttons are held;
    /// `Layer::load` also sets `always_triggerable` because the slice has no rival to be a victim.
    pub fn player_vehicle(t: &crate::sim::Tick) -> Vehicle {
        Vehicle { index: 0, position: [t.origin.x, t.origin.y, t.origin.z], player: true, power: 100.0, l1: true, l2: true, speed: t.report.speed_mph * MPH, progress: None, ..Default::default() }
    }

    /// Gives the decision the AI track, so that the victims are those of the estimator `0x448fe0` (docs/46 section 5.5); a candidate then needs a
    /// victim: the stand-in `always_triggerable` is turned off.
    pub fn attach_lane(&mut self, lane: &ss_ai::lane::Lane) {
        if self.pp.decider.lane.is_none() {
            self.pp.decider.lane = Some(Arc::new(lane.clone()));
            self.pp.decider.switches.always_triggerable = false;
        }
    }

    /// The racers of a sim as the decision sees them: the player (racer 0, human, `player`) and the AI cars (racers `1 + i`); `None` when the sim has no AI.
    pub fn racers(sim: &crate::sim::Sim, player: Vehicle) -> Vec<Vehicle> {
        let (Some(ai), Some(track)) = (&sim.ai, &sim.track) else { return vec![player] };
        let speed = |c: &ss_driving::car::Car| {
            let v = sim.level.world.body(c.body).lin_vel;
            (v.x * v.x + v.y * v.y + v.z * v.z).sqrt()
        };
        let mut out = vec![Vehicle { progress: sim.race.as_ref().map(|r| r.distance(track)), ..player }];
        out.extend(ai.cars.iter().enumerate().map(|(i, c)| {
            let o = c.car.origin(&sim.level.world);
            Vehicle { index: i + 1, position: [o.x, o.y, o.z], player: false, speed: speed(&c.car), progress: Some(c.race.distance(track)), ..Default::default() }
        }));
        out
    }

    /// A camera 45 m from the site looking at it, for inspecting the powerplay (offscreen frames).
    pub fn camera(&self, base: &ss_camera::Camera, yaw_deg: f32, dist: f32, height: f32) -> ss_camera::Camera {
        let (s, c) = yaw_deg.to_radians().sin_cos();
        let at = std::env::var("SS_PP_AT").ok().and_then(|v| v.split(',').map(|x| x.trim().parse::<f32>().ok()).collect::<Option<Vec<_>>>()).filter(|v| v.len() == 3);
        let target = at.map_or([self.site[0], self.site[1] + 8.0, self.site[2]], |v| [v[0], v[1], v[2]]);
        let eye = [target[0] + dist * s, target[1] + height, target[2] + dist * c];
        let mut f = [target[0] - eye[0], target[1] - eye[1], target[2] - eye[2]];
        let n = f.iter().map(|x| x * x).sum::<f32>().sqrt();
        f = f.map(|x| x / n);
        let mut r = [f[2], 0.0, -f[0]];
        let rn = (r[0] * r[0] + r[2] * r[2]).sqrt().max(1e-6);
        r = r.map(|x| x / rn);
        let u = [f[1] * r[2] - f[2] * r[1], f[2] * r[0] - f[0] * r[2], f[0] * r[1] - f[1] * r[0]];
        ss_camera::Camera { pos: eye, basis: [r, u, f], fov: 0.9, near: 0.5, ..base.clone() }
    }
}
