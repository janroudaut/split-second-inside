//! The deferred lighting stage `0x88c180` (docs/40): one full-screen quad with the `ss_global_light_pass` combination of the sun, reading the
//! G-buffer, writing the half-float `color` target and the depth.
//!
//! The shaders are the exe's own (`resident/global_shader_combos/global_light_shader_combos.fxc`, block `CRC("GlobalLight OutputDepth gl_sun_light
//! gl_sky")`); this module feeds them. Register meanings are read from the shader code, the values from the light rig (docs/40 section 4).
use crate::pipeline::{BuildError, Compiled, ShaderCache};
use crate::scene::{Camera, Targets};
use wgpu::util::DeviceExt;

/// Values the pass reads (all in the world frame of the level).
#[derive(Debug, Clone, Copy)]
pub struct LightRig {
    /// Direction the sun light travels (from the sun to the scene), unit.
    pub travel: [f32; 3],
    /// Same for the specular term (`sslighting_light_dir_spec`).
    pub travel_spec: [f32; 3],
    /// `sslighting_specular`.
    pub specular: [f32; 3],
    /// The six `Lighting/sun/diffuse` colours: the ramp the shader indexes by `(1 - N.L) / 2`.
    pub diffuse: [[f32; 3]; 6],
    /// `sslighting_constants1.w`: scale of unlit pixels (the sky).
    pub unlit_scale: f32,
    /// `sslighting_constants1.z` (`Lighting/Emissive/Emissive Scale`): the factor of the emissive term of the material shaders.
    pub emissive_scale: f32,
    /// `sslighting_reflectionConstants.x` (`Lighting/Unlit/Sigmoid offset`): the `k` of the `x / (x + k)` packing of RT2, shared with the material shaders.
    pub packing: f32,
    /// `lightscattering_extinction_per_metre`, `_ls_constants`, `_inscattering_color_to`, `_from` (registers c27..c30) of the
    /// scattering combinations, built by the exe's `0x8944a0` from `Lighting/ATV_LS`.
    pub scatter: [[f32; 4]; 4],
}

pub struct LightPass {
    ps: std::rc::Rc<Compiled>,
    pipeline: wgpu::RenderPipeline,
    depth_copy: wgpu::RenderPipeline,
    quad: wgpu::Buffer,
    ramp_texture: wgpu::Texture,
    ramp: wgpu::TextureView,
    nearest: wgpu::Sampler,
    linear: wgpu::Sampler,
    vs_bank: wgpu::Buffer,
    ps_bank: wgpu::Buffer,
    noise: wgpu::TextureView,
    repeat: wgpu::Sampler,
}

/// What the shadow combination reads besides the G-buffer: the `R32Float` shadow atlas and the pixel-constant registers of `ShadowMap_*`.
pub struct ShadowFrame<'a> {
    pub map: &'a wgpu::Texture,
    pub constants: &'a [(usize, [f32; 4])],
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

fn bank(device: &wgpu::Device, n: usize) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor { label: Some("light bank"), size: (n * 16) as u64, usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false })
}

fn f16_row(c: [f32; 3], alpha: f32) -> [u8; 8] {
    let h = |x: f32| half(x).to_le_bytes();
    let (a, b, d, e) = (h(c[0]), h(c[1]), h(c[2]), h(alpha));
    [a[0], a[1], b[0], b[1], d[0], d[1], e[0], e[1]]
}

fn half(f: f32) -> u16 {
    let b = f.to_bits();
    let sign = ((b >> 16) & 0x8000) as u16;
    let e = ((b >> 23) & 0xff) as i32 - 112;
    if e >= 31 {
        return sign | 0x7bff;
    }
    if e <= 0 {
        return sign;
    }
    sign | ((e as u16) << 10) | ((b >> 13) & 0x3ff) as u16
}

impl LightPass {
    /// `vs` and `ps` are the SM3 bytecodes of the combination.
    pub async fn new(device: &wgpu::Device, queue: &wgpu::Queue, cache: &mut ShaderCache, vs: &[u8], ps: &[u8]) -> Result<LightPass, BuildError> {
        let vs = cache.vertex(device, vs).await?;
        let ps = cache.pixel(device, ps, None).await?;
        let attrs = [wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x2, offset: 0, shader_location: 0 }];
        let buffers = [Some(wgpu::VertexBufferLayout { array_stride: 8, step_mode: wgpu::VertexStepMode::Vertex, attributes: &attrs })];
        let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("global light"),
            layout: None,
            vertex: wgpu::VertexState { module: &vs.module, entry_point: Some("vs_main"), compilation_options: Default::default(), buffers: &buffers },
            fragment: Some(wgpu::FragmentState {
                module: &ps.module,
                entry_point: Some("fs_main"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState { format: crate::graph::HDR_FORMAT, blend: None, write_mask: wgpu::ColorWrites::ALL })],
            }),
            primitive: wgpu::PrimitiveState { topology: wgpu::PrimitiveTopology::TriangleStrip, ..Default::default() },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: crate::graph::DEPTH_FORMAT,
                depth_write_enabled: Some(true),
                depth_compare: Some(wgpu::CompareFunction::Always),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });
        if let Some(e) = scope.pop().await {
            return Err(BuildError::Gpu(e.to_string()));
        }
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("depth copy"), source: wgpu::ShaderSource::Wgsl(COPY.into()) });
        let depth_copy = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("depth copy"),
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
        let quad: Vec<u8> = [0f32, 0., 1., 0., 0., 1., 1., 1.].iter().flat_map(|x| x.to_le_bytes()).collect();
        let quad = device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some("quad"), contents: &quad, usage: wgpu::BufferUsages::VERTEX });
        let sampler = |f| device.create_sampler(&wgpu::SamplerDescriptor { mag_filter: f, min_filter: f, ..Default::default() });
        let ramp_texture = device
            .create_texture_with_data(
                queue,
                &wgpu::TextureDescriptor {
                    label: Some("NDotLTex"),
                    size: wgpu::Extent3d { width: RAMP, height: 1, depth_or_array_layers: 1 },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format: wgpu::TextureFormat::Rgba16Float,
                    usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                    view_formats: &[],
                },
                wgpu::util::TextureDataOrder::LayerMajor,
                &vec![0; RAMP as usize * 8],
            );
        let ramp = ramp_texture.create_view(&Default::default());
        let noise = device
            .create_texture_with_data(
                queue,
                &wgpu::TextureDescriptor {
                    label: Some("ShadowMap_texRotate"),
                    size: wgpu::Extent3d { width: crate::shadow::NOISE, height: crate::shadow::NOISE, depth_or_array_layers: 1 },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format: wgpu::TextureFormat::Rgba8Unorm,
                    usage: wgpu::TextureUsages::TEXTURE_BINDING,
                    view_formats: &[],
                },
                wgpu::util::TextureDataOrder::LayerMajor,
                &crate::shadow::noise(),
            )
            .create_view(&Default::default());
        let repeat = device.create_sampler(&wgpu::SamplerDescriptor { address_mode_u: wgpu::AddressMode::Repeat, address_mode_v: wgpu::AddressMode::Repeat, ..Default::default() });
        Ok(LightPass { ps, pipeline, depth_copy, quad, ramp_texture, ramp, nearest: sampler(wgpu::FilterMode::Nearest), linear: sampler(wgpu::FilterMode::Linear), vs_bank: bank(device, 256), ps_bank: bank(device, 224), noise, repeat })
    }

    /// Records the stage: depth copy, then the lighting quad into `color` and the depth.
    pub fn encode(&self, device: &wgpu::Device, queue: &wgpu::Queue, enc: &mut wgpu::CommandEncoder, t: &Targets, cam: &Camera, rig: &LightRig, shadow: Option<&ShadowFrame>) {
        self.write_constants(queue, cam, rig, shadow);
        let map = shadow.map(|s| s.map.create_view(&Default::default()));
        let depth_view = t.depth.create_view(&wgpu::TextureViewDescriptor { aspect: wgpu::TextureAspect::DepthOnly, ..Default::default() });
        let lin = t.depth_linear.create_view(&Default::default());
        {
            let mut rp = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("depth copy"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: &lin, depth_slice: None, resolve_target: None, ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::WHITE), store: wgpu::StoreOp::Store } })],
                ..Default::default()
            });
            rp.set_pipeline(&self.depth_copy);
            let bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: None,
                layout: &self.depth_copy.get_bind_group_layout(0),
                entries: &[wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&depth_view) }],
            });
            rp.set_bind_group(0, &bg, &[]);
            rp.draw(0..3, 0..1);
        }
        let views: Vec<wgpu::TextureView> = t.gbuffer.iter().map(|x| x.create_view(&Default::default())).collect();
        let hdr = t.hdr.create_view(&Default::default());
        let depth = t.depth.create_view(&Default::default());
        let mut tex = Vec::new();
        for s in &self.ps.translated.info.samplers {
            let (view, smp) = match s.unit {
                0 => (&views[0], &self.nearest),
                1 => (&views[1], &self.nearest),
                2 => (&views[2], &self.nearest),
                3 => (&lin, &self.nearest),
                5 => (&self.noise, &self.repeat),
                6 => (map.as_ref().unwrap_or(&lin), &self.nearest),
                _ => (&self.ramp, &self.linear),
            };
            tex.push(wgpu::BindGroupEntry { binding: s.texture_binding, resource: wgpu::BindingResource::TextureView(view) });
            tex.push(wgpu::BindGroupEntry { binding: s.sampler_binding, resource: wgpu::BindingResource::Sampler(smp) });
        }
        let group = |i: u32, e: &[wgpu::BindGroupEntry<'_>]| device.create_bind_group(&wgpu::BindGroupDescriptor { label: None, layout: &self.pipeline.get_bind_group_layout(i), entries: e });
        let g0 = group(0, &[wgpu::BindGroupEntry { binding: 0, resource: self.vs_bank.as_entire_binding() }]);
        let g1 = group(1, &tex);
        let g2 = group(2, &[wgpu::BindGroupEntry { binding: 0, resource: self.ps_bank.as_entire_binding() }]);
        let mut rp = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("lighting"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: &hdr, depth_slice: None, resolve_target: None, ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), store: wgpu::StoreOp::Store } })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &depth,
                depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store }),
                stencil_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store }),
            }),
            ..Default::default()
        });
        rp.set_pipeline(&self.pipeline);
        rp.set_bind_group(0, &g0, &[]);
        rp.set_bind_group(1, &g1, &[]);
        rp.set_bind_group(2, &g2, &[]);
        rp.set_vertex_buffer(0, self.quad.slice(..));
        rp.draw(0..4, 0..1);
    }

    fn write_constants(&self, queue: &wgpu::Queue, cam: &Camera, rig: &LightRig, shadow: Option<&ShadowFrame>) {
        let (v, p) = (&cam.view, &cam.proj);
        let (right, up, fwd) = ([v[0], v[4], v[8]], [v[1], v[5], v[9]], [v[2], v[6], v[10]]);
        let (tx, ty) = (1.0 / p[0], 1.0 / p[5]);
        let corner = |sx: f32, sy: f32| -> [f32; 4] { std::array::from_fn(|k| if k < 3 { fwd[k] + sx * tx * right[k] + sy * ty * up[k] } else { 0.0 }) };
        let mut vs = vec![[0f32; 4]; 256];
        vs[24] = [1.0, 1.0, 0.0, 0.0];
        vs[25] = corner(1.0, -1.0);
        vs[26] = corner(-1.0, -1.0);
        vs[27] = corner(1.0, 1.0);
        vs[28] = corner(-1.0, 1.0);
        let mut ps = vec![[0f32; 4]; 224];
        ps[21] = [rig.specular[0], rig.specular[1], rig.specular[2], 0.0];
        ps[22] = [rig.travel[0], rig.travel[1], rig.travel[2], 0.0];
        ps[23] = [rig.travel_spec[0], rig.travel_spec[1], rig.travel_spec[2], 0.0];
        ps[24] = [1.0 / p[14], -p[10] / p[14], 0.0, rig.unlit_scale];
        ps[26] = [rig.packing, 0.0, 0.0, 0.0];
        ps[27..31].copy_from_slice(&rig.scatter);
        for (r, v) in shadow.map_or(&[][..], |s| s.constants) {
            ps[*r] = *v;
        }
        let bytes = |b: &[[f32; 4]]| b.iter().flatten().flat_map(|x| x.to_le_bytes()).collect::<Vec<u8>>();
        queue.write_buffer(&self.vs_bank, 0, &bytes(&vs));
        queue.write_buffer(&self.ps_bank, 0, &bytes(&ps));
    }

    /// The `NDotLTex` ramp, for the forward shaders that sample it as `deferred_lighting_NDotLTex`.
    pub fn ramp_view(&self) -> wgpu::TextureView {
        self.ramp.clone()
    }

    /// Rebuilds the `NDotLTex` ramp from the rig: [`RAMP`] texels, the six colours spread evenly over `u` in `[0, 1]`, texel 0 the
    /// first colour (docs/40 section 4).
    pub fn set_ramp(&self, queue: &wgpu::Queue, rig: &LightRig) {
        let mut data = Vec::with_capacity(RAMP as usize * 8);
        for i in 0..RAMP {
            let x = (i as f32 + 0.5) / RAMP as f32 * 5.0;
            let k = (x.floor() as usize).min(4);
            let f = x - k as f32;
            let c: [f32; 3] = std::array::from_fn(|j| rig.diffuse[k][j] * (1.0 - f) + rig.diffuse[k + 1][j] * f);
            let luma = |c: [f32; 3]| c[0] * 0.3 + c[1] * 0.59 + c[2] * 0.11;
            data.extend(f16_row(c, (luma(c) / luma(rig.diffuse[5]).max(1e-6)).min(1.0)));
        }
        queue.write_texture(self.ramp_texture.as_image_copy(), &data, wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(RAMP * 8), rows_per_image: Some(1) }, wgpu::Extent3d { width: RAMP, height: 1, depth_or_array_layers: 1 });
    }
}

pub const RAMP: u32 = 256;

/// `sslighting_constants1` as the material shaders read it: only `z` and `w` are rig data (`x`, `y` are the depth terms of the lighting pass).
pub fn constants1(rig: &LightRig) -> [[f32; 4]; 1] {
    [[0.0, 0.0, rig.emissive_scale, rig.unlit_scale]]
}
