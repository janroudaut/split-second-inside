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
    pub dist: f32,
    pub height: f32,
}

pub struct Layer {
    pub pp: Powerplays,
    draws: HashMap<String, Draw>,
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
        let mut mats: HashMap<usize, Materials> = HashMap::new();
        let mut draws = HashMap::new();
        let mut missing = Vec::new();
        for path in paths {
            let h = ss_level::names::hash(&path);
            let Some((ai, e)) = pps.iter().enumerate().find_map(|(i, p)| find(p.entries(), h).filter(|e| e.stored > 0).map(|e| (i, e))) else {
                missing.push(path);
                continue;
            };
            let Some(d) = pps[ai].read(e) else { continue };
            let Ok(m) = Model::parse(&d) else { continue };
            let StreamLoc::Internal(s) = m.stream_loc(&d) else { continue };
            let lib_m = mats.entry(ai).or_insert_with(|| Materials::from_ark(pps[ai]));
            let mut scene = Scene::new(device, queue);
            let bones = lib.system_for_model(&path).and_then(|i| lib.pack.systems[i].skeleton.as_ref()).map_or(0, |k| k.bones.len());
            if bones > 0 {
                scene.set_deform_points(device, queue, &vec![[0.0; 4]; 3 * bones]);
            }
            scene.set_engine_constant("gbuffer_MotionID", &[[1.0, 0.0, 0.0, 0.0]]);
            scene.set_engine_constant("sslighting_reflectionConstants", &[[1.0, 1.0, 0.0, 0.0]]);
            let rep = scene.add_model_textured(device, Some((queue, &tex)), &m, &d[s..], &[lib_m], 1).await;
            if rep.draws == 0 {
                continue;
            }
            scene.finish();
            scene.no_cull = true;
            draws.insert(path, Draw { scene, bones, model: ss_scene::scene::IDENTITY, visible: false });
        }
        let w = lib.defs[def].world[3];
        let mut pp = Powerplays::new(lib);
        pp.decider.switches.always_triggerable = true;
        Ok(Layer { pp, draws, def, site: w, started: false, missing_models: missing, audio: Vec::new(), drive: std::env::var("SS_PP_DRIVE").ok().and_then(|v| v.parse().ok()), fx: if crate::fx::Fx::from_env() { crate::fx::PpFx::new(a, crate::fx::light_of(a, level, subtrack)) } else { None } })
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
        Some(Vehicle { index: 0, position: [ph.center[0] + away, ph.center[1], ph.center[2]], player: true, power: 100.0, l1: true, l2: true })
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
        let out = self.pp.step(world, vehicles, dynamic);
        if std::env::var_os("SS_PP_LOG").is_some() {
            for f in &out.fired {
                let t = &self.pp.lib.triggers[f.trigger];
                eprintln!("tick {}: trigger {} starts {} ({} timelines named, power spent {})", self.pp.runner.ticks, t.id, self.pp.lib.defs[f.def].name, t.timelines.len(), out.spent);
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
        for p in out.pieces.iter().filter(|p| p.visible) {
            let Some(d) = self.draws.get_mut(&p.model) else { continue };
            d.visible = true;
            d.model = p.placement.to_row_major_4x4();
            if !p.palette.is_empty() && d.bones > 0 {
                d.scene.write_deform_points(queue, &rows(&p.palette, d.bones));
            }
        }
    }

    pub fn place(&self, queue: &wgpu::Queue, cam: &Camera) {
        for d in self.draws.values().filter(|d| d.visible) {
            d.scene.set_camera_model(queue, cam, &d.model);
        }
    }

    pub fn scenes<'a>(&'a self, cam: &'a Camera) -> impl Iterator<Item = (&'a Scene, &'a Camera)> {
        self.draws.values().filter(|d| d.visible).map(move |d| (&d.scene, cam))
    }

    /// The player's car as the decision sees it. Stand-ins: the race has no power bar and no trigger buttons yet, so the bar is full and both buttons are held;
    /// `Layer::load` also sets `always_triggerable` because the slice has no rival to be a victim.
    pub fn player_vehicle(t: &crate::sim::Tick) -> Vehicle {
        Vehicle { index: 0, position: [t.origin.x, t.origin.y, t.origin.z], player: true, power: 100.0, l1: true, l2: true }
    }

    /// A camera 45 m from the site looking at it, for inspecting the powerplay (offscreen frames).
    pub fn camera(&self, base: &ss_camera::Camera, yaw_deg: f32, dist: f32, height: f32) -> ss_camera::Camera {
        let (s, c) = yaw_deg.to_radians().sin_cos();
        let target = [self.site[0], self.site[1] + 8.0, self.site[2]];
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
