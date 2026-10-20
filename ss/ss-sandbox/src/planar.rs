//! The planar floor reflection of the front-end (docs/47, `PlanarReflection::cReflection`, `0x7a09d0`, render `0x7a0470`).
//!
//! The scene is drawn through the camera mirrored by the plane of the layer's `reflection` placeholder into a quarter-size half-float target
//! (`planar_reflection`, `0xb209d0`), blurred by one horizontal and one vertical 13-tap Gaussian (`0x7a0090`, `0xae0250`, `0xae0700`), and the
//! podium's `PodReflection_*` shader samples it at the screen position of the surface.
use ss_scene::scene::{mul, Camera};
use ss_scene::Scene;
use wgpu::util::DeviceExt;

/// `UI/Serialised/Render/Reflection` of `UITweaks.params` (the registrations at `0xb7f540..0xb7f5f4`; the variables `0xd3757c`, `0xd37584`, `0xd3758c`, `0xd37594`).
#[derive(Clone, Copy, Debug)]
pub struct Tweaks {
    pub blur_amount: f32,
    pub fresnel_power: f32,
    pub fresnel_fade: f32,
    pub object_distance: f32,
}

impl Tweaks {
    /// The values the exe's variables hold before the file is read.
    pub const EXE_DEFAULTS: Tweaks = Tweaks { blur_amount: 2.5, fresnel_power: -0.4, fresnel_fade: 0.15, object_distance: 0.07 };

    pub fn from_params(p: &ss_assets::params::Params) -> Tweaks {
        let g = "UI/Serialised/Render/Reflection";
        let f = |n: &str, d: f32| crate::rig::get(p, g, n).unwrap_or(d);
        let d = Tweaks::EXE_DEFAULTS;
        Tweaks { blur_amount: f("Blur Amount", d.blur_amount), fresnel_power: f("Fresnel Power", d.fresnel_power), fresnel_fade: f("Fresnel Fade", d.fresnel_fade), object_distance: f("Object Distance", d.object_distance) }
    }
}

/// Plane `n . x + d = 0` of a placeholder: the unit up row (`0x465930`) and `d = -n . position`.
pub fn plane_of(m: &[f32; 16]) -> [f32; 4] {
    let up = [m[4], m[5], m[6]];
    let len = (up[0] * up[0] + up[1] * up[1] + up[2] * up[2]).sqrt();
    let n = if len == 0.0 { [0.0, 1.0, 0.0] } else { up.map(|x| x / len) };
    [n[0], n[1], n[2], -(n[0] * m[12] + n[1] * m[13] + n[2] * m[14])]
}

/// The reflection matrix of `0x79ff50` (row vectors): `x - 2 (n . x + d) n`.
pub fn mirror(p: &[f32; 4]) -> [f32; 16] {
    let [x, y, z, d] = *p;
    [1.0 - 2.0 * x * x, -2.0 * x * y, -2.0 * x * z, 0.0, -2.0 * y * x, 1.0 - 2.0 * y * y, -2.0 * y * z, 0.0, -2.0 * z * x, -2.0 * z * y, 1.0 - 2.0 * z * z, 0.0, -2.0 * d * x, -2.0 * d * y, -2.0 * d * z, 1.0]
}

/// `cam` seen through the mirror: the world is reflected before the view.
pub fn mirrored(cam: &Camera, p: &[f32; 4]) -> Camera {
    let m = mirror(p);
    let e = cam.eye;
    let eye = [0, 1, 2].map(|j| e[0] * m[j] + e[1] * m[4 + j] + e[2] * m[8 + j] + m[12 + j]);
    Camera { view: mul(&m, &cam.view), proj: cam.proj, eye }
}

/// The values of the four `PodReflection_*` constants for the camera `cam` (the exe writes them in `0x7a0470` and `0x7a01d0`).
pub fn constants(cam: &Camera, p: &[f32; 4], t: &Tweaks) -> [(&'static str, [f32; 4]); 4] {
    let m = mirrored(cam, p);
    let h = -(p[0] * m.eye[0] + p[1] * m.eye[1] + p[2] * m.eye[2] + p[3]);
    [
        ("PodReflection_reflectedCameraPos", [m.eye[0], m.eye[1], m.eye[2], 1.0]),
        ("PodReflection_reflectionPlaneNormal", [p[0], p[1], p[2], h / (t.object_distance + h)]),
        ("PodReflection_reflectionConstants", [t.fresnel_power, t.fresnel_fade, 0.0, t.object_distance]),
        // Read by no shader seen so far; kept so that the name resolves.
        ("PodReflection_blurAmount", [t.blur_amount, 0.0, 0.0, 0.0]),
    ]
}

/// Weights of the 13-tap Gaussian of `0xae0250` (centre, then six taps on each side), normalised.
pub fn weights(sigma: f32) -> [f32; 7] {
    let mut w = [0.0f32; 7];
    for (k, x) in w.iter_mut().enumerate() {
        *x = if sigma != 0.0 { (-((k * k) as f32) / (sigma * sigma * 2.0)).exp() / (std::f32::consts::TAU.sqrt() * sigma) } else { 1.0 };
    }
    let sum = w[0] + 2.0 * w[1..].iter().sum::<f32>();
    w.map(|x| x / sum)
}

const BLUR: &str = "
struct P { step: vec4<f32>, w: array<vec4<f32>, 2>, }
@group(0) @binding(0) var<uniform> p: P;
@group(0) @binding(1) var src: texture_2d<f32>;
@group(0) @binding(2) var smp: sampler;
struct V { @builtin(position) pos: vec4<f32>, @location(0) uv: vec2<f32>, }
@vertex fn vs(@builtin(vertex_index) i: u32) -> V {
  let t = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
  return V(vec4<f32>(t * 2.0 - 1.0, 0.0, 1.0), vec2<f32>(t.x, 1.0 - t.y));
}
fn weight(k: i32) -> f32 {
  let v = p.w[u32(k) >> 2u];
  return v[u32(k) & 3u];
}
@fragment fn fs(v: V) -> @location(0) vec4<f32> {
  var acc = textureSampleLevel(src, smp, v.uv, 0.0) * weight(0);
  for (var k = 1; k <= 6; k = k + 1) {
    let o = p.step.xy * f32(k);
    acc = acc + (textureSampleLevel(src, smp, v.uv + o, 0.0) + textureSampleLevel(src, smp, v.uv - o, 0.0)) * weight(k);
  }
  return acc;
}
";

pub struct Planar {
    color: wgpu::Texture,
    tmp: wgpu::Texture,
    depth: wgpu::TextureView,
    pipeline: wgpu::RenderPipeline,
    horizontal: wgpu::BindGroup,
    vertical: wgpu::BindGroup,
    pub plane: [f32; 4],
    pub tweaks: Tweaks,
}

const FORMAT: wgpu::TextureFormat = ss_scene::graph::HDR_FORMAT;

impl Planar {
    /// Target of a quarter of `size` (`0xb209d0`).
    pub fn new(device: &wgpu::Device, size: (u32, u32), plane: [f32; 4], tweaks: Tweaks) -> Planar {
        let (w, h) = ((size.0 / 4).max(1), (size.1 / 4).max(1));
        let tex = |label, usage| {
            device.create_texture(&wgpu::TextureDescriptor { label: Some(label), size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 }, mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2, format: FORMAT, usage, view_formats: &[] })
        };
        let usage = wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::RENDER_ATTACHMENT;
        let (color, tmp) = (tex("planar_reflection", usage), tex("planar_reflection blur", usage));
        let depth = device
            .create_texture(&wgpu::TextureDescriptor { label: Some("planar_reflection depth"), size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 }, mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2, format: ss_scene::graph::DEPTH_FORMAT, usage: wgpu::TextureUsages::RENDER_ATTACHMENT, view_formats: &[] })
            .create_view(&Default::default());
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("planar blur"), source: wgpu::ShaderSource::Wgsl(BLUR.into()) });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("planar blur"),
            layout: None,
            vertex: wgpu::VertexState { module: &module, entry_point: Some("vs"), compilation_options: Default::default(), buffers: &[] },
            fragment: Some(wgpu::FragmentState { module: &module, entry_point: Some("fs"), compilation_options: Default::default(), targets: &[Some(FORMAT.into())] }),
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor { mag_filter: wgpu::FilterMode::Linear, min_filter: wgpu::FilterMode::Linear, address_mode_u: wgpu::AddressMode::ClampToEdge, address_mode_v: wgpu::AddressMode::ClampToEdge, ..Default::default() });
        let wt = weights(tweaks.blur_amount);
        let uniform = |step: [f32; 2]| {
            let mut v = vec![step[0], step[1], 0.0, 0.0];
            v.extend(wt);
            v.push(0.0);
            device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: None, contents: &v.iter().flat_map(|x| x.to_le_bytes()).collect::<Vec<u8>>(), usage: wgpu::BufferUsages::UNIFORM })
        };
        let bind = |u: &wgpu::Buffer, src: &wgpu::Texture| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: None,
                layout: &pipeline.get_bind_group_layout(0),
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: u.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&src.create_view(&Default::default())) },
                    wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(&sampler) },
                ],
            })
        };
        let (hu, vu) = (uniform([1.0 / w as f32, 0.0]), uniform([0.0, 1.0 / h as f32]));
        let (horizontal, vertical) = (bind(&hu, &color), bind(&vu, &tmp));
        Planar { color, tmp, depth, pipeline, horizontal, vertical, plane, tweaks }
    }

    /// The blurred reflection, for the engine sampler `PodReflection_reflectionBlurTexture`.
    pub fn view(&self) -> wgpu::TextureView {
        self.color.create_view(&Default::default())
    }

    pub fn size(&self) -> (u32, u32) {
        (self.color.width(), self.color.height())
    }

    /// Draws `scenes` through the mirrored `cam` into the target (cleared to 0) and blurs it. Each scene's camera constants are written first.
    pub fn render(&self, device: &wgpu::Device, queue: &wgpu::Queue, scenes: &[(&Scene, [f32; 16])], cam: &Camera) {
        use ss_scene::state::Pass;
        let m = mirrored(cam, &self.plane);
        for (s, model) in scenes {
            s.set_camera_model(queue, &m, model);
        }
        let mut enc = device.create_command_encoder(&Default::default());
        let view = self.color.create_view(&Default::default());
        {
            let mut rp = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("planar reflection"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: &view, depth_slice: None, resolve_target: None, ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), store: wgpu::StoreOp::Store } })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &self.depth,
                    depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Store }),
                    stencil_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(0), store: wgpu::StoreOp::Store }),
                }),
                ..Default::default()
            });
            for (s, _) in scenes {
                s.draw_passes(&mut rp, &[Pass::OpaqueReflection, Pass::AlphaTestReflection], &m);
            }
        }
        for (dst, bind) in [(&self.tmp, &self.horizontal), (&self.color, &self.vertical)] {
            let v = dst.create_view(&Default::default());
            let mut rp = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("planar blur"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: &v, depth_slice: None, resolve_target: None, ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), store: wgpu::StoreOp::Store } })],
                ..Default::default()
            });
            rp.set_pipeline(&self.pipeline);
            rp.set_bind_group(0, bind, &[]);
            rp.draw(0..3, 0..1);
        }
        queue.submit([enc.finish()]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_mirror_fixes_the_plane_and_flips_the_normal() {
        let p = plane_of(&[0.5, 0.0, 0.0, 0.0, 0.0, 0.5, 0.0, 0.0, 0.0, 0.0, 0.5, 0.0, 3.0, 2.0, 4.0, 1.0]);
        assert_eq!(p, [0.0, 1.0, 0.0, -2.0]);
        let m = mirror(&p);
        let at = |v: [f32; 3]| [0, 1, 2].map(|j| v[0] * m[j] + v[1] * m[4 + j] + v[2] * m[8 + j] + m[12 + j]);
        assert_eq!(at([1.0, 2.0, 5.0]), [1.0, 2.0, 5.0]);
        assert_eq!(at([1.0, 5.0, 5.0]), [1.0, -1.0, 5.0]);
    }

    #[test]
    fn the_blur_weights_sum_to_one_and_a_small_sigma_keeps_the_centre() {
        let w = weights(0.5390625);
        assert!((w[0] + 2.0 * w[1..].iter().sum::<f32>() - 1.0).abs() < 1e-6);
        assert!(w[0] > 0.6 && w[6] < 1e-6);
    }
}
