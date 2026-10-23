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

/// Share of non-black pixels on sampled rows of the presented frame, in permille; -1 until a probe lands.
#[derive(Default)]
pub struct Probe {
    permille: std::sync::atomic::AtomicI32,
    busy: std::sync::atomic::AtomicBool,
}

const PROBE_ROWS: u32 = 9;
const PROBE_EVERY: u64 = 90;

impl Probe {
    pub fn permille(&self) -> i32 {
        self.permille.load(std::sync::atomic::Ordering::Relaxed)
    }
}

pub struct Renderer {
    probe: Option<std::sync::Arc<Probe>>,
    frames: u64,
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
        // wgpu does not list COPY_SRC for canvas surfaces, which the browser accepts.
        if cfg!(target_arch = "wasm32") || surface.get_capabilities(adapter).usages.contains(wgpu::TextureUsages::COPY_SRC) {
            config.usage |= wgpu::TextureUsages::COPY_SRC;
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
        Ok(Self { probe: None, frames: 0, adapter_info: adapter.get_info(), surface, device, queue, config, pipeline, max_dim, depth })
    }

    /// The same surface over a new device; the old one is destroyed. A browser frees the resources wgpu drops only when its garbage collector runs, which is
    /// not soon enough between two levels (the second level then loads over the first one's memory and the canvas stays black).
    pub async fn recycled(self, adapter: &wgpu::Adapter, skip: wgpu::Features) -> Result<Self, RenderError> {
        let (w, h) = self.size();
        self.device.destroy();
        Self::from_adapter_without(adapter, self.surface, w, h, Some(self.config.present_mode), true, skip).await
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
        self.frames += 1;
        if let Some(p) = self.probe.clone().filter(|_| self.frames % PROBE_EVERY == 1) {
            self.sample(&frame.texture, p);
        }
        self.queue.present(frame);
    }

    /// Turns on the pixel probe; `None` when the surface cannot be copied from. Read it with [`Probe::permille`].
    pub fn enable_probe(&mut self) -> Option<std::sync::Arc<Probe>> {
        if !self.config.usage.contains(wgpu::TextureUsages::COPY_SRC) {
            return None;
        }
        let p = std::sync::Arc::new(Probe { permille: (-1).into(), busy: false.into() });
        self.probe = Some(p.clone());
        Some(p)
    }

    /// Copies a few full rows of the frame to a buffer and counts the pixels whose colour is not black.
    fn sample(&self, tex: &wgpu::Texture, p: std::sync::Arc<Probe>) {
        use std::sync::atomic::Ordering::Relaxed;
        let (w, h) = (self.config.width, self.config.height);
        let bgra = match self.config.format {
            wgpu::TextureFormat::Bgra8Unorm => true,
            wgpu::TextureFormat::Rgba8Unorm => false,
            _ => return,
        };
        if p.busy.swap(true, Relaxed) {
            return;
        }
        let pitch = (w * 4).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        let buf = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("probe"),
            size: u64::from(pitch * PROBE_ROWS),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut enc = self.device.create_command_encoder(&Default::default());
        for i in 0..PROBE_ROWS {
            let y = (h - 1) * (i + 1) / (PROBE_ROWS + 1);
            enc.copy_texture_to_buffer(
                wgpu::TexelCopyTextureInfo { texture: tex, mip_level: 0, origin: wgpu::Origin3d { x: 0, y, z: 0 }, aspect: wgpu::TextureAspect::All },
                wgpu::TexelCopyBufferInfo { buffer: &buf, layout: wgpu::TexelCopyBufferLayout { offset: u64::from(i * pitch), bytes_per_row: Some(pitch), rows_per_image: None } },
                wgpu::Extent3d { width: w, height: 1, depth_or_array_layers: 1 },
            );
        }
        self.queue.submit([enc.finish()]);
        let b = buf.clone();
        buf.map_async(wgpu::MapMode::Read, .., move |r| {
            if let (Ok(()), Ok(data)) = (r, b.get_mapped_range(..)) {
                let (mut lit, mut total) = (0u32, 0u32);
                for row in data.chunks(pitch as usize) {
                    for px in row[..(w * 4) as usize].chunks_exact(4) {
                        let (a, c) = if bgra { (px[2], px[0]) } else { (px[0], px[2]) };
                        total += 1;
                        lit += u32::from(a > 8 || px[1] > 8 || c > 8);
                    }
                }
                drop(data);
                b.unmap();
                p.permille.store((lit * 1000 / total.max(1)) as i32, Relaxed);
            }
            p.busy.store(false, Relaxed);
        });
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
