//! The 3D layer behind a front-end screen (docs/47 section 2.6): the models of one `Layer` of `frontendmapv2.xml` placed in the shared world, seen from
//! one of the layer's camera viewpoints, with the surfaces named by `TextureSwap` replaced by pictures the caller supplies (a Bink frame, a Flash canvas).
//! Lit by nothing: the albedo target is shown (the front-end light set is not located, docs/47 section 2.6).
use crate::archives::entry;
use ss_assets::ark::{find, ArkSource};
use ss_assets::model::{Model, StreamLoc};
use ss_assets::texture::Sxet;
use ss_frontend::map::{mul, Layer, Mat, Model as MapModel, SwapKind};
use ss_materials::Library;
use crate::planar::{self, Planar};
use crate::rig::Rig;
use ss_scene::lighting::LightPass;
use ss_scene::pipeline::ShaderCache;
use ss_scene::{Camera, Scene, Targets, TextureLoader};
use std::collections::HashMap;
use std::rc::Rc;

/// Seconds a card takes to slide to its new slot **[inf]**.
const CARD_MOVE_S: f32 = 0.25;

/// Directory of the models and their texture banks (`Resident|UI/Frontend/Models/`, exe `0x458990`).
/// Wall-clock timer for the load logs; `Instant::now` panics on wasm32-unknown-unknown, where it reads zero.
struct Clock(Option<std::time::Instant>);

impl Clock {
    fn start() -> Clock {
        Clock((!cfg!(target_arch = "wasm32")).then(std::time::Instant::now))
    }

    fn secs(&self) -> f32 {
        self.0.map_or(0.0, |t| t.elapsed().as_secs_f32())
    }
}

pub const MODELS: &str = "ui/frontend/models/";

/// A DDS of one uncompressed A8R8G8B8 level, for a surface the engine fills at run time.
pub fn dds_bgra8(width: u32, height: u32, rgba: &[u8]) -> Vec<u8> {
    let mut d = vec![0u8; 128];
    let put = |d: &mut Vec<u8>, o: usize, v: u32| d[o..o + 4].copy_from_slice(&v.to_le_bytes());
    d[..4].copy_from_slice(b"DDS ");
    put(&mut d, 4, 124);
    put(&mut d, 8, 0x1007);
    put(&mut d, 12, height);
    put(&mut d, 16, width);
    put(&mut d, 28, 1);
    put(&mut d, 76, 32);
    put(&mut d, 80, 0x41);
    put(&mut d, 88, 32);
    put(&mut d, 92, 0x00ff_0000);
    put(&mut d, 96, 0x0000_ff00);
    put(&mut d, 100, 0x0000_00ff);
    put(&mut d, 104, 0xff00_0000);
    put(&mut d, 108, 0x1000);
    d.extend(rgba.chunks_exact(4).flat_map(|p| [p[2], p[1], p[0], p[3]]));
    d
}

/// The car of a front-end body path `vehicles/frontend/bodies/<car>/<car>`.
fn car_of(base: &str) -> Option<&str> {
    base.strip_prefix("vehicles/frontend/bodies/")?.split('/').next()
}

/// The model's own `SXET` bank first, then the shared one.
struct Bank {
    containers: Vec<Rc<(Vec<u8>, Sxet)>>,
    over: HashMap<u32, Vec<u8>>,
    pub missing: std::cell::Cell<usize>,
    pub missing_hashes: std::cell::RefCell<Vec<u32>>,
}

impl Bank {
    fn open(src: &dyn ArkSource, banks: &mut BankCache, base: &str, shared: bool, over: HashMap<u32, Vec<u8>>) -> Bank {
        let mut paths = vec![format!("{base}.textures")];
        if let Some(car) = car_of(base) {
            paths.extend([format!("vehicles/bodies/{car}/{car}.textures"), format!("vehicles/bodies/{car}/{car}_whls.textures"), "vehicles/generic/textures/generic.textures".into()]);
        }
        if shared {
            paths.push(format!("{MODELS}fe_merged.textures"));
        }
        let containers = paths.iter().filter_map(|p| banks.get(src, p)).collect();
        Bank { containers, over, missing: Default::default(), missing_hashes: Default::default() }
    }

    fn hash_of(&self, name: &str) -> Option<u32> {
        self.containers.iter().find_map(|c| c.1.names.iter().find(|n| n.1.eq_ignore_ascii_case(name)).map(|n| n.0))
    }
}

impl TextureLoader for Bank {
    fn dds(&self, hash: u32) -> Option<Vec<u8>> {
        if let Some(o) = self.over.get(&hash) {
            return Some(o.clone());
        }
        for c in &self.containers {
            let (d, s) = (&c.0, &c.1);
            if let Some(k) = s.entries.iter().position(|e| e.hash == hash) {
                if let Some(i) = s.image_of_entry(k) {
                    return Some(d[s.images[i].clone()].to_vec());
                }
            }
        }
        self.missing.set(self.missing.get() + 1);
        self.missing_hashes.borrow_mut().push(hash);
        None
    }
}

pub struct Item {
    pub name: String,
    pub file: String,
    pub inst: Inst,
    scene: Scene,
    /// (texture hash, swap) of the surfaces a caller can refill.
    swaps: Vec<(u32, ss_frontend::map::Swap)>,
    from: Mat,
    to: Mat,
    k: f32,
    hidden: bool,
}

impl Item {
    fn world(&self) -> Mat {
        let k = self.k.clamp(0.0, 1.0);
        let k = k * k * (3.0 - 2.0 * k);
        std::array::from_fn(|i| self.from[i] + (self.to[i] - self.from[i]) * k)
    }
}

/// What every layer shares: the material library and the translated shaders (a bytecode is translated once for the whole front-end).
pub struct Loader {
    lib: Library,
    shaders: ShaderCache,
    banks: BankCache,
    /// The front-end light rig `lightrigs/timeofday_01` and the lighting stage; `None` draws the albedo.
    light: Option<Rc<(LightPass, Rig)>>,
    /// `ui/frontend/params/postprocess.params` and `postprocessdb.params`.
    post_files: Option<Rc<(ss_assets::params::Params, ss_assets::params::Params)>>,
    /// `UI/Serialised/Render/Reflection` of `ui/frontend/params/uitweaks.params`.
    reflection: planar::Tweaks,
}

/// The post-process state of a layer: the integer under its name in `UI/Frontend/PostProcessingDatabase` (1 to 15) names `Frontend NN`; 0 is none.
pub fn post_state(db: &ss_assets::params::Params, layer: &str) -> Option<String> {
    let n = crate::rig::get(db, crate::post::FRONTEND_DB, layer)? as u32;
    (1..=15).contains(&n).then(|| format!("Frontend {n:02}"))
}

/// The light rig of the front-end: `0x4630f0` passes `timeofday_01` with the directory `UI/Frontend/Models`, which `lightrigs/<name>/<name>.params` follows.
pub const RIG: &str = "ui/frontend/models/lightrigs/timeofday_01/timeofday_01.params";

/// Texture banks read and parsed once (the shared bank is several megabytes and every instance opens it).
#[derive(Default)]
struct BankCache(HashMap<String, Option<Rc<(Vec<u8>, Sxet)>>>);

impl BankCache {
    fn get(&mut self, src: &dyn ArkSource, path: &str) -> Option<Rc<(Vec<u8>, Sxet)>> {
        self.0.entry(path.to_string()).or_insert_with(|| entry(src, path).and_then(|d| Some(Rc::new((d.clone(), Sxet::parse(&d).ok()?))))).clone()
    }
}

impl Loader {
    pub fn new(resident: &dyn ArkSource) -> Loader {
        let reflection = entry(resident, "ui/frontend/params/uitweaks.params").map_or(planar::Tweaks::EXE_DEFAULTS, |d| planar::Tweaks::from_params(&ss_assets::params::parse(&d)));
        Loader { lib: Library::from_ark(resident), shaders: ShaderCache::default(), banks: BankCache::default(), light: None, post_files: Self::post_files(resident), reflection }
    }

    fn post_files(resident: &dyn ArkSource) -> Option<Rc<(ss_assets::params::Params, ss_assets::params::Params)>> {
        let p = |n: &str| entry(resident, n).map(|d| ss_assets::params::parse(&d));
        Some(Rc::new((p("ui/frontend/params/postprocess.params")?, p("ui/frontend/params/postprocessdb.params")?)))
    }

    /// Builds the lighting stage from the front-end rig (skipped when `SS_FE_UNLIT` is set or the rig is missing).
    pub async fn with_light(mut self, device: &wgpu::Device, queue: &wgpu::Queue, resident: &dyn ArkSource) -> Loader {
        if std::env::var_os("SS_FE_UNLIT").is_some() {
            return self;
        }
        if let Some(d) = entry(resident, RIG) {
            let rig = Rig::from_params("timeofday_01".into(), &ss_assets::params::parse(&d));
            if std::env::var_os("SS_FE_TIME").is_some() {
                eprintln!("{rig:#?}");
            }
            self.light = crate::visual::load_lighting(device, queue, resident, &rig, std::env::var_os("SS_FE_SHADOW").is_some()).await.ok().map(Rc::new);
        }
        self
    }
}

#[derive(Default, Debug, Clone)]
pub struct Stats {
    pub models: usize,
    pub not_found: Vec<String>,
    pub draws: usize,
    pub build_errors: usize,
    pub first_error: Option<String>,
    pub missing_textures: usize,
    /// (model file, texture name, found in the model's bank) per applied swap.
    pub swaps: Vec<(String, String, bool)>,
}

pub struct Layer3d {
    pub items: Vec<Item>,
    pub stats: Stats,
    pub targets: Targets,
    resolve: crate::visual::Resolve,
    post: Option<std::cell::RefCell<crate::post::Post>>,
    format: wgpu::TextureFormat,
    light: Option<Rc<(LightPass, Rig)>>,
    /// The floor reflection of the layer (`None` when the layer has no `reflection` placeholder or no light rig).
    planar: Option<Planar>,
    /// The sun's cascaded shadow map, off unless `SS_FE_SHADOW` is set: the original capture shows no shadow under the car.
    shadow: Option<ss_scene::shadow::ShadowTargets>,
    /// `water_scene_copy` (`0x455700`): the lit colour before the forward phase, the refraction source of the glass; the size it was loaded at.
    water_copy: wgpu::Texture,
}

/// The plane of a layer's `reflection` placeholder (`0x465930` on the placeholder object; the placeholders are already in world coordinates, like the car's).
pub fn reflection_plane(layer: &Layer) -> Option<[f32; 4]> {
    layer.placeholder("reflection").map(|p| planar::plane_of(&p.transform))
}

/// Pictures for the swapped surfaces: `(model file, texture name)` to RGBA and size; the closure is asked once per swap of the layer.
pub type Feed<'a> = &'a dyn Fn(&Inst, &ss_frontend::map::Swap) -> Option<(u32, u32, Vec<u8>)>;

/// A model to draw: the map's model with its world matrix; `card` is the item index of a `DynamicMenu` instance.
#[derive(Clone)]
pub struct Inst {
    pub model: MapModel,
    pub world: Mat,
    pub card: Option<usize>,
    /// `parent * layer` of a map model whose local matrix can be animated (`anim*`); `None` for cards and the car.
    pub parent: Option<Mat>,
    /// Archive path without extension: `ui/frontend/models/<file>` for map models, `vehicles/frontend/bodies/<car>/<car>` for a car.
    pub base: String,
}

/// Every model of `layer` plus the cards of its `MediaModuleBehaviour` menu: `cards` items, item `selected` at the `selected` slot, the items after it
/// at `right` and the following slots, the items before it at `left` and the preceding ones **[inf]** (the slot step is not read: x and y of the
/// distance between `selected` and the first side slot, repeated).
pub fn instances(layer: &Layer, cards: usize, selected: usize) -> Vec<Inst> {
    let mut v: Vec<Inst> = layer.placed().into_iter().map(|p| Inst { model: p.model.clone(), world: p.world, card: None, parent: Some(p.parent), base: format!("{MODELS}{}", p.model.file.to_ascii_lowercase()) }).collect();
    for m in &layer.menus {
        let Some(t) = &m.template else { continue };
        let slot = |n: &str| m.slots.iter().find(|s| s.0 == n).map(|s| s.1);
        let (Some(sel), Some(right)) = (slot("selected"), slot("right")) else { continue };
        let left = slot("left").unwrap_or(sel);
        for i in 0..cards {
            let k = i as i64 - selected as i64;
            let mut at = if k == 0 {
                sel
            } else if k > 0 {
                let mut r = right;
                for c in 0..2 {
                    r[12 + c] += (k - 1) as f32 * (right[12 + c] - sel[12 + c]);
                }
                r
            } else {
                let mut r = left;
                for c in 0..2 {
                    r[12 + c] += (-k - 1) as f32 * (left[12 + c] - sel[12 + c]);
                }
                r
            };
            if (k > 0 && k as usize > m.max_right) || (k < 0 && (-k) as usize > m.max_left) {
                at[12] = f32::MAX;
            }
            if at[12] == f32::MAX {
                continue;
            }
            let world = mul(&mul(&t.local, &at), &layer.world);
            v.push(Inst { model: t.clone(), world, card: Some(i), parent: None, base: format!("{MODELS}{}", t.file.to_ascii_lowercase()) });
        }
    }
    v
}

/// The car of the vehicle-select screen: `vehicles/frontend/bodies/<car>/<car>.model` at the layer's `car` placeholder **[inf]** (the exe formats
/// `frontend/bodies/%s/%s.model`; that the placeholder is the car's matrix is read from its name only).
pub fn car_instance(layer: &Layer, car: &str) -> Option<Inst> {
    let ph = layer.placeholder("car")?;
    let model = MapModel { name: car.to_string(), file: car.to_string(), anim_axis: 0, anim_speed: 0.0, arc_angle: 0.0, oscillator: false, local: ss_frontend::map::IDENTITY, swaps: Vec::new(), children: Vec::new() };
    Some(Inst { model, world: ph.transform, card: None, parent: None, base: format!("vehicles/frontend/bodies/{car}/{car}") })
}

/// The pass of the glass shards' `ss_water` key: `Water`, with the scene copy bound (docs/47); `SS_FE_WATER` = `alpha`, `decal_add`, `opaque`, `none` keep the old stand-ins.
fn water_pass() -> Option<ss_scene::Pass> {
    match std::env::var("SS_FE_WATER").as_deref() {
        Ok("none") => None,
        Ok("opaque") => Some(ss_scene::Pass::Opaque),
        Ok("decal_add") => Some(ss_scene::Pass::DecalAdd),
        Ok("alpha") => Some(ss_scene::Pass::Alpha),
        _ => Some(ss_scene::Pass::Water),
    }
}

/// Read as sRGB because the floor measures so; no exe flag was found for it (docs/47, X30).
const SRGB_SAMPLERS: [&str; 1] = ["PodReflection_diff_spec_0_diffuse"];

/// Race number of the front-end car: the default of `0x484740` (`mov esi, 0x63`) outside a race, with no vehicle record.
const FE_RACE_NUMBER: i32 = 99;

/// Fixed exposure of the lit front-end picture (`SS_FE_EXPOSURE`).
fn exposure() -> f32 {
    std::env::var("SS_FE_EXPOSURE").ok().and_then(|v| v.parse().ok()).unwrap_or(0.5)
}

/// The globals the exe's per-frame writer `0x88ac50` feeds to the models that are not cars (`/ambience`, not `/ambience_vehicle`); `sslighting_constants2` and `_default` stay 0.
fn lighting_constants(scene: &Scene, r: &Rig) {
    let v4 = |c: [f32; 3]| [c[0], c[1], c[2], 0.0];
    let [amb, sky, ground] = r.ambience;
    scene.set_engine_constant("ss_deferred_gbuffer_globalFace", &[[1.0, 0.0, 0.0, 0.0]]);
    scene.set_engine_constant("sslighting_ambient", &[v4(amb)]);
    scene.set_engine_constant("sslighting_sky", &[v4(sky)]);
    scene.set_engine_constant("sslighting_ground", &[v4(ground)]);
    scene.set_engine_constant("sslighting_diffuse2", &[v4(r.kicker.0)]);
    scene.set_engine_constant("sslighting_light_dir2", &[v4(r.kicker.1)]);
    scene.set_engine_constant("sslighting_specular", &[v4(r.light.specular)]);
    scene.set_engine_constant("sslighting_light_dir", &[v4(r.light.travel)]);
    scene.set_engine_constant("sslighting_light_dir_spec", &[v4(r.light.travel_spec)]);
}

/// The car's environment rendered from the front-end `ReflectionMap`: `0x7a2dd0` loads the `Environments/<Env>` model only (its skydome path is the literal
/// `REMOVE_ME`); `SS_FE_ENV` = `sky` or `both` are measurement switches.
async fn front_env(device: &wgpu::Device, queue: &wgpu::Queue, resident: &dyn ArkSource, loader: &mut Loader, scene: &mut Scene, rig: &Rig, car: &Mat, mode: &str) {
    let root = "ui/frontend/models/reflectionmap";
    let r = &rig.reflection;
    let mut one = |dir: &str, name: &str| {
        let base = format!("{root}/{dir}/{}", name.to_ascii_lowercase());
        let bank = Bank::open(resident, &mut loader.banks, &base, false, HashMap::new());
        (base, bank)
    };
    let (env_base, env_bank) = one("environments", &r.env);
    let (sky_base, sky_bank) = one("skydomes", &r.skydome);
    let env = if mode == "sky" { None } else { crate::envmap::load(device, queue, resident, &env_bank, &loader.lib, &format!("{env_base}.model")).await };
    let sky = if mode == "env" { None } else { crate::envmap::load(device, queue, resident, &sky_bank, &loader.lib, &format!("{sky_base}.model")).await };
    let Some(map) = crate::envmap::EnvMap::from_scenes(device, env, sky, None, r) else { return };
    let rows = [0, 4, 8].map(|k| {
        let v = [car[k], car[k + 1], car[k + 2]];
        let n = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt().max(1e-12);
        v.map(|x| x / n)
    });
    let rigid = [rows[0][0], rows[0][1], rows[0][2], 0.0, rows[1][0], rows[1][1], rows[1][2], 0.0, rows[2][0], rows[2][1], rows[2][2], 0.0, 0.0, 0.0, 0.0, 1.0];
    let basis = map.render(device, queue, &rigid);
    scene.set_named_view("ParaboloidEnvMap_paraboloidEnvMapFront", map.view());
    scene.set_engine_constant("ParaboloidEnvMap_paraboloidBasis", &basis);
}

/// World matrix of an item at animation time `t`.
pub fn pose(i: &Item, t: f32) -> Mat {
    let m = &i.inst.model;
    match i.inst.parent {
        Some(parent) if m.anim_axis != 0 && i.inst.card.is_none() => mul(&spin(&m.local, m.anim_axis, angle(m, t)), &parent),
        _ => i.world(),
    }
}

/// Angle of an animated model after `t` seconds, from the exe's update `0x45bdd0`: the phase advances `animSpeed * 30` per second, wraps at
/// 2 pi, and an oscillating model swings `-arcAngle * cos(2 pi phase / (4 arcAngle))` with `arcAngle` in degrees.
fn angle(m: &MapModel, t: f32) -> f32 {
    let phase = m.anim_speed * 30.0 * t;
    if m.oscillator {
        let amp = m.arc_angle.to_radians();
        let max = amp * 4.0;
        if max <= 0.0 {
            return 0.0;
        }
        (std::f32::consts::TAU * (phase % max) / max - std::f32::consts::FRAC_PI_2).sin() * amp
    } else {
        phase % std::f32::consts::TAU
    }
}

/// `local` with its 3x3 rotated by `a` about the model's axis 1 (x), 2 (y) or else 3 (z), as the exe's `0x577190`, `0x577200`, `0x577360` build it
/// (row vectors); the y and z matrices follow the x one **[inf]**.
fn spin(local: &Mat, axis: u32, a: f32) -> Mat {
    let (s, c) = a.sin_cos();
    let r: [[f32; 3]; 3] = match axis {
        1 => [[1., 0., 0.], [0., c, s], [0., -s, c]],
        2 => [[c, 0., -s], [0., 1., 0.], [s, 0., c]],
        _ => [[c, s, 0.], [-s, c, 0.], [0., 0., 1.]],
    };
    let mut out = *local;
    for i in 0..3 {
        for j in 0..3 {
            out[i * 4 + j] = (0..3).map(|k| r[i][k] * local[k * 4 + j]).sum();
        }
    }
    out
}

/// Frame `n` of a Bink file as RGBA (the decoder is sequential: frames 0..=n are decoded).
pub fn bink_frame(bytes: &[u8], n: usize) -> Option<(u32, u32, Vec<u8>)> {
    let b = ss_gfx_formats::bink::Bink::parse(bytes).ok()?;
    let mut dec = ss_gfx_formats::bink_video::Decoder::new(&b.header).ok()?;
    let n = n.min(b.header.frames as usize - 1);
    let mut last = None;
    for i in 0..=n {
        let f = dec.decode(b.packets(i)?.1).ok()?;
        if i == n {
            last = Some((f.width as u32, f.height as u32, f.to_rgba()));
        }
    }
    last
}


impl Layer3d {
    #[allow(clippy::too_many_arguments)]
    pub async fn load(device: &wgpu::Device, queue: &wgpu::Queue, resident: &dyn ArkSource, loader: &mut Loader, layer: &str, insts: &[Inst], plane: Option<[f32; 4]>, size: (u32, u32), format: wgpu::TextureFormat, feed: Feed<'_>) -> Layer3d {
        let mut pending = LayerLoad::new(device, loader, layer, insts.to_vec(), plane, size, format);
        loop {
            if let Some(l) = pending.step(device, queue, resident, loader, feed, f32::INFINITY).await {
                return l;
            }
        }
    }
}

/// A layer being loaded a few models per call, so that the window can keep drawing and pumping events between the calls.
pub struct LayerLoad {
    layer: String,
    insts: Vec<Inst>,
    next: usize,
    items: Vec<Item>,
    stats: Stats,
    shadow: Option<ss_scene::shadow::ShadowTargets>,
    planar: Option<Planar>,
    water_copy: wgpu::Texture,
    size: (u32, u32),
    format: wgpu::TextureFormat,
}

impl LayerLoad {
    pub fn new(device: &wgpu::Device, loader: &Loader, layer: &str, insts: Vec<Inst>, plane: Option<[f32; 4]>, size: (u32, u32), format: wgpu::TextureFormat) -> LayerLoad {
        let shadow = loader.light.as_ref().filter(|_| std::env::var_os("SS_FE_SHADOW").is_some()).map(|_| ss_scene::shadow::ShadowTargets::new(device));
        let planar = plane.filter(|_| loader.light.is_some()).map(|p| Planar::new(device, size, p, loader.reflection));
        let water_copy = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("water_scene_copy"),
            size: wgpu::Extent3d { width: size.0, height: size.1, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: ss_scene::graph::HDR_FORMAT,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        LayerLoad { layer: layer.to_owned(), insts, next: 0, items: Vec::new(), stats: Stats::default(), shadow, planar, water_copy, size, format }
    }

    /// Fraction of the models loaded.
    pub fn progress(&self) -> f32 {
        self.next as f32 / self.insts.len().max(1) as f32
    }

    /// Loads models until `budget` seconds have passed; the layer once the last one is in.
    #[allow(clippy::too_many_arguments)]
    pub async fn step(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, resident: &dyn ArkSource, loader: &mut Loader, feed: Feed<'_>, budget: f32) -> Option<Layer3d> {
        let slice = Clock::start();
        let LayerLoad { layer, insts, next, items, stats, shadow, planar, water_copy, size, format } = self;
        let (size, format) = (*size, *format);
        let layer = layer.as_str();
        let water_view = water_copy.create_view(&Default::default());
        while *next < insts.len() && (*next == 0 || slice.secs() < budget) {
            let p = &insts[*next];
            *next += 1;
            let file = p.base.as_str();
            let Some(d) = entry(resident, &format!("{file}.model")) else {
                stats.not_found.push(p.model.file.clone());
                continue;
            };
            let Ok(m) = Model::parse(&d) else {
                stats.not_found.push(format!("{} (parse)", p.model.file));
                continue;
            };
            let ext;
            let stream: &[u8] = match m.stream_loc(&d) {
                StreamLoc::Internal(s) => &d[s..],
                StreamLoc::External => match find(resident.entries(), ss_assets::ark::stream_hash(ss_level::names::hash(&format!("{file}.model")))).and_then(|e| resident.read(e)) {
                    Some(b) => {
                        ext = b;
                        &ext[12..]
                    }
                    None => {
                        stats.not_found.push(format!("{} (stream)", p.model.file));
                        continue;
                    }
                },
                StreamLoc::None => continue,
            };
            let mut over = HashMap::new();
            let mut swapped = Vec::new();
            let probe = Bank::open(resident, &mut loader.banks, file, true, HashMap::new());
            for s in &p.model.swaps {
                let hash = probe.hash_of(&s.target);
                stats.swaps.push((p.model.file.clone(), s.target.clone(), hash.is_some()));
                if let Some(h) = hash {
                    swapped.push((h, s.clone()));
                }
                if let (Some(h), Some((w, hh, rgba))) = (hash, feed(p, s)) {
                    over.insert(h, dds_bgra8(w, hh, &rgba));
                }
            }
            let bank = Bank::open(resident, &mut loader.banks, file, true, over);
            let t_scene = Clock::start();
            let mut scene = Scene::new(device, queue);
            scene.water_pass = water_pass();
            scene.set_named_view("ss_water_runtime_tRenderTexture", water_view.clone());
            scene.set_engine_constant("ss_water_runtime_fInvVP", &[[1.0 / size.0 as f32, 1.0 / size.1 as f32, 1.0, 0.0]]);
            scene.set_engine_constant("ss_ui_glass_GlassUVScale", &[[0.0, 0.0, 1.0, 1.0]]);
            scene.srgb_samplers = match std::env::var("SS_FE_SRGB").as_deref() {
                Ok("none") => Vec::new(),
                Ok(v) => v.split(',').map(str::to_owned).collect(),
                Err(_) => SRGB_SAMPLERS.iter().map(|s| s.to_string()).collect(),
            };
            if let Some(l) = &loader.light {
                scene.set_engine_constant("gbuffer_MotionID", &crate::visual::MOTION_ID);
                scene.set_engine_constant("sslighting_reflectionConstants", &crate::visual::reflection(l.1.light.packing));
                scene.set_engine_constant("sslighting_constants1", &ss_scene::lighting::constants1(&l.1.light));
                scene.set_engine_constant("sslighting_radiosityTweaks", &[l.1.radiosity]);
            }
            if let Some(l) = &loader.light {
                lighting_constants(&scene, &l.1);
                scene.set_named_view("deferred_lighting_NDotLTex", l.0.ramp_view());
            }
            if let Some(p) = &planar {
                scene.set_named_view("PodReflection_reflectionBlurTexture", p.view());
            }
            if let (Some(l), Some(car)) = (loader.light.clone(), car_of(file)) {
                let a = crate::archives::Archives { resident, main: resident, statics: resident, stream: resident };
                crate::visual::car_look(&mut scene, device, queue, &a, car, &l.1, FE_RACE_NUMBER);
                let mode = std::env::var("SS_FE_ENV").unwrap_or_else(|_| "env".into());
                if mode != "analytic" {
                    front_env(device, queue, resident, loader, &mut scene, &l.1, &p.world, &mode).await;
                }
            }
            scene.swap_shader_cache(&mut loader.shaders);
            let r = scene.add_model_textured(device, Some((queue, &bank)), &m, stream, &[&loader.lib], 1).await;
            scene.swap_shader_cache(&mut loader.shaders);
            scene.finish();
            if std::env::var_os("SS_FE_TIME").is_some() {
                eprintln!("{} {:.2} s ({} draws, not drawn pass {}, missing material {}, skipped {}, errors {:?})", p.base, t_scene.secs(), r.draws, r.not_drawn_pass, r.missing_material, r.meshes_skipped, r.build_errors.first());
            }
            stats.models += 1;
            stats.draws += r.draws;
            stats.build_errors += r.build_errors.len();
            if stats.first_error.is_none() {
                stats.first_error = r.build_errors.into_iter().next();
            }
            stats.missing_textures += bank.missing.get();
            if std::env::var_os("SS_FE_TIME").is_some() && bank.missing.get() > 0 {
                eprintln!("missing in {}: {:08x?}", p.base, bank.missing_hashes.borrow());
            }
            items.push(Item { name: p.model.name.clone(), file: p.model.file.clone(), inst: p.clone(), scene, swaps: swapped, from: p.world, to: p.world, k: 1.0, hidden: false });
        }
        if *next < insts.len() {
            return None;
        }
        let targets = Targets::new(device, size.0, size.1);
        let resolve = crate::visual::Resolve::new(device, &targets, format);
        let caps = ss_render::targets::Caps { rgba16f: true, r32f: true, depth: None };
        let post = loader
            .post_files
            .as_ref()
            .filter(|_| loader.light.is_some() && !format.is_srgb() && std::env::var_os("SS_FE_FIXED_EXPOSURE").is_none())
            .and_then(|f| crate::post::Post::frontend(device, caps, f.0.clone(), &f.1, &post_state(&f.1, layer)?, size).ok())
            .map(std::cell::RefCell::new);
        Some(Layer3d { items: std::mem::take(items), stats: std::mem::take(stats), targets, resolve, post, format, light: loader.light.clone(), planar: planar.take(), shadow: shadow.take(), water_copy: water_copy.clone() })
    }
}

impl Layer3d {

    /// Moves the cards to the slots of `new` (see [`instances`]); a card absent from `new` is hidden.
    pub fn retarget(&mut self, new: &[Inst]) {
        for i in &mut self.items {
            let Some(c) = i.inst.card else { continue };
            let cur = i.world();
            match new.iter().find(|n| n.card == Some(c)) {
                Some(n) => (i.from, i.to, i.k, i.hidden) = (cur, n.world, 0.0, false),
                None => i.hidden = true,
            }
        }
    }

    /// Advances the card moves by `dt` seconds.
    pub fn advance(&mut self, dt: f32) {
        for i in &mut self.items {
            i.k += dt / CARD_MOVE_S;
        }
    }

    /// Asks `feed` again for every swapped surface and rewrites the textures that keep their size.
    pub fn refeed(&self, queue: &wgpu::Queue, feed: Feed<'_>) {
        for i in &self.items {
            for (h, s) in &i.swaps {
                if let Some((w, hh, rgba)) = feed(&i.inst, s) {
                    let bgra: Vec<u8> = rgba.chunks_exact(4).flat_map(|p| [p[2], p[1], p[0], p[3]]).collect();
                    i.scene.overwrite_texture(queue, *h, w, hh, &bgra);
                }
            }
        }
    }

    /// Follows a window of a new size (the models stay as loaded).
    pub fn resize(&mut self, device: &wgpu::Device, size: (u32, u32)) {
        if size != self.targets.size && size.0 > 0 && size.1 > 0 {
            self.targets = Targets::new(device, size.0, size.1);
            self.resolve = crate::visual::Resolve::new(device, &self.targets, self.format);
            if let Some(p) = &self.post {
                p.borrow_mut().resize(device, size);
            }
        }
    }

    /// Draws every model seen from `cam` at animation time `t` (seconds) into `view`, of the format given to [`Layer3d::load`].
    pub fn render_to(&self, device: &wgpu::Device, queue: &wgpu::Queue, cam: &Camera, t: f32, view: &wgpu::TextureView) {
        let hide = std::env::var("SS_FE_HIDE").ok();
        let vis = |i: &&Item| !i.hidden && !hide.as_deref().is_some_and(|h| h.split(',').any(|k| !k.is_empty() && i.file.to_ascii_lowercase().contains(k)));
        for i in self.items.iter().filter(vis) {
            i.scene.set_camera_model(queue, cam, &pose(i, t));
        }
        if let Some(pl) = &self.planar {
            let scenes: Vec<(&Scene, [f32; 16])> = self.items.iter().filter(vis).map(|i| (&i.scene, pose(i, t))).collect();
            for (s, _) in &scenes {
                for (name, v) in planar::constants(cam, &pl.plane, &pl.tweaks) {
                    s.set_engine_constant(name, &[v]);
                }
            }
            pl.render(device, queue, &scenes, cam);
            for i in self.items.iter().filter(vis) {
                i.scene.set_camera_model(queue, cam, &pose(i, t));
            }
        }
        let shadow_constants = self.shadow.as_ref().zip(self.light.as_ref()).map(|(st, l)| {
            let cascades = ss_scene::shadow::fit(cam, l.1.light.travel, &l.1.shadow, crate::chase::NEAR);
            for (k, c) in cascades.iter().enumerate() {
                for i in self.items.iter().filter(vis) {
                    i.scene.set_camera_for(queue, &c.camera, &pose(i, t), 1);
                }
                let scenes: Vec<(&Scene, &Camera)> = self.items.iter().filter(vis).map(|i| (&i.scene, &c.camera)).collect();
                let mut enc = device.create_command_encoder(&Default::default());
                st.render(&mut enc, &scenes, k);
                queue.submit([enc.finish()]);
            }
            ss_scene::shadow::constants(cam, &cascades, &l.1.shadow)
        });
        let mut enc = device.create_command_encoder(&Default::default());
        let scenes: Vec<(&Scene, &Camera)> = self.items.iter().filter(vis).map(|i| (&i.scene, cam)).collect();
        Scene::render_gbuffer(&mut enc, &self.targets, &scenes, [0.0, 0.0, 1.0, 1.0]);
        match &self.light {
            Some(l) => {
                let frame = self.shadow.as_ref().zip(shadow_constants.as_deref()).map(|(st, constants)| {
                    st.resolve(device, &mut enc);
                    ss_scene::lighting::ShadowFrame { map: &st.map, constants }
                });
                l.0.encode(device, queue, &mut enc, &self.targets, cam, &l.1.light, frame.as_ref());
                if self.items.iter().filter(vis).any(|i| i.scene.has_water()) {
                    let (w, h) = (self.targets.size.0.min(self.water_copy.width()), self.targets.size.1.min(self.water_copy.height()));
                    enc.copy_texture_to_texture(self.targets.hdr.as_image_copy(), self.water_copy.as_image_copy(), wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 });
                }
                Scene::render_forward(&mut enc, &self.targets, &scenes, [0.0, 0.0, 1.0, 1.0], false);
                let posted = self.post.as_ref().is_some_and(|p| p.borrow_mut().encode(&mut enc, &self.targets.hdr, view, self.format).is_ok());
                if !posted {
                    self.resolve.draw_fixed(queue, &mut enc, view, exposure());
                }
            }
            None => {
                Scene::render_forward(&mut enc, &self.targets, &scenes, [0.0, 0.0, 1.0, 1.0], true);
                self.resolve.draw(queue, &mut enc, view);
            }
        }
        queue.submit([enc.finish()]);
    }

    /// Albedo of every model seen from `cam`, as RGBA8 (`size` is the one given to [`Layer3d::load`], whose format must be `Rgba8Unorm`).
    pub fn render(&self, device: &wgpu::Device, queue: &wgpu::Queue, cam: &Camera, t: f32) -> Vec<u8> {
        let (w, h) = self.targets.size;
        let out = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("fe3d"),
            size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        self.render_to(device, queue, cam, t, &out.create_view(&Default::default()));
        crate::png::read_rgba(device, queue, &out)
    }
}

/// The `key = value` text of the `Cameras/Data/<data>` group in the archive's text entries. The data files have no readable names: the group
/// header inside the text is the key.
fn data_group(resident: &dyn ArkSource, data: &str) -> Option<String> {
    let header = format!("Cameras/Data/{data}:");
    for e in resident.entries().iter().filter(|e| e.stored > 0 && e.size < 400_000) {
        let Some(h) = resident.head(e, 26) else { continue };
        if !h.starts_with(b"!directory: /Cameras/Data/") {
            continue;
        }
        let text = String::from_utf8_lossy(&resident.read(e)?).into_owned();
        if let Some(at) = text.find(&header) {
            let group = &text[at + header.len()..];
            return Some(group.split("!directory").next().unwrap_or(group).to_string());
        }
    }
    None
}

/// Value of `key` in the data of the camera `friendly` (`behavior` None) or of its behavior of type `behavior`, from `ui/frontend/cameras/cameras.xml`.
fn camera_value(resident: &dyn ArkSource, friendly: &str, behavior: Option<&str>, key: &str) -> Option<f32> {
    let xml = String::from_utf8_lossy(&entry(resident, "ui/frontend/cameras/cameras.xml")?).into_owned();
    let cam = xml.split("<Camera ").skip(1).find(|t| t.contains(&format!("FriendlyName=\"{friendly}\"")))?;
    let cam = cam.split("</Camera>").next().unwrap_or(cam);
    let tag = match behavior {
        None => cam,
        Some(b) => cam.split("<Behavior ").skip(1).find(|t| t.contains(&format!("Type=\"{b}\"")))?,
    };
    let data = tag.split("Data=\"").nth(1)?.split('"').next()?;
    let group = data_group(resident, data)?;
    let prefix = format!("{key} = ");
    group.lines().find_map(|l| l.trim().strip_prefix(prefix.as_str()))?.split_whitespace().next()?.parse().ok()
}

/// `FieldOfView16To9` (degrees) of the camera with this `FriendlyName` in `ui/frontend/cameras/cameras.xml`.
pub fn camera_fov(resident: &dyn ArkSource, friendly: &str) -> Option<f32> {
    camera_value(resident, friendly, None, "FieldOfView16To9")
}

/// The vehicle screen's camera at rest: `0x472040` puts the camera at the placeholder `camPosPlaceholder` (`Truck` for a name holding `truck`, `unique_03` or
/// `unique_04`, `0x4730c9`) looking at the placeholder `car` with the world up; `OffsetPositionRelativeToCameraOrientationBehavior` (`0xa5f670`) then moves the
/// position by `XOffset` along the right row and `YOffset` along the up row.
pub fn vehicle_pose(resident: &dyn ArkSource, layer: &Layer, car: &str) -> Option<ss_camera::Camera> {
    let car_at = layer.placeholder("car")?.transform;
    let lower = car.to_ascii_lowercase();
    let truck = ["truck", "unique_03", "unique_04"].iter().any(|k| lower.contains(k));
    let at = layer.placeholder(if truck { "camPosPlaceholderTruck" } else { "camPosPlaceholder" })?.transform;
    let (eye, target) = ([at[12], at[13], at[14]], [car_at[12], car_at[13], car_at[14]]);
    let norm = |v: [f32; 3]| {
        let n = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt().max(1e-12);
        [v[0] / n, v[1] / n, v[2] / n]
    };
    let cross = |a: [f32; 3], b: [f32; 3]| [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
    let f = norm([target[0] - eye[0], target[1] - eye[1], target[2] - eye[2]]);
    let r = norm(cross([0.0, 1.0, 0.0], f));
    let u = cross(f, r);
    let get = |k| camera_value(resident, "VehicleSelectCamera", Some("OffsetPositionRelativeToCameraOrientationBehavior"), k).unwrap_or(0.0);
    let (x, y) = (get("XOffset"), get("YOffset"));
    let pos = [0, 1, 2].map(|i| eye[i] + r[i] * x + u[i] * y);
    let fov = camera_fov(resident, "VehicleSelectCamera").unwrap_or(60.0);
    Some(ss_camera::Camera { pos, basis: [r, u, f], fov: fov.to_radians(), ..ss_camera::Camera::default() })
}

/// The scene camera of viewpoint `vp` of `layer` for a target of `size`: position and orientation of the viewpoint, vertical field of view of
/// its camera data at 16:9 (decision C4), the clip planes of the race view.
pub fn camera(resident: &dyn ArkSource, layer: &Layer, vp: &str, size: (u32, u32)) -> Option<Camera> {
    Some(crate::chase::scene_camera(&viewpoint_pose(resident, layer, vp)?, size.0, size.1))
}

/// The camera state of viewpoint `vp`.
pub fn viewpoint_pose(resident: &dyn ArkSource, layer: &Layer, vp: &str) -> Option<ss_camera::Camera> {
    let v = layer.viewpoint(vp)?;
    let fov = camera_fov(resident, vp).unwrap_or(60.0);
    Some(ss_camera::Camera { pos: v.pos, basis: v.basis(), fov: fov.to_radians(), ..ss_camera::Camera::default() })
}

fn blend_pose(a: &ss_camera::Camera, b: &ss_camera::Camera, k: f32) -> ss_camera::Camera {
    let k = k.clamp(0.0, 1.0);
    let k = k * k * (3.0 - 2.0 * k);
    let l = |x: f32, y: f32| x + (y - x) * k;
    let norm = |v: [f32; 3]| {
        let n = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt().max(1e-12);
        [v[0] / n, v[1] / n, v[2] / n]
    };
    let dot = |x: [f32; 3], y: [f32; 3]| x[0] * y[0] + x[1] * y[1] + x[2] * y[2];
    let sub = |x: [f32; 3], y: [f32; 3], d: f32| [x[0] - y[0] * d, x[1] - y[1] * d, x[2] - y[2] * d];
    let row = |i: usize| [l(a.basis[i][0], b.basis[i][0]), l(a.basis[i][1], b.basis[i][1]), l(a.basis[i][2], b.basis[i][2])];
    let f = norm(row(2));
    let u = norm(sub(row(1), f, dot(row(1), f)));
    let r = norm(sub(sub(row(0), f, dot(row(0), f)), u, dot(row(0), u)));
    ss_camera::Camera { pos: [l(a.pos[0], b.pos[0]), l(a.pos[1], b.pos[1]), l(a.pos[2], b.pos[2])], basis: [r, u, f], fov: l(a.fov, b.fov), ..a.clone() }
}

pub struct Shot {
    pub png: Vec<u8>,
    pub report: String,
}

/// Bytes of a file under `data/movies/` (`Screens/MainMenu/FE_MM_Generic1.bik`).
pub type Movies<'a> = &'a dyn Fn(&str) -> Option<Vec<u8>>;

/// The pictures of the main-menu cards: the selected card plays its `FE_MM_Generic<n>` video, the others the noise video, all carrying the
/// card's Flash movie (`TEXT_SEASON`...) in the `FE_MediaModule03_Movie.gfx` surface.
pub fn card_feed<'a>(movies: Movies<'a>, menu: Option<&'a ss_frontend::screens::MainMenu>, selected: usize, frame: u32) -> Box<dyn Fn(&Inst, &ss_frontend::map::Swap) -> Option<(u32, u32, Vec<u8>)> + 'a> {
    let noise = movies("Screens/All/FE_MM_Static.bik").and_then(|b| bink_frame(&b, frame as usize));
    // The panels of the other screens take their video from the screen class (no player here); `FE_Placeholder.bik` is the neutral picture of the data.
    let placeholder = movies("Screens/All/FE_Placeholder.bik").and_then(|b| bink_frame(&b, frame as usize));
    Box::new(move |i: &Inst, s: &ss_frontend::map::Swap| {
        // The plate is the render target of `VehicleSelectName.gfx`, which draws nothing at rest; the bank's loading placeholder must not show.
        if s.kind == SwapKind::Gfx && s.replacement.eq_ignore_ascii_case("VehicleSelectName.gfx") {
            return Some((1, 1, vec![0; 4]));
        }
        let Some(k) = i.card else { return if s.kind == SwapKind::Bink { placeholder.clone() } else { None } };
        match s.kind {
            SwapKind::Bink => {
                if k != selected && noise.is_some() {
                    return noise.clone();
                }
                let path = match menu.and_then(|m| m.video_index(k)) {
                    Some(n) if k == selected => format!("Screens/MainMenu/FE_MM_Generic{n}.bik"),
                    _ => "Screens/All/FE_MM_Static.bik".to_string(),
                };
                movies(&path).and_then(|b| bink_frame(&b, frame as usize))
            }
            SwapKind::Gfx if s.replacement.eq_ignore_ascii_case("FE_MediaModule03_Movie.gfx") => {
                let card = menu?.cards.get(k)?;
                let (w, h) = (256usize, 256usize);
                let mut c = ss_hud::Canvas::new(w, h);
                let f = h as f32 / card.stage.1;
                card.render(&mut c, &[f, 0.0, 0.0, f, 0.0, 0.0], &ss_hud::Options::default());
                let rgba = c.over.iter().zip(&c.add).flat_map(|(o, a)| {
                    let q = |v: f32| (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
                    let inv = if o[3] > 0.0 { 1.0 / o[3] } else { 0.0 };
                    [q(o[0] * inv + a[0]), q(o[1] * inv + a[1]), q(o[2] * inv + a[2]), q(o[3])]
                });
                Some((w as u32, h as u32, rgba.collect()))
            }
            SwapKind::Gfx => None,
        }
    })
}

/// One picture of `layer` (default viewpoint: its first), `frame` being the video frame shown on the Bink surfaces. On the main menu the cards carry
/// their Flash movie (`TEXT_SEASON`...) over the video of their item: the selected item plays its `FE_MM_Generic<n>`, the others the noise video.
#[allow(clippy::too_many_arguments)]
pub async fn shot(device: &wgpu::Device, queue: &wgpu::Queue, resident: &dyn ArkSource, movies: Movies<'_>, layer: &str, viewpoint: Option<&str>, frame: u32, car: Option<&str>, size: (u32, u32)) -> Result<Shot, String> {
    use ss_frontend::screens::{Assets, Language, MainMenu, MAIN_MENU_CARDS};
    let xml = entry(resident, "ui/frontend/frontendmapv2.xml").ok_or("ui/frontend/frontendmapv2.xml is missing from resident.ark")?;
    let map = ss_frontend::map::Map::parse(&String::from_utf8_lossy(&xml))?;
    let l = map.layer(layer).ok_or_else(|| format!("no layer {layer}; layers: {}", map.layers.iter().map(|l| l.name.as_str()).collect::<Vec<_>>().join(", ")))?;
    let vp = viewpoint.map(str::to_string).or_else(|| l.viewpoints.first().map(|v| v.name.clone())).ok_or("the layer has no camera viewpoint")?;
    let cam = match (layer, viewpoint, car) {
        ("FE_vehicle_select", None, Some(c)) => vehicle_pose(resident, l, c).map(|p| crate::chase::scene_camera(&p, size.0, size.1)),
        _ => camera(resident, l, &vp, size),
    }
    .ok_or_else(|| format!("no viewpoint {vp}"))?;
    let selected = 0;
    let mut insts = instances(l, MAIN_MENU_CARDS.len(), selected);
    if let Some(car) = car {
        insts.extend(car_instance(l, car));
    }
    let src = crate::menu::ResidentSource(resident);
    let assets = Assets::load(&src, Language::French);
    let mut menu = assets.as_ref().and_then(|a| MainMenu::new(a, &src, &MAIN_MENU_CARDS.map(|c| (c.0, c.1))));
    if let Some(m) = menu.as_mut() {
        m.select(selected);
        m.advance(2.0);
    }
    let feed = card_feed(movies, menu.as_ref(), selected, frame);
    let t0 = Clock::start();
    let mut loader = Loader::new(resident).with_light(device, queue, resident).await;
    let scene = Layer3d::load(device, queue, resident, &mut loader, layer, &insts, reflection_plane(l), size, wgpu::TextureFormat::Rgba8Unorm, &*feed).await;
    let load_s = t0.secs();
    let rgba = scene.render(device, queue, &cam, 0.0);
    let s = &scene.stats;
    let report = format!(
        "layer {layer} from {vp}: loaded in {load_s:.1} s, {} models drawn ({} draws, {} build errors, {} missing textures), not found {:?}, first error {:?}, swaps {:?}",
        s.models, s.draws, s.build_errors, s.missing_textures, s.not_found, s.first_error, s.swaps.iter().take(6).collect::<Vec<_>>()
    );
    Ok(Shot { png: crate::png::encode(size.0, size.1, &rgba), report })
}

/// The layer of `FrontendMapV2.xml` behind each stage of the port's menu.
pub fn layer_of(stage: ss_frontend::flow::Stage) -> Option<&'static str> {
    use ss_frontend::flow::Stage::*;
    Some(match stage {
        Title => "FE_title_screen",
        MainMenu => "FE_main_menu",
        Mode | Track => "FE_quick_play",
        Vehicle => "FE_vehicle_select",
        Episode => "FE_episode_select",
        Event => "FE_event_select",
        Settings => "FE_options",
        Race => return None,
    })
}

/// Seconds the camera takes from the rest pose of one layer to the next **[inf]**.
const CAMERA_MOVE_S: f32 = 1.0;

/// The live 3D backdrop of the menu: layers loaded once on first use (models, textures, shaders shared), the active one drawn each frame, the camera
/// gliding from the previous layer's viewpoint to the new one.
pub struct Backdrop {
    map: ss_frontend::map::Map,
    loader: Option<Loader>,
    layers: HashMap<String, Layer3d>,
    format: wgpu::TextureFormat,
    movies: std::path::PathBuf,
    active: Option<String>,
    from: Option<ss_camera::Camera>,
    to: Option<ss_camera::Camera>,
    blend: f32,
    clock: f32,
    selected: usize,
    pub log: Vec<String>,
    /// The layer being loaded a slice per frame: its key, the load, the loader it borrows, the start time.
    pending: Option<(String, LayerLoad, Loader, Clock)>,
}

/// Seconds of loading per frame while a layer loads (the window draws and pumps events in between).
const LOAD_SLICE_S: f32 = 0.1;

impl Backdrop {
    pub fn new(resident: &dyn ArkSource, movies: std::path::PathBuf, format: wgpu::TextureFormat) -> Result<Backdrop, String> {
        let xml = entry(resident, "ui/frontend/frontendmapv2.xml").ok_or("ui/frontend/frontendmapv2.xml is missing from resident.ark")?;
        let map = ss_frontend::map::Map::parse(&String::from_utf8_lossy(&xml))?;
        Ok(Backdrop { map, loader: Some(Loader::new(resident)), layers: HashMap::new(), format, movies, active: None, from: None, to: None, blend: 1.0, clock: 0.0, selected: 0, log: Vec::new(), pending: None })
    }

    /// Makes the layer of `stage` the active one, loading it when it is new (`size`: the window), and moves the cards to the menu's selection.
    pub async fn prepare(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, resident: &dyn ArkSource, stage: ss_frontend::flow::Stage, menu: &ss_frontend::screens::MainMenu, car: Option<&str>, size: (u32, u32)) {
        self.prepare_with(device, queue, resident, stage, Some(menu), menu.cards.len(), menu.selected, car, size).await;
    }

    /// True when the layer of `stage` (and `car`) is not loaded yet, so that [`Backdrop::prepare_with`] will await real work.
    pub fn needs_load(&self, stage: ss_frontend::flow::Stage, car: Option<&str>) -> bool {
        let Some(layer_name) = layer_of(stage) else { return false };
        let key = match (layer_name, car) {
            ("FE_vehicle_select", Some(c)) => format!("{layer_name}/{c}"),
            _ => layer_name.to_string(),
        };
        !self.layers.contains_key(&key)
    }

    /// [`Backdrop::prepare`] from plain values: `menu` feeds the card pictures (`None` leaves them unfed), `cards` and `selected` place the cards.
    #[allow(clippy::too_many_arguments)]
    pub async fn prepare_with(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, resident: &dyn ArkSource, stage: ss_frontend::flow::Stage, menu: Option<&ss_frontend::screens::MainMenu>, cards: usize, selected: usize, car: Option<&str>, size: (u32, u32)) {
        let Some(layer_name) = layer_of(stage) else { return };
        let key = match (layer_name, car) {
            ("FE_vehicle_select", Some(c)) => format!("{layer_name}/{c}"),
            _ => layer_name.to_string(),
        };
        let name = layer_name;
        if self.active.as_deref() != Some(key.as_str()) {
            let Some(layer) = self.map.layer(name).cloned() else { return };
            let Some(vp) = layer.viewpoints.first().map(|v| v.name.clone()) else { return };
            let pose = match (name, car) {
                ("FE_vehicle_select", Some(c)) => vehicle_pose(resident, &layer, c),
                _ => viewpoint_pose(resident, &layer, &vp),
            };
            let Some(to) = pose else { return };
            if !self.layers.contains_key(&key) {
                if let Some((_, stale, loader, _)) = self.pending.take_if(|p| p.0 != key) {
                    drop(stale);
                    self.loader = Some(loader);
                }
                if self.pending.is_none() {
                    self.layers.clear();
                    self.selected = selected;
                    let mut insts = instances(&layer, cards.max(1), self.selected);
                    if let (true, Some(c)) = (name == "FE_vehicle_select", car) {
                        insts.extend(car_instance(&layer, c));
                    }
                    let loader = match self.loader.take() {
                        Some(l) if l.light.is_none() => l.with_light(device, queue, resident).await,
                        Some(l) => l,
                        None => return,
                    };
                    self.pending = Some((key.clone(), LayerLoad::new(device, &loader, name, insts, reflection_plane(&layer), size, self.format), loader, Clock::start()));
                }
                let Some((pkey, mut load, mut loader, t0)) = self.pending.take() else { return };
                let dir = self.movies.clone();
                let mv = move |p: &str| std::fs::read(dir.join(p)).ok();
                let feed = card_feed(&mv, menu, self.selected, 0);
                match load.step(device, queue, resident, &mut loader, &*feed, LOAD_SLICE_S).await {
                    Some(loaded) => {
                        self.loader = Some(loader);
                        self.log.push(format!("layer {name}: {} models, {} draws, {} missing textures, {:.1} s", loaded.stats.models, loaded.stats.draws, loaded.stats.missing_textures, t0.secs()));
                        self.layers.insert(key.clone(), loaded);
                    }
                    None => {
                        self.pending = Some((pkey, load, loader, t0));
                        return;
                    }
                }
            }
            self.from = self.to.take().or_else(|| Some(to.clone()));
            self.to = Some(to);
            self.blend = if self.active.is_some() { 0.0 } else { 1.0 };
            self.active = Some(key.clone());
        }
        if name == "FE_main_menu" && selected != self.selected {
            self.selected = selected;
            if let Some(layer) = self.map.layer(name).cloned() {
                let insts = instances(&layer, cards.max(1), self.selected);
                let dir = self.movies.clone();
                let mv = move |p: &str| std::fs::read(dir.join(p)).ok();
                let feed = card_feed(&mv, menu, self.selected, 0);
                if let Some(l) = self.layers.get_mut(name) {
                    l.retarget(&insts);
                    l.refeed(queue, &*feed);
                }
            }
        }
    }

    /// Draws the active layer into `view` (the window's format and size).
    pub fn render(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, view: &wgpu::TextureView, size: (u32, u32), dt: f32) -> bool {
        let (Some(name), Some(to)) = (&self.active, &self.to) else { return false };
        let Some(layer) = self.layers.get_mut(name) else { return false };
        self.clock += dt;
        self.blend += dt / CAMERA_MOVE_S;
        layer.advance(dt);
        layer.resize(device, size);
        let pose = match &self.from {
            Some(f) if self.blend < 1.0 => blend_pose(f, to, self.blend),
            _ => to.clone(),
        };
        layer.render_to(device, queue, &crate::chase::scene_camera(&pose, size.0, size.1), self.clock, view);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn model(axis: u32, speed: f32, arc: f32, osc: bool) -> MapModel {
        MapModel { name: String::new(), file: String::new(), anim_axis: axis, anim_speed: speed, arc_angle: arc, oscillator: osc, local: ss_frontend::map::IDENTITY, swaps: Vec::new(), children: Vec::new() }
    }

    #[test]
    fn a_spin_advances_speed_times_thirty_radians_per_second() {
        let m = model(3, 0.01, 0.0, false);
        assert!((angle(&m, 2.0) - 0.6).abs() < 1e-6);
        assert!(angle(&m, 1000.0) < std::f32::consts::TAU);
    }

    #[test]
    fn an_oscillator_swings_between_minus_and_plus_the_arc() {
        let m = model(1, 0.5, 30.0, true);
        let amp = 30f32.to_radians();
        assert!((angle(&m, 0.0) + amp).abs() < 1e-5);
        let half = amp * 4.0 / 2.0 / (0.5 * 30.0);
        assert!((angle(&m, half) - amp).abs() < 1e-4);
    }

    #[test]
    fn a_layer_names_its_post_state_by_the_integer_of_the_database() {
        let db = ss_assets::params::parse(b"/UI/Frontend/PostProcessingDatabase:\n\tFE_vehicle_select = 10 (0, 15);\n\tFE_start_game = 0 (0, 15);\n");
        assert_eq!(post_state(&db, "FE_vehicle_select").as_deref(), Some("Frontend 10"));
        assert_eq!(post_state(&db, "FE_start_game"), None);
        assert_eq!(post_state(&db, "FE_unknown"), None);
    }

    #[test]
    fn a_spin_about_z_turns_the_x_row_into_the_y_row_after_a_quarter_turn() {
        let m = spin(&ss_frontend::map::IDENTITY, 3, std::f32::consts::FRAC_PI_2);
        assert!((m[1] - 1.0).abs() < 1e-6 && m[0].abs() < 1e-6);
    }
}
