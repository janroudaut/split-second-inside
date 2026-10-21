#![forbid(unsafe_code)]
pub use wgpu;

pub mod frame;
pub mod graph;
pub mod overlay;
pub mod post;
pub mod targets;

#[derive(Debug)]
pub struct RenderError(pub String);

impl std::fmt::Display for RenderError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

pub struct Renderer {
    pub adapter_info: wgpu::AdapterInfo,
    surface: wgpu::Surface<'static>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    config: wgpu::SurfaceConfiguration,
    pipeline: wgpu::RenderPipeline,
    max_dim: u32,
    depth: wgpu::TextureView,
}

const DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;

fn depth_view(device: &wgpu::Device, w: u32, h: u32) -> wgpu::TextureView {
    device
        .create_texture(&wgpu::TextureDescriptor {
            label: Some("depth"),
            size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: DEPTH_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        })
        .create_view(&Default::default())
}

impl Renderer {
    pub async fn new(instance: &wgpu::Instance, surface: wgpu::Surface<'static>, width: u32, height: u32) -> Result<Self, RenderError> {
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions { compatible_surface: Some(&surface), ..Default::default() })
            .await
            .map_err(|e| RenderError(format!("no GPU adapter: {e}")))?;
        Self::from_adapter(&adapter, surface, width, height, None).await
    }

    /// `present_mode` `None` keeps the surface default.
    pub async fn from_adapter(adapter: &wgpu::Adapter, surface: wgpu::Surface<'static>, width: u32, height: u32, present_mode: Option<wgpu::PresentMode>) -> Result<Self, RenderError> {
        Self::from_adapter_with(adapter, surface, width, height, present_mode, false).await
    }

    /// `full`: the adapter's own limits and its BC texture compression instead of the WebGL2-class limits (the scene renderer needs them).
    pub async fn from_adapter_with(adapter: &wgpu::Adapter, surface: wgpu::Surface<'static>, width: u32, height: u32, present_mode: Option<wgpu::PresentMode>, full: bool) -> Result<Self, RenderError> {
        Self::from_adapter_without(adapter, surface, width, height, present_mode, full, wgpu::Features::empty()).await
    }

    /// As `from_adapter_with`, leaving out the `skip` features (forces the CPU texture fallback by skipping `TEXTURE_COMPRESSION_BC`).
    pub async fn from_adapter_without(adapter: &wgpu::Adapter, surface: wgpu::Surface<'static>, width: u32, height: u32, present_mode: Option<wgpu::PresentMode>, full: bool, skip: wgpu::Features) -> Result<Self, RenderError> {
        let (required_limits, required_features) = if full {
            (adapter.limits(), adapter.features() & (wgpu::Features::TEXTURE_COMPRESSION_BC | wgpu::Features::FLOAT32_FILTERABLE) & !skip)
        } else {
            (wgpu::Limits::downlevel_webgl2_defaults().using_resolution(adapter.limits()), wgpu::Features::empty())
        };
        let (device, queue) = adapter
            .request_device(&wgpu::DeviceDescriptor { required_limits, required_features, ..Default::default() })
            .await
            .map_err(|e| RenderError(format!("GPU device refused: {e}")))?;
        let max_dim = device.limits().max_texture_dimension_2d;
        let mut config = surface.get_default_config(adapter, width.clamp(1, max_dim), height.clamp(1, max_dim)).ok_or_else(|| RenderError("surface incompatible with the adapter".into()))?;
        config.format = config.format.remove_srgb_suffix();
        // The post chain leaves alpha at 0: with a premultiplied canvas (Chrome's default) the page background shows through.
        if surface.get_capabilities(adapter).alpha_modes.contains(&wgpu::CompositeAlphaMode::Opaque) {
            config.alpha_mode = wgpu::CompositeAlphaMode::Opaque;
        }
        if let Some(m) = present_mode {
            config.present_mode = m;
        }
        surface.configure(&device, &config);

        let module = device.create_shader_module(wgpu::include_wgsl!("triangle.wgsl"));
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("triangle"),
            layout: None,
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("fs"),
                compilation_options: Default::default(),
                targets: &[Some(config.format.into())],
            }),
            primitive: Default::default(),
            depth_stencil: Some(wgpu::DepthStencilState {
                format: DEPTH_FORMAT,
                depth_write_enabled: Some(false),
                depth_compare: Some(wgpu::CompareFunction::Always),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });
        let depth = depth_view(&device, config.width, config.height);
        Ok(Self { adapter_info: adapter.get_info(), surface, device, queue, config, pipeline, max_dim, depth })
    }

    pub fn resize(&mut self, width: u32, height: u32) {
        if width == 0 || height == 0 {
            return;
        }
        self.config.width = width.min(self.max_dim);
        self.config.height = height.min(self.max_dim);
        self.surface.configure(&self.device, &self.config);
        self.depth = depth_view(&self.device, self.config.width, self.config.height);
    }

    pub fn device(&self) -> &wgpu::Device {
        &self.device
    }

    pub fn queue(&self) -> &wgpu::Queue {
        &self.queue
    }

    pub fn format(&self) -> wgpu::TextureFormat {
        self.config.format
    }

    /// Acquires the next frame, lets `draw` render into its view (it submits its own work), then presents.
    pub fn render_with(&mut self, draw: impl FnOnce(&wgpu::Device, &wgpu::Queue, &wgpu::TextureView)) {
        use wgpu::CurrentSurfaceTexture as T;
        let frame = match self.surface.get_current_texture() {
            T::Success(f) | T::Suboptimal(f) => f,
            T::Outdated | T::Lost => return self.surface.configure(&self.device, &self.config),
            _ => return,
        };
        draw(&self.device, &self.queue, &frame.texture.create_view(&Default::default()));
        self.queue.present(frame);
    }

    pub fn size(&self) -> (u32, u32) {
        (self.config.width, self.config.height)
    }

    pub fn render(&mut self) {
        use wgpu::CurrentSurfaceTexture as T;
        let frame = match self.surface.get_current_texture() {
            T::Success(f) | T::Suboptimal(f) => f,
            T::Outdated | T::Lost => return self.surface.configure(&self.device, &self.config),
            _ => return,
        };
        let view = frame.texture.create_view(&Default::default());
        let mut enc = self.device.create_command_encoder(&Default::default());
        {
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color { r: 0.02, g: 0.03, b: 0.08, a: 1.0 }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &self.depth,
                    depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Discard }),
                    stencil_ops: None,
                }),
                ..Default::default()
            });
            pass.set_pipeline(&self.pipeline);
            pass.draw(0..3, 0..1);
        }
        self.queue.submit([enc.finish()]);
        self.queue.present(frame);
    }
}
