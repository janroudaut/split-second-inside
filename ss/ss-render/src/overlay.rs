//! 2D overlay pass: the HUD canvas (docs/43) drawn over a colour target as two fullscreen layers, a premultiplied
//! normal layer (SRC ONE, DEST INVSRCALPHA) and an additive layer (SRC ONE, DEST ONE: the exe's Add row, docs/35 section 9).

pub struct Overlay {
    device: wgpu::Device,
    bgl: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    over_pipe: wgpu::RenderPipeline,
    add_pipe: wgpu::RenderPipeline,
    layers: Option<[(wgpu::Texture, wgpu::BindGroup); 2]>,
}

impl Overlay {
    pub fn new(device: &wgpu::Device, format: wgpu::TextureFormat) -> Self {
        let module = device.create_shader_module(wgpu::include_wgsl!("overlay.wgsl"));
        let bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("overlay"),
            entries: &[
                wgpu::BindGroupLayoutEntry { binding: 0, visibility: wgpu::ShaderStages::FRAGMENT, ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering), count: None },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: true }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false },
                    count: None,
                },
            ],
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("overlay"), bind_group_layouts: &[Some(&bgl)], immediate_size: 0 });
        let pipe = |label, dst| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&layout),
                vertex: wgpu::VertexState { module: &module, entry_point: Some("vs"), compilation_options: Default::default(), buffers: &[] },
                fragment: Some(wgpu::FragmentState {
                    module: &module,
                    entry_point: Some("fs"),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format,
                        blend: Some(wgpu::BlendState {
                            color: wgpu::BlendComponent { src_factor: wgpu::BlendFactor::One, dst_factor: dst, operation: wgpu::BlendOperation::Add },
                            alpha: wgpu::BlendComponent { src_factor: wgpu::BlendFactor::Zero, dst_factor: wgpu::BlendFactor::One, operation: wgpu::BlendOperation::Add },
                        }),
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                primitive: Default::default(),
                depth_stencil: None,
                multisample: Default::default(),
                multiview_mask: None,
                cache: None,
            })
        };
        Overlay {
            device: device.clone(),
            bgl,
            sampler: device.create_sampler(&wgpu::SamplerDescriptor { mag_filter: wgpu::FilterMode::Linear, min_filter: wgpu::FilterMode::Linear, ..Default::default() }),
            over_pipe: pipe("overlay_over", wgpu::BlendFactor::OneMinusSrcAlpha),
            add_pipe: pipe("overlay_add", wgpu::BlendFactor::One),
            layers: None,
        }
    }

    /// Uploads the two layers, `w * h` RGBA8 each (normal premultiplied, additive); recreated when the size changes.
    pub fn upload(&mut self, queue: &wgpu::Queue, w: u32, h: u32, over: &[u8], add: &[u8]) {
        if self.layers.as_ref().is_none_or(|l| l[0].0.width() != w || l[0].0.height() != h) {
            let make = || {
                let t = self.device.create_texture(&wgpu::TextureDescriptor {
                    label: Some("overlay_layer"),
                    size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format: wgpu::TextureFormat::Rgba8Unorm,
                    usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                    view_formats: &[],
                });
                let g = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("overlay_layer"),
                    layout: &self.bgl,
                    entries: &[
                        wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::Sampler(&self.sampler) },
                        wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&t.create_view(&Default::default())) },
                    ],
                });
                (t, g)
            };
            self.layers = Some([make(), make()]);
        }
        for (l, data) in self.layers.as_ref().expect("layers").iter().zip([over, add]) {
            queue.write_texture(
                l.0.as_image_copy(),
                data,
                wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(w * 4), rows_per_image: Some(h) },
                wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
            );
        }
    }

    /// Draws the uploaded layers over `target` (no clear).
    pub fn draw(&self, enc: &mut wgpu::CommandEncoder, target: &wgpu::TextureView) {
        let Some(layers) = &self.layers else { return };
        let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("overlay"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: target, depth_slice: None, resolve_target: None, ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store } })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        for (pipe, l) in [&self.over_pipe, &self.add_pipe].into_iter().zip(layers) {
            pass.set_pipeline(pipe);
            pass.set_bind_group(0, &l.1, &[]);
            pass.draw(0..3, 0..1);
        }
    }
}
