//! Billboard pass for particles (docs/48 section 5): quads facing the camera, or stretched along the velocity, blended into `color` after the
//! forward phase, tested against the scene depth and faded against it (soft particles).
//!
//! The exe draws them with `standard.fxc` / `vehicleparticles.fxc` and the `StandardParticle_*` constants of `0x4a42d0`; this pass is a stand-in
//! with a procedural round sprite: the class's texture binding is not decoded.
use crate::graph::{DEPTH_FORMAT, HDR_FORMAT};
use crate::scene::{Camera, Targets};
use wgpu::util::DeviceExt;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Sprite {
    pub pos: [f32; 3],
    pub rot: f32,
    pub size: [f32; 2],
    /// Soft particle distance as a fraction of the size; 0 = hard.
    pub soft: f32,
    /// 0 viewplane aligned, 1 stretched along `vel`.
    pub kind: u32,
    /// Linear colour, already lit.
    pub color: [f32; 3],
    pub alpha: f32,
    pub vel: [f32; 3],
    pub additive: bool,
}

pub struct ParticlePass {
    alpha: wgpu::RenderPipeline,
    add: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    uniform: wgpu::Buffer,
    instances: wgpu::Buffer,
    capacity: usize,
}

const FLOATS: usize = 16;

impl ParticlePass {
    pub fn new(device: &wgpu::Device, capacity: usize) -> ParticlePass {
        let module = device.create_shader_module(wgpu::include_wgsl!("particles.wgsl"));
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("particles"),
            entries: &[
                wgpu::BindGroupLayoutEntry { binding: 0, visibility: wgpu::ShaderStages::VERTEX_FRAGMENT, ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None }, count: None },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: false }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false },
                    count: None,
                },
            ],
        });
        let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("particles"), bind_group_layouts: &[Some(&layout)], immediate_size: 0 });
        let attrs = wgpu::vertex_attr_array![0 => Float32x4, 1 => Float32x4, 2 => Float32x4, 3 => Float32x4];
        let pipe = |dst: wgpu::BlendFactor| {
            let blend = wgpu::BlendState { color: wgpu::BlendComponent { src_factor: wgpu::BlendFactor::One, dst_factor: dst, operation: wgpu::BlendOperation::Add }, alpha: wgpu::BlendComponent { src_factor: wgpu::BlendFactor::One, dst_factor: dst, operation: wgpu::BlendOperation::Add } };
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("particles"),
                layout: Some(&pl),
                vertex: wgpu::VertexState {
                    module: &module,
                    entry_point: Some("vs"),
                    compilation_options: Default::default(),
                    buffers: &[Some(wgpu::VertexBufferLayout { array_stride: (FLOATS * 4) as u64, step_mode: wgpu::VertexStepMode::Instance, attributes: &attrs })],
                },
                fragment: Some(wgpu::FragmentState { module: &module, entry_point: Some("fs"), compilation_options: Default::default(), targets: &[Some(wgpu::ColorTargetState { format: HDR_FORMAT, blend: Some(blend), write_mask: wgpu::ColorWrites::ALL })] }),
                primitive: Default::default(),
                depth_stencil: Some(wgpu::DepthStencilState { format: DEPTH_FORMAT, depth_write_enabled: Some(false), depth_compare: Some(wgpu::CompareFunction::LessEqual), stencil: Default::default(), bias: Default::default() }),
                multisample: Default::default(),
                multiview_mask: None,
                cache: None,
            })
        };
        let uniform = device.create_buffer(&wgpu::BufferDescriptor { label: Some("particle uniform"), size: 160, usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        let instances = device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some("particle instances"), contents: &vec![0u8; capacity * FLOATS * 4], usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST });
        ParticlePass { alpha: pipe(wgpu::BlendFactor::OneMinusSrcAlpha), add: pipe(wgpu::BlendFactor::One), layout, uniform, instances, capacity }
    }

    /// Draws `sprites` (far to near; the additive ones are drawn after the alpha ones) into `t.hdr`. Returns how many were drawn.
    pub fn draw(&self, device: &wgpu::Device, queue: &wgpu::Queue, enc: &mut wgpu::CommandEncoder, t: &Targets, cam: &Camera, sprites: &[Sprite]) -> usize {
        let mut ordered: Vec<&Sprite> = sprites.iter().filter(|s| !s.additive).collect();
        let n_alpha = ordered.len().min(self.capacity);
        ordered.extend(sprites.iter().filter(|s| s.additive));
        ordered.truncate(self.capacity);
        if ordered.is_empty() {
            return 0;
        }
        let mut data = Vec::with_capacity(ordered.len() * FLOATS);
        for s in &ordered {
            data.extend_from_slice(&[s.pos[0], s.pos[1], s.pos[2], s.rot, s.size[0], s.size[1], s.soft, s.kind as f32, s.color[0], s.color[1], s.color[2], s.alpha, s.vel[0], s.vel[1], s.vel[2], 0.0]);
        }
        queue.write_buffer(&self.instances, 0, &f32_bytes(&data));
        let v = &cam.view;
        let p = &cam.proj;
        let mut u = Vec::with_capacity(40);
        u.extend_from_slice(&cam.view_proj());
        u.extend_from_slice(&[v[0], v[4], v[8], 0.0, v[1], v[5], v[9], 0.0, v[2], v[6], v[10], 0.0]);
        u.extend_from_slice(&[1.0 / p[14], -p[10] / p[14], t.size.0 as f32, t.size.1 as f32]);
        queue.write_buffer(&self.uniform, 0, &f32_bytes(&u));
        let depth_lin = t.depth_linear.create_view(&Default::default());
        let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("particles"),
            layout: &self.layout,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: self.uniform.as_entire_binding() }, wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&depth_lin) }],
        });
        let hdr = t.hdr.create_view(&Default::default());
        let depth = t.depth.create_view(&Default::default());
        let mut rp = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("particles"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: &hdr, depth_slice: None, resolve_target: None, ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store } })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &depth,
                depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store }),
                stencil_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store }),
            }),
            ..Default::default()
        });
        rp.set_bind_group(0, &bind, &[]);
        rp.set_vertex_buffer(0, self.instances.slice(..));
        rp.set_pipeline(&self.alpha);
        rp.draw(0..6, 0..n_alpha as u32);
        rp.set_pipeline(&self.add);
        rp.draw(0..6, n_alpha as u32..ordered.len() as u32);
        ordered.len()
    }
}

fn f32_bytes(v: &[f32]) -> Vec<u8> {
    v.iter().flat_map(|f| f.to_le_bytes()).collect()
}
