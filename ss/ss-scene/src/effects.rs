//! Optional full-screen effects between the lit `color` target and the post chain (docs/48 section 6): the camera-only motion blur and the depth of field
//! of the exe, ported from their shader bytecode (`SimpleMotionBlur` block `0xd6081d7e`, `dof_24bit` block `0x08a0b486` of `global_shader_combos.fxc`).
//! What feeds their constants (camera velocity, focus distances) is a stand-in; both are off unless the caller asks.
use crate::graph::HDR_FORMAT;
use crate::scene::{Camera, Targets};
use wgpu::util::DeviceExt;

/// `SimpleMotionBlur_*` constants. Pixel units for the lateral velocity (`c69.xy`), `c69.z * c73.x * c69.w` is the zoom term.
#[derive(Clone, Copy, Debug)]
pub struct MotionBlur {
    pub camera_velocity: [f32; 4],
    pub depth_scale: f32,
    pub focus_uv: [f32; 2],
    pub lateral_scale: f32,
    /// `SimpleMotionBlur_zBufferScale` (`c100.xyz`).
    pub z_scale: [f32; 3],
}

/// `dof_24bit_focalConstants1/2`: sharp between `near` and `far` view distances, blurred ramps outside, scaled by `blend`.
#[derive(Clone, Copy, Debug)]
pub struct Dof {
    pub near: f32,
    pub far: f32,
    pub near_scale: f32,
    pub far_scale: f32,
    pub blend: f32,
}

impl Dof {
    /// From the data's `Focus Near/Mid 1/Mid 2/Far`, `Blur Amount` and `Blend Amount` (`PostProcess/DoF`): blurred below `mid1` (fully at `near`), sharp up to
    /// `mid2`, blurred beyond (fully `blur` at `far`). The mapping of the five distances to `c100.yz` and `c101.yz` is **[inf]** (the bytecode only shows two ramps).
    pub fn from_focus(near: f32, mid1: f32, mid2: f32, far: f32, blur: f32, blend: f32) -> Dof {
        Dof { near: mid1, far: mid2, near_scale: -blur / (mid1 - near).max(1e-3), far_scale: blur / (far - mid2).max(1e-3), blend }
    }
}

impl MotionBlur {
    /// Stand-in feed: the camera's motion between two frames. The lateral term is the screen displacement of a point 100 m ahead, the zoom term the
    /// distance travelled along the view axis over a reference depth of 30 m, both times `gain` (velocity multiplier x blur amount).
    pub fn from_cameras(prev: &Camera, cur: &Camera, size: (u32, u32), gain: f32) -> MotionBlur {
        let fwd = [cur.view[2], cur.view[6], cur.view[10]];
        let ahead = [cur.eye[0] + fwd[0] * 100.0, cur.eye[1] + fwd[1] * 100.0, cur.eye[2] + fwd[2] * 100.0];
        let uv = |c: &Camera| {
            let m = c.view_proj();
            let p = [ahead[0], ahead[1], ahead[2], 1.0];
            let o: Vec<f32> = (0..4).map(|k| p[0] * m[k] + p[1] * m[4 + k] + p[2] * m[8 + k] + p[3] * m[12 + k]).collect();
            [o[0] / o[3] * 0.5 + 0.5, 0.5 - o[1] / o[3] * 0.5]
        };
        let (a, b) = (uv(prev), uv(cur));
        let moved = [cur.eye[0] - prev.eye[0], cur.eye[1] - prev.eye[1], cur.eye[2] - prev.eye[2]];
        let forward_m = moved[0] * fwd[0] + moved[1] * fwd[1] + moved[2] * fwd[2];
        MotionBlur {
            camera_velocity: [(a[0] - b[0]) * size.0 as f32 * gain, -(a[1] - b[1]) * size.1 as f32 * gain, forward_m / 30.0 * gain, 1.0],
            depth_scale: 1.0,
            focus_uv: [0.5, 0.5],
            lateral_scale: 1.0,
            z_scale: [1.0, 0.0, 1.0],
        }
    }
}

pub struct Effects {
    blur: wgpu::RenderPipeline,
    dof: wgpu::RenderPipeline,
    mb: wgpu::RenderPipeline,
    copy: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    scratch: wgpu::Texture,
    half: [wgpu::Texture; 2],
    uniform: wgpu::Buffer,
    size: (u32, u32),
}

fn tex(device: &wgpu::Device, w: u32, h: u32, label: &str) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d { width: w.max(1), height: h.max(1), depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: HDR_FORMAT,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
    })
}

impl Effects {
    pub fn new(device: &wgpu::Device, size: (u32, u32)) -> Effects {
        let module = device.create_shader_module(wgpu::include_wgsl!("effects.wgsl"));
        let entry = |binding: u32, vis: wgpu::ShaderStages, ty: wgpu::BindingType| wgpu::BindGroupLayoutEntry { binding, visibility: vis, ty, count: None };
        let texture = |filterable: bool| wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("effects"),
            entries: &[
                entry(0, wgpu::ShaderStages::FRAGMENT, wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None }),
                entry(1, wgpu::ShaderStages::FRAGMENT, texture(true)),
                entry(2, wgpu::ShaderStages::FRAGMENT, texture(true)),
                entry(3, wgpu::ShaderStages::FRAGMENT, texture(false)),
                entry(4, wgpu::ShaderStages::FRAGMENT, wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering)),
            ],
        });
        let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("effects"), bind_group_layouts: &[Some(&layout)], immediate_size: 0 });
        let pipe = |fs: &str| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(fs),
                layout: Some(&pl),
                vertex: wgpu::VertexState { module: &module, entry_point: Some("vs"), compilation_options: Default::default(), buffers: &[] },
                fragment: Some(wgpu::FragmentState { module: &module, entry_point: Some(fs), compilation_options: Default::default(), targets: &[Some(HDR_FORMAT.into())] }),
                primitive: Default::default(),
                depth_stencil: None,
                multisample: Default::default(),
                multiview_mask: None,
                cache: None,
            })
        };
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor { mag_filter: wgpu::FilterMode::Linear, min_filter: wgpu::FilterMode::Linear, address_mode_u: wgpu::AddressMode::ClampToEdge, address_mode_v: wgpu::AddressMode::ClampToEdge, ..Default::default() });
        let uniform = device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some("effects"), contents: &[0u8; 64], usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST });
        Effects {
            blur: pipe("fs_blur"),
            dof: pipe("fs_dof"),
            mb: pipe("fs_mb"),
            copy: pipe("fs_copy"),
            layout,
            sampler,
            scratch: tex(device, size.0, size.1, "fx scratch"),
            half: [tex(device, size.0 / 2, size.1 / 2, "fx half a"), tex(device, size.0 / 2, size.1 / 2, "fx half b")],
            uniform,
            size,
        }
    }

    fn pass(&self, device: &wgpu::Device, queue: &wgpu::Queue, enc: &mut wgpu::CommandEncoder, pipeline: &wgpu::RenderPipeline, u: [[f32; 4]; 4], srcs: [&wgpu::Texture; 2], depth: &wgpu::Texture, dst: &wgpu::Texture) {
        let bytes: Vec<u8> = u.iter().flatten().flat_map(|f| f.to_le_bytes()).collect();
        // one uniform buffer per pass would be needed to batch passes in one submission; each pass writes through the queue before its own submit
        queue.write_buffer(&self.uniform, 0, &bytes);
        let views = [srcs[0].create_view(&Default::default()), srcs[1].create_view(&Default::default()), depth.create_view(&Default::default())];
        let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("effects"),
            layout: &self.layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: self.uniform.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&views[0]) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&views[1]) },
                wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(&views[2]) },
                wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::Sampler(&self.sampler) },
            ],
        });
        let dv = dst.create_view(&Default::default());
        let mut rp = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("effect"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: &dv, depth_slice: None, resolve_target: None, ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store } })],
            ..Default::default()
        });
        rp.set_pipeline(pipeline);
        rp.set_bind_group(0, &bind, &[]);
        rp.draw(0..3, 0..1);
    }

    /// Runs the enabled effects on `t.hdr` in place (the depth of field first, then the motion blur). The uniforms are written through the queue, so
    /// each pass is submitted on its own: `submit` receives the encoder after every pass.
    pub fn encode(&self, device: &wgpu::Device, queue: &wgpu::Queue, t: &Targets, cam: &Camera, mb: Option<&MotionBlur>, dof: Option<&Dof>) {
        assert_eq!(t.size, self.size, "effects built for another size");
        let run = |f: &dyn Fn(&mut wgpu::CommandEncoder)| {
            let mut enc = device.create_command_encoder(&Default::default());
            f(&mut enc);
            queue.submit([enc.finish()]);
        };
        let p = cam.proj;
        let (cx, cy) = (1.0 / p[14], -p[10] / p[14]);
        let (w, h) = (self.size.0 as f32, self.size.1 as f32);
        let zero = [[0.0; 4]; 4];
        if let Some(d) = dof {
            let (hw, hh) = ((self.size.0 / 2).max(1) as f32, (self.size.1 / 2).max(1) as f32);
            run(&|e| self.pass(device, queue, e, &self.copy, zero, [&t.hdr, &t.hdr], &t.depth_linear, &self.half[0]));
            for _ in 0..2 {
                run(&|e| self.pass(device, queue, e, &self.blur, [[1.5 / hw, 0.0, 0.0, 0.0], [0.0; 4], [0.0; 4], [0.0; 4]], [&self.half[0], &self.half[0]], &t.depth_linear, &self.half[1]));
                run(&|e| self.pass(device, queue, e, &self.blur, [[0.0, 1.5 / hh, 0.0, 0.0], [0.0; 4], [0.0; 4], [0.0; 4]], [&self.half[1], &self.half[1]], &t.depth_linear, &self.half[0]));
            }
            let u = [[d.blend, d.near_scale, d.far_scale, 0.0], [d.near, d.far, cx, cy], [0.0; 4], [0.0; 4]];
            run(&|e| self.pass(device, queue, e, &self.dof, u, [&t.hdr, &self.half[0]], &t.depth_linear, &self.scratch));
            run(&|e| self.pass(device, queue, e, &self.copy, zero, [&self.scratch, &self.scratch], &t.depth_linear, &t.hdr));
        }
        if let Some(m) = mb {
            let u = [m.camera_velocity, [m.depth_scale, m.focus_uv[0], m.focus_uv[1], m.lateral_scale], [m.z_scale[0], m.z_scale[1], m.z_scale[2], 0.0], [w, h, cx, cy]];
            run(&|e| self.pass(device, queue, e, &self.mb, u, [&t.hdr, &t.hdr], &t.depth_linear, &self.scratch));
            run(&|e| self.pass(device, queue, e, &self.copy, zero, [&self.scratch, &self.scratch], &t.depth_linear, &t.hdr));
        }
    }
}
