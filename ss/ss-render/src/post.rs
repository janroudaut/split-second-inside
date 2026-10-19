//! Fullscreen passes (shaders of `global_shader_combos.fxc`, `post.wgsl`), their uniform packing and a CPU reference.
use crate::RenderError;
use std::collections::HashMap;
use wgpu::util::DeviceExt;

pub const LUM_WEIGHTS: [f32; 3] = [0.2125, 0.7154, 0.0721];
pub const LOG_BIAS: f32 = 9.21034;

/// The final pass is written with `SRGBWRITEENABLE` in the exe (`0x492f50`, docs/40 section 25): the piecewise sRGB encoding, `GAMMA` in `post.wgsl`.
pub fn srgb_encode(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    if x <= 0.003_130_8 { 12.92 * x } else { 1.055 * x.powf(1.0 / 2.4) - 0.055 }
}

/// 16 vec4 registers, the layout every fragment entry of `post.wgsl` reads (`u.c[i]`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Uniforms(pub [[f32; 4]; 16]);

impl Uniforms {
    pub fn bytes(&self) -> [u8; 256] {
        let mut b = [0u8; 256];
        for (i, v) in self.0.iter().flatten().enumerate() {
            b[i * 4..i * 4 + 4].copy_from_slice(&v.to_le_bytes());
        }
        b
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LogLum {
    /// The four tap offsets (c100.xy, c100.zw, c101.xy, c101.zw of the original).
    pub taps: [[f32; 2]; 4],
    pub lo: f32,
    pub hi: f32,
    /// Source rectangle (x, y, w, h) of the 16 x 16 grid in the 1/8 target: the frame inset by one grid cell (`0x491e83`, `0x491e70`).
    pub rect: [f32; 4],
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ExpLum {
    pub rate: f32,
    pub mix: f32,
    pub mul: f32,
    pub add: f32,
}

/// Exposure `s = b*(a*L - 1) + 1`, shared by the tone mapper and the bright pass.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Exposure {
    pub a: f32,
    pub b: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Curve {
    /// `Y (1 + Y/w) / (1 + Y)`.
    Reinhard { white: f32 },
    /// `k Y^g / (Y^g + w)`.
    Filmic { g: f32, w: f32, k: f32 },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tone {
    pub exposure: Exposure,
    pub curve: Curve,
    /// SSBloomAdd_Curve; `None` = the shader variant without bloom.
    pub bloom_curve: Option<f32>,
    /// pow(1/2.2) in the shader, the only output conversion observed; off = external conversion.
    pub gamma: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bright {
    pub exposure: Exposure,
    pub threshold: f32,
    pub tone: [f32; 3],
}

/// Final overlay `color_cube + ss_gradient_and_vignette` (shader `0x...` of `global_shader_combos.fxc`, registers c101..c110): the cube lookup, a tint
/// at one screen edge and a vignette. Field order follows the registers named in the data.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Grade {
    /// `color_cube_blending` (c101): weight of the graded colour against the source.
    pub input_blend: f32,
    /// `gradColour` (c106): rgb and alpha.
    pub gradient: [f32; 4],
    /// `gradParams` (c107): height of the tinted band and the power of its falloff.
    pub gradient_band: [f32; 2],
    /// `vigColour` (c108).
    pub vignette_colour: [f32; 3],
    /// `vigParams` (c109): u scale, v scale, inner and outer distance.
    pub vignette: [f32; 4],
    /// `color_cube_blending_color_cubes_blending` (c100 of the blend shader): weight of the second cube.
    pub cube_blend: f32,
}

impl Grade {
    pub const CUBE_W: f32 = 1024.0;
    pub const SLICES: f32 = 32.0;

    pub fn pack(&self) -> Uniforms {
        let mut u = Uniforms::default();
        u.0[0] = [self.input_blend, Self::SLICES, 1.0 / Self::SLICES, 0.5 / Self::CUBE_W];
        u.0[1] = [(Self::SLICES - 1.0) / Self::SLICES, 0.0, 0.0, 0.0];
        u.0[2] = self.gradient;
        u.0[3] = [self.gradient_band[0], self.gradient_band[1], 0.0, 0.0];
        u.0[4] = [self.vignette_colour[0], self.vignette_colour[1], self.vignette_colour[2], 0.0];
        u.0[5] = self.vignette;
        u.0[6] = [0.0, 0.0, 1.0, 1.0];
        u
    }

    pub fn pack_blend(&self) -> Uniforms {
        let mut u = Uniforms::default();
        u.0[0][0] = self.cube_blend;
        u
    }
}

impl LogLum {
    pub fn pack(&self) -> Uniforms {
        let t = self.taps;
        let mut u = Uniforms::default();
        u.0[0] = [t[0][0], t[0][1], t[1][0], t[1][1]];
        u.0[1] = [t[2][0], t[2][1], t[3][0], t[3][1]];
        u.0[2] = [self.lo, self.hi, 0.0, 0.0];
        u.0[3] = self.rect;
        u
    }
}

/// One direction of the 13-tap box blur of the 16 x 16 log-luminance target (`GaussianFilter` with sigma 0, `0xae1b8c`).
pub fn lum_box(dir: [f32; 2]) -> Uniforms {
    let mut u = Uniforms::default();
    u.0[0] = [dir[0], dir[1], 0.0, 0.0];
    u
}

impl ExpLum {
    pub fn pack(&self) -> Uniforms {
        let mut u = Uniforms::default();
        u.0[0] = [self.rate, self.mix, 0.0, 0.0];
        u.0[1] = [self.mul, self.add, 0.0, 0.0];
        u
    }
}

impl Bright {
    pub fn pack(&self) -> Uniforms {
        let mut u = Uniforms::default();
        u.0[0] = [self.exposure.a, self.exposure.b, self.threshold, 0.0];
        u.0[1] = [self.tone[0], self.tone[1], self.tone[2], 0.0];
        u
    }
}

impl Tone {
    pub fn pack(&self) -> Uniforms {
        let (a, b) = (self.exposure.a, self.exposure.b);
        let mut u = Uniforms::default();
        match self.curve {
            Curve::Reinhard { white } => u.0[0] = [a, b, white, 0.0],
            Curve::Filmic { g, w, k } => {
                u.0[0] = [a, b, g, w];
                u.0[1][0] = k;
            }
        }
        u.0[2][0] = self.bloom_curve.unwrap_or(1.0);
        u
    }

    fn variant(&self) -> Variant {
        Variant { filmic: matches!(self.curve, Curve::Filmic { .. }), bloom: self.bloom_curve.is_some(), gamma: self.gamma, unpack: false }
    }
}

/// 13 weighted taps along `dir` (in texels of `texel` size): the normalised Gaussian `exp(-x^2 / 2 sigma^2)` of `0xae0250`, equal weights for sigma 0.
pub fn gaussian(texel: [f32; 2], dir: [f32; 2], sigma: f32) -> Uniforms {
    let w: Vec<f32> = (-6..=6).map(|i| if sigma == 0.0 { 1.0 } else { (-((i * i) as f32) / (2.0 * sigma * sigma)).exp() }).collect();
    let sum: f32 = w.iter().sum();
    let mut u = Uniforms::default();
    for (i, k) in (-6..=6).enumerate() {
        u.0[i] = [k as f32 * dir[0] * texel[0], k as f32 * dir[1] * texel[1], w[i] / sum, 0.0];
    }
    u
}

pub mod reference {
    //! CPU form of the shaders, equal to the closed forms checked in `check_render_chain.py` / `check_renderer_core.py`.
    use super::*;

    fn lum(c: [f32; 3]) -> f32 {
        c[0] * LUM_WEIGHTS[0] + c[1] * LUM_WEIGHTS[1] + c[2] * LUM_WEIGHTS[2]
    }

    pub fn log_luminance(avg_rgb: [f32; 3], lo: f32, hi: f32) -> f32 {
        (lum(avg_rgb).clamp(lo, hi) + 1e-4).ln() + LOG_BIAS
    }

    /// `x` = log-luminance texel, `last` = previous output texel (an inverse luminance). Returns 1/clamp(L').
    pub fn exp_luminance(x: f32, last: f32, p: &ExpLum) -> f32 {
        let target = (0.5 + p.mix * ((x - LOG_BIAS).exp() - 0.5)).ln();
        let cur = if last > 1e-4 { -last.ln() } else { LOG_BIAS };
        let s = (cur + p.rate * (target - cur)).exp().mul_add(p.mul, p.add).clamp(0.0, 1.0);
        if s > 1e-4 { 1.0 / s } else { 10000.0 }
    }

    fn exposure(e: &Exposure, l: f32) -> f32 {
        e.b * (e.a * l - 1.0) + 1.0
    }

    pub fn tonemap(t: &Tone, scene: [f32; 3], l: f32, bloom: [f32; 3]) -> [f32; 3] {
        let s = exposure(&t.exposure, l);
        let mut c = scene.map(|x| x * s);
        let y = lum(c);
        c = match t.curve {
            Curve::Reinhard { white } => c.map(|x| x * (1.0 + y / white) / (1.0 + y)),
            Curve::Filmic { g, w, k } => c.map(|x| x * k * y.powf(g) / (y.powf(g) + w) / y),
        };
        if let Some(curve) = t.bloom_curve {
            for i in 0..3 {
                let q = bloom[i].powf(curve);
                c[i] = c[i] * (1.0 - q.clamp(0.0, 1.0)) + q;
            }
        }
        if t.gamma {
            c = c.map(srgb_encode);
        }
        c
    }

    pub fn bright(b: &Bright, scene: [f32; 3], l: f32) -> [f32; 3] {
        let s = exposure(&b.exposure, l);
        let c = scene.map(|x| x * s);
        let y = lum(c).max(1e-4);
        let t = y - b.threshold;
        if t >= 0.0 { [0, 1, 2].map(|i| c[i] * t / y * b.tone[i]) } else { [0.0; 3] }
    }

    /// DownSample2x2 variant that decodes 8-bit storage [inf]: `0.5 x / (1.0001 - x)`.
    pub fn unpack(x: f32) -> f32 {
        0.5 * x / (1.0001 - x)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct Variant {
    filmic: bool,
    bloom: bool,
    gamma: bool,
    unpack: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Pass {
    Copy { unpack: bool },
    Gauss,
    LogLum,
    LumBox,
    ExpLum,
    Bright,
    Tonemap(Tone),
    CubeBlend,
    Grade,
}

impl Pass {
    fn entry(&self) -> &'static str {
        match self {
            Pass::Copy { .. } => "fs_copy",
            Pass::Gauss => "fs_gauss",
            Pass::LogLum => "fs_log_lum",
            Pass::LumBox => "fs_lum_box",
            Pass::ExpLum => "fs_exp_lum",
            Pass::Bright => "fs_bright",
            Pass::Tonemap(_) => "fs_tonemap",
            Pass::CubeBlend => "fs_cube_blend",
            Pass::Grade => "fs_grade",
        }
    }

    fn variant(&self) -> Variant {
        match self {
            Pass::Tonemap(t) => t.variant(),
            Pass::Copy { unpack } => Variant { filmic: false, bloom: false, gamma: false, unpack: *unpack },
            _ => Variant { filmic: false, bloom: false, gamma: false, unpack: false },
        }
    }
}

/// Inputs of one fullscreen draw. `a`/`b` are filtered colour textures, `lum_a`/`lum_b` R32F textures read by texel.
#[derive(Default)]
pub struct Inputs<'a> {
    pub a: Option<&'a wgpu::TextureView>,
    pub b: Option<&'a wgpu::TextureView>,
    pub lum_a: Option<&'a wgpu::TextureView>,
    pub lum_b: Option<&'a wgpu::TextureView>,
}

pub struct PostChain {
    device: wgpu::Device,
    module: wgpu::ShaderModule,
    bgl: wgpu::BindGroupLayout,
    layout: wgpu::PipelineLayout,
    sampler: wgpu::Sampler,
    dummy_f: wgpu::TextureView,
    dummy_l: wgpu::TextureView,
    cubes: Option<(wgpu::TextureView, wgpu::TextureView)>,
    cache: HashMap<(&'static str, wgpu::TextureFormat, Variant), wgpu::RenderPipeline>,
}

impl PostChain {
    pub fn new(device: &wgpu::Device) -> Self {
        let module = device.create_shader_module(wgpu::include_wgsl!("post.wgsl"));
        let tex = |binding, filterable| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        };
        let bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("post"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                tex(2, true),
                tex(3, true),
                tex(4, false),
                tex(5, false),
            ],
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("post"), bind_group_layouts: &[Some(&bgl)], immediate_size: 0 });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let dummy = |format| {
            device
                .create_texture(&wgpu::TextureDescriptor {
                    label: Some("dummy"),
                    size: wgpu::Extent3d { width: 1, height: 1, depth_or_array_layers: 1 },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format,
                    usage: wgpu::TextureUsages::TEXTURE_BINDING,
                    view_formats: &[],
                })
                .create_view(&Default::default())
        };
        Self {
            device: device.clone(),
            module,
            bgl,
            layout,
            sampler,
            dummy_f: dummy(wgpu::TextureFormat::Rgba16Float),
            dummy_l: dummy(wgpu::TextureFormat::R32Float),
            cubes: None,
            cache: HashMap::new(),
        }
    }

    /// The two colour-cube strips (1024 x 32) blended by `Grade::cube_blend` before the final overlay; `None` leaves the lookup on the placeholder.
    pub fn set_cubes(&mut self, cubes: Option<(wgpu::TextureView, wgpu::TextureView)>) {
        self.cubes = cubes;
    }

    pub(crate) fn cubes(&self) -> Option<&(wgpu::TextureView, wgpu::TextureView)> {
        self.cubes.as_ref()
    }

    fn pipeline(&mut self, pass: &Pass, format: wgpu::TextureFormat) -> &wgpu::RenderPipeline {
        let (entry, v) = (pass.entry(), pass.variant());
        self.cache.entry((entry, format, v)).or_insert_with(|| {
            let flag = |b: bool| if b { 1.0 } else { 0.0 };
            let consts = [("FILMIC", flag(v.filmic)), ("BLOOM", flag(v.bloom)), ("GAMMA", flag(v.gamma)), ("UNPACK", flag(v.unpack))];
            self.device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(entry),
                layout: Some(&self.layout),
                vertex: wgpu::VertexState {
                    module: &self.module,
                    entry_point: Some("vs"),
                    compilation_options: Default::default(),
                    buffers: &[],
                },
                fragment: Some(wgpu::FragmentState {
                    module: &self.module,
                    entry_point: Some(entry),
                    compilation_options: wgpu::PipelineCompilationOptions { constants: &consts, ..Default::default() },
                    targets: &[Some(format.into())],
                }),
                primitive: Default::default(),
                depth_stencil: None,
                multisample: Default::default(),
                multiview_mask: None,
                cache: None,
            })
        })
    }

    /// Records one fullscreen draw covering `target`.
    pub fn draw(&mut self, enc: &mut wgpu::CommandEncoder, pass: Pass, uniforms: &Uniforms, inp: &Inputs, target: &wgpu::TextureView, format: wgpu::TextureFormat) {
        let ubo = self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some(pass.entry()),
            contents: &uniforms.bytes(),
            usage: wgpu::BufferUsages::UNIFORM,
        });
        let bind = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some(pass.entry()),
            layout: &self.bgl,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: ubo.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&self.sampler) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(inp.a.unwrap_or(&self.dummy_f)) },
                wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(inp.b.unwrap_or(&self.dummy_f)) },
                wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::TextureView(inp.lum_a.unwrap_or(&self.dummy_l)) },
                wgpu::BindGroupEntry { binding: 5, resource: wgpu::BindingResource::TextureView(inp.lum_b.unwrap_or(&self.dummy_l)) },
            ],
        });
        self.pipeline(&pass, format);
        let pipeline = &self.cache[&(pass.entry(), format, pass.variant())];
        let mut rp = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some(pass.entry()),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: target,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store },
            })],
            ..Default::default()
        });
        rp.set_pipeline(pipeline);
        rp.set_bind_group(0, &bind, &[]);
        rp.draw(0..3, 0..1);
    }
}

/// The output must not be an sRGB format: the conversion is written in the shader (decision C3).
pub fn check_output_format(format: wgpu::TextureFormat) -> Result<(), RenderError> {
    if format.is_srgb() { Err(RenderError(format!("{format:?} is sRGB: the tone mapper already applies the sRGB encoding"))) } else { Ok(()) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registers_follow_the_original_layout() {
        let t = Tone { exposure: Exposure { a: 1.0, b: 2.0 }, curve: Curve::Filmic { g: 3.0, w: 4.0, k: 5.0 }, bloom_curve: Some(6.0), gamma: true };
        let u = t.pack().0;
        assert_eq!((u[0], u[1][0], u[2][0]), ([1.0, 2.0, 3.0, 4.0], 5.0, 6.0));
        let r = Tone { curve: Curve::Reinhard { white: 7.0 }, ..t }.pack().0;
        assert_eq!(r[0], [1.0, 2.0, 7.0, 0.0]);
        let l = LogLum { taps: [[1.0, 2.0], [3.0, 4.0], [5.0, 6.0], [7.0, 8.0]], lo: 9.0, hi: 10.0, rect: [11.0, 12.0, 13.0, 14.0] }.pack().0;
        assert_eq!((l[0], l[1], l[2][..2].to_vec(), l[3]), ([1.0, 2.0, 3.0, 4.0], [5.0, 6.0, 7.0, 8.0], vec![9.0, 10.0], [11.0, 12.0, 13.0, 14.0]));
        assert_eq!(&t.pack().bytes()[4..8], &2.0f32.to_le_bytes());
    }

    #[test]
    fn exposure_blend_and_log_bias() {
        let e = Exposure { a: 2.0, b: 0.0 };
        let t = Tone { exposure: e, curve: Curve::Reinhard { white: 1e9 }, bloom_curve: None, gamma: false };
        let c = reference::tonemap(&t, [0.5; 3], 7.0, [0.0; 3]);
        assert!((c[0] - 0.5 / 1.5).abs() < 1e-5, "b = 0 disables the automatic exposure");
        assert!((reference::log_luminance([1.0; 3], 0.0, 9.0) - (1.0001f32.ln() + LOG_BIAS)).abs() < 1e-6);
        let adapted = reference::exp_luminance(LOG_BIAS, 1.0, &ExpLum { rate: 0.0, mix: 1.0, mul: 1.0, add: 0.0 });
        assert!((adapted - 1.0).abs() < 1e-6, "rate 0 keeps the previous value");
    }

    #[test]
    fn gaussian_sums_to_one_and_sigma_zero_is_a_box() {
        for sigma in [0.0, 0.5, 3.58] {
            let u = gaussian([0.1, 0.1], [1.0, 0.0], sigma).0;
            assert!((u[..13].iter().map(|t| t[2]).sum::<f32>() - 1.0).abs() < 1e-5);
            assert!((u[12][0] - 0.6).abs() < 1e-6);
        }
        assert!(gaussian([1.0; 2], [1.0, 0.0], 0.0).0[..13].iter().all(|t| (t[2] - 1.0 / 13.0).abs() < 1e-6));
    }
}
