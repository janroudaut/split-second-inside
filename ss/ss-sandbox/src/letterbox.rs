//! Black bars over the top and bottom of the frame (the start cinematic, docs/27 section 9): two scissored fullscreen triangles.

const SHADER: &str = "@vertex fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {\
    let p = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u)); return vec4<f32>(p * 2.0 - 1.0, 0.0, 1.0); }\
    @fragment fn fs() -> @location(0) vec4<f32> { return vec4<f32>(0.0, 0.0, 0.0, 1.0); }";

pub struct Letterbox {
    pipeline: wgpu::RenderPipeline,
}

impl Letterbox {
    pub fn new(device: &wgpu::Device, format: wgpu::TextureFormat) -> Letterbox {
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("letterbox"), source: wgpu::ShaderSource::Wgsl(SHADER.into()) });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("letterbox"),
            layout: None,
            vertex: wgpu::VertexState { module: &module, entry_point: Some("vs"), compilation_options: Default::default(), buffers: &[] },
            fragment: Some(wgpu::FragmentState { module: &module, entry_point: Some("fs"), compilation_options: Default::default(), targets: &[Some(format.into())] }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });
        Letterbox { pipeline }
    }

    /// Covers `fraction` of the height at the top and again at the bottom of `view`.
    pub fn draw(&self, encoder: &mut wgpu::CommandEncoder, view: &wgpu::TextureView, size: (u32, u32), fraction: f32) {
        let bar = (size.1 as f32 * fraction).round() as u32;
        if bar == 0 {
            return;
        }
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("letterbox"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment { view, depth_slice: None, resolve_target: None, ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store } })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_pipeline(&self.pipeline);
        for y in [0, size.1 - bar] {
            pass.set_scissor_rect(0, y, size.0, bar);
            pass.draw(0..3, 0..1);
        }
    }
}
