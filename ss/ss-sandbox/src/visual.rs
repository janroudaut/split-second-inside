//! The level and the car on the GPU, and the stand-in for the lighting stage that turns the G-buffer into a picture (docs/39 section 5).
use crate::archives::Archives;
use crate::rig::{self, Rig};
use crate::sim::Options;
use crate::chase;
use crate::textures::Textures;
use ss_assets::ark::{find, sniff, stream_hash, ArkSource, Kind};
use ss_assets::model::{Model, StreamLoc};
use ss_materials::Library;
use ss_scene::lighting::LightPass;
use ss_scene::{Scene, Targets, TextureLoader};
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
    /// The car body, placed as a whole by the car matrix; `None` when the model does not load.
    car_body: Option<Scene>,
    /// One scene per wheel with its matrix in the car frame (front +x, front -x, rear +x, rear -x).
    wheels: Vec<(Scene, [f32; 16])>,
    /// The sky object (`0x78ba90`): placed at the camera every frame.
    sky: Option<Scene>,
    lighting: Option<(LightPass, Rig)>,
    pub targets: Targets,
    car_box: CarBox,
    resolve: wgpu::RenderPipeline,
    resolve_bind: wgpu::BindGroup,
    mode: wgpu::Buffer,
    lum: Lum,
    pub stats: LoadStats,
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

/// Body model of the car on the grid (docs/40 section 2): `vehicles/bodies/<car>/<car>_high.model` with the cage points of `<car>.deform`,
/// paint colours of palette entry 0.
#[allow(clippy::too_many_arguments)]
async fn load_car(device: &wgpu::Device, queue: &wgpu::Queue, a: &Archives<'_>, tex: &Textures<'_>, lib: &Library, rig: Option<&Rig>, o: &Options, stats: &mut LoadStats) -> Option<Scene> {
    let car = &o.car;
    let d = crate::archives::entry(a.resident, &format!("vehicles/bodies/{car}/{car}_high.model"))?;
    let m = Model::parse(&d).ok()?;
    let StreamLoc::Internal(s) = m.stream_loc(&d) else { return None };
    let points = ss_assets::deform::points(&crate::archives::entry(a.resident, &format!("vehicles/bodies/{car}/{car}.deform"))?).ok()?;
    let mut scene = Scene::new(device, queue);
    scene.set_deform_points(device, queue, &points);
    if let Some(r) = rig {
        car_constants(&mut scene, r, rig::palette(a, car, 0));
    }
    let r = scene.add_model_textured(device, Some((queue, tex)), &m, &d[s..], &[lib], 1).await;
    stats.draws += r.draws;
    stats.build_errors += r.build_errors.len();
    if stats.first_error.is_none() {
        stats.first_error = r.build_errors.into_iter().next();
    }
    scene.finish();
    (r.draws > 0).then_some(scene)
}

/// Engine constants of the car shaders that come from the rig and the palette (docs/40 section 5).
fn car_constants(scene: &mut Scene, r: &Rig, palette: Option<[[f32; 3]; 3]>) {
    let v4 = |c: [f32; 3]| [c[0], c[1], c[2], 0.0];
    let [amb, sky, ground] = r.ambience_vehicle;
    scene.set_engine_constant("sslighting_ambient", &[v4(amb)]);
    scene.set_engine_constant("sslighting_sky", &[v4(sky)]);
    scene.set_engine_constant("sslighting_ground", &[v4(ground)]);
    scene.set_engine_constant("sslighting_diffuse2", &[v4(r.kicker.0)]);
    scene.set_engine_constant("sslighting_light_dir2", &[v4(r.kicker.1)]);
    scene.set_engine_constant("sslighting_reflectionConstants", &[[1.0, 1.0, 0.0, 0.0]]);
    scene.set_engine_constant("ss_deferred_gbuffer_globalFace", &[[1.0, 0.0, 0.0, 0.0]]);
    if let Some([paint, lacquer, flake]) = palette {
        scene.set_engine_constant("VehiclePaintAndDamage_paintColour", &[v4(paint)]);
        scene.set_engine_constant("VehiclePaintAndDamage_lacquerColour", &[v4(lacquer)]);
        scene.set_engine_constant("VehiclePaintAndDamage_flakeColour", &[v4(flake)]);
    }
}

/// Wheel model entries of the resident archive (front, rear), chosen by `SS_WHEEL=<front hex>,<rear hex>` while the naming is open.
const DEFAULT_WHEELS: &str = "1f008d6c,09ca4190";

async fn load_wheels(device: &wgpu::Device, queue: &wgpu::Queue, a: &Archives<'_>, tex: &Textures<'_>, lib: &Library, car: &str, stats: &mut LoadStats) -> Vec<(Scene, [f32; 16])> {
    let mut out = Vec::new();
    let sel = std::env::var("SS_WHEEL").unwrap_or_else(|_| DEFAULT_WHEELS.into());
    let hashes: Vec<u32> = sel.split(',').filter_map(|h| u32::from_str_radix(h, 16).ok()).collect();
    let Some(centres) = crate::archives::entry(a.resident, &format!("vehicles/handling/configs/{car}.rdata")).and_then(|d| ss_driving::car::wheel_centres(&d)) else { return out };
    for (i, c) in centres.iter().enumerate() {
        let Some(&h) = hashes.get(usize::from(i >= 2)).or(hashes.first()) else { break };
        let Some(e) = find(a.resident.entries(), h) else { continue };
        let Some(d) = a.resident.read(e) else { continue };
        let Ok(m) = Model::parse(&d) else { continue };
        let StreamLoc::Internal(s) = m.stream_loc(&d) else { continue };
        let mut scene = Scene::new(device, queue);
        let r = scene.add_model_textured(device, Some((queue, tex)), &m, &d[s..], &[lib], 1).await;
        stats.draws += r.draws;
        scene.finish();
        let flip = if c[0] < 0.0 { [-1., 0., 0., 0., 0., 1., 0., 0., 0., 0., -1., 0., 0., 0., 0., 1.] } else { ss_scene::scene::IDENTITY };
        let mut t = ss_scene::scene::IDENTITY;
        t[12..15].copy_from_slice(&c[..3]);
        out.push((scene, ss_scene::scene::mul(&flip, &t)));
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

async fn load_lighting(device: &wgpu::Device, queue: &wgpu::Queue, a: &Archives<'_>, r: &Rig) -> Result<(LightPass, Rig), String> {
    let e = find(a.resident.entries(), LIGHT_COMBOS).ok_or("no light combinations")?;
    let c = ss_materials::cxf::Cxf::parse(a.resident.read(e).ok_or("light combinations unreadable")?).map_err(|e| e.to_string())?;
    let b = c.blocks.iter().find(|b| b.name == LIGHT_BLOCK).ok_or("light block missing")?;
    let mut cache = ss_scene::pipeline::ShaderCache::default();
    let p = LightPass::new(device, queue, &mut cache, c.code(&b.vs), c.code(&b.ps)).await.map_err(|e| format!("light pass: {e}"))?;
    p.set_ramp(queue, &r.light);
    Ok((p, r.clone()))
}

impl Visual {
    pub async fn new(device: &wgpu::Device, queue: &wgpu::Queue, a: &Archives<'_>, size: (u32, u32), format: wgpu::TextureFormat, o: &Options) -> Visual {
        let tex = Textures::new(a);
        let mut stats = LoadStats::default();
        let lib = Library::from_ark(a.main);
        let mut level = Scene::new(device, queue);
        add_all(&mut level, device, queue, &tex, a.statics, a.stream, &[&lib], &mut stats).await;
        level.finish();
        let rig = Rig::load(a, &o.level, o.subtrack.to_ascii_uppercase());
        let res_lib = Library::from_ark(a.resident);
        let wheels = load_wheels(device, queue, a, &tex, &res_lib, &o.car, &mut stats).await;
        let car_body = load_car(device, queue, a, &tex, &res_lib, rig.as_ref(), o, &mut stats).await;
        if let Some(r) = &rig {
            level.set_engine_constant("sslighting_radiosityTweaks", &[r.radiosity]);
        }
        let sky = match &rig {
            Some(r) => load_sky(device, queue, a, &tex, &lib, r, &mut stats).await,
            None => None,
        };
        let lighting = match &rig {
            Some(r) => load_lighting(device, queue, a, r).await.map_err(|e| stats.first_error.get_or_insert(e)).ok(),
            None => None,
        };
        stats.pipelines = level.pipeline_count();
        (stats.textures_requested, stats.textures_uploaded) = level.texture_counts();
        let targets = Targets::new(device, size.0, size.1);
        let lum = Lum::new(device);
        let (resolve, resolve_bind, mode) = resolve_pass(device, &targets, format, &lum);
        Visual { lum, level, car_body, wheels, sky, lighting, targets, car_box: CarBox::new(device), resolve, resolve_bind, mode, stats }
    }

    pub fn resize(&mut self, device: &wgpu::Device, format: wgpu::TextureFormat, size: (u32, u32)) {
        if size == self.targets.size || size.0 == 0 || size.1 == 0 {
            return;
        }
        self.targets = Targets::new(device, size.0, size.1);
        let (p, b, m) = resolve_pass(device, &self.targets, format, &self.lum);
        (self.resolve, self.resolve_bind, self.mode) = (p, b, m);
    }

    /// Draws one frame into `target` (a view of the format given to `new`); `car_model` places the car mesh.
    pub fn render(&self, device: &wgpu::Device, queue: &wgpu::Queue, target: &wgpu::TextureView, camera: &ss_camera::Camera, car: &CarPlacement, view: ViewMode) {
        let (w, h) = self.targets.size;
        let cam = chase::scene_camera(camera, w, h);
        self.level.set_camera(queue, &cam);
        if let Some(b) = &self.car_body {
            b.set_camera_model(queue, &cam, &car.model);
        }
        for (w, local) in &self.wheels {
            w.set_camera_model(queue, &cam, &ss_scene::scene::mul(local, &car.model));
        }
        if let (Some(sky), Some((_, rig))) = (&self.sky, &self.lighting) {
            let (s, c) = rig.sky_rotation.to_radians().sin_cos();
            let spin = [c, 0., -s, 0., 0., 1., 0., 0., s, 0., c, 0., 0., 0., 0., 1.];
            let mut at = ss_scene::scene::IDENTITY;
            at[12..15].copy_from_slice(&[cam.eye[0], cam.eye[1] + rig.sky_height, cam.eye[2]]);
            sky.set_camera_model(queue, &cam, &ss_scene::scene::mul(&spin, &at));
        }
        self.car_box.write(queue, &ss_scene::scene::mul(&car.model, &cam.view_proj()), car);
        let lit = view == 0 && self.lighting.is_some();
        let mode = if lit { 4 } else if view == 5 { 0 } else { view };
        queue.write_buffer(&self.mode, 0, &[mode.to_le_bytes(), EXPOSURE_KEY.to_le_bytes()].concat());
        let mut enc = device.create_command_encoder(&Default::default());
        let mut scenes = vec![(&self.level, &cam)];
        scenes.extend(self.car_body.iter().map(|b| (b, &cam)));
        scenes.extend(self.wheels.iter().map(|(w, _)| (w, &cam)));
        scenes.extend(self.sky.iter().map(|b| (b, &cam)));
        Scene::render_gbuffer(&mut enc, &self.targets, &scenes, [0.0, 0.0, 1.0, 1.0]);
        if self.car_body.is_none() && self.wheels.is_empty() {
            self.car_box.draw(&mut enc, &self.targets);
        }
        match &self.lighting {
            Some((pass, rig)) => {
                pass.encode(device, queue, &mut enc, &self.targets, &cam, &rig.light);
                Scene::render_forward(&mut enc, &self.targets, &scenes, [0.0, 0.0, 1.0, 1.0], false);
            }
            None => {
                Scene::render_forward(&mut enc, &self.targets, &scenes, [0.0, 0.0, 1.0, 1.0], true);
            }
        }
        if lit {
            self.lum.encode(device, &mut enc, &self.targets);
        }
        {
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
    }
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

/// Where and how big the car stand-in is: the chassis collision box of the physics (docs/36 section 4).
#[derive(Clone, Copy, Debug)]
pub struct CarPlacement {
    pub model: [f32; 16],
    pub half: [f32; 3],
    /// Box centre in the car frame.
    pub center: [f32; 3],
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
