//! The level and the car on the GPU, and the stand-in for the lighting stage that turns the G-buffer into a picture (docs/39 section 5).
use crate::archives::Archives;
use crate::rig::{self, Rig};
use crate::post::Post;
use crate::sectors::LevelSectors;
use crate::sim::Options;
use std::cell::RefCell;
use crate::chase;
use crate::textures::Textures;
use ss_assets::ark::{find, sniff, stream_hash, ArkSource, Kind};
use ss_assets::model::{Model, StreamLoc};
use ss_materials::Library;
use ss_scene::lighting::{LightPass, ShadowFrame};
use ss_scene::shadow::{self, ShadowTargets};
use ss_scene::visibility::SectorMap;
use ss_scene::{ModelTag, Scene, Targets, TextureLoader, TierRule};
use wgpu::util::DeviceExt;

#[derive(Clone, Debug, Default)]
pub struct LoadStats {
    pub models: usize,
    pub draws: usize,
    pub pipelines: usize,
    pub build_errors: usize,
    pub meshes_skipped: usize,
    pub missing_material: usize,
    pub textures_requested: usize,
    pub textures_uploaded: usize,
    pub first_error: Option<String>,
}

/// What the resolve pass shows (`--view`): 0 the lit image (the albedo when there is no light rig), 1 RT1 rgb, 2 RT2 rgb, 3 RT0 alpha, 5 the albedo.
pub type ViewMode = u32;

pub struct Visual {
    pub level: Scene,
    /// The visibility rule of the level's sectors (docs/37 section 7); `None` draws every model of the scene.
    sectors: Option<SectorMap>,
    /// The car body, placed as a whole by the car matrix; `None` when the model does not load.
    car_body: Option<Scene>,
    /// The reflection render around the car (docs/40 section 18); `None` keeps the analytic stand-in map.
    env: Option<crate::envmap::EnvMap>,
    /// One scene per wheel (front +x, front -x, rear +x, rear -x); the model is shared by the two wheels of an axle.
    wheels: Vec<WheelDraw>,
    /// The sky object (`0x78ba90`): placed at the camera every frame.
    sky: Option<Scene>,
    lighting: Option<(LightPass, Rig)>,
    shadow: Option<ShadowTargets>,
    pub targets: Targets,
    car_box: CarBox,
    resolve: wgpu::RenderPipeline,
    resolve_bind: wgpu::BindGroup,
    mode: wgpu::Buffer,
    lum: Lum,
    post: Option<RefCell<Post>>,
    format: wgpu::TextureFormat,
    pub stats: LoadStats,
    prof: Option<crate::prof::Prof>,
    /// Far clip plane of the level view: the data's clip planes start at 1000 m and the level draws sectors up to its low LOD distance.
    far: f32,
    /// Powerplays (docs/46), off unless a caller sets it.
    pub powerplay: Option<crate::powerplay::Layer>,
    /// The Nemesis convoy (docs/51 section 6.15): loaded for a Survival event, placed by [`CarPlacement::trucks`].
    trucks: Option<crate::trucks::Layer>,
    particle_pass: ss_scene::particles::ParticlePass,
    /// Motion blur and depth of field (docs/48 section 6), built when `SS_MB` or `SS_DOF` is set.
    effects: Option<(ss_scene::effects::Effects, Option<f32>, Option<ss_scene::effects::Dof>)>,
    prev_cam: RefCell<Option<ss_scene::Camera>>,
    /// The sun's lens flare (docs/48 section 6.3), on whenever the level is lit and has the settings; `SS_NO_FLARE=1` switches it off.
    flare: Option<crate::flare::Flare>,
    /// Game time of the previous picture, for the state fades.
    post_clock: std::cell::Cell<Option<f64>>,
}

#[allow(clippy::too_many_arguments)]
async fn add_all(scene: &mut Scene, device: &wgpu::Device, queue: &wgpu::Queue, tex: &dyn TextureLoader, models: &dyn ArkSource, streams: &dyn ArkSource, libs: &[&Library], stats: &mut LoadStats) -> bool {
    let mut any = false;
    for e in models.entries().iter().filter(|e| e.stored > 0) {
        let Some(head) = models.head(e, 16) else { continue };
        if sniff(&head) != Kind::R0108 {
            continue;
        }
        let Some(d) = models.read(e) else { continue };
        let Ok(m) = Model::parse(&d) else { continue };
        let bin;
        let st: &[u8] = match m.stream_loc(&d) {
            StreamLoc::Internal(s) => &d[s..],
            StreamLoc::External => match find(streams.entries(), stream_hash(e.hash)).and_then(|be| streams.read(be)) {
                Some(b) => {
                    bin = b;
                    &bin[12..]
                }
                None => continue,
            },
            StreamLoc::None => continue,
        };
        let r = scene.add_model_textured(device, Some((queue, tex)), &m, st, libs, 1).await;
        stats.models += 1;
        stats.draws += r.draws;
        stats.meshes_skipped += r.meshes_skipped;
        stats.missing_material += r.missing_material;
        stats.build_errors += r.build_errors.len();
        if stats.first_error.is_none() {
            stats.first_error = r.build_errors.into_iter().next();
        }
        any |= r.draws > 0;
    }
    any
}

/// The static models of the light rig `ls.rig`, tagged with their sector and tier (docs/37 section 7). Returns the box of the models of each sector.
#[allow(clippy::too_many_arguments)]
async fn add_sectors(scene: &mut Scene, device: &wgpu::Device, queue: &wgpu::Queue, tex: &dyn TextureLoader, models: &dyn ArkSource, streams: &dyn ArkSource, libs: &[&Library], ls: &LevelSectors, stats: &mut LoadStats) -> Vec<Option<([f32; 3], [f32; 3])>> {
    let mut boxes: Vec<Option<([f32; 3], [f32; 3])>> = vec![None; ls.info.sectors.len()];
    let mut order: Vec<(u32, &crate::sectors::Member)> = ls.models.iter().map(|(h, m)| (*h, m)).collect();
    order.sort_by_key(|(h, m)| (m.sector, m.md, *h));
    let (total, step) = (order.len(), (order.len() / 20).max(1));
    for (n, (h, member)) in order.into_iter().enumerate() {
        if n % step == 0 {
            crate::progress::say(&format!("level models {n}/{total} ({} draws so far)", stats.draws));
        }
        crate::progress::yield_now().await;
        let Some(e) = find(models.entries(), h).filter(|e| e.stored > 0) else { continue };
        let Some(d) = models.read(e) else { continue };
        let Ok(m) = Model::parse(&d) else { continue };
        let bin;
        let st: &[u8] = match m.stream_loc(&d) {
            StreamLoc::Internal(s) => &d[s..],
            StreamLoc::External => match find(streams.entries(), stream_hash(e.hash)).and_then(|be| streams.read(be)) {
                Some(b) => {
                    bin = b;
                    &bin[12..]
                }
                None => continue,
            },
            StreamLoc::None => continue,
        };
        let b = boxes[member.sector].get_or_insert(([f32::MAX; 3], [f32::MIN; 3]));
        for n in &m.nodes {
            for j in 0..3 {
                b.0[j] = b.0[j].min(n.min[j]);
                b.1[j] = b.1[j].max(n.max[j]);
            }
        }
        let tiers = if member.md { TierRule::ByBound([ss_scene::visibility::TIER_MID, ss_scene::visibility::TIER_DETAIL, 0, 0, 0, 0, 0, 0]) } else { TierRule::All(ss_scene::visibility::TIER_LOW) };
        let r = scene.add_model_tagged(device, Some((queue, tex)), &m, st, libs, 1, Some(ModelTag { sector: member.sector as u32, tiers })).await;
        stats.models += 1;
        stats.draws += r.draws;
        stats.meshes_skipped += r.meshes_skipped;
        stats.missing_material += r.missing_material;
        stats.build_errors += r.build_errors.len();
        if stats.first_error.is_none() {
            stats.first_error = r.build_errors.into_iter().next();
        }
    }
    boxes
}

/// The sampler block of `vehicle_diffuseMap` carries `SRGBTEXTURE` 1 in the exe (`0xac13d0`, docs/40 section 25).
const LIVERY_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;

/// Body model of the car on the grid (docs/40 section 2): `vehicles/bodies/<car>/<car>_high.model` with the cage points of `<car>.deform`,
/// paint colours of palette entry 0.
#[allow(clippy::too_many_arguments)]
async fn load_car(device: &wgpu::Device, queue: &wgpu::Queue, a: &Archives<'_>, tex: &Textures<'_>, lib: &Library, rig: Option<&Rig>, env: Option<&crate::envmap::EnvMap>, o: &Options, stats: &mut LoadStats) -> Option<Scene> {
    let car = &o.car;
    let d = crate::archives::entry(a.resident, &format!("vehicles/bodies/{car}/{car}_high.model"))?;
    let m = Model::parse(&d).ok()?;
    let StreamLoc::Internal(s) = m.stream_loc(&d) else { return None };
    let points = ss_assets::deform::points(&crate::archives::entry(a.resident, &format!("vehicles/bodies/{car}/{car}.deform"))?).ok()?;
    let mut scene = Scene::new(device, queue);
    scene.set_deform_points(device, queue, &points);
    scene.set_missing_texture(device, queue, 10, 0, false);
    if std::env::var_os("SS_NO_LIVERY").is_none() {
        let number = std::env::var("SS_NUMBER").ok().and_then(|v| v.parse().ok()).unwrap_or(o.slot as i32);
        let stages = std::env::var("SS_LIVERY_STAGES").ok().and_then(|v| v.parse().ok()).unwrap_or(0usize);
        if let Some(img) = crate::livery::compose(a, car, number, &|_| stages) {
            if let Some(path) = std::env::var_os("SS_LIVERY_DUMP") {
                let _ = std::fs::write(path, crate::png::encode(img.width as u32, img.height as u32, &img.rgba));
            }
            let levels = img.mip_chain();
            let data: Vec<u8> = levels.iter().flat_map(|l| l.rgba.iter().copied()).collect();
            let t = wgpu::util::DeviceExt::create_texture_with_data(device, queue, &wgpu::TextureDescriptor {
                label: Some("vehicle_diffuseMap"),
                size: wgpu::Extent3d { width: img.width as u32, height: img.height as u32, depth_or_array_layers: 1 },
                mip_level_count: levels.len() as u32,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: LIVERY_FORMAT,
                usage: wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            }, wgpu::util::TextureDataOrder::LayerMajor, &data);
            scene.set_named_view("vehicle_diffuseMap", t.create_view(&Default::default()));
        }
    }
    if let Some(r) = rig {
        car_constants(&mut scene, r, rig::palette(a, car, 0), rig::surface_colours(a), env.map_or(1.0, |_| r.reflection.emissive_scale));
        let analytic = wgpu::util::DeviceExt::create_texture_with_data(device, queue, &wgpu::TextureDescriptor {
            label: Some("paraboloid env"),
            size: wgpu::Extent3d { width: crate::envmap::WIDTH, height: crate::envmap::HEIGHT, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        }, wgpu::util::TextureDataOrder::LayerMajor, &crate::envmap::build(r));
        scene.set_named_view("ParaboloidEnvMap_paraboloidEnvMapFront", env.map_or_else(|| analytic.create_view(&Default::default()), |e| e.view()));
        scene.set_engine_constant("ParaboloidEnvMap_paraboloidBasis", &crate::envmap::BASIS);
    }
    let scoped = tex.scoped(&format!("vehicles/bodies/{car}/{car}.textures"));
    let r = scene.add_model_textured(device, Some((queue, &scoped)), &m, &d[s..], &[lib], 1).await;
    stats.draws += r.draws;
    stats.build_errors += r.build_errors.len();
    if stats.first_error.is_none() {
        stats.first_error = r.build_errors.into_iter().next();
    }
    scene.finish();
    (r.draws > 0).then_some(scene)
}

/// Paint, livery and environment of a car scene without the level machinery (the front-end podium): the missing-texture stand-in of the car shaders,
/// the livery of race number `number` as `vehicle_diffuseMap`, the rig's vehicle constants and the analytic paraboloid environment.
pub(crate) fn car_look(scene: &mut Scene, device: &wgpu::Device, queue: &wgpu::Queue, a: &Archives<'_>, car: &str, r: &Rig, number: i32) {
    scene.set_missing_texture(device, queue, 10, 0, false);
    if let Some(img) = crate::livery::compose(a, car, number, &|_| 0) {
        let levels = img.mip_chain();
        let data: Vec<u8> = levels.iter().flat_map(|l| l.rgba.iter().copied()).collect();
        let t = wgpu::util::DeviceExt::create_texture_with_data(device, queue, &wgpu::TextureDescriptor {
            label: Some("vehicle_diffuseMap"),
            size: wgpu::Extent3d { width: img.width as u32, height: img.height as u32, depth_or_array_layers: 1 },
            mip_level_count: levels.len() as u32,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: LIVERY_FORMAT,
            usage: wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        }, wgpu::util::TextureDataOrder::LayerMajor, &data);
        scene.set_named_view("vehicle_diffuseMap", t.create_view(&Default::default()));
    }
    car_constants(scene, r, rig::palette(a, car, 0), rig::surface_colours(a), 1.0);
    let analytic = wgpu::util::DeviceExt::create_texture_with_data(device, queue, &wgpu::TextureDescriptor {
        label: Some("paraboloid env"),
        size: wgpu::Extent3d { width: crate::envmap::WIDTH, height: crate::envmap::HEIGHT, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
    }, wgpu::util::TextureDataOrder::LayerMajor, &crate::envmap::build(r));
    scene.set_named_view("ParaboloidEnvMap_paraboloidEnvMapFront", analytic.create_view(&Default::default()));
    scene.set_engine_constant("ParaboloidEnvMap_paraboloidBasis", &crate::envmap::BASIS);
}

/// Engine constants of the car shaders that come from the rig and the palette (docs/40 section 5).
pub(crate) fn car_constants(scene: &mut Scene, r: &Rig, palette: Option<[[f32; 3]; 3]>, surface: Option<[[f32; 3]; 3]>, emissive_scale: f32) {
    let v4 = |c: [f32; 3]| [c[0], c[1], c[2], 0.0];
    let [amb, sky, ground] = r.ambience_vehicle;
    scene.set_engine_constant("gbuffer_MotionID", &MOTION_ID);
    scene.set_engine_constant("sslighting_ambient", &[v4(amb)]);
    scene.set_engine_constant("sslighting_sky", &[v4(sky)]);
    scene.set_engine_constant("sslighting_ground", &[v4(ground)]);
    scene.set_engine_constant("sslighting_diffuse2", &[v4(r.kicker.0)]);
    scene.set_engine_constant("sslighting_light_dir2", &[v4(r.kicker.1)]);
    scene.set_engine_constant("sslighting_reflectionConstants", &[[r.light.packing, emissive_scale, 1.0, 0.0]]);
    scene.set_engine_constant("sslighting_constants1", &ss_scene::lighting::constants1(&r.light));
    scene.set_engine_constant("ss_deferred_gbuffer_globalFace", &[[1.0, 0.0, 0.0, 0.0]]);
    let debug: Option<Vec<f32>> = std::env::var("SS_PAINT").ok().map(|v| v.split(',').filter_map(|x| x.parse().ok()).collect());
    let palette = match debug.as_deref() {
        Some([a, b, c, d, e, f, g, h, i]) => Some([[*a, *b, *c], [*d, *e, *f], [*g, *h, *i]]),
        _ => palette,
    };
    if let Some([dirt, undercoat, base_metal]) = surface {
        scene.set_engine_constant("VehiclePaintAndDamage_dirtColor", &[v4(dirt)]);
        scene.set_engine_constant("VehiclePaintAndDamage_undercoatColor", &[v4(undercoat)]);
        scene.set_engine_constant("VehiclePaintAndDamage_baseMetalColor", &[v4(base_metal)]);
    }
    if let Some([paint, lacquer, flake]) = palette {
        scene.set_engine_constant("VehiclePaintAndDamage_paintColour", &[v4(paint)]);
        scene.set_engine_constant("VehiclePaintAndDamage_lacquerColour", &[v4(lacquer)]);
        scene.set_engine_constant("VehiclePaintAndDamage_flakeColour", &[v4(flake)]);
    }
}

struct WheelDraw {
    scene: Scene,
    rest: [f32; 3],
    right: bool,
}

/// Where a wheel is in the car frame and how it turns: hub centre, steering yaw and spin angle (radians).
#[derive(Clone, Copy, Debug, Default)]
pub struct WheelPose {
    pub centre: [f32; 3],
    pub steer: f32,
    pub spin: f32,
}

/// `gbuffer_MotionID.x` of the lit materials: the lighting stage treats a zero flag byte as unlit (docs/40 section 4.2).
pub(crate) const MOTION_ID: [[f32; 4]; 1] = [[1.0, 0.0, 0.0, 0.0]];
/// `sslighting_reflectionConstants`: `x` is the `k` of the baked light packing `x / (x + k)` (a zero makes every packed value 1), the same value in the lighting pass.
pub(crate) fn reflection(k: f32) -> [[f32; 4]; 1] {
    [[k, 1.0, 0.0, 0.0]]
}

/// Wheel poses from the car state: the ray start of the suspension lowered by its length (`0x8bd9e0` geometry, docs/36), the steering
/// angle on the front pair, the rim travel of each wheel object (`+0x44`, metres: its rate is the rim speed) over the radius.
pub fn wheel_poses(car: &ss_driving::car::Car, report: &ss_driving::car::Report) -> [WheelPose; 4] {
    std::array::from_fn(|k| {
        let l = car.sim.susp.local[k];
        let s = &car.spec.settings.suspension;
        let radius = if k < 2 { s.front_axle_wheel_radius } else { s.rear_axle_wheel_radius };
        WheelPose { centre: [l[0], l[1] - report.lengths[k], l[2]], steer: if k < 2 { report.steer_angle } else { 0.0 }, spin: car.sim.wheels[k].angle / radius }
    })
}

fn rot_x(a: f32) -> [f32; 16] {
    let (s, c) = a.sin_cos();
    [1., 0., 0., 0., 0., c, s, 0., 0., -s, c, 0., 0., 0., 0., 1.]
}

fn rot_y(a: f32) -> [f32; 16] {
    let (s, c) = a.sin_cos();
    [c, 0., -s, 0., 0., 1., 0., 0., s, 0., c, 0., 0., 0., 0., 1.]
}

/// Matrix of a wheel in the car frame: spin about the axle, the left wheel is the right model turned half a turn (so its spin reverses), then steering and placement.
pub(crate) fn wheel_matrix(right: bool, p: &WheelPose) -> [f32; 16] {
    use ss_scene::scene::{mul, IDENTITY};
    let mut t = IDENTITY;
    t[12..15].copy_from_slice(&p.centre);
    let spin = rot_x(if right { p.spin } else { -p.spin });
    let side = if right { IDENTITY } else { rot_y(std::f32::consts::PI) };
    mul(&mul(&mul(&spin, &side), &rot_y(p.steer)), &t)
}

/// Wheel models of the car: `vehicles/bodies/<car>/<car>_fw_high.model` and `_bw_high.model`, the rule of the vehicle model-set loader `0xac92b0`
/// (`<car>_<fw|bw>` + LOD name + `.model`, LOD names `High Mid Low XLow` from `0xd54354`), with the textures of `<car>_whls.textures`.
/// `SS_WHEEL_LOD=mid` picks another detail level.
async fn load_wheels(device: &wgpu::Device, queue: &wgpu::Queue, a: &Archives<'_>, tex: &Textures<'_>, lib: &Library, car: &str, stats: &mut LoadStats) -> Vec<WheelDraw> {
    let mut out = Vec::new();
    let lod = std::env::var("SS_WHEEL_LOD").unwrap_or_else(|_| "high".into());
    let Some(centres) = crate::archives::entry(a.resident, &format!("vehicles/handling/configs/{car}.rdata")).and_then(|d| ss_driving::car::wheel_centres(&d)) else { return out };
    let scoped = tex.scoped(&format!("vehicles/bodies/{car}/{car}_whls.textures"));
    for (i, c) in centres.iter().enumerate() {
        let axle = if i < 2 { "fw" } else { "bw" };
        let Some(d) = crate::archives::entry(a.resident, &format!("vehicles/bodies/{car}/{car}_{axle}_{lod}.model")) else { continue };
        let Ok(m) = Model::parse(&d) else { continue };
        let StreamLoc::Internal(s) = m.stream_loc(&d) else { continue };
        let mut scene = Scene::new(device, queue);
        scene.set_engine_constant("gbuffer_MotionID", &MOTION_ID);
        scene.set_engine_constant("sslighting_reflectionConstants", &reflection(1.0));
        let r = scene.add_model_textured(device, Some((queue, &scoped)), &m, &d[s..], &[lib], 1).await;
        stats.draws += r.draws;
        scene.finish();
        out.push(WheelDraw { scene, rest: [c[0], c[1], c[2]], right: c[0] >= 0.0 });
    }
    out
}

/// `skydome/<Filename>.model` of the level archive, drawn in the G-buffer at the camera (docs/40 section 6).
async fn load_sky(device: &wgpu::Device, queue: &wgpu::Queue, a: &Archives<'_>, tex: &Textures<'_>, lib: &Library, r: &Rig, stats: &mut LoadStats) -> Option<Scene> {
    let d = crate::archives::entry(a.main, &format!("skydome/{}.model", r.sky))?;
    let m = Model::parse(&d).ok()?;
    let StreamLoc::Internal(s) = m.stream_loc(&d) else { return None };
    let mut scene = Scene::new(device, queue);
    let rep = scene.add_model_textured(device, Some((queue, tex)), &m, &d[s..], &[lib], 1).await;
    stats.draws += rep.draws;
    if stats.first_error.is_none() {
        stats.first_error = rep.build_errors.into_iter().next();
    }
    scene.finish();
    (rep.draws > 0).then_some(scene)
}

/// Block `CRC("GlobalLight OutputDepth gl_sun_light gl_sky")` of the light combinations (docs/40 section 4).
const LIGHT_COMBOS: u32 = 0x26f0_0709;
const LIGHT_BLOCK: &str = "0x6ad80284";
/// Block `CRC("GlobalLight OutputDepth gl_shadow gl_sun_light gl_sky")`: the sun and sky with the cascaded shadow map.
const LIGHT_BLOCK_SHADOW: &str = "0xff0e4b65";

/// The same two combinations with `gl_light_scattering` (the exe's `0x8944a0` feeds `lightscattering_*` every frame, docs/40 section 16).
const LIGHT_BLOCK_SCATTER: &str = "0xf7902e33";
const LIGHT_BLOCK_SHADOW_SCATTER: &str = "0x83866436";

pub(crate) async fn load_lighting(device: &wgpu::Device, queue: &wgpu::Queue, resident: &dyn ArkSource, r: &Rig, shadows: bool) -> Result<(LightPass, Rig), String> {
    let e = find(resident.entries(), LIGHT_COMBOS).ok_or("no light combinations")?;
    let c = ss_materials::cxf::Cxf::parse(resident.read(e).ok_or("light combinations unreadable")?).map_err(|e| e.to_string())?;
    let scatter = std::env::var_os("SS_NO_LS").is_none();
    let wanted = match (shadows, scatter) {
        (true, true) => LIGHT_BLOCK_SHADOW_SCATTER,
        (true, false) => LIGHT_BLOCK_SHADOW,
        (false, true) => LIGHT_BLOCK_SCATTER,
        (false, false) => LIGHT_BLOCK,
    };
    let b = c.blocks.iter().find(|b| b.name == wanted).ok_or("light block missing")?;
    let mut cache = ss_scene::pipeline::ShaderCache::default();
    let p = LightPass::new(device, queue, &mut cache, c.code(&b.vs), c.code(&b.ps)).await.map_err(|e| format!("light pass: {e}"))?;
    p.set_ramp(queue, &r.light);
    Ok((p, r.clone()))
}

/// `SS_CAM_YAW` / `SS_CAM_PITCH` (degrees): turns the camera about the world vertical, then about its right axis, to look at the sky of a
/// frame from the heading of another one (a measurement switch, off by default).
fn turn_for_measurement(cam: &mut ss_camera::Camera) {
    let num = |k: &str| std::env::var(k).ok().and_then(|v| v.parse::<f32>().ok()).unwrap_or(0.0).to_radians();
    let (yaw, pitch) = (num("SS_CAM_YAW"), num("SS_CAM_PITCH"));
    if yaw == 0.0 && pitch == 0.0 {
        return;
    }
    let (sy, cy) = yaw.sin_cos();
    for v in cam.basis.iter_mut() {
        *v = [v[0] * cy + v[2] * sy, v[1], -v[0] * sy + v[2] * cy];
    }
    let (sp, cp) = pitch.sin_cos();
    let [_, u, f] = cam.basis;
    cam.basis[1] = std::array::from_fn(|i| u[i] * cp - f[i] * sp);
    cam.basis[2] = std::array::from_fn(|i| f[i] * cp + u[i] * sp);
}

impl Visual {
    pub async fn new(device: &wgpu::Device, queue: &wgpu::Queue, a: &Archives<'_>, size: (u32, u32), format: wgpu::TextureFormat, o: &Options) -> Visual {
        crate::progress::say("level: indexing the textures of resident.ark");
        let tex = Textures::new(a);
        let mut stats = LoadStats::default();
        crate::progress::say("level: material library of the level");
        let lib = Library::from_ark(a.main);
        let mut level = Scene::new(device, queue);
        level.set_engine_constant("gbuffer_MotionID", &MOTION_ID);
        level.set_engine_constant("sslighting_reflectionConstants", &reflection(1.0));
        crate::progress::say("level: light rig and sector layout");
        let rig_index = Rig::index_requested(a, &o.level, o.subtrack.to_ascii_uppercase(), o.light_rig.as_deref());
        let sectors = if std::env::var_os("SS_ALL_MODELS").is_some() { None } else { LevelSectors::load(a, &o.level, o.subtrack, std::env::var("SS_RIG_INDEX").ok().and_then(|v| v.parse().ok()).or(rig_index).unwrap_or(0)) };
        let far = std::env::var("SS_FAR").ok().and_then(|v| v.parse().ok()).unwrap_or_else(|| sectors.as_ref().map_or(chase::FAR, |ls| (ls.lod.low * 4.0 / 3.0).max(chase::FAR)));
        crate::progress::say("level: reading sector models and textures");
        let map = match &sectors {
            Some(ls) => {
                for (name, v) in ls.lod.fade_constants() {
                    level.set_engine_constant(name, &[v]);
                }
                let boxes = add_sectors(&mut level, device, queue, &tex, a.statics, a.stream, &[&lib], ls, &mut stats).await;
                (std::env::var_os("SS_NO_SECTOR_RULE").is_none()).then(|| ls.map(&boxes))
            }
            None => {
                add_all(&mut level, device, queue, &tex, a.statics, a.stream, &[&lib], &mut stats).await;
                None
            }
        };
        crate::progress::say(&format!("level: {} models, {} draws read; finishing the scene", stats.models, stats.draws));
        level.finish();
        crate::progress::yield_now().await;
        let rig = Rig::load_requested(a, &o.level, o.subtrack.to_ascii_uppercase(), o.light_rig.as_deref());
        let res_lib = Library::from_ark(a.resident);
        crate::progress::say("car: wheels");
        let mut wheels = load_wheels(device, queue, a, &tex, &res_lib, &o.car, &mut stats).await;
        let env = match &rig {
            Some(r) if std::env::var_os("SS_NO_ENVMAP").is_none() => crate::envmap::EnvMap::new(device, queue, a, &tex, &lib, r).await,
            _ => None,
        };
        crate::progress::yield_now().await;
        crate::progress::say("car: body, livery, reflections");
        let car_body = load_car(device, queue, a, &tex, &res_lib, rig.as_ref(), env.as_ref(), o, &mut stats).await;
        if let Some(r) = &rig {
            level.set_engine_constant("sslighting_radiosityTweaks", &[r.radiosity]);
            level.set_engine_constant("sslighting_constants1", &ss_scene::lighting::constants1(&r.light));
            level.set_engine_constant("sslighting_reflectionConstants", &reflection(r.light.packing));
            for w in &mut wheels {
                w.scene.set_engine_constant("sslighting_reflectionConstants", &reflection(r.light.packing));
                w.scene.set_engine_constant("sslighting_constants1", &ss_scene::lighting::constants1(&r.light));
            }
        }
        crate::progress::yield_now().await;
        crate::progress::say("sky and lighting");
        let sky = match &rig {
            Some(r) => load_sky(device, queue, a, &tex, &lib, r, &mut stats).await,
            None => None,
        };
        let shadows = std::env::var_os("SS_NO_SHADOW").is_none();
        let lighting = match &rig {
            Some(r) => load_lighting(device, queue, a.resident, r, shadows).await.map_err(|e| stats.first_error.get_or_insert(e)).ok(),
            None => None,
        };
        let t = ss_scene::pipeline::timings();
        crate::progress::say(&format!("profile: shader parse+translate {:.1} s, shader modules {:.1} s ({:.0}), pipelines {:.1} s ({:.0}), awaited one by one", t[0] / 1e3, t[1] / 1e3, t[3], t[2] / 1e3, t[4]));
        stats.pipelines = level.pipeline_count();
        (stats.textures_requested, stats.textures_uploaded) = level.texture_counts();
        crate::progress::say(&format!("post-processing chain ({} pipelines so far, {}/{} textures)", stats.pipelines, stats.textures_uploaded, stats.textures_requested));
        crate::progress::yield_now().await;
        let targets = Targets::new(device, size.0, size.1);
        let lum = Lum::new(device);
        let caps = ss_render::targets::Caps { rgba16f: true, r32f: true, depth: None };
        let state = std::env::var("SS_POST_STATE").ok().filter(|s| !s.is_empty());
        crate::progress::say("post: chain");
        crate::progress::yield_now().await;
        let post = match &rig {
            Some(r) if !format.is_srgb() && std::env::var_os("SS_NO_POST").is_none() => Post::new(device, queue, caps, a, r, size, state.as_deref()).await.map_err(|e| stats.first_error.get_or_insert(e)).ok().map(RefCell::new),
            _ => None,
        };
        crate::progress::say("post: resolve pass");
        crate::progress::yield_now().await;
        let (resolve, resolve_bind, mode) = resolve_pass(device, &targets, format, &lum);
        crate::progress::say("flare");
        crate::progress::yield_now().await;
        let flare = match (&rig, lighting.is_some(), std::env::var_os("SS_NO_FLARE")) {
            (Some(r), true, None) => crate::flare::Flare::new(device, queue, a, &tex, &lib, r, size, far).await,
            _ => None,
        };
        crate::progress::say("trucks");
        let trucks = match o.game_mode.as_deref().and_then(ss_modes::Kind::of_season_mode) {
            Some(ss_modes::Kind::Survival) => crate::trucks::Layer::load(device, queue, a, &tex, &res_lib, &lib, rig.as_ref()).await,
            Some(ss_modes::Kind::AirStrike | ss_modes::Kind::AirRevenge) => crate::trucks::Layer::load_heli(device, queue, a, &tex, &res_lib, rig.as_ref()).await,
            _ => None,
        };
        Visual { trucks, env, far, prof: crate::prof::Prof::from_env(), sectors: map, shadow: (lighting.is_some() && shadows).then(|| ShadowTargets::new(device)), post, format, lum, level, car_body, wheels, sky, lighting, targets, car_box: CarBox::new(device), resolve, resolve_bind, mode, stats, powerplay: None, particle_pass: ss_scene::particles::ParticlePass::new(device, 4096), effects: effects_from_env(device, size), prev_cam: RefCell::new(None), flare, post_clock: std::cell::Cell::new(None) }
    }

    pub fn resize(&mut self, device: &wgpu::Device, format: wgpu::TextureFormat, size: (u32, u32)) {
        if size == self.targets.size || size.0 == 0 || size.1 == 0 {
            return;
        }
        self.targets = Targets::new(device, size.0, size.1);
        let (p, b, m) = resolve_pass(device, &self.targets, format, &self.lum);
        (self.resolve, self.resolve_bind, self.mode) = (p, b, m);
        if let Some(p) = &self.post {
            p.borrow_mut().resize(device, size);
        }
        if let Some(f) = &mut self.flare {
            f.resize(device, size);
        }
    }

    /// Sets the constants of the scenes that carry the car for `cam`: the level, the body and the four wheels.
    fn place(&self, queue: &wgpu::Queue, cam: &ss_scene::Camera, car: &CarPlacement, class: usize) {
        self.level.set_camera_for(queue, cam, &ss_scene::scene::IDENTITY, class);
        if let Some(l) = &self.powerplay {
            if let Some((_, r)) = &self.lighting {
                l.set_packing(r.light.packing);
                l.set_constants1(&ss_scene::lighting::constants1(&r.light));
            } else {
                l.set_packing(1.0);
            }
            l.place(queue, cam);
        }
        if let Some(b) = &self.car_body {
            b.set_camera_for(queue, cam, &car.model, class);
        }
        if let Some(t) = &self.trucks {
            t.place(queue, cam, &car.trucks, &car.barrels, &car.drones, class);
        }
        for (k, w) in self.wheels.iter().enumerate() {
            let pose = car.wheels.map_or(WheelPose { centre: w.rest, ..Default::default() }, |p| p[k]);
            w.scene.set_camera_for(queue, cam, &ss_scene::scene::mul(&wheel_matrix(w.right, &pose), &car.model), class);
        }
    }

    /// The three cascades of the sun shadow map, each submitted on its own because the constants of a scene are written per submission.
    /// Returns the `ShadowMap_*` pixel constants for the lighting pass.
    fn render_shadow(&self, device: &wgpu::Device, queue: &wgpu::Queue, cam: &ss_scene::Camera, car: &CarPlacement, main_levels: &[u8]) -> Option<Vec<(usize, [f32; 4])>> {
        let (st, (_, rig)) = (self.shadow.as_ref()?, self.lighting.as_ref()?);
        let cascades = shadow::fit(cam, rig.light.travel, &rig.shadow, chase::NEAR);
        for (k, c) in cascades.iter().enumerate() {
            if let Some(map) = &self.sectors {
                self.level.set_sector_levels(map.shadow_levels(cam.eye, main_levels, &c.camera.planes(), SHADOW_MAX_LOD));
            }
            self.place(queue, &c.camera, car, 1);
            let mut scenes = vec![(&self.level, &c.camera)];
            scenes.extend(self.car_body.iter().map(|b| (b, &c.camera)));
            scenes.extend(self.wheels.iter().map(|w| (&w.scene, &c.camera)));
            scenes.extend(self.trucks.iter().flat_map(|t| t.scenes(&c.camera, car.trucks.len(), &car.barrels, car.drones.len())));
            scenes.extend(self.powerplay.iter().flat_map(|l| l.scenes(&c.camera)));
            let mut enc = device.create_command_encoder(&Default::default());
            st.render(&mut enc, &scenes, k);
            queue.submit([enc.finish()]);
        }
        Some(shadow::constants(cam, &cascades, &rig.shadow))
    }

    /// `SS_ORBIT=<yaw degrees>,<distance>,<height>` replaces the camera by one circling the car (inspection of the model from any side).
    fn orbit(car: &CarPlacement, camera: &ss_camera::Camera) -> Option<ss_camera::Camera> {
        let spec = std::env::var("SS_ORBIT").ok()?;
        let v: Vec<f32> = spec.split(',').filter_map(|x| x.trim().parse().ok()).collect();
        let [yaw, dist, h] = v[..] else { return None };
        let m = &car.model;
        let (s, c) = yaw.to_radians().sin_cos();
        let axis = |i: usize, k: f32| [m[4 * i] * k, m[4 * i + 1] * k, m[4 * i + 2] * k];
        let target = [m[12] + m[4] * 0.35, m[13] + m[5] * 0.35, m[14] + m[6] * 0.35];
        let off: Vec<[f32; 3]> = vec![axis(0, dist * s), axis(2, dist * c), axis(1, h)];
        let eye: [f32; 3] = std::array::from_fn(|j| target[j] + off[0][j] + off[1][j] + off[2][j]);
        let mut f: [f32; 3] = std::array::from_fn(|j| target[j] - eye[j]);
        let n = f.iter().map(|x| x * x).sum::<f32>().sqrt();
        f = f.map(|x| x / n);
        let mut r = [f[2], 0.0, -f[0]];
        let rn = (r[0] * r[0] + r[2] * r[2]).sqrt().max(1e-6);
        r = r.map(|x| x / rn);
        let u = [f[1] * r[2] - f[2] * r[1], f[2] * r[0] - f[0] * r[2], f[0] * r[1] - f[1] * r[0]];
        Some(ss_camera::Camera { pos: eye, basis: [r, u, f], fov: 0.6, near: 0.1, ..camera.clone() })
    }

    /// Draws one frame into `target` (a view of the format given to `new`); `car_model` places the car mesh.
    pub fn render(&self, device: &wgpu::Device, queue: &wgpu::Queue, target: &wgpu::TextureView, camera: &ss_camera::Camera, car: &CarPlacement, view: ViewMode) {
        let (w, h) = self.targets.size;
        let lap = |name: &'static str| {
            if let Some(p) = &self.prof {
                let _ = device.poll(wgpu::PollType::wait_indefinitely());
                p.lap(name);
            }
        };
        if let Some(p) = &self.prof {
            p.start();
        }
        let orbit = Self::orbit(car, camera);
        let mut eye_cam = orbit.unwrap_or_else(|| camera.clone());
        eye_cam.far = self.far;
        turn_for_measurement(&mut eye_cam);
        let cam = chase::scene_camera(&eye_cam, w, h);
        let main_levels = self.sectors.as_ref().map_or_else(Vec::new, |m| m.levels(cam.eye, &cam.planes()));
        lap("levels");
        let shadow_constants = self.render_shadow(device, queue, &cam, car, &main_levels);
        lap("shadow");
        if std::env::var_os("SS_SECTOR_DEBUG").is_some() {
            if let Some(m) = &self.sectors {
                let c = m.camera_sector(cam.eye[0], cam.eye[2]);
                let mut h = [0usize; 5];
                main_levels.iter().for_each(|&l| h[l as usize] += 1);
                eprintln!("sector debug: eye {:?} camera sector {c:?} levels histogram {h:?}", cam.eye);
                if let Some(c) = c {
                    let by_dist: Vec<(usize, f32, u8, u8)> = (0..m.sectors.len()).map(|i| (i, m.distance(i, cam.eye[0], cam.eye[2]), m.rows.get(c).map_or(3, |r| r[i]), main_levels[i])).filter(|x| x.1 > 600.0 && x.1 < 1700.0).collect();
                    eprintln!("sectors 600..1700 m (index, distance, row, level): {by_dist:?}");
                }
            }
        }
        self.level.set_sector_levels(main_levels);
        if let (Some(env), Some(body)) = (&self.env, &self.car_body) {
            body.set_engine_constant("ParaboloidEnvMap_paraboloidBasis", &env.render(device, queue, &car.model));
        }
        lap("reflection");
        self.place(queue, &cam, car, 0);
        if let (Some(sky), Some((_, rig))) = (&self.sky, &self.lighting) {
            let (s, c) = rig.sky_rotation.to_radians().sin_cos();
            let spin = [c, 0., -s, 0., 0., 1., 0., 0., s, 0., c, 0., 0., 0., 0., 1.];
            let mut at = ss_scene::scene::IDENTITY;
            at[12..15].copy_from_slice(&[cam.eye[0], cam.eye[1] + rig.sky_height, cam.eye[2]]);
            sky.set_camera_model(queue, &cam, &ss_scene::scene::mul(&spin, &at));
        }
        self.car_box.write(queue, &ss_scene::scene::mul(&car.model, &cam.view_proj()), car);
        let lit = view == 0 && self.lighting.is_some();
        if let (true, Some(p)) = (lit, &self.post) {
            let dt = self.post_clock.replace(Some(car.clock)).map_or(0.0, |t| (car.clock - t).max(0.0));
            p.borrow_mut().step(dt as f32, &car.post);
        }
        let mode = if lit { 4 } else if view == 5 { 0 } else { view };
        queue.write_buffer(&self.mode, 0, &[mode.to_le_bytes(), EXPOSURE_KEY.to_le_bytes()].concat());
        lap("place");
        let mut enc = device.create_command_encoder(&Default::default());
        let mut scenes = vec![(&self.level, &cam)];
        scenes.extend(self.car_body.iter().map(|b| (b, &cam)));
        scenes.extend(self.wheels.iter().map(|w| (&w.scene, &cam)));
        scenes.extend(self.sky.iter().map(|b| (b, &cam)));
        scenes.extend(self.trucks.iter().flat_map(|t| t.scenes(&cam, car.trucks.len(), &car.barrels, car.drones.len())));
        scenes.extend(self.powerplay.iter().flat_map(|l| l.scenes(&cam)));
        Scene::render_gbuffer(&mut enc, &self.targets, &scenes, [0.0, 0.0, 1.0, 1.0]);
        if self.prof.is_some() {
            queue.submit([enc.finish()]);
            lap("gbuffer");
            if let Some(p) = &self.prof {
                p.note("calls[draw,pipe,bind,vb]", self.level.take_counts());
            }
            enc = device.create_command_encoder(&Default::default());
        }
        if self.car_body.is_none() && self.wheels.is_empty() {
            self.car_box.draw(&mut enc, &self.targets);
        }
        match &self.lighting {
            Some((pass, rig)) => {
                let frame = self.shadow.as_ref().zip(shadow_constants.as_deref()).map(|(st, constants)| {
                    st.resolve(device, &mut enc);
                    ShadowFrame { map: &st.map, constants }
                });
                pass.encode(device, queue, &mut enc, &self.targets, &cam, &rig.light, frame.as_ref());
                Scene::render_forward(&mut enc, &self.targets, &scenes, [0.0, 0.0, 1.0, 1.0], false);
                self.particle_pass.draw(device, queue, &mut enc, &self.targets, &cam, &car.particles);
            }
            None => {
                Scene::render_forward(&mut enc, &self.targets, &scenes, [0.0, 0.0, 1.0, 1.0], true);
            }
        }
        if self.prof.is_some() {
            queue.submit([enc.finish()]);
            lap("light+forward");
            enc = device.create_command_encoder(&Default::default());
        }
        if let (true, Some((fx, mb, dof))) = (lit, &self.effects) {
            queue.submit([enc.finish()]);
            let prev = self.prev_cam.replace(Some(cam));
            let mb = mb.zip(prev.as_ref()).map(|(g, p)| ss_scene::effects::MotionBlur::from_cameras(p, &cam, (w, h), g));
            fx.encode(device, queue, &self.targets, &cam, mb.as_ref(), dof.as_ref());
            enc = device.create_command_encoder(&Default::default());
        }
        if let (true, Some(f)) = (lit, &self.flare) {
            queue.submit([enc.finish()]);
            f.render(device, queue, &cam, &self.targets.hdr);
            enc = device.create_command_encoder(&Default::default());
        }
        let posted = lit && self.post.as_ref().is_some_and(|p| p.borrow_mut().encode(&mut enc, &self.targets.hdr, target, self.format).is_ok());
        if lit && !posted {
            self.lum.encode(device, &mut enc, &self.targets);
        }
        if !posted {
            let mut rp = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("resolve"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: target, depth_slice: None, resolve_target: None, ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store } })],
                ..Default::default()
            });
            rp.set_pipeline(&self.resolve);
            rp.set_bind_group(0, &self.resolve_bind, &[]);
            rp.draw(0..3, 0..1);
        }
        queue.submit([enc.finish()]);
        lap("post");
        if let Some(p) = &self.prof {
            p.end_frame();
        }
    }
}

/// `SS_MB=<gain>` (velocity multiplier x blur amount; the data's base file gives 8 x 0.5) and `SS_DOF=1` (the Start Grid state's distances) or
/// `SS_DOF=near,mid1,mid2,far,blur`.
fn effects_from_env(device: &wgpu::Device, size: (u32, u32)) -> Option<(ss_scene::effects::Effects, Option<f32>, Option<ss_scene::effects::Dof>)> {
    let mb = std::env::var("SS_MB").ok().map(|v| v.parse::<f32>().unwrap_or(4.0));
    let dof = std::env::var("SS_DOF").ok().map(|v| {
        let n: Vec<f32> = v.split(',').filter_map(|x| x.parse().ok()).collect();
        match n[..] {
            [a, b, c, d, e] => ss_scene::effects::Dof::from_focus(a, b, c, d, e, 1.0),
            _ => ss_scene::effects::Dof::from_focus(2.0, 3.0, 5.0, 10000.0, 1.6, 1.0),
        }
    });
    (mb.is_some() || dof.is_some()).then(|| (ss_scene::effects::Effects::new(device, size), mb, dof))
}

fn resolve_pass(device: &wgpu::Device, t: &Targets, format: wgpu::TextureFormat, lum: &Lum) -> (wgpu::RenderPipeline, wgpu::BindGroup, wgpu::Buffer) {
    let module = device.create_shader_module(wgpu::include_wgsl!("resolve.wgsl"));
    let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("resolve"),
        layout: None,
        vertex: wgpu::VertexState { module: &module, entry_point: Some("vs"), compilation_options: Default::default(), buffers: &[] },
        fragment: Some(wgpu::FragmentState { module: &module, entry_point: Some("fs"), compilation_options: Default::default(), targets: &[Some(format.into())] }),
        primitive: Default::default(),
        depth_stencil: None,
        multisample: Default::default(),
        multiview_mask: None,
        cache: None,
    });
    let mode = device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some("mode"), contents: &[0u8; 16], usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST });
    let views: Vec<wgpu::TextureView> = t.gbuffer.iter().map(|x| x.create_view(&Default::default())).collect();
    let hdr = t.hdr.create_view(&Default::default());
    let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("resolve"),
        layout: &pipeline.get_bind_group_layout(0),
        entries: &[
            wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&views[0]) },
            wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&views[1]) },
            wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&views[2]) },
            wgpu::BindGroupEntry { binding: 3, resource: mode.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::TextureView(&hdr) },
            wgpu::BindGroupEntry { binding: 5, resource: wgpu::BindingResource::TextureView(&lum.avg_view) },
        ],
    });
    (pipeline, bind, mode)
}

/// The G-buffer albedo plus the forward phase shown as the picture (no lighting stage).
pub struct Resolve {
    pipeline: wgpu::RenderPipeline,
    bind: wgpu::BindGroup,
    mode: wgpu::Buffer,
    lum: Lum,
}

impl Resolve {
    pub fn new(device: &wgpu::Device, t: &Targets, format: wgpu::TextureFormat) -> Resolve {
        let lum = Lum::new(device);
        let (pipeline, bind, mode) = resolve_pass(device, t, format, &lum);
        Resolve { pipeline, bind, mode, lum }
    }

    /// The lit picture: log-average exposure of the HDR target, then the tone mapping (mode 4 of the resolve shader).
    pub fn draw_lit(&self, device: &wgpu::Device, queue: &wgpu::Queue, enc: &mut wgpu::CommandEncoder, t: &Targets, target: &wgpu::TextureView) {
        self.lum.encode(device, enc, t);
        self.pass(queue, enc, target, 4, EXPOSURE_KEY);
    }

    /// The lit picture at a fixed exposure `key` (a dark scene would otherwise be scaled up by the adaptive one).
    pub fn draw_fixed(&self, queue: &wgpu::Queue, enc: &mut wgpu::CommandEncoder, target: &wgpu::TextureView, key: f32) {
        self.pass(queue, enc, target, 6, key);
    }

    pub fn draw(&self, queue: &wgpu::Queue, enc: &mut wgpu::CommandEncoder, target: &wgpu::TextureView) {
        self.pass(queue, enc, target, 5, EXPOSURE_KEY);
    }

    fn pass(&self, queue: &wgpu::Queue, enc: &mut wgpu::CommandEncoder, target: &wgpu::TextureView, mode: u32, key: f32) {
        queue.write_buffer(&self.mode, 0, &[mode.to_le_bytes(), key.to_le_bytes()].concat());
        let mut rp = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("resolve"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: target, depth_slice: None, resolve_target: None, ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store } })],
            ..Default::default()
        });
        rp.set_pipeline(&self.pipeline);
        rp.set_bind_group(0, &self.bind, &[]);
        rp.draw(0..3, 0..1);
    }
}

/// Where and how big the car stand-in is: the chassis collision box of the physics (docs/36 section 4).
#[derive(Clone, Debug)]
pub struct CarPlacement {
    pub model: [f32; 16],
    pub half: [f32; 3],
    /// Box centre in the car frame.
    pub center: [f32; 3],
    /// Wheel poses of the car state; `None` draws the wheels at their rest position.
    pub wheels: Option<[WheelPose; 4]>,
    /// Particle sprites to blend over the lit picture (docs/48), far to near; empty without `SS_FX`.
    pub particles: Vec<ss_scene::particles::Sprite>,
    /// Game time of this picture in seconds: the post-process states fade over it (docs/40 section 19).
    pub clock: f64,
    /// Target weights of the `PostProcessDatabase` states this frame.
    pub post: crate::post::PostWeights,
    /// Poses of the convoy's trucks (`trucks::pose`); empty outside a Survival event.
    pub trucks: Vec<[f32; 16]>,
    /// Barrels in flight (red or not, model matrix) and the drones; empty outside a Survival event.
    pub barrels: Vec<(bool, [f32; 16])>,
    pub drones: Vec<crate::trucks::DronePose>,
}

/// Untextured box drawn into the G-buffer where the car body mesh would be (the body model is not renderable yet, docs/39 section 7).
struct CarBox {
    pipeline: wgpu::RenderPipeline,
    uniform: wgpu::Buffer,
    bind: wgpu::BindGroup,
}

impl CarBox {
    fn new(device: &wgpu::Device) -> CarBox {
        let module = device.create_shader_module(wgpu::include_wgsl!("carbox.wgsl"));
        let target = Some(wgpu::ColorTargetState { format: ss_scene::graph::GBUFFER_FORMAT, blend: None, write_mask: wgpu::ColorWrites::ALL });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("car box"),
            layout: None,
            vertex: wgpu::VertexState { module: &module, entry_point: Some("vs"), compilation_options: Default::default(), buffers: &[] },
            fragment: Some(wgpu::FragmentState { module: &module, entry_point: Some("fs"), compilation_options: Default::default(), targets: &[target.clone(), target.clone(), target] }),
            primitive: Default::default(),
            depth_stencil: Some(wgpu::DepthStencilState { format: ss_scene::graph::DEPTH_FORMAT, depth_write_enabled: Some(true), depth_compare: Some(wgpu::CompareFunction::LessEqual), stencil: Default::default(), bias: Default::default() }),
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });
        let uniform = device.create_buffer(&wgpu::BufferDescriptor { label: Some("car box"), size: 112, usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        let bind = device.create_bind_group(&wgpu::BindGroupDescriptor { label: None, layout: &pipeline.get_bind_group_layout(0), entries: &[wgpu::BindGroupEntry { binding: 0, resource: uniform.as_entire_binding() }] });
        CarBox { pipeline, uniform, bind }
    }

    fn write(&self, queue: &wgpu::Queue, mvp: &[f32; 16], c: &CarPlacement) {
        let mut v: Vec<f32> = mvp.to_vec();
        v.extend([c.half[0], c.half[1], c.half[2], 0.0, c.center[0], c.center[1], c.center[2], 0.0, 0.75, 0.05, 0.05, 1.0]);
        queue.write_buffer(&self.uniform, 0, &v.iter().flat_map(|x| x.to_le_bytes()).collect::<Vec<u8>>());
    }

    fn draw(&self, enc: &mut wgpu::CommandEncoder, t: &Targets) {
        let views: Vec<wgpu::TextureView> = t.gbuffer.iter().map(|x| x.create_view(&Default::default())).collect();
        let depth = t.depth.create_view(&Default::default());
        let att = |v| Some(wgpu::RenderPassColorAttachment { view: v, depth_slice: None, resolve_target: None, ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store } });
        let mut rp = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("car box"),
            color_attachments: &[att(&views[0]), att(&views[1]), att(&views[2])],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &depth,
                depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store }),
                stencil_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store }),
            }),
            ..Default::default()
        });
        rp.set_pipeline(&self.pipeline);
        rp.set_bind_group(0, &self.bind, &[]);
        rp.draw(0..36, 0..1);
    }
}

/// `Sectors/Shadows/Max Shadow Lod` (`[0xd36864]`, `.data`): the highest level a shadow cascade draws a sector at.
const SHADOW_MAX_LOD: u8 = 3;

/// `PostProcess/SSToneMapper/Exposure Key` of the midday rigs (docs/40 section 7); the original adapts the average over time, this stand-in does not.
const EXPOSURE_KEY: f32 = 0.19;

/// Log-average luminance of `color`: 16 x 16 cells of 8 x 8 taps, then their mean (the original's `LogLuminance` and `ExpLuminance` shape, without adaptation).
struct Lum {
    cells: wgpu::RenderPipeline,
    avg: wgpu::RenderPipeline,
    t16: wgpu::TextureView,
    avg_view: wgpu::TextureView,
}

impl Lum {
    fn new(device: &wgpu::Device) -> Lum {
        let module = device.create_shader_module(wgpu::include_wgsl!("lum.wgsl"));
        let target = |entry| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(entry),
                layout: None,
                vertex: wgpu::VertexState { module: &module, entry_point: Some("vs"), compilation_options: Default::default(), buffers: &[] },
                fragment: Some(wgpu::FragmentState {
                    module: &module,
                    entry_point: Some(entry),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::TextureFormat::R16Float.into())],
                }),
                primitive: Default::default(),
                depth_stencil: None,
                multisample: Default::default(),
                multiview_mask: None,
                cache: None,
            })
        };
        let tex = |n| {
            device
                .create_texture(&wgpu::TextureDescriptor {
                    label: Some("lum"),
                    size: wgpu::Extent3d { width: n, height: n, depth_or_array_layers: 1 },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format: wgpu::TextureFormat::R16Float,
                    usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
                    view_formats: &[],
                })
                .create_view(&Default::default())
        };
        Lum { cells: target("cells"), avg: target("average"), t16: tex(16), avg_view: tex(1) }
    }

    fn encode(&self, device: &wgpu::Device, enc: &mut wgpu::CommandEncoder, t: &Targets) {
        let hdr = t.hdr.create_view(&Default::default());
        let pass = |enc: &mut wgpu::CommandEncoder, pipe: &wgpu::RenderPipeline, to: &wgpu::TextureView, a: &wgpu::TextureView, b: &wgpu::TextureView| {
            let bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: None,
                layout: &pipe.get_bind_group_layout(0),
                entries: &[wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(a) }, wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(b) }],
            });
            let mut rp = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("luminance"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: to, depth_slice: None, resolve_target: None, ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store } })],
                ..Default::default()
            });
            rp.set_pipeline(pipe);
            rp.set_bind_group(0, &bg, &[]);
            rp.draw(0..3, 0..1);
        };
        pass(enc, &self.cells, &self.t16, &hdr, &self.avg_view);
        pass(enc, &self.avg, &self.avg_view, &hdr, &self.t16);
    }
}
