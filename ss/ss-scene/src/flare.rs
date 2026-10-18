//! The lens flare of the exe (`cSSLensFlareEffect`, render function `0x499fb0`; docs/48 section 6.3): the sun sprite drawn into a small target, a
//! radial mask, a box blur, two aberration passes of seven ghosts each, and an additive final blend onto the scene colour.
//! The sun sprite itself is drawn by the caller into [`LensFlare::source`] (it needs the level's material library).
use crate::graph::{DEPTH_FORMAT, GBUFFER_FORMAT};
use wgpu::util::DeviceExt;

/// Mirror, red, yellow, green, cyan, blue, magenta-UV: the order of the shader constants `cMir..cMuv` and of `dist_0.xyzw`, `dist_1.xyz`.
pub const GHOSTS: usize = 7;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ghosts {
    pub colour: [[f32; 3]; GHOSTS],
    pub dist: [f32; GHOSTS],
}

impl Default for Ghosts {
    /// The palette of `cSSLensFlareParams` (`0x4996c0`), the same in both passes.
    fn default() -> Self {
        Ghosts { colour: [[1.0, 0.0, 1.0], [1.0, 0.0, 0.0], [1.0, 1.0, 0.0], [0.0, 1.0, 0.0], [0.0, 1.0, 1.0], [0.0, 0.0, 1.0], [1.0, 0.0, 1.0]], dist: [1.0, 0.666, 0.333, 0.0, -0.333, -0.666, -1.0] }
    }
}

/// `SSLensFlare` settings in the exe's `cSSLensFlareParams` layout (`0x4996c0`).
#[derive(Clone, Debug, PartialEq)]
pub struct FlareParams {
    /// Threshold mask `t_ModGrad MUL, ADD` (`+0x1c`, `+0x20`) and ghost mask `a_ModGrad MUL, ADD` (`+0x28`, `+0x2c`).
    pub threshold: [f32; 2],
    pub aberration: [f32; 2],
    pub angle: f32,
    /// `a_SepU1, a_SepV1` (`+0x30`, `+0x34`) and `a_SepU2, a_SepV2` (`+0xa8`, `+0xac`).
    pub sep1: [f32; 2],
    pub sep2: [f32; 2],
    /// `+0x124`: multiplies the sun's screen position that every tap scales about (0 scales about the screen centre).
    pub sun_tracking: f32,
    pub exposure: f32,
    /// `Blur Amount`: the sigma, in texels of the small targets, of the blur's 13 taps (`0xae0250`).
    pub blur_sigma: f32,
    pub blur_passes: u32,
    /// The three targets are the scene size shifted right by this many bits (`0x498460`).
    pub downsamples: u32,
    pub pass1: Ghosts,
    pub pass2: Ghosts,
}

impl Default for FlareParams {
    /// The values `0x4996c0` gives a setting that no file sets.
    fn default() -> Self {
        FlareParams {
            threshold: [6.4, -2.6],
            aberration: [19.7298, -8.84],
            angle: 0.0,
            sep1: [-7.23277, -6.7666],
            sep2: [1.47843, 0.99001],
            sun_tracking: 0.0,
            exposure: 2.4,
            blur_sigma: 10.0,
            blur_passes: 1,
            downsamples: 2,
            pass1: Ghosts::default(),
            pass2: Ghosts::default(),
        }
    }
}

/// The scale each tap applies about the sun uv, and the weight of each ghost, as the two aberration pixel shaders combine them: with
/// `w = saturate(|v2.y v2.x|)` (1, or 0 for a zero `sep.x`) the weights are `0.25 w` for mirror and magenta, `0.5` (`1 - 0.5 w`) for red, green and
/// blue, and `0.5 w` for yellow and cyan, which are added twice.
pub fn ghosts(g: &Ghosts, sep: [f32; 2]) -> ([[f32; 2]; GHOSTS], [[f32; 3]; GHOSTS]) {
    let w = if sep[0] != 0.0 { 1.0 } else { 0.0 };
    let (q, h) = (0.25 * w, 1.0 - 0.5 * w);
    let weight = [q, h, 2.0 * q, h, 2.0 * q, h, q];
    let scale = std::array::from_fn(|k| [1.0 + sep[0] * g.dist[k], 1.0 + sep[1] * g.dist[k]]);
    let colour = std::array::from_fn(|k| g.colour[k].map(|c| c * weight[k]));
    (scale, colour)
}

/// The seven distinct weights of the blur's 13 taps, centre first, as `0xae0250` fills them: a Gaussian of `sigma` texels at offsets 0..6, all equal
/// when `sigma` is zero, normalised over the 13 taps.
pub fn blur_weights(sigma: f32) -> [f32; 7] {
    let g = |x: f32| if sigma != 0.0 { (-x * x / (2.0 * sigma * sigma)).exp() / (sigma * std::f32::consts::TAU.sqrt()) } else { 1.0 };
    let mut w: [f32; 7] = std::array::from_fn(|k| g(k as f32));
    let sum = w[0] + 2.0 * w[1..].iter().sum::<f32>();
    w.iter_mut().for_each(|x| *x /= sum);
    w
}

/// The sun uv every tap scales about: its normalised device position times the tracking factor, in texture space (`o1.zw` of the vertex shaders).
pub fn sun_uv(ndc: [f32; 2], tracking: f32) -> [f32; 2] {
    [ndc[0] * tracking * 0.5 + 0.5, -ndc[1] * tracking * 0.5 + 0.5]
}

pub struct LensFlare {
    mask: wgpu::RenderPipeline,
    blur: wgpu::RenderPipeline,
    ghost: wgpu::RenderPipeline,
    add: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    targets: [wgpu::Texture; 3],
    scratch: wgpu::Texture,
    depth: wgpu::TextureView,
    size: (u32, u32),
}

fn target(device: &wgpu::Device, (w, h): (u32, u32), label: &str) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: GBUFFER_FORMAT,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    })
}

fn bytes(v: &[[f32; 4]]) -> Vec<u8> {
    v.iter().flatten().flat_map(|f| f.to_le_bytes()).collect()
}

impl LensFlare {
    pub fn new(device: &wgpu::Device, scene: (u32, u32), downsamples: u32) -> LensFlare {
        let size = ((scene.0 >> downsamples).max(1), (scene.1 >> downsamples).max(1));
        let module = device.create_shader_module(wgpu::include_wgsl!("flare.wgsl"));
        let entry = |binding: u32, ty: wgpu::BindingType| wgpu::BindGroupLayoutEntry { binding, visibility: wgpu::ShaderStages::VERTEX_FRAGMENT, ty, count: None };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("flare"),
            entries: &[
                entry(0, wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None }),
                entry(1, wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: true }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false }),
                entry(2, wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering)),
            ],
        });
        let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("flare"), bind_group_layouts: &[Some(&layout)], immediate_size: 0 });
        let pipe = |vs: &str, fs: &str, format: wgpu::TextureFormat, blend: Option<wgpu::BlendState>| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(fs),
                layout: Some(&pl),
                vertex: wgpu::VertexState { module: &module, entry_point: Some(vs), compilation_options: Default::default(), buffers: &[] },
                fragment: Some(wgpu::FragmentState { module: &module, entry_point: Some(fs), compilation_options: Default::default(), targets: &[Some(wgpu::ColorTargetState { format, blend, write_mask: wgpu::ColorWrites::ALL })] }),
                primitive: Default::default(),
                depth_stencil: None,
                multisample: Default::default(),
                multiview_mask: None,
                cache: None,
            })
        };
        let comp = |src, dst| wgpu::BlendComponent { src_factor: src, dst_factor: dst, operation: wgpu::BlendOperation::Add };
        let multiply = wgpu::BlendState { color: comp(wgpu::BlendFactor::Zero, wgpu::BlendFactor::Src), alpha: comp(wgpu::BlendFactor::Zero, wgpu::BlendFactor::Src) };
        let additive = wgpu::BlendState { color: comp(wgpu::BlendFactor::One, wgpu::BlendFactor::One), alpha: comp(wgpu::BlendFactor::Zero, wgpu::BlendFactor::One) };
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor { mag_filter: wgpu::FilterMode::Linear, min_filter: wgpu::FilterMode::Linear, address_mode_u: wgpu::AddressMode::ClampToEdge, address_mode_v: wgpu::AddressMode::ClampToEdge, ..Default::default() });
        let depth = device
            .create_texture(&wgpu::TextureDescriptor {
                label: Some("flare source depth"),
                size: wgpu::Extent3d { width: size.0, height: size.1, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: DEPTH_FORMAT,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                view_formats: &[],
            })
            .create_view(&Default::default());
        LensFlare {
            mask: pipe("vs_quad", "fs_mask", GBUFFER_FORMAT, Some(multiply)),
            blur: pipe("vs_quad", "fs_blur", GBUFFER_FORMAT, None),
            ghost: pipe("vs_ghost", "fs_ghost", GBUFFER_FORMAT, None),
            add: pipe("vs_quad", "fs_final", crate::graph::HDR_FORMAT, Some(additive)),
            layout,
            sampler,
            targets: [target(device, size, "flare source"), target(device, size, "flare pass 1"), target(device, size, "flare pass 2")],
            scratch: target(device, size, "flare blur"),
            depth,
            size,
        }
    }

    pub fn size(&self) -> (u32, u32) {
        self.size
    }

    /// Colour and depth of the target the sun sprite is drawn into (`0x499220` clears it to black first).
    pub fn source(&self) -> (&wgpu::Texture, &wgpu::TextureView) {
        (&self.targets[0], &self.depth)
    }

    fn draw(&self, device: &wgpu::Device, enc: &mut wgpu::CommandEncoder, pipeline: &wgpu::RenderPipeline, uniform: &[[f32; 4]], src: &wgpu::Texture, dst: &wgpu::Texture, clear: bool) {
        let ub = device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some("flare"), contents: &bytes(uniform), usage: wgpu::BufferUsages::UNIFORM });
        let sv = src.create_view(&Default::default());
        let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("flare"),
            layout: &self.layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: ub.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&sv) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(&self.sampler) },
            ],
        });
        let dv = dst.create_view(&Default::default());
        let load = if clear { wgpu::LoadOp::Clear(wgpu::Color::BLACK) } else { wgpu::LoadOp::Load };
        let mut rp = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("flare"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: &dv, depth_slice: None, resolve_target: None, ops: wgpu::Operations { load, store: wgpu::StoreOp::Store } })],
            ..Default::default()
        });
        rp.set_pipeline(pipeline);
        rp.set_bind_group(0, &bind, &[]);
        rp.draw(0..3, 0..1);
    }

    /// Everything after the sun sprite: mask, blur, the two aberration passes and the additive blend onto `hdr`. `sun_ndc` is the sun's
    /// `(x / w, y / w)` in the camera's clip space.
    pub fn encode(&self, device: &wgpu::Device, enc: &mut wgpu::CommandEncoder, p: &FlareParams, sun_ndc: [f32; 2], hdr: &wgpu::Texture) {
        let zero = [[0.0; 4]; 16];
        let [s0, s1, s2] = &self.targets;
        let texel = [1.0 / self.size.0 as f32, 1.0 / self.size.1 as f32];
        let mut u = zero;
        u[1] = [p.threshold[0], p.threshold[1], 0.0, 0.0];
        self.draw(device, enc, &self.mask, &u, &self.scratch, s0, false);
        let weights = blur_weights(p.blur_sigma);
        for k in 0..7 {
            u[9 + k][0] = weights[k];
        }
        for _ in 0..p.blur_passes {
            u[0] = [texel[0], 0.0, 0.0, 0.0];
            self.draw(device, enc, &self.blur, &u, s0, &self.scratch, true);
            u[0] = [0.0, texel[1], 0.0, 0.0];
            self.draw(device, enc, &self.blur, &u, &self.scratch, s0, true);
        }
        let sun = sun_uv(sun_ndc, p.sun_tracking);
        for (g, sep, mask, sign, from, to) in [(&p.pass1, p.sep1, true, -0.159155, s0, s1), (&p.pass2, p.sep2, false, 0.159155, s1, s2)] {
            let (scale, colour) = ghosts(g, sep);
            let mut u = zero;
            u[0] = [sun[0], sun[1], p.angle, sign];
            u[1] = [p.aberration[0], p.aberration[1], if mask { 1.0 } else { 0.0 }, 0.0];
            for k in 0..GHOSTS {
                u[2 + k] = [scale[k][0], scale[k][1], 0.0, 0.0];
                u[2 + GHOSTS + k] = [colour[k][0], colour[k][1], colour[k][2], 0.0];
            }
            self.draw(device, enc, &self.ghost, &u, from, to, true);
        }
        let mut u = zero;
        u[0] = [p.exposure, 0.0, 0.0, 0.0];
        let hv = hdr.create_view(&Default::default());
        let ub = device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some("flare"), contents: &bytes(&u), usage: wgpu::BufferUsages::UNIFORM });
        let sv = s2.create_view(&Default::default());
        let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("flare final"),
            layout: &self.layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: ub.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&sv) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(&self.sampler) },
            ],
        });
        let mut rp = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("flare final"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: &hv, depth_slice: None, resolve_target: None, ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store } })],
            ..Default::default()
        });
        rp.set_pipeline(&self.add);
        rp.set_bind_group(0, &bind, &[]);
        rp.draw(0..3, 0..1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn data() -> Ghosts {
        Ghosts { colour: [[1.0, 0.0, 1.0], [1.0, 0.0, 0.0], [1.0, 1.0, 0.0], [0.0, 1.0, 0.0], [0.0, 1.0, 1.0], [0.0, 0.0, 1.0], [1.0, 0.0, 1.0]], dist: [1.0, 0.666, 0.333, 0.0, -0.333, -0.666, -1.0] }
    }

    #[test]
    fn the_weights_and_scales_of_the_ghosts_follow_the_shader() {
        let (scale, colour) = ghosts(&data(), [-4.29688, -4.29688]);
        let total: f32 = colour.iter().flatten().sum();
        assert!((total - 4.5).abs() < 1e-5, "{total}");
        assert_eq!(scale[3], [1.0, 1.0]);
        assert!((scale[0][0] + 3.29688).abs() < 1e-5, "the mirror ghost is flipped and 3.3 times smaller: {:?}", scale[0]);
        assert_eq!(colour[1], [0.5, 0.0, 0.0]);
        assert_eq!(colour[2], [0.5, 0.5, 0.0]);
    }

    #[test]
    fn the_blur_weights_are_normalised_and_flat_without_a_sigma() {
        for sigma in [0.0, 1.0, 10.0] {
            let w = blur_weights(sigma);
            assert!((w[0] + 2.0 * w[1..].iter().sum::<f32>() - 1.0).abs() < 1e-5);
        }
        assert!(blur_weights(0.0).iter().all(|x| (x - 1.0 / 13.0).abs() < 1e-6));
        let w = blur_weights(1.0);
        assert!(w.windows(2).all(|p| p[0] > p[1]));
    }

    #[test]
    fn a_zero_u_separation_zeroes_the_product_term_and_keeps_red_green_blue_at_one() {
        let (_, colour) = ghosts(&data(), [0.0, 0.3]);
        assert_eq!(colour[1], [1.0, 0.0, 0.0]);
        assert_eq!(colour[0], [0.0, 0.0, 0.0]);
    }

    #[test]
    fn the_sun_uv_is_the_screen_centre_without_tracking() {
        assert_eq!(sun_uv([0.4, -0.2], 0.0), [0.5, 0.5]);
        assert_eq!(sun_uv([0.4, -0.2], 1.0), [0.7, 0.6]);
    }
}
