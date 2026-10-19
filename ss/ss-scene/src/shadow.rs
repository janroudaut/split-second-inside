//! Cascaded sun shadow map (docs/40 section 8): three orthographic fits of slices of the view frustum, drawn with the `shadow_opaque` and
//! `shadow_alphatest` passes into a `1024 x 3072` atlas (kind 1 of `0xb20db0`, docs/37 section 2.2), then read by the shader of the
//! `gl_shadow gl_sun_light gl_sky` combination (`ShadowMap_*` constants, cascade `k` in atlas rows `k/3..(k+1)/3`).
//!
//! The shader reads: `SplitDists` (three view-space distances, the third is the range), `FilterScale` (per cascade, in cascade widths),
//! `matProjections` (per cascade three rows giving u, v, depth from the world position), the Poisson taps and a rotation noise.
//! Everything except the layout is a stand-in: fit method, bias, taps and noise are not read from the exe.
use crate::scene::{mul, Camera, Scene};
use crate::state::Pass;

/// Side of one cascade in texels.
pub const MAP: u32 = 1024;
pub const CASCADES: usize = 3;
/// Distance from the sphere that holds a cascade back along the light, so that casters outside the view still shade it.
const BEHIND: f32 = 300.0;
/// Receiver depth bias in texels. The caster pass of the exe has a polygon offset (docs/40 section 12.4) that `ss-scene` pipelines do not carry; 1.5 texels
/// left acne on curved, sun-grazing panels (the car body), 6 removes it with no visible detachment of the shadows **[inf]**.
const RECEIVER_BIAS_TEXELS: f32 = 3.0;
const PASSES: [Pass; 2] = [Pass::ShadowOpaque, Pass::ShadowAlphaTest];

/// Settings of `Lighting/sun shadow/single player`.
#[derive(Clone, Copy, Debug)]
pub struct ShadowRig {
    pub range: f32,
    pub split_weight: f32,
    pub fadeout: f32,
    pub filter_scale: f32,
    /// `bias0/1/2` of the `ps3` group: the caster depth offset of each cascade, normalised depth, negative towards the light.
    pub bias: [f32; 3],
}

#[derive(Clone, Copy, Debug)]
pub struct Cascade {
    /// The light camera, drawn with by the caster pass.
    pub camera: Camera,
    pub view_proj: [f32; 16],
    /// View-space distance at which the cascade ends.
    pub far: f32,
    /// Half side of the fitted square, metres.
    pub radius: f32,
    /// Length of the light-space depth range, metres.
    pub length: f32,
}

fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

fn unit(a: [f32; 3]) -> [f32; 3] {
    let n = dot(a, a).sqrt().max(1e-12);
    [a[0] / n, a[1] / n, a[2] / n]
}

/// View-space split distances: the practical scheme, a blend of logarithmic and uniform splits by `weight`.
pub fn splits(near: f32, rig: &ShadowRig) -> [f32; CASCADES] {
    std::array::from_fn(|i| {
        let t = (i + 1) as f32 / CASCADES as f32;
        let log = near * (rig.range / near).powf(t);
        let lin = near + (rig.range - near) * t;
        if i + 1 == CASCADES { rig.range } else { rig.split_weight * log + (1.0 - rig.split_weight) * lin }
    })
}

/// The three cascades for `cam`, a light travelling along `travel`. The light view is mirrored like the scene view (docs/39 section 6a) so that the
/// face culling of the caster pipelines keeps the faces it keeps in the picture.
pub fn fit(cam: &Camera, travel: [f32; 3], rig: &ShadowRig, near: f32) -> [Cascade; CASCADES] {
    let v = &cam.view;
    let (right, up, fwd) = ([v[0], v[4], v[8]], [v[1], v[5], v[9]], [v[2], v[6], v[10]]);
    let (tx, ty) = (1.0 / cam.proj[0], 1.0 / cam.proj[5]);
    let f = unit(travel);
    let helper = if f[1].abs() > 0.99 { [0.0, 0.0, 1.0] } else { [0.0, 1.0, 0.0] };
    let r = unit(cross(helper, f));
    let u = cross(f, r);
    let rm = [-r[0], -r[1], -r[2]];
    let splits = splits(near, rig);
    std::array::from_fn(|k| {
        let (d0, d1) = (if k == 0 { near } else { splits[k - 1] }, splits[k]);
        let mut corners = Vec::with_capacity(8);
        for d in [d0, d1] {
            for (sx, sy) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
                corners.push(std::array::from_fn::<f32, 3, _>(|j| cam.eye[j] + fwd[j] * d + right[j] * sx * tx * d + up[j] * sy * ty * d));
            }
        }
        let c: [f32; 3] = std::array::from_fn(|j| corners.iter().map(|p| p[j]).sum::<f32>() / 8.0);
        let radius = corners.iter().map(|p| dot(sub(*p, c), sub(*p, c)).sqrt()).fold(0.0, f32::max).max(1.0);
        let texel = 2.0 * radius / MAP as f32;
        let snap = |x: f32| (x / texel).round() * texel;
        let (cx, cy, cz) = (snap(dot(c, rm)), snap(dot(c, u)), dot(c, f));
        let centre: [f32; 3] = std::array::from_fn(|j| rm[j] * cx + u[j] * cy + f[j] * cz);
        let eye: [f32; 3] = std::array::from_fn(|j| centre[j] - f[j] * (radius + BEHIND));
        let length = BEHIND + 2.0 * radius;
        let view = [rm[0], u[0], f[0], 0.0, rm[1], u[1], f[1], 0.0, rm[2], u[2], f[2], 0.0, -dot(rm, eye), -dot(u, eye), -dot(f, eye), 1.0];
        let proj = [1.0 / radius, 0., 0., 0., 0., 1.0 / radius, 0., 0., 0., 0., 1.0 / length, 0., 0., 0., 0., 1.0];
        Cascade { camera: Camera { view, proj, eye }, view_proj: mul(&view, &proj), far: splits[k], radius, length }
    })
}

/// The pixel-shader constant bank values of one frame: `(register, value)` pairs for `WorldCameraPos`, `constants2`, `ShadowMap_Poisson`,
/// `_FilterScale`, `_SplitDists` and `_matProjections`.
pub fn constants(cam: &Camera, cascades: &[Cascade; CASCADES], rig: &ShadowRig) -> Vec<(usize, [f32; 4])> {
    let mut out = vec![(15, [cam.eye[0], cam.eye[1], cam.eye[2], 1.0])];
    out.push((25, [0.0, 0.0, 1.0 / rig.fadeout, -(rig.range - rig.fadeout) / rig.fadeout]));
    for (i, p) in POISSON.iter().enumerate() {
        out.push((31 + i, [p[0], p[1], 0.0, 0.0]));
    }
    out.push((39, [rig.filter_scale / MAP as f32; 4]));
    out.push((40, [cascades[0].far, cascades[1].far, cascades[2].far, 0.0]));
    for (k, c) in cascades.iter().enumerate() {
        let m = &c.view_proj;
        let col = |j: usize| [m[j], m[4 + j], m[8 + j], m[12 + j]];
        let bias = RECEIVER_BIAS_TEXELS * (2.0 * c.radius / MAP as f32) / c.length + rig.bias[k];
        let (x, y, z) = (col(0), col(1), col(2));
        let base = 41 + 4 * k;
        out.push((base, [0.5 * x[0], 0.5 * x[1], 0.5 * x[2], 0.5 * x[3] + 0.5]));
        out.push((base + 1, [-0.5 * y[0], -0.5 * y[1], -0.5 * y[2], -0.5 * y[3] + 0.5]));
        out.push((base + 2, [z[0], z[1], z[2], z[3] - bias]));
    }
    out
}

/// Eight Poisson-disk taps in the unit disk.
pub const POISSON: [[f32; 2]; 8] = [
    [-0.613392, 0.617481],
    [0.170019, -0.040254],
    [-0.299417, 0.791925],
    [0.645680, 0.493210],
    [-0.651784, 0.717887],
    [0.421003, 0.027070],
    [-0.817194, -0.271096],
    [-0.705374, -0.668203],
];

/// Side of the repeating noise texture whose alpha is the per-pixel rotation of the taps.
pub const NOISE: u32 = 64;

/// Deterministic noise bytes (RGBA8, only alpha is read).
pub fn noise() -> Vec<u8> {
    let mut s = 0x2545_f491u32;
    (0..NOISE * NOISE * 4)
        .map(|_| {
            s = s.wrapping_mul(1664525).wrapping_add(1013904223);
            (s >> 24) as u8
        })
        .collect()
}

/// Depth atlas, the dummy colour target of the `DepthMap*_Color` entries, and the `R32Float` copy the lighting pass samples.
pub struct ShadowTargets {
    depth: wgpu::Texture,
    colour: wgpu::Texture,
    pub map: wgpu::Texture,
    copy: wgpu::RenderPipeline,
}

const COPY: &str = "
@group(0) @binding(0) var d: texture_depth_2d;
@vertex fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
  let p = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
  return vec4<f32>(p * 2.0 - 1.0, 0.0, 1.0);
}
@fragment fn fs(@builtin(position) f: vec4<f32>) -> @location(0) vec4<f32> {
  return vec4<f32>(textureLoad(d, vec2<i32>(f.xy), 0), 0.0, 0.0, 1.0);
}
";

fn clear_first<T>(cascade: usize, value: T) -> wgpu::LoadOp<T> {
    if cascade == 0 { wgpu::LoadOp::Clear(value) } else { wgpu::LoadOp::Load }
}

impl ShadowTargets {
    pub fn new(device: &wgpu::Device) -> ShadowTargets {
        let make = |format, usage, label| {
            device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d { width: MAP, height: MAP * CASCADES as u32, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage,
                view_formats: &[],
            })
        };
        let rt = wgpu::TextureUsages::RENDER_ATTACHMENT;
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("shadow copy"), source: wgpu::ShaderSource::Wgsl(COPY.into()) });
        let copy = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("shadow copy"),
            layout: None,
            vertex: wgpu::VertexState { module: &module, entry_point: Some("vs"), compilation_options: Default::default(), buffers: &[] },
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("fs"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState { format: wgpu::TextureFormat::R32Float, blend: None, write_mask: wgpu::ColorWrites::ALL })],
            }),
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });
        ShadowTargets {
            depth: make(crate::graph::DEPTH_FORMAT, rt | wgpu::TextureUsages::TEXTURE_BINDING, "DepthMap"),
            colour: make(crate::graph::GBUFFER_FORMAT, rt, "DepthMap_Color"),
            map: make(wgpu::TextureFormat::R32Float, rt | wgpu::TextureUsages::TEXTURE_BINDING, "ShadowMap"),
            copy,
        }
    }

    /// Draws the shadow passes of `scenes` (each with its constants already written for the light camera of `cascade`) into that cascade's rows.
    pub fn render(&self, enc: &mut wgpu::CommandEncoder, scenes: &[(&Scene, &Camera)], cascade: usize) -> usize {
        let depth = self.depth.create_view(&Default::default());
        let colour = self.colour.create_view(&Default::default());
        let mut rp = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("shadow cascade"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: &colour, depth_slice: None, resolve_target: None, ops: wgpu::Operations { load: clear_first(cascade, wgpu::Color::BLACK), store: wgpu::StoreOp::Store } })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &depth,
                depth_ops: Some(wgpu::Operations { load: clear_first(cascade, 1.0), store: wgpu::StoreOp::Store }),
                stencil_ops: Some(wgpu::Operations { load: clear_first(cascade, 0), store: wgpu::StoreOp::Store }),
            }),
            ..Default::default()
        });
        rp.set_viewport(0.0, (cascade as u32 * MAP) as f32, MAP as f32, MAP as f32, 0.0, 1.0);
        rp.set_scissor_rect(0, cascade as u32 * MAP, MAP, MAP);
        scenes.iter().map(|(s, c)| s.draw_passes(&mut rp, &PASSES, c)).sum()
    }

    /// Copies the depth atlas into the sampled `R32Float` map.
    pub fn resolve(&self, device: &wgpu::Device, enc: &mut wgpu::CommandEncoder) {
        let depth = self.depth.create_view(&wgpu::TextureViewDescriptor { aspect: wgpu::TextureAspect::DepthOnly, ..Default::default() });
        let map = self.map.create_view(&Default::default());
        let bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &self.copy.get_bind_group_layout(0),
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&depth) }],
        });
        let mut rp = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("shadow resolve"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: &map, depth_slice: None, resolve_target: None, ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::WHITE), store: wgpu::StoreOp::Store } })],
            ..Default::default()
        });
        rp.set_pipeline(&self.copy);
        rp.set_bind_group(0, &bg, &[]);
        rp.draw(0..3, 0..1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn camera() -> Camera {
        let proj = [1.0 / 0.7, 0., 0., 0., 0., 1.0 / 0.4, 0., 0., 0., 0., 1.0001, 1.0, 0., 0., -0.2, 0.];
        let view = [1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0., 0., -2.0, 0., 1.];
        Camera { view, proj, eye: [0.0, 2.0, 0.0] }
    }

    const RIG: ShadowRig = ShadowRig { range: 350.0, split_weight: 0.8, fadeout: 140.0, filter_scale: 1.56, bias: [-0.00004, -0.00008, -0.00016] };

    #[test]
    fn splits_grow_and_end_at_the_range() {
        let s = splits(1.0, &RIG);
        assert!(s[0] > 1.0 && s[0] < s[1] && s[1] < s[2] && s[2] == 350.0, "{s:?}");
    }

    #[test]
    fn the_receiver_rows_put_every_slice_point_inside_its_cascade() {
        let cam = camera();
        let casc = fit(&cam, [-0.3, -0.8, -0.5], &RIG, 1.0);
        let regs = constants(&cam, &casc, &RIG);
        let reg = |r: usize| regs.iter().find(|x| x.0 == r).unwrap().1;
        for (k, c) in casc.iter().enumerate() {
            let d0 = if k == 0 { 1.0 } else { casc[k - 1].far };
            for d in [d0 + 0.01, c.far - 0.01] {
                for (sx, sy) in [(-0.99, -0.99), (0.99, 0.99), (0.0, 0.0)] {
                    let p = [sx * 0.7 * d, 2.0 + sy * 0.4 * d, d];
                    let at = |row: [f32; 4]| row[0] * p[0] + row[1] * p[1] + row[2] * p[2] + row[3];
                    let (u, v, z) = (at(reg(41 + 4 * k)), at(reg(42 + 4 * k)), at(reg(43 + 4 * k)));
                    assert!((0.0..=1.0).contains(&u) && (0.0..=1.0).contains(&v) && (0.0..=1.0).contains(&z), "cascade {k} d {d}: {u} {v} {z}");
                }
            }
        }
    }

    #[test]
    fn a_point_nearer_to_the_light_gets_a_smaller_depth() {
        let cam = camera();
        let t = [0.0, -1.0, 0.0];
        let casc = fit(&cam, t, &RIG, 1.0);
        let regs = constants(&cam, &casc, &RIG);
        let z = regs.iter().find(|x| x.0 == 43).unwrap().1;
        let depth = |y: f32| z[1] * y + z[3];
        assert!(depth(30.0) < depth(0.0));
    }

    #[test]
    fn noise_is_deterministic_and_fills_the_texture() {
        assert_eq!(noise().len() as u32, NOISE * NOISE * 4);
        assert_eq!(noise(), noise());
    }
}
