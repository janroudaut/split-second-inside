//! Stand-in for the car's paraboloid environment map (docs/40 section 12.9): the pixel shader of the paint (`texldd s12`, constants
//! `ParaboloidEnvMap_paraboloidBasis` c103..c105) reads one texture holding two paraboloids side by side.
//!
//! ```text
//! u in [0, 0.5]   front paraboloid, centre (0.25, 0.5):  u = 0.25 + 0.25 x / (1 + z)     v = 0.5 - 0.5 y / (1 + z)
//! u in [0.5, 1]   back paraboloid,  centre (0.75, 0.5):  u = 0.75 + 0.25 x / (1 - z)     v = 0.5 - 0.5 y / (1 - z)
//! ```
//!
//! with `(x, y, z) = R.x c103 + R.y c104 + R.z c105` the reflection vector `R` in the basis of the constants. The shader is read from the exe;
//! the exe fills the map by rendering the surroundings (`Lighting/ReflectionMap` names the skydome, sun, point and spot light files and an
//! `Env` model). This module paints an analytic sky, sun and ground from the light rig instead **[inf]**.
use crate::archives::Archives;
use ss_assets::ark::ArkSource;
use ss_scene::TextureLoader;
use crate::rig::{ReflectionRig, Rig};
use ss_assets::model::{Model, StreamLoc};
use ss_materials::library::Library;
use ss_scene::state::Pass;
use ss_scene::Scene;

pub const WIDTH: u32 = 512;
pub const HEIGHT: u32 = 256;

/// Rows of the basis constants: the paraboloid axis `z` is the world up axis, `x` is world x, `y` world z.
pub const BASIS: [[f32; 4]; 3] = [[1.0, 0.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [0.0, 1.0, 0.0, 0.0]];

const SUN_COLOUR: [f32; 3] = [1.0, 0.949, 0.824];

/// RGBA8 pixels of the map for a rig.
pub fn build(rig: &Rig) -> Vec<u8> {
    let [_, sky, ground] = rig.ambience_vehicle;
    let sun = rig.light.travel.map(|c| -c);
    let mut px = Vec::with_capacity((WIDTH * HEIGHT * 4) as usize);
    for j in 0..HEIGHT {
        for i in 0..WIDTH {
            let (u, v) = ((i as f32 + 0.5) / WIDTH as f32, (j as f32 + 0.5) / HEIGHT as f32);
            let c = direction(u, v).map_or([0.0; 3], |r| radiance(r, sky, ground, sun));
            px.extend(c.map(|x| (x.clamp(0.0, 1.0) * 255.0 + 0.5) as u8));
            px.push(255);
        }
    }
    px
}

/// World direction of a texel (`None` outside both disks), inverse of the shader's mapping with [`BASIS`].
pub fn direction(u: f32, v: f32) -> Option<[f32; 3]> {
    let back = u >= 0.5;
    let (px, py) = ((u - if back { 0.75 } else { 0.25 }) / 0.25, (0.5 - v) / 0.5);
    let s = px * px + py * py;
    if s > 1.0 {
        return None;
    }
    let z = if back { -(1.0 - s) / (1.0 + s) } else { (1.0 - s) / (1.0 + s) };
    let k = if back { 1.0 - z } else { 1.0 + z };
    let d = [px * k, py * k, z];
    Some([d[0], d[2], d[1]])
}

fn radiance(r: [f32; 3], sky: [f32; 3], ground: [f32; 3], sun: [f32; 3]) -> [f32; 3] {
    let up = r[1];
    let blend = ((up + 0.1) / 0.2).clamp(0.0, 1.0);
    let sky_c = sky.map(|c| c * (1.2 - 0.4 * up.max(0.0)));
    let glow = (r[0] * sun[0] + r[1] * sun[1] + r[2] * sun[2]).max(0.0).powf(120.0) * 6.0;
    std::array::from_fn(|k| ground[k] * (1.0 - blend) + (sky_c[k] + SUN_COLOUR[k] * glow) * blend)
}


/// Paraboloid disks of the real reflection render (docs/40 section 18): the target of `reflection1` of the exe, 768 x 384 A8R8G8B8 with a four-level
/// chain; the front disk fills the left half, the back disk the right half.
pub const MAP_WIDTH: u32 = 768;
pub const MAP_HEIGHT: u32 = 384;
const LEVELS: u32 = 4;
/// `Lighting/ReflectionMap/Cam offset y` and `Near clip`, `draw dist near` / `far` (the defaults of the exe's tweak variables).
const CAM_OFFSET_Y: f32 = 2.5;
const NEAR_CLIP: f32 = 0.45;
const DRAW_NEAR: f32 = 100.0;
const DRAW_FAR: f32 = 400.0;
const FAR_CLIP: f32 = 10000.0;
/// Distance of the sun sprite from the camera (`[0xc15828]`).
const SUN_DISTANCE: f32 = 1500.0;

const BLIT: &str = "
@group(0) @binding(0) var src: texture_2d<f32>;
@group(0) @binding(1) var smp: sampler;
@vertex fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
  let p = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
  return vec4<f32>(p * 2.0 - 1.0, 0.0, 1.0);
}
@fragment fn fs(@builtin(position) f: vec4<f32>) -> @location(0) vec4<f32> {
  return textureSample(src, smp, f.xy / (vec2<f32>(textureDimensions(src)) * 0.5));
}
";

pub struct EnvMap {
    env: Option<Scene>,
    sky: Option<Scene>,
    sun: Option<Scene>,
    rig: ReflectionRig,
    target: wgpu::Texture,
    depth: wgpu::TextureView,
    blit: wgpu::RenderPipeline,
    sampler: wgpu::Sampler,
}

pub(crate) async fn load(device: &wgpu::Device, queue: &wgpu::Queue, main: &dyn ArkSource, tex: &dyn TextureLoader, lib: &Library, path: &str) -> Option<Scene> {
    let d = crate::archives::entry(main, &path.to_ascii_lowercase())?;
    let m = Model::parse(&d).ok()?;
    let StreamLoc::Internal(s) = m.stream_loc(&d) else { return None };
    let mut scene = Scene::new(device, queue);
    scene.reflection = true;
    scene.no_cull = true;
    let r = scene.add_model_textured(device, Some((queue, tex)), &m, &d[s..], &[lib], 1).await;
    scene.finish();
    (r.draws > 0).then_some(scene)
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// Row-vector view matrix of the frame `(right, up, forward)` at `eye`: `p * M = (d.right, d.up, d.forward, 1)` with `d = p - eye`.
fn view(r: [f32; 3], u: [f32; 3], f: [f32; 3], eye: [f32; 3]) -> [f32; 16] {
    [r[0], u[0], f[0], 0., r[1], u[1], f[1], 0., r[2], u[2], f[2], 0., -dot(eye, r), -dot(eye, u), -dot(eye, f), 1.]
}

/// The matrix that places the sun sprite (`0x7a2ed0`): rows `S (up x D)`, `S ((up x D) x D)` (neither normalised, as in the exe), `S D` and the
/// position `eye + 1500 D`, with `D` the direction to the sun from the rig's `ReflectionMap/Sun` turns.
pub fn sun_matrix(eye: [f32; 3], elevation: f32, rotation: f32, scale: f32) -> [f32; 16] {
    let (e, r) = (elevation * std::f32::consts::FRAC_PI_2, rotation * std::f32::consts::TAU);
    sprite_matrix(eye, [-r.sin() * e.cos(), e.sin(), -r.cos() * e.cos()], SUN_DISTANCE, scale)
}

/// A sprite of size `scale` facing the camera at `eye + distance D` (`0x7a2ed0` and the lens flare's `0x499220` build the same rows).
pub fn sprite_matrix(eye: [f32; 3], d: [f32; 3], distance: f32, scale: f32) -> [f32; 16] {
    let x = [d[2], 0.0, -d[0]];
    let y = [-d[0] * d[1], d[0] * d[0] + d[2] * d[2], -d[1] * d[2]];
    let row = |v: [f32; 3]| [v[0] * scale, v[1] * scale, v[2] * scale, 0.0];
    let (x, y, z) = (row(x), row(y), row(d));
    let mut m = [0.0; 16];
    m[0..4].copy_from_slice(&x);
    m[4..8].copy_from_slice(&y);
    m[8..12].copy_from_slice(&z);
    m[12..16].copy_from_slice(&[eye[0] + d[0] * distance, eye[1] + d[1] * distance, eye[2] + d[2] * distance, 1.0]);
    m
}

/// `ParaboloidEnvMap_paraboloidBasis` (c103..c105) for a car matrix with rows `(right, up, forward)`: `0x7a2550` stores the transposed 3x3.
pub fn basis_of(car: &[f32; 16]) -> [[f32; 4]; 3] {
    [[car[0], car[4], car[8], 0.0], [car[1], car[5], car[9], 0.0], [car[2], car[6], car[10], 0.0]]
}

impl EnvMap {
    pub async fn new(device: &wgpu::Device, queue: &wgpu::Queue, a: &Archives<'_>, tex: &dyn TextureLoader, lib: &Library, rig: &Rig) -> Option<EnvMap> {
        let r = &rig.reflection;
        let env = load(device, queue, a.main, tex, lib, &format!("reflectionmap/environments/{}.model", r.env)).await;
        let sky = load(device, queue, a.main, tex, lib, &format!("reflectionmap/skydomes/{}.model", r.skydome)).await;
        let sun = load(device, queue, a.main, tex, lib, &format!("reflectionmap/sunlights/{}.model", r.sun_light)).await;
        EnvMap::from_scenes(device, env, sky, sun, r)
    }

    /// The map of already loaded models (the front-end loads each with its own texture bank).
    pub fn from_scenes(device: &wgpu::Device, env: Option<Scene>, sky: Option<Scene>, sun: Option<Scene>, r: &ReflectionRig) -> Option<EnvMap> {
        if env.is_none() && sky.is_none() && sun.is_none() {
            return None;
        }
        let target = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("paraboloid env"),
            size: wgpu::Extent3d { width: MAP_WIDTH, height: MAP_HEIGHT, depth_or_array_layers: 1 },
            mip_level_count: LEVELS,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[wgpu::TextureFormat::Rgba8UnormSrgb],
        });
        let depth = device
            .create_texture(&wgpu::TextureDescriptor {
                label: Some("paraboloid env depth"),
                size: wgpu::Extent3d { width: MAP_WIDTH, height: MAP_HEIGHT, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: ss_scene::graph::DEPTH_FORMAT,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                view_formats: &[],
            })
            .create_view(&Default::default());
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("env blit"), source: wgpu::ShaderSource::Wgsl(BLIT.into()) });
        let blit = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("env blit"),
            layout: None,
            vertex: wgpu::VertexState { module: &module, entry_point: Some("vs"), compilation_options: Default::default(), buffers: &[] },
            fragment: Some(wgpu::FragmentState { module: &module, entry_point: Some("fs"), compilation_options: Default::default(), targets: &[Some(wgpu::TextureFormat::Rgba8Unorm.into())] }),
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor { mag_filter: wgpu::FilterMode::Linear, min_filter: wgpu::FilterMode::Linear, ..Default::default() });
        Some(EnvMap { env, sky, sun, rig: r.clone(), target, depth, blit, sampler })
    }

    /// The whole chain, for the car's sampler, read as sRGB like the exe's reflection target (`0x7a27f0`, docs/40 section 25).
    pub fn view(&self) -> wgpu::TextureView {
        self.target.create_view(&wgpu::TextureViewDescriptor { format: Some(wgpu::TextureFormat::Rgba8UnormSrgb), ..Default::default() })
    }

    /// Renders both disks around the car (`0x7a3660`): the camera sits `CAM_OFFSET_Y` above the car and takes its three axes from the car matrix `car`
    /// (rows right, up, forward). The back disk is the frame with the forward axis negated, so that texel `(u, v)` of either disk is
    /// `(0.25 | 0.75) + 0.25 x / (1 +- z)` for a direction with car-frame components `(x, y, z)`, as the car shader reads it. Returns the basis constants.
    pub fn render(&self, device: &wgpu::Device, queue: &wgpu::Queue, car: &[f32; 16]) -> [[f32; 4]; 3] {
        let eye = [car[12], car[13] + CAM_OFFSET_Y, car[14]];
        let (r, u, f) = ([car[0], car[1], car[2]], [car[4], car[5], car[6]], [car[8], car[9], car[10]]);
        let rig = &self.rig;
        let c = rig.contrib;
        for (disk, fwd) in [f, f.map(|x| -x)].into_iter().enumerate() {
            let cam = ss_scene::Camera { view: view(r, u, fwd, eye), proj: ss_scene::scene::IDENTITY, eye };
            let scenes = [(&self.env, ss_scene::scene::IDENTITY, [Pass::OpaqueNearReflection, Pass::OpaqueFarReflection].as_slice()), (&self.sky, translation(eye), &[Pass::SkyReflection]), (&self.sun, sun_matrix(eye, rig.sun_elevation, rig.sun_rotation, rig.sun_scale), &[Pass::SpriteReflection])];
            for (scene, model, _) in scenes.iter().filter_map(|(s, m, p)| s.as_ref().map(|s| (s, *m, *p))) {
                scene.set_engine_constant("ReflectionMap_FarClipAndXMultiplier", &[[FAR_CLIP, 1.0, 0.0, 1.0]]);
                scene.set_engine_constant("ReflectionMap_XMultiplier", &[[1.0, 0.0, 0.0, 1.0]]);
                scene.set_engine_constant("ReflectionMap_NearClip", &[[NEAR_CLIP, 0.0, 0.0, 1.0]]);
                scene.set_engine_constant("ReflectionMap_ReflectionMapEmissiveContrib", &[c]);
                scene.set_engine_constant("ReflectionMapLight_LightDiffuse", &[[rig.sun_diffuse[0], rig.sun_diffuse[1], rig.sun_diffuse[2], 1.0]]);
                scene.draw_distance.set(Some((eye, DRAW_NEAR, DRAW_FAR)));
                scene.set_camera_model(queue, &cam, &model);
            }
            let mut enc = device.create_command_encoder(&Default::default());
            let level0 = self.target.create_view(&wgpu::TextureViewDescriptor { base_mip_level: 0, mip_level_count: Some(1), ..Default::default() });
            {
                let mut rp = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("reflection disk"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &level0,
                        depth_slice: None,
                        resolve_target: None,
                        ops: wgpu::Operations { load: if disk == 0 { wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT) } else { wgpu::LoadOp::Load }, store: wgpu::StoreOp::Store },
                    })],
                    depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                        view: &self.depth,
                        depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Store }),
                        stencil_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(0), store: wgpu::StoreOp::Store }),
                    }),
                    ..Default::default()
                });
                rp.set_viewport(disk as f32 * MAP_WIDTH as f32 * 0.5, 0.0, MAP_WIDTH as f32 * 0.5, MAP_HEIGHT as f32, 0.0, 1.0);
                for (scene, _, passes) in scenes.iter().filter_map(|(s, m, p)| s.as_ref().map(|s| (s, *m, *p))) {
                    scene.draw_passes(&mut rp, passes, &cam);
                }
            }
            queue.submit([enc.finish()]);
        }
        let mut enc = device.create_command_encoder(&Default::default());
        for level in 1..LEVELS {
            let src = self.target.create_view(&wgpu::TextureViewDescriptor { base_mip_level: level - 1, mip_level_count: Some(1), ..Default::default() });
            let dst = self.target.create_view(&wgpu::TextureViewDescriptor { base_mip_level: level, mip_level_count: Some(1), ..Default::default() });
            let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: None,
                layout: &self.blit.get_bind_group_layout(0),
                entries: &[wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&src) }, wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&self.sampler) }],
            });
            let mut rp = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("env mip"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: &dst, depth_slice: None, resolve_target: None, ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), store: wgpu::StoreOp::Store } })],
                ..Default::default()
            });
            rp.set_pipeline(&self.blit);
            rp.set_bind_group(0, &bind, &[]);
            rp.draw(0..3, 0..1);
        }
        queue.submit([enc.finish()]);
        if let Some(path) = std::env::var_os("SS_ENV_DUMP") {
            let px = crate::png::read_rgba(device, queue, &self.target);
            let rgb: Vec<u8> = px.chunks(4).flat_map(|p| [p[0], p[1], p[2], 255]).collect();
            let alpha: Vec<u8> = px.chunks(4).flat_map(|p| [p[3], p[3], p[3], 255]).collect();
            let path = std::path::PathBuf::from(path);
            let _ = std::fs::write(path.with_extension("rgb.png"), crate::png::encode(MAP_WIDTH, MAP_HEIGHT, &rgb));
            let _ = std::fs::write(path.with_extension("a.png"), crate::png::encode(MAP_WIDTH, MAP_HEIGHT, &alpha));
        }
        basis_of(car)
    }
}

fn translation(p: [f32; 3]) -> [f32; 16] {
    let mut m = ss_scene::scene::IDENTITY;
    m[12..15].copy_from_slice(&p);
    m
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sun_sprite_sits_1500_m_towards_the_rig_sun_and_faces_the_camera() {
        let m = sun_matrix([10.0, 2.0, -5.0], 0.29, 0.63, 290.55);
        let d = [m[8] / 290.55, m[9] / 290.55, m[10] / 290.55];
        assert!((d.iter().map(|x| x * x).sum::<f32>() - 1.0).abs() < 1e-5);
        assert!(d[1] > 0.4 && d[1] < 0.5, "elevation 0.29 x 90 degrees: {d:?}");
        assert!((m[12] - (10.0 + 1500.0 * d[0])).abs() < 1e-3 && (m[13] - (2.0 + 1500.0 * d[1])).abs() < 1e-3);
        // D is minus the direction the main sun formula gives for the same turns
        let t = crate::rig::travel(0.63, 0.29);
        assert!((0..3).all(|k| (t[k] + d[k]).abs() < 1e-5), "{t:?} vs {d:?}");
        let x = [m[0], m[1], m[2]];
        assert!(x[0] * d[0] + x[1] * d[1] + x[2] * d[2] < 1e-3, "the sprite plane is perpendicular to the direction");
    }

    #[test]
    fn the_basis_is_the_transposed_rotation() {
        let car = [0., 0., 1., 0., 0., 1., 0., 0., -1., 0., 0., 0., 5., 6., 7., 1.];
        let b = basis_of(&car);
        // direction along the car's forward axis (world +x here is minus its third row): (x', y', z') = R . rows
        let r = [-1.0f32, 0.0, 0.0];
        let v: Vec<f32> = (0..3).map(|k| r[0] * b[0][k] + r[1] * b[1][k] + r[2] * b[2][k]).collect();
        assert_eq!(v, vec![0.0, 0.0, 1.0]);
    }

    #[test]
    fn texel_centres_map_to_the_poles() {
        let up = direction(0.25, 0.5).unwrap();
        assert!((up[1] - 1.0).abs() < 1e-6, "front pole is world up");
        let down = direction(0.75, 0.5).unwrap();
        assert!((down[1] + 1.0).abs() < 1e-6, "back pole is world down");
        assert!(direction(0.0, 0.0).is_none());
    }

    #[test]
    fn mapping_inverts_the_shader_formula() {
        let r = [0.3f32, 0.5, -0.8];
        let n = (r[0] * r[0] + r[1] * r[1] + r[2] * r[2]).sqrt();
        let (x, y, z) = (r[0] / n, r[2] / n, r[1] / n);
        let (u, v) = if z >= 0.0 { (0.25 + 0.25 * x / (1.0 + z), 0.5 - 0.5 * y / (1.0 + z)) } else { (0.75 + 0.25 * x / (1.0 - z), 0.5 - 0.5 * y / (1.0 - z)) };
        let back = direction(u, v).unwrap();
        for k in 0..3 {
            assert!((back[k] - r[k] / n).abs() < 1e-5);
        }
    }
}
