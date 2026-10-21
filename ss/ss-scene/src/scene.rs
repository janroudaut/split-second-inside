//! Level geometry on the GPU and the draw loop in the original pass order (docs/37).
//!
//! Static models are stored in world space (docs/23 section 7), so a draw needs no instance matrix. Textures are 1x1
//! placeholders; constants come from the material record and, for the names in [`engine_constant`], from the camera.
use crate::pipeline::{create, PipelineDesc, ShaderCache, VertexInput};
use crate::state::{Pass, Tweaks};
use ss_assets::model::Model;
use crate::texture::{self, GpuTexture, TextureLoader};
use ss_materials::cxf::{FLOAT4, SAMPLER};
use ss_materials::sampler::SamplerStates;
use ss_materials::materials::Source;
use ss_materials::{model_materials, Library, Missing};
use ss_shader::wgsl::ShaderInfo;
use std::cell::Cell;
use std::collections::HashMap;
use std::rc::Rc;
use wgpu::util::DeviceExt;

/// Row-major D3D matrices (row vectors, `v * M`), uploaded as they are: WGSL's `m * v` then sees the D3D rows as columns.
#[derive(Debug, Clone, Copy)]
pub struct Camera {
    pub view: [f32; 16],
    pub proj: [f32; 16],
    pub eye: [f32; 3],
}

/// Sphere `(x, y, z, radius)` against [`Camera::planes`].
pub fn sees(planes: &[[f32; 4]; 6], sphere: [f32; 4]) -> bool {
    planes.iter().all(|p| {
        let len = (p[0] * p[0] + p[1] * p[1] + p[2] * p[2]).sqrt().max(1e-12);
        (p[0] * sphere[0] + p[1] * sphere[1] + p[2] * sphere[2] + p[3]) / len >= -sphere[3]
    })
}

/// Box against [`Camera::planes`]: per plane the corner its normal points to must be inside (`0x82d7a0`).
pub fn sees_box(planes: &[[f32; 4]; 6], lo: [f32; 3], hi: [f32; 3]) -> bool {
    planes.iter().all(|p| {
        let c = |k: usize| if p[k] >= 0.0 { hi[k] } else { lo[k] };
        p[0] * c(0) + p[1] * c(1) + p[2] * c(2) + p[3] >= 0.0
    })
}

/// A model that belongs to a sector of the level: it is drawn when the sector's level (`Scene::set_sector_levels`) shows its tier.
#[derive(Debug, Clone, Copy)]
pub struct ModelTag {
    pub sector: u32,
    pub tiers: TierRule,
}

/// Which tier (`visibility::TIER_*`) the nodes of a model belong to: all the same, or by the index of the bounds element that lists them.
#[derive(Debug, Clone, Copy)]
pub enum TierRule {
    All(u8),
    ByBound([u8; 8]),
}

pub fn mul(a: &[f32; 16], b: &[f32; 16]) -> [f32; 16] {
    let mut o = [0.0; 16];
    for r in 0..4 {
        for c in 0..4 {
            o[r * 4 + c] = (0..4).map(|k| a[r * 4 + k] * b[k * 4 + c]).sum();
        }
    }
    o
}

pub const IDENTITY: [f32; 16] = [1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1.];

impl Camera {
    pub fn view_proj(&self) -> [f32; 16] {
        mul(&self.view, &self.proj)
    }

    /// Frustum planes (inside is `dot(n, p) + d >= 0`) of the D3D clip volume `-w <= x, y <= w`, `0 <= z <= w`.
    pub fn planes(&self) -> [[f32; 4]; 6] {
        let m = self.view_proj();
        let col = |c: usize| [m[c], m[4 + c], m[8 + c], m[12 + c]];
        let (c0, c1, c2, c3) = (col(0), col(1), col(2), col(3));
        let add = |a: [f32; 4], b: [f32; 4], s: f32| [a[0] + s * b[0], a[1] + s * b[1], a[2] + s * b[2], a[3] + s * b[3]];
        [add(c3, c0, 1.0), add(c3, c0, -1.0), add(c3, c1, 1.0), add(c3, c1, -1.0), c2, add(c3, c2, -1.0)]
    }

    pub fn sees(&self, sphere: [f32; 4]) -> bool {
        sees(&self.planes(), sphere)
    }
}

/// Engine-fed shader constants by name (docs/33 section 4.3 counts them under `Engine`; docs/37 section 5 lists the most
/// frequent ones). `D3DX` matrices are row-major with row vectors, and the shaders multiply with `dp4`, so register `k`
/// of a matrix holds its column `k`. Statics are in world space: `Trans` and `NormalTrans` are identities.
pub fn engine_constant(name: &str, count: usize, cam: &Camera) -> Option<Vec<[f32; 4]>> {
    engine_constant_model(name, count, cam, &IDENTITY)
}

/// [`engine_constant`] for an instance placed by `model` (row-major, row vectors, rigid): `Trans` is the matrix, `NormalTrans` its
/// rotation, `TransViewProj` is `model * view * proj`.
pub fn engine_constant_model(name: &str, count: usize, cam: &Camera, model: &[f32; 16]) -> Option<Vec<[f32; 4]>> {
    let cols = |m: &[f32; 16], n: usize| -> Vec<[f32; 4]> { (0..n).map(|c| [m[c], m[4 + c], m[8 + c], m[12 + c]]).collect() };
    let mut rot = *model;
    rot[12..15].fill(0.0);
    let v = match name {
        "TransViewProj" => cols(&mul(model, &cam.view_proj()), 4),
        "ViewProj" => cols(&cam.view_proj(), 4),
        "Trans" => cols(model, count.min(4)),
        "NormalTrans" => cols(&rot, count.min(4)),
        "WorldCameraPos" => vec![[cam.eye[0], cam.eye[1], cam.eye[2], 1.0]],
        _ => return None,
    };
    (v.len() == count).then_some(v)
}

/// Bytes of a vertex and a pixel constant bank in the arena (256 and 224 registers; both multiples of the 256-byte uniform offset alignment).
const VS_BANK: usize = 256 * 16;
const PS_BANK: usize = 224 * 16;

struct MaterialGpu {
    /// Offsets of the material's vertex and pixel banks in the scene's constant arena.
    vs_off: usize,
    ps_off: usize,
    /// Which arena: 0 for the camera passes, 1 for the shadow passes (a cascade rewrites only the shadow materials).
    class: usize,
    ints: wgpu::Buffer,
    bools: wgpu::Buffer,
    /// (stage is pixel, byte offset, name, registers) of camera-dependent constants.
    live: Vec<(bool, u64, String, usize)>,
    /// Pixel samplers fed by the record: (register, texture hash, sampler).
    samplers: Vec<(u32, u32, Rc<wgpu::Sampler>)>,
    /// Pixel samplers the engine feeds: (register, name).
    engine_samplers: Vec<(u32, String)>,
}

#[derive(Default)]
pub struct Report {
    pub draws: usize,
    pub meshes_skipped: usize,
    pub missing_material: usize,
    pub not_drawn_pass: usize,
    pub build_errors: Vec<String>,
    pub input_gaps: usize,
}

const NO_SECTOR: u32 = u32::MAX;

struct Draw {
    pass: Pass,
    pipeline: usize,
    material: usize,
    model: usize,
    vb: usize,
    first: u32,
    count: u32,
    lo: [f32; 3],
    hi: [f32; 3],
    sector: u32,
    tier: u8,
}

struct ModelGpu {
    ib: wgpu::Buffer,
    vbs: HashMap<usize, wgpu::Buffer>,
}

#[derive(Hash, PartialEq, Eq)]
struct PipeKey {
    pass: Pass,
    vs: u64,
    ps: u64,
    input: VertexInput,
}

pub struct Scene {
    cache: ShaderCache,
    pipelines: Vec<wgpu::RenderPipeline>,
    pipe_infos: Vec<(ShaderInfo, ShaderInfo)>,
    pipe_index: HashMap<PipeKey, usize>,
    bad_pipes: HashMap<PipeKey, String>,
    materials: Vec<MaterialGpu>,
    material_index: HashMap<(u32, u64), usize>,
    binds: HashMap<(usize, usize), Rc<[Option<wgpu::BindGroup>; 3]>>,
    /// The (pipeline, material) pairs the draws use; their bind groups are built by `finish`.
    bind_keys: std::collections::BTreeSet<(usize, usize)>,
    /// Every material's constant banks, back to back: the camera constants are patched into the CPU copy and the whole arena is written once
    /// per submission (one `write_buffer` instead of two per material).
    arena_cpu: [std::cell::RefCell<Vec<u8>>; 2],
    arena: [Option<wgpu::Buffer>; 2],
    device: wgpu::Device,
    models: Vec<ModelGpu>,
    draws: Vec<Draw>,
    /// `draws[pass_ranges[pass as usize]]` are the draws of a pass (valid after `finish`).
    pass_ranges: [std::ops::Range<usize>; 21],
    finished: bool,
    /// Calls recorded since the last `take_counts`: draws, pipeline sets, bind-group sets, vertex-buffer sets.
    counts: Cell<[u32; 4]>,
    /// Level (0..=4) of every sector for the next submission; empty draws every sector (`visibility`).
    levels: std::cell::RefCell<Vec<u8>>,
    placeholders: Placeholders,
    /// 2D pixel-stage textures standing in, per sampler unit, for a texture that is missing (instead of the white placeholder).
    missing: HashMap<u32, (wgpu::TextureView, bool)>,
    named: HashMap<String, wgpu::TextureView>,
    tweaks: Tweaks,
    model: Cell<[f32; 16]>,
    textures: HashMap<u32, Option<Rc<GpuTexture>>>,
    sampler_cache: HashMap<[u32; 8], Rc<wgpu::Sampler>>,
    /// Vertex-stage deformation texture (cage points) and its width.
    deform: Option<(wgpu::TextureView, u32)>,
    deform_tex: Option<wgpu::Texture>,
    /// Skip the frustum test (models whose vertices are moved by the caller leave their node boxes).
    pub no_cull: bool,
    /// Engine constants fed by the caller (lighting, radiosity tweaks, ...), by name; the camera ones stay computed.
    extra: std::cell::RefCell<HashMap<String, Vec<[f32; 4]>>>,
    /// A reflection-map model set: its draws take the passes of `Pass::from_key_reflection`.
    pub reflection: bool,
    /// Names of the material samplers whose texture is read as sRGB (`SRGBTEXTURE`); empty: every texture is read as stored.
    pub srgb_samplers: Vec<String>,
    /// Pass drawn for the draws keyed `ss_water`, which the exe has no render-state setter for (docs/35); `None` skips them.
    pub water_pass: Option<Pass>,
    /// `(eye, near limit, far limit)`: the near and far groups of the reflection environment are drawn only within their distance of the eye
    /// (`0x810fb0`; the tweaks `Lighting/ReflectionMap/draw dist near/far` are 100 and 400 m).
    pub draw_distance: Cell<Option<([f32; 3], f32, f32)>>,
}

struct Placeholders {
    /// Black 2D texture for the vertex-stage samplers (vertex-texture deformation reads zero offsets).
    vertex_d2: wgpu::TextureView,
    d2: wgpu::TextureView,
    cube: wgpu::TextureView,
    d3: wgpu::TextureView,
    sampler: wgpu::Sampler,
}

fn placeholder(device: &wgpu::Device, queue: &wgpu::Queue, dim: wgpu::TextureDimension, layers: u32, view: wgpu::TextureViewDimension) -> wgpu::TextureView {
    placeholder_value(device, queue, dim, layers, view, 255)
}

fn placeholder_value(device: &wgpu::Device, queue: &wgpu::Queue, dim: wgpu::TextureDimension, layers: u32, view: wgpu::TextureViewDimension, value: u8) -> wgpu::TextureView {
    let size = match dim {
        wgpu::TextureDimension::D3 => wgpu::Extent3d { width: 1, height: 1, depth_or_array_layers: 1 },
        _ => wgpu::Extent3d { width: 1, height: 1, depth_or_array_layers: layers },
    };
    let t = device.create_texture_with_data(
        queue,
        &wgpu::TextureDescriptor {
            label: Some("placeholder"),
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: dim,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        },
        wgpu::util::TextureDataOrder::LayerMajor,
        &vec![value; 4 * layers as usize],
    );
    t.create_view(&wgpu::TextureViewDescriptor { dimension: Some(view), ..Default::default() })
}

/// IEEE half from `f` (round to nearest even; overflow to infinity, tiny values flush to subnormal or zero).
fn f16_bits(f: f32) -> u16 {
    let b = f.to_bits();
    let sign = ((b >> 16) & 0x8000) as u16;
    let e = ((b >> 23) & 0xff) as i32 - 127 + 15;
    let m = b & 0x7f_ffff;
    if (b >> 23) & 0xff == 0xff {
        return sign | 0x7c00 | u16::from(m != 0) << 9;
    }
    if e >= 31 {
        return sign | 0x7c00;
    }
    if e <= 0 {
        if e < -10 {
            return sign;
        }
        let m = m | 0x80_0000;
        let shift = (14 - e) as u32;
        let h = (m >> shift) as u16;
        let rem = m & ((1 << shift) - 1);
        let half = 1 << (shift - 1);
        return sign | (h + u16::from(rem > half || (rem == half && h & 1 == 1)));
    }
    let h = ((e as u32) << 10 | m >> 13) as u16;
    let rem = m & 0x1fff;
    sign | (h + u16::from(rem > 0x1000 || (rem == 0x1000 && h & 1 == 1)))
}

fn fnv(b: &[u8]) -> u64 {
    b.iter().fold(0xcbf2_9ce4_8422_2325, |h, &c| (h ^ u64::from(c)).wrapping_mul(0x100_0000_01b3))
}

impl Scene {
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue) -> Scene {
        Scene::with_tweaks(device, queue, Tweaks::default())
    }

    /// Rewrites the base level of the loaded texture `hash` with `bgra` (same size, one mip level, uncompressed B8G8R8A8); false when it does not fit.
    pub fn overwrite_texture(&self, queue: &wgpu::Queue, hash: u32, width: u32, height: u32, bgra: &[u8]) -> bool {
        let Some(Some(t)) = self.textures.get(&hash) else { return false };
        let tex = &t.texture;
        if tex.width() != width || tex.height() != height || tex.mip_level_count() != 1 || tex.format() != wgpu::TextureFormat::Bgra8Unorm || bgra.len() != (width * height * 4) as usize {
            return false;
        }
        queue.write_texture(tex.as_image_copy(), bgra, wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(width * 4), rows_per_image: Some(height) }, tex.size());
        true
    }

    /// Swaps the translated-shader cache with `cache`, so that scenes built one after the other translate each bytecode once.
    pub fn swap_shader_cache(&mut self, cache: &mut ShaderCache) {
        std::mem::swap(&mut self.cache, cache);
    }

    pub fn with_tweaks(device: &wgpu::Device, queue: &wgpu::Queue, tweaks: Tweaks) -> Scene {
        let placeholders = Placeholders {
            vertex_d2: placeholder_value(device, queue, wgpu::TextureDimension::D2, 1, wgpu::TextureViewDimension::D2, 0),
            d2: placeholder(device, queue, wgpu::TextureDimension::D2, 1, wgpu::TextureViewDimension::D2),
            cube: placeholder(device, queue, wgpu::TextureDimension::D2, 6, wgpu::TextureViewDimension::Cube),
            d3: placeholder(device, queue, wgpu::TextureDimension::D3, 1, wgpu::TextureViewDimension::D3),
            sampler: device.create_sampler(&wgpu::SamplerDescriptor {
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                mipmap_filter: wgpu::MipmapFilterMode::Linear,
                ..Default::default()
            }),
        };
        Scene {
            cache: ShaderCache::default(),
            pipelines: Vec::new(),
            pipe_infos: Vec::new(),
            pipe_index: HashMap::new(),
            bad_pipes: HashMap::new(),
            materials: Vec::new(),
            material_index: HashMap::new(),
            binds: HashMap::new(),
            bind_keys: Default::default(),
            arena_cpu: Default::default(),
            arena: [None, None],
            device: device.clone(),
            models: Vec::new(),
            draws: Vec::new(),
            pass_ranges: std::array::from_fn(|_| 0..0),
            finished: false,
            counts: Cell::new([0; 4]),
            levels: std::cell::RefCell::new(Vec::new()),
            placeholders,
            missing: HashMap::new(),
            named: HashMap::new(),
            tweaks,
            model: Cell::new(IDENTITY),
            textures: HashMap::new(),
            sampler_cache: HashMap::new(),
            deform: None,
            deform_tex: None,
            extra: Default::default(),
            no_cull: false,
            reflection: false,
            srgb_samplers: Vec::new(),
            water_pass: None,
            draw_distance: Cell::new(None),
        }
    }

    /// Gives the models added afterwards the deformation texture their vertex shaders read (`DeformVertexPosition_DeformTexture`): one
    /// texel per cage point of the `.deform` file, `1 x n` (docs/40 section 2).
    pub fn set_deform_points(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, points: &[[f32; 4]]) {
        let data: Vec<u8> = points.iter().flatten().flat_map(|&x| f16_bits(x).to_le_bytes()).collect();
        let t = device.create_texture_with_data(
            queue,
            &wgpu::TextureDescriptor {
                label: Some("deform points"),
                size: wgpu::Extent3d { width: points.len() as u32, height: 1, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba16Float,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            },
            wgpu::util::TextureDataOrder::LayerMajor,
            &data,
        );
        self.deform = Some((t.create_view(&Default::default()), points.len() as u32));
        self.deform_tex = Some(t);
    }

    /// Rewrites the texels of the deformation texture (same count as given to [`Scene::set_deform_points`]): bone matrices of a skinned model, three texels per bone.
    pub fn write_deform_points(&self, queue: &wgpu::Queue, points: &[[f32; 4]]) {
        let (Some(t), Some((_, w))) = (&self.deform_tex, &self.deform) else { return };
        let n = points.len().min(*w as usize);
        let data: Vec<u8> = points[..n].iter().flatten().flat_map(|&x| f16_bits(x).to_le_bytes()).collect();
        queue.write_texture(
            wgpu::TexelCopyTextureInfo { texture: t, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
            &data,
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: None, rows_per_image: None },
            wgpu::Extent3d { width: n as u32, height: 1, depth_or_array_layers: 1 },
        );
    }

    /// A 1x1 texture of `value` in all four channels for the 2D pixel sampler `unit` whenever a material's texture is missing; call before adding models.
    /// With `force` the stand-in is used even when the material's texture exists.
    pub fn set_missing_texture(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, unit: u32, value: u8, force: bool) {
        self.missing.insert(unit, (placeholder_value(device, queue, wgpu::TextureDimension::D2, 1, wgpu::TextureViewDimension::D2, value), force));
    }

    /// [`Scene::set_missing_texture`] with a texture of the caller's (the paraboloid environment map of a car).
    pub fn set_missing_view(&mut self, unit: u32, view: wgpu::TextureView) {
        self.missing.insert(unit, (view, false));
    }

    /// A texture of the caller's for the engine-fed 2D pixel sampler of that name (`vehicle_diffuseMap`, `ParaboloidEnvMap_paraboloidEnvMapFront`),
    /// whatever unit each shader puts it on; call before adding models.
    pub fn set_named_view(&mut self, name: &str, view: wgpu::TextureView) {
        self.named.insert(name.to_owned(), view);
    }

    /// A texture of the caller's for the 2D pixel sampler `unit`, used even when the material has its own (a car's composed `vehicle_diffuseMap`).
    pub fn set_forced_view(&mut self, unit: u32, view: wgpu::TextureView) {
        self.missing.insert(unit, (view, true));
    }

    /// Sets an engine constant by its name in the material tables (`sslighting_radiosityTweaks`, ...); registers beyond the values
    /// the shader reads are ignored, missing ones stay zero.
    pub fn set_engine_constant(&self, name: &str, values: &[[f32; 4]]) {
        self.extra.borrow_mut().insert(name.to_owned(), values.to_vec());
    }

    /// Engine-fed constants of the materials in use, with the number of materials that read each.
    pub fn engine_constants(&self) -> std::collections::BTreeMap<String, usize> {
        let mut m = std::collections::BTreeMap::new();
        for g in &self.materials {
            for (_, _, n, _) in &g.live {
                *m.entry(n.clone()).or_default() += 1;
            }
        }
        m
    }

    /// Number of draws per pass name.
    pub fn pass_counts(&self) -> std::collections::BTreeMap<&'static str, usize> {
        let mut m = std::collections::BTreeMap::new();
        for d in &self.draws {
            *m.entry(d.pass.name()).or_default() += 1;
        }
        m
    }

    /// Groups the draws of the depth-tested passes by pipeline and material so that `draw_passes` changes state less often. The
    /// blended passes keep the model order. Call once after the last `add_model`.
    pub fn finish(&mut self) {
        let device = self.device.clone();
        let device = &device;
        let sortable = |p: Pass| matches!(p, Pass::PreZed | Pass::Opaque | Pass::OpaqueBackdrop | Pass::AlphaTest);
        self.draws.sort_by_key(|d| if sortable(d.pass) { (d.pass as usize, d.pipeline, d.material, d.model, d.vb) } else { (d.pass as usize, 0, 0, 0, 0) });
        let mut at = 0;
        for (i, r) in self.pass_ranges.iter_mut().enumerate() {
            let n = self.draws[at..].iter().take_while(|d| d.pass as usize == i).count();
            *r = at..at + n;
            at += n;
        }
        for c in 0..2 {
            self.arena[c] = Some(device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("constant arena"),
                contents: &self.arena_cpu[c].borrow(),
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            }));
        }
        self.binds.clear();
        for &(pipeline, material) in &self.bind_keys {
            let b = self.make_binds(device, pipeline, material);
            self.binds.insert((pipeline, material), Rc::new(b));
        }
        if std::env::var_os("SS_PROFILE").is_some() {
            eprintln!("scene: {} draws, {} materials, {} bind groups, {} pipelines, arena {} + {} KB", self.draws.len(), self.materials.len(), self.binds.len(), self.pipelines.len(), self.arena_cpu[0].borrow().len() / 1024, self.arena_cpu[1].borrow().len() / 1024);
        }
        self.finished = true;
    }

    /// The recorded call counts since the previous call (draws, pipelines, bind groups, vertex buffers).
    pub fn take_counts(&self) -> [u32; 4] {
        self.counts.replace([0; 4])
    }

    /// Sets the level of every sector (`visibility::SectorMap::levels`) for the draws that follow; the draws of tagged models only show
    /// the tiers that the level of their sector allows.
    pub fn set_sector_levels(&self, levels: Vec<u8>) {
        *self.levels.borrow_mut() = levels;
    }

    /// Texture hashes the materials asked for, and how many of them became GPU textures (the others stay 1x1 placeholders).
    pub fn texture_counts(&self) -> (usize, usize) {
        (self.textures.len(), self.textures.values().filter(|t| t.is_some()).count())
    }

    pub fn pipeline_count(&self) -> usize {
        self.pipelines.len()
    }

    /// Whether any draw is of the water pass (the frame then needs a copy of the lit colour before the forward phase).
    pub fn has_water(&self) -> bool {
        self.draws.iter().any(|d| d.pass == Pass::Water)
    }

    pub fn draw_count(&self) -> usize {
        self.draws.len()
    }

    pub fn shader_count(&self) -> (usize, usize) {
        self.cache.len()
    }

    /// Distinct failed pipeline keys with their messages.
    pub fn failures(&self) -> impl Iterator<Item = &String> {
        self.bad_pipes.values()
    }

    /// Resolves the materials of `model` against `libs`, builds the pipelines it needs (once per distinct combination) and
    /// keeps one draw per (pass, node). `stream` is the model's vertex and index stream.
    pub async fn add_model(&mut self, device: &wgpu::Device, model: &Model, stream: &[u8], libs: &[&Library], variant: u8) -> Report {
        self.add_model_textured(device, None, model, stream, libs, variant).await
    }

    /// [`Scene::add_model`] with the textures of the materials fetched from `textures` (once per hash) and uploaded through `queue`.
    pub async fn add_model_textured(&mut self, device: &wgpu::Device, textures: Option<(&wgpu::Queue, &dyn TextureLoader)>, model: &Model, stream: &[u8], libs: &[&Library], variant: u8) -> Report {
        self.add_model_tagged(device, textures, model, stream, libs, variant, None).await
    }

    /// [`Scene::add_model_textured`] for a model that belongs to a sector: its draws carry the sector and the tier of their node.
    #[allow(clippy::too_many_arguments)]
    pub async fn add_model_tagged(&mut self, device: &wgpu::Device, textures: Option<(&wgpu::Queue, &dyn TextureLoader)>, model: &Model, stream: &[u8], libs: &[&Library], variant: u8, tag: Option<ModelTag>) -> Report {
        let mut rep = Report::default();
        let mut node_bound = vec![0usize; model.nodes.len()];
        for (bi, bd) in model.bounds.iter().enumerate() {
            for e in bd.records.iter().flat_map(|r| r.entries.iter()) {
                if let Some(n) = model.node_offs.iter().position(|&o| o == e.node) {
                    node_bound[n] = bi;
                }
            }
        }
        let mm = model_materials(model, libs, variant);
        let Some(min_off) = model.buffers.iter().map(|b| b.offset as usize).min() else { return rep };
        let ib_len = (min_off / 2 * 2).min(stream.len());
        let mut ib_bytes = stream[..ib_len].to_vec();
        let mut ib_u16: Vec<u16> = stream[..ib_len].chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
        let model_id = self.models.len();
        let mut vbs: HashMap<usize, wgpu::Buffer> = HashMap::new();
        let mut widened: HashMap<usize, usize> = HashMap::new();
        for e in &mm.entries {
            let water = self.water_pass.filter(|_| e.pass_key == ss_materials::passes::pass_key("ss_water"));
            let Some(pass) = water.or(if self.reflection { Pass::from_key_reflection(e.pass_key) } else { Pass::from_key(e.pass_key) }) else {
                if std::env::var_os("SS_PASS_DEBUG").is_some() {
                    eprintln!("pass key {:08x} not drawn", e.pass_key);
                }
                rep.not_drawn_pass += 1;
                continue;
            };
            let mat = match &e.material {
                Ok(m) => m,
                Err(Missing::Record | Missing::Shader) => {
                    rep.missing_material += 1;
                    continue;
                }
            };
            let (Some(node_i), Some(di)) = (e.node, e.draw) else { continue };
            let node = &model.nodes[node_i];
            let (Some(bi), Some(decl)) = (node.buffer, model.decls.get(e.decl as usize)) else { continue };
            let (dr, b) = (model.draws[di], model.buffers[bi]);
            let (mut first, cnt) = (dr.first_index(), dr.count as usize);
            let vb_end = b.offset as usize + b.count as usize * b.stride as usize;
            if dr.wide() {
                // 32-bit indices, rewritten once as 16-bit ones at the end of the model's index buffer.
                first = *widened.entry(di).or_insert_with(|| {
                    let at = ib_u16.len();
                    let wide = stream.get(first * 2..first * 2 + cnt * 4).map(|r| r.chunks_exact(4).map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect::<Vec<_>>());
                    match wide.filter(|w| w.iter().all(|&x| x < b.count.min(0x1_0000))) {
                        Some(w) => {
                            ib_bytes.extend(w.iter().flat_map(|&x| (x as u16).to_le_bytes()));
                            ib_u16.extend(w.iter().map(|&x| x as u16));
                            at
                        }
                        None => usize::MAX / 4,
                    }
                });
            }
            let shadow = matches!(pass, Pass::ShadowOpaque | Pass::ShadowAlphaTest);
            let ok = (decl.stride == b.stride || shadow && decl.stride < b.stride)
                && cnt % 3 == 0
                && cnt > 0
                && ib_u16.get(first..first + cnt).is_some_and(|s| s.iter().all(|&x| u32::from(x) < b.count))
                && vb_end <= stream.len();
            if !ok {
                rep.meshes_skipped += 1;
                continue;
            }
            let (vs_code, ps_code) = (mat.shader.vs_code(), mat.shader.ps_code());
            let vs_sh = match ss_shader::parse(vs_code) {
                Ok(s) => s,
                Err(err) => {
                    rep.build_errors.push(format!("{}: vs parse: {err}", pass.name()));
                    continue;
                }
            };
            let (mut input, gaps) = VertexInput::of(decl, &vs_sh);
            input.stride = b.stride;
            rep.input_gaps += gaps;
            let state = pass.state_with(&self.tweaks);
            let alpha_ref = state.alpha_test;
            let key = PipeKey { pass, vs: fnv(vs_code), ps: fnv(ps_code), input };
            let pipeline = match self.pipe_index.get(&key) {
                Some(&i) => i,
                None if self.bad_pipes.contains_key(&key) => continue,
                None => {
                    let built = async {
                        let vs = self.cache.vertex(device, vs_code).await?;
                        let ps = self.cache.pixel(device, ps_code, alpha_ref).await?;
                        let p = create(device, &PipelineDesc { pass, state, vs: &vs, ps: &ps, input: &key.input }).await?;
                        Ok::<_, crate::pipeline::BuildError>((p, vs.translated.info.clone(), ps.translated.info.clone()))
                    }
                    .await;
                    match built {
                        Ok((p, vi, pi)) => {
                            self.pipelines.push(p);
                            self.pipe_infos.push((vi, pi));
                            self.pipe_index.insert(key, self.pipelines.len() - 1);
                            self.pipelines.len() - 1
                        }
                        Err(err) => {
                            rep.build_errors.push(format!("{}: {err}", pass.name()));
                            self.bad_pipes.insert(key, format!("{}: {err}", pass.name()));
                            continue;
                        }
                    }
                }
            };
            let class = usize::from(matches!(pass, Pass::ShadowOpaque | Pass::ShadowAlphaTest));
            let mkey = (e.material_key, (fnv(vs_code) ^ fnv(ps_code).rotate_left(1)).wrapping_add(class as u64));
            let material = match self.material_index.get(&mkey) {
                Some(&i) => i,
                None => {
                    if let Some((queue, loader)) = textures {
                        self.load_textures(device, queue, loader, mat).await;
                    }
                    let m = self.material_gpu(device, mat, class);
                    self.materials.push(m);
                    self.material_index.insert(mkey, self.materials.len() - 1);
                    self.materials.len() - 1
                }
            };
            self.bind_keys.insert((pipeline, material));
            vbs.entry(bi).or_insert_with(|| {
                device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("vb"),
                    contents: &pad4(&stream[b.offset as usize..vb_end]),
                    usage: wgpu::BufferUsages::VERTEX,
                })
            });
            self.draws.push(Draw {
                pass,
                pipeline,
                material,
                model: model_id,
                vb: bi,
                first: first as u32,
                count: cnt as u32,
                lo: node.min,
                hi: node.max,
                sector: tag.map_or(NO_SECTOR, |t| t.sector),
                tier: tag.map_or(0, |t| match t.tiers {
                    TierRule::All(x) => x,
                    TierRule::ByBound(b) => b[node_bound[node_i].min(7)],
                }),
            });
            rep.draws += 1;
        }
        ib_bytes.resize(ib_bytes.len().next_multiple_of(4).max(4), 0);
        let ib = device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some("ib"), contents: &ib_bytes, usage: wgpu::BufferUsages::INDEX });
        self.models.push(ModelGpu { ib, vbs });
        rep
    }

    fn make_binds(&self, device: &wgpu::Device, pipeline: usize, material: usize) -> [Option<wgpu::BindGroup>; 3] {
        let (vi, pi) = &self.pipe_infos[pipeline];
        let m = &self.materials[material];
        let p = &self.pipelines[pipeline];
        let arena = self.arena[m.class].as_ref().expect("finish builds the arena");
        let bank = |off: usize, size: usize| wgpu::BindingResource::Buffer(wgpu::BufferBinding { buffer: arena, offset: off as u64, size: wgpu::BufferSize::new(size as u64) });
        fn consts<'b>(i: &ShaderInfo, cf: wgpu::BindingResource<'b>, m: &'b MaterialGpu) -> Vec<wgpu::BindGroupEntry<'b>> {
            let mut e = Vec::new();
            if i.uses_float_consts {
                e.push(wgpu::BindGroupEntry { binding: 0, resource: cf });
            }
            if i.uses_int_consts {
                e.push(wgpu::BindGroupEntry { binding: 1, resource: m.ints.as_entire_binding() });
            }
            if i.uses_bool_consts {
                e.push(wgpu::BindGroupEntry { binding: 2, resource: m.bools.as_entire_binding() });
            }
            e
        }
        let group = |index: u32, entries: &[wgpu::BindGroupEntry<'_>]| {
            (!entries.is_empty()).then(|| device.create_bind_group(&wgpu::BindGroupDescriptor { label: None, layout: &p.get_bind_group_layout(index), entries }))
        };
        let mut tex = Vec::new();
        for (pixel, s) in vi.samplers.iter().map(|s| (false, s)).chain(pi.samplers.iter().map(|s| (true, s))) {
            let own = if pixel { m.samplers.iter().find(|x| x.0 == s.unit) } else { None };
            let forced = pixel && s.kind == ss_shader::SamplerKind::Dim2 && self.missing.get(&s.unit).is_some_and(|m| m.1);
            let gpu = own.and_then(|x| self.textures.get(&x.1)).and_then(|t| t.as_ref()).filter(|t| t.kind == s.kind && !forced);
            let view = match gpu {
                Some(t) => &t.view,
                None => match s.kind {
                    ss_shader::SamplerKind::Dim2 if !pixel => self.deform.as_ref().map_or(&self.placeholders.vertex_d2, |d| &d.0),
                    ss_shader::SamplerKind::Dim2 => m
                        .engine_samplers
                        .iter()
                        .find(|e| e.0 == s.unit)
                        .and_then(|e| self.named.get(&e.1))
                        .or_else(|| self.missing.get(&s.unit).map(|m| &m.0))
                        .unwrap_or(&self.placeholders.d2),
                    ss_shader::SamplerKind::Cube => &self.placeholders.cube,
                    ss_shader::SamplerKind::Volume => &self.placeholders.d3,
                },
            };
            let smp: &wgpu::Sampler = own.filter(|_| gpu.is_some()).map_or(&self.placeholders.sampler, |x| &x.2);
            tex.push(wgpu::BindGroupEntry { binding: s.texture_binding, resource: wgpu::BindingResource::TextureView(view) });
            tex.push(wgpu::BindGroupEntry { binding: s.sampler_binding, resource: wgpu::BindingResource::Sampler(smp) });
        }
        [group(0, &consts(vi, bank(m.vs_off, VS_BANK), m)), group(1, &tex), group(2, &consts(pi, bank(m.ps_off, PS_BANK), m))]
    }

    /// Writes the camera-dependent constants of every material. Call before submitting a frame; one camera per submission.
    pub fn set_camera(&self, queue: &wgpu::Queue, cam: &Camera) {
        self.set_camera_model(queue, cam, &IDENTITY);
    }

    /// [`Scene::set_camera`] for a scene whose models are placed as a whole by `model` (a driven car).
    pub fn set_camera_model(&self, queue: &wgpu::Queue, cam: &Camera, model: &[f32; 16]) {
        self.set_camera_for(queue, cam, model, 0);
        self.set_camera_for(queue, cam, model, 1);
    }

    /// [`Scene::set_camera_model`] for the camera passes (`shadow` false) or the shadow passes only: the other materials keep their constants.
    pub fn set_camera_for(&self, queue: &wgpu::Queue, cam: &Camera, model: &[f32; 16], class: usize) {
        self.model.set(*model);
        let mut arena = self.arena_cpu[class].borrow_mut();
        // The value of a constant depends on its name and size only: build each once per call.
        let mut values: HashMap<(&str, usize), Option<Vec<u8>>> = HashMap::new();
        for m in self.materials.iter().filter(|m| m.class == class) {
            for (pixel, offset, name, count) in &m.live {
                let bytes = values.entry((name.as_str(), *count)).or_insert_with(|| {
                    let v = match (&self.deform, name.as_str()) {
                        (Some((_, w)), "DeformVertexPosition_DeformTextureProperties") => Some(vec![[1.0 / *w as f32, 0.5 / *w as f32, 0.0, 0.0]]),
                        // Vertex-texture skinning: three texels (matrix rows) per bone; the fade terms are set to fully shown.
                        (Some((_, w)), "vertexTextureSkinning_packedData") => {
                            let w = *w as f32;
                            let mut v = vec![[0.0; 4]; *count];
                            v[0] = [3.0 / w, 0.5 / w, 1.0 / w, 0.0];
                            if *count >= 7 {
                                v[5][0] = -1.0e30;
                                v[6] = [0.0, 1.0, 0.0, 0.0];
                            }
                            Some(v)
                        }
                        _ => engine_constant_model(name, *count, cam, model).or_else(|| {
                            self.extra.borrow().get(name).map(|v| (0..*count).map(|i| v.get(i).copied().unwrap_or([0.0; 4])).collect())
                        }),
                    };
                    v.map(|v| v.iter().flatten().flat_map(|x| x.to_le_bytes()).collect())
                });
                if let Some(bytes) = bytes {
                    let o = *offset as usize + if *pixel { m.ps_off } else { m.vs_off };
                    arena[o..o + bytes.len()].copy_from_slice(bytes);
                }
            }
        }
        if let Some(buf) = &self.arena[class] {
            queue.write_buffer(buf, 0, &arena);
        }
    }

    /// Draws `passes` (in the given order) that `cam` sees into `rp`.
    pub fn draw_passes(&self, rp: &mut wgpu::RenderPass<'_>, passes: &[Pass], cam: &Camera) -> usize {
        let mut n = 0;
        let planes = cam.planes();
        let model = self.model.get();
        let moved = model != IDENTITY;
        let levels = self.levels.borrow();
        let mut c = self.counts.get();
        let corner = |lo: [f32; 3], hi: [f32; 3], k: usize| [if k & 1 == 0 { lo[0] } else { hi[0] }, if k & 2 == 0 { lo[1] } else { hi[1] }, if k & 4 == 0 { lo[2] } else { hi[2] }];
        let world_box = |lo: [f32; 3], hi: [f32; 3]| {
            let (mut wl, mut wh) = ([f32::MAX; 3], [f32::MIN; 3]);
            for k in 0..8 {
                let c = corner(lo, hi, k);
                for j in 0..3 {
                    let v = c[0] * model[j] + c[1] * model[4 + j] + c[2] * model[8 + j] + model[12 + j];
                    wl[j] = wl[j].min(v);
                    wh[j] = wh[j].max(v);
                }
            }
            (wl, wh)
        };
        for &pass in passes.iter().filter(|p| p.drawn(&self.tweaks)) {
            let range = if self.finished { self.pass_ranges[pass as usize].clone() } else { 0..self.draws.len() };
            let mut last: Option<(usize, usize, usize, usize)> = None;
            for d in self.draws[range].iter().filter(|d| d.pass == pass) {
                if d.sector != NO_SECTOR && !levels.is_empty() && !crate::visibility::tier_drawn(levels.get(d.sector as usize).copied().unwrap_or(0), d.tier) {
                    continue;
                }
                let (lo, hi) = if moved { world_box(d.lo, d.hi) } else { (d.lo, d.hi) };
                if !self.no_cull && !sees_box(&planes, lo, hi) {
                    continue;
                }
                if let (Some((eye, near, far)), true) = (self.draw_distance.get(), matches!(pass, Pass::OpaqueNearReflection | Pass::OpaqueFarReflection)) {
                    let limit = if pass == Pass::OpaqueFarReflection { far } else { near };
                    let d2: f32 = (0..3).map(|k| ((lo[k] + hi[k]) * 0.5 - eye[k]).powi(2)).sum();
                    if d2 >= limit * limit {
                        continue;
                    }
                }
                let m = &self.models[d.model];
                if last.map(|l| l.0) != Some(d.pipeline) {
                    rp.set_pipeline(&self.pipelines[d.pipeline]);
                    c[1] += 1;
                }
                if last.map(|l| (l.0, l.1)) != Some((d.pipeline, d.material)) {
                    c[2] += 1;
                    for (i, g) in self.binds[&(d.pipeline, d.material)].iter().enumerate() {
                        if let Some(g) = g {
                            rp.set_bind_group(i as u32, g, &[]);
                        }
                    }
                }
                if last.map(|l| (l.2, l.3)) != Some((d.model, d.vb)) {
                    rp.set_vertex_buffer(0, m.vbs[&d.vb].slice(..));
                    rp.set_index_buffer(m.ib.slice(..), wgpu::IndexFormat::Uint16);
                    c[3] += 1;
                }
                last = Some((d.pipeline, d.material, d.model, d.vb));
                rp.draw_indexed(d.first..d.first + d.count, 0, 0..1);
                n += 1;
                c[0] += 1;
            }
        }
        self.counts.set(c);
        n
    }

    /// One frame of the scene part: the G-buffer phase, then the forward phase (docs/37 section 4). Lighting between the two
    /// is not drawn. Returns the number of draws issued per phase.
    pub fn render(&self, enc: &mut wgpu::CommandEncoder, t: &Targets, cam: &Camera, viewport: [f32; 4]) -> [usize; 2] {
        Scene::render_all(enc, t, &[(self, cam)], viewport)
    }

    /// [`Scene::render`] for several scenes drawn into the same targets, each with its camera (constants are per scene).
    pub fn render_all(enc: &mut wgpu::CommandEncoder, t: &Targets, scenes: &[(&Scene, &Camera)], viewport: [f32; 4]) -> [usize; 2] {
        let g = Scene::render_gbuffer(enc, t, scenes, viewport);
        [g, Scene::render_forward(enc, t, scenes, viewport, true)]
    }

    /// The G-buffer phase alone: clears the three targets and the depth, draws [`GBUFFER_PASSES`].
    pub fn render_gbuffer(enc: &mut wgpu::CommandEncoder, t: &Targets, scenes: &[(&Scene, &Camera)], viewport: [f32; 4]) -> usize {
        let views: Vec<wgpu::TextureView> = t.gbuffer.iter().map(|x| x.create_view(&Default::default())).collect();
        let depth = t.depth.create_view(&Default::default());
        let [x, y, w, h] = crate::graph::viewport_pixels(viewport, t.size.0, t.size.1);
        let clear = |view| wgpu::RenderPassColorAttachment { view, depth_slice: None, resolve_target: None, ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), store: wgpu::StoreOp::Store } };
        let mut rp = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("gbuffer"),
            color_attachments: &[Some(clear(&views[0])), Some(clear(&views[1])), Some(clear(&views[2]))],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &depth,
                depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Store }),
                stencil_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(0), store: wgpu::StoreOp::Store }),
            }),
            ..Default::default()
        });
        rp.set_viewport(x as f32, y as f32, w as f32, h as f32, 0.0, 1.0);
        scenes.iter().map(|(s, c)| s.draw_passes(&mut rp, &GBUFFER_PASSES, c)).sum()
    }

    /// The forward phase into `color`: `clear` starts from black (no lighting stage), otherwise the lit image is kept and blended onto.
    pub fn render_forward(enc: &mut wgpu::CommandEncoder, t: &Targets, scenes: &[(&Scene, &Camera)], viewport: [f32; 4], clear: bool) -> usize {
        let depth = t.depth.create_view(&Default::default());
        let hdr = t.hdr.create_view(&Default::default());
        let [x, y, w, h] = crate::graph::viewport_pixels(viewport, t.size.0, t.size.1);
        let load = if clear { wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT) } else { wgpu::LoadOp::Load };
        let mut rp = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("forward"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: &hdr, depth_slice: None, resolve_target: None, ops: wgpu::Operations { load, store: wgpu::StoreOp::Store } })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &depth,
                depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store }),
                stencil_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(0), store: wgpu::StoreOp::Store }),
            }),
            ..Default::default()
        });
        rp.set_viewport(x as f32, y as f32, w as f32, h as f32, 0.0, 1.0);
        scenes.iter().map(|(s, c)| s.draw_passes(&mut rp, &FORWARD_PASSES, c)).sum()
    }
}

/// Passes of the G-buffer phase in draw order: the opaque section `0x4b6300` (pre-z, opaque, the four decal sub-passes,
/// backdrop), `0x4b6e50`, the sky `0x78ba90`, `0x4b71b0`.
pub const GBUFFER_PASSES: [Pass; 10] = [
    Pass::PreZed,
    Pass::Opaque,
    Pass::DecalAlphaBlend,
    Pass::DecalAdd,
    Pass::DecalMul,
    Pass::DecalAlphaTest,
    Pass::OpaqueBackdrop,
    Pass::AlphaTest,
    Pass::Skydome,
    Pass::PoshAlpha,
];

/// Forward phase after the lighting stage: `0x4b7340`, `0x4b6840`.
pub const FORWARD_PASSES: [Pass; 3] = [Pass::Water, Pass::Alpha, Pass::Corona];

/// The colour and depth targets of the scene phases at one render size.
pub struct Targets {
    pub gbuffer: [wgpu::Texture; 3],
    pub depth: wgpu::Texture,
    pub hdr: wgpu::Texture,
    /// `R32Float` copy of the depth for the lighting stage (a depth texture cannot be sampled with a filtering sampler).
    pub depth_linear: wgpu::Texture,
    pub size: (u32, u32),
}

impl Targets {
    pub fn new(device: &wgpu::Device, width: u32, height: u32) -> Targets {
        let make = |format, label| {
            device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_SRC,
                view_formats: &[],
            })
        };
        Targets {
            gbuffer: [make(crate::graph::GBUFFER_FORMAT, "g_color_0"), make(crate::graph::GBUFFER_FORMAT, "g_color_1"), make(crate::graph::GBUFFER_FORMAT, "g_color_2")],
            depth: make(crate::graph::DEPTH_FORMAT, "g_depth"),
            hdr: make(crate::graph::HDR_FORMAT, "color"),
            depth_linear: make(wgpu::TextureFormat::R32Float, "depth_linear"),
            size: (width, height),
        }
    }
}

fn pad4(b: &[u8]) -> Vec<u8> {
    let mut v = b.to_vec();
    v.resize(v.len().next_multiple_of(4).max(4), 0);
    v
}

impl Scene {
    async fn load_textures(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, loader: &dyn TextureLoader, m: &ss_materials::Material<'_>) {
        for s in &m.record.samplers {
            if self.textures.contains_key(&s.texture) {
                continue;
            }
            let t = match loader.dds(s.texture) {
                Some(bytes) => match ss_assets::texture::Dds::parse(&bytes) {
                    Ok(d) => texture::upload(device, queue, &d, self.srgb_samplers.iter().any(|n| *n == s.name)).await.map(Rc::new),
                    Err(_) => None,
                },
                None => None,
            };
            self.textures.insert(s.texture, t);
        }
    }

    fn material_gpu(&mut self, device: &wgpu::Device, m: &ss_materials::Material<'_>, class: usize) -> MaterialGpu {
    let mut vs = vec![[0f32; 4]; 256];
    let mut ps = vec![[0f32; 4]; 224];
    let mut live = Vec::new();
    let mut samplers = Vec::new();
    let mut engine_samplers = Vec::new();
    for b in m.bindings().unwrap_or_default() {
        if b.kind == SAMPLER {
            if let (Source::Engine, ss_shader::Stage::Pixel) = (b.source, b.stage) {
                engine_samplers.push((b.code_register(), b.name.to_owned()));
            }
            if let (Source::Sampler(s), ss_shader::Stage::Pixel) = (b.source, b.stage) {
                let st = SamplerStates::of(s);
                let key: [u32; 8] = std::array::from_fn(|i| s.states[i].1);
                let smp = match (st, self.sampler_cache.get(&key)) {
                    (_, Some(c)) => Some(c.clone()),
                    (Some(st), None) => {
                        let c = Rc::new(texture::sampler(device, &st));
                        self.sampler_cache.insert(key, c.clone());
                        Some(c)
                    }
                    (None, None) => None,
                };
                if let Some(smp) = smp {
                    samplers.push((b.code_register(), s.texture, smp));
                }
            }
            continue;
        }
        if b.kind != FLOAT4 {
            continue;
        }
        let pixel = b.stage == ss_shader::Stage::Pixel;
        let (bank, cap) = if pixel { (&mut ps, 224) } else { (&mut vs, 256) };
        let reg = b.code_register() as usize;
        match b.source {
            Source::Material(p) => {
                for (i, v) in p.values.iter().enumerate().take(b.count as usize) {
                    if reg + i < cap {
                        bank[reg + i] = *v;
                    }
                }
            }
            Source::Engine if reg + b.count as usize <= cap => live.push((pixel, (reg * 16) as u64, b.name.to_owned(), b.count as usize)),
            _ => {}
        }
    }
    let buf = |label, bytes: Vec<u8>| {
        device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some(label), contents: &bytes, usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST })
    };
    let f = |v: &Vec<[f32; 4]>| v.iter().flatten().flat_map(|x| x.to_le_bytes()).collect::<Vec<u8>>();
    let arena = self.arena_cpu[class].get_mut();
    let (vs_off, ps_off) = (arena.len(), arena.len() + VS_BANK);
    arena.extend(f(&vs));
    arena.extend(f(&ps));
    MaterialGpu { vs_off, ps_off, class, ints: buf("int consts", vec![0; 256]), bools: buf("bool consts", vec![0; 128]), live, samplers, engine_samplers }
    }
}
