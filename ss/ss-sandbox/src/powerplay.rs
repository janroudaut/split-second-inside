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
            if std::env::var_os("SS_PP_DEBUG").is_some() {
                eprintln!("model {path}: draws {} passes {:?} failures {:?} constants {:?}", scene.draw_count(), scene.pass_counts(), scene.failures().take(2).collect::<Vec<_>>(), scene.engine_constants());
            }
            draws.insert(path, Draw { scene, bones, model: ss_scene::scene::IDENTITY, visible: false });
        }
        let w = lib.defs[def].world[3];
        Ok(Layer { pp: Powerplays::new(lib), draws, def, site: w, started: false, missing_models: missing })
    }

    pub fn draws_len(&self) -> usize {
        self.draws.len()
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
        if std::env::var_os("SS_PP_DEBUG").is_some() && self.pp.runner.ticks % 60 == 1 {
            let drawn = out.pieces.iter().filter(|p| p.visible && self.draws.contains_key(&p.model)).count();
            eprintln!("powerplay tick {} pieces {} visible {} drawable {drawn} events {}", self.pp.runner.ticks, out.pieces.len(), out.pieces.iter().filter(|p| p.visible).count(), out.events.len());
        }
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

    /// The player's car as the trigger rules see it: the button held and enough power (the race has no power bar yet, docs/46 section 6).
    pub fn player_vehicle(t: &crate::sim::Tick) -> Vehicle {
        let [x, y, z, w] = t.rot;
        let forward = [2.0 * (x * z + y * w), 2.0 * (y * z - x * w), 1.0 - 2.0 * (x * x + y * y)];
        Vehicle { position: [t.origin.x, t.origin.y, t.origin.z], forward, speed: t.report.speed_mph, player: true, last_lap: false, power: 3, button: true }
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
