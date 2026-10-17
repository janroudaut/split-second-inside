#![forbid(unsafe_code)]
use std::{
    fs::File,
    io::{Read, Seek, SeekFrom},
    ops::Range,
    path::PathBuf,
    sync::Arc,
    time::{Duration, Instant},
};

use ss_display::{AdapterDesc, Api, Caps, Kind, Pacer, Pacing, Pref, PresentMode, RateSetting};
use ss_engine::{Storage, StorageError};
use ss_render::{Renderer, wgpu};
use winit::{
    application::ApplicationHandler,
    event::WindowEvent,
    event_loop::{ActiveEventLoop, EventLoop},
    window::{Window, WindowId},
};

struct FileStorage(PathBuf);

impl Storage for FileStorage {
    async fn read_range(&self, name: &str, range: Range<u64>) -> Result<Vec<u8>, StorageError> {
        let err = |e: std::io::Error| StorageError(format!("{name}: {e}"));
        let mut f = File::open(self.0.join(name)).map_err(err)?;
        f.seek(SeekFrom::Start(range.start)).map_err(err)?;
        let mut buf = vec![0; (range.end - range.start) as usize];
        f.read_exact(&mut buf).map_err(err)?;
        Ok(buf)
    }
}

struct App {
    window: Option<Arc<Window>>,
    renderer: Option<Renderer>,
    frames: u32,
    max_frames: Option<u32>,
    setting: RateSetting,
    pref: Pref,
    pacer: Option<(Pacer, f64)>,
    t0: Instant,
}

fn desc(a: &wgpu::Adapter, surface: &wgpu::Surface<'_>) -> AdapterDesc {
    let i = a.get_info();
    AdapterDesc {
        name: i.name,
        vendor: i.vendor,
        kind: match i.device_type {
            wgpu::DeviceType::DiscreteGpu => Kind::Discrete,
            wgpu::DeviceType::IntegratedGpu => Kind::Integrated,
            wgpu::DeviceType::VirtualGpu => Kind::Virtual,
            wgpu::DeviceType::Cpu => Kind::Cpu,
            wgpu::DeviceType::Other => Kind::Other,
        },
        api: match i.backend {
            wgpu::Backend::Vulkan => Api::Vulkan,
            wgpu::Backend::Dx12 => Api::Dx12,
            wgpu::Backend::Metal => Api::Metal,
            wgpu::Backend::Gl => Api::Gl,
            wgpu::Backend::BrowserWebGpu => Api::WebGpu,
            wgpu::Backend::Noop => Api::Other,
        },
        driver: format!("{} {}", i.driver, i.driver_info).trim().to_string(),
        surface_ok: a.is_surface_supported(surface),
    }
}

fn from_wgpu(m: wgpu::PresentMode) -> Option<PresentMode> {
    Some(match m {
        wgpu::PresentMode::Fifo => PresentMode::Fifo,
        wgpu::PresentMode::FifoRelaxed => PresentMode::FifoRelaxed,
        wgpu::PresentMode::Mailbox => PresentMode::Mailbox,
        wgpu::PresentMode::Immediate => PresentMode::Immediate,
        _ => return None,
    })
}

fn to_wgpu(m: PresentMode) -> wgpu::PresentMode {
    match m {
        PresentMode::Fifo => wgpu::PresentMode::Fifo,
        PresentMode::FifoRelaxed => wgpu::PresentMode::FifoRelaxed,
        PresentMode::Mailbox => wgpu::PresentMode::Mailbox,
        PresentMode::Immediate => wgpu::PresentMode::Immediate,
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        let window = Arc::new(el.create_window(Window::default_attributes().with_title("Split/Second")).unwrap());
        let instance = wgpu::Instance::default();
        let surface = instance.create_surface(window.clone()).unwrap();
        let size = window.inner_size();
        let mut adapters = pollster::block_on(instance.enumerate_adapters(wgpu::Backends::PRIMARY));
        if adapters.is_empty() {
            adapters = pollster::block_on(instance.enumerate_adapters(wgpu::Backends::GL));
        }
        let descs: Vec<_> = adapters.iter().map(|a| desc(a, &surface)).collect();
        for l in ss_display::listing(&descs) {
            println!("{l}");
        }
        let choice = ss_display::select(&descs, &self.pref).unwrap_or_else(|e| {
            eprintln!("no usable GPU adapter: {e:?}");
            std::process::exit(1)
        });
        println!("{}", choice.log);
        let adapter = &adapters[choice.index];
        let caps = Caps {
            monitor_mhz: window.current_monitor().and_then(|m| m.refresh_rate_millihertz()),
            variable_refresh: false,
            modes: surface.get_capabilities(adapter).present_modes.into_iter().filter_map(from_wgpu).collect(),
        };
        let plan = ss_display::plan(self.setting, &caps);
        println!("monitor {:?} mHz, offered rates {:?}", caps.monitor_mhz, ss_display::offered_rates(&caps));
        println!("{}", plan.describe());
        if let Pacing::Timer { period_s, spin_s } = plan.pacing {
            self.pacer = Some((Pacer::new(period_s), spin_s));
        }
        let renderer = pollster::block_on(Renderer::from_adapter(adapter, surface, size.width, size.height, Some(to_wgpu(plan.present)))).expect("renderer");
        println!("GPU initialisé : {:?}, surface {}x{}", renderer.adapter_info, size.width, size.height);
        self.renderer = Some(renderer);
        window.request_redraw();
        self.window = Some(window);
    }

    fn window_event(&mut self, el: &ActiveEventLoop, _: WindowId, ev: WindowEvent) {
        match ev {
            WindowEvent::CloseRequested => el.exit(),
            WindowEvent::Resized(s) => {
                if let Some(r) = &mut self.renderer {
                    r.resize(s.width, s.height);
                }
            }
            WindowEvent::RedrawRequested => {
                if let Some(r) = &mut self.renderer {
                    r.render();
                }
                self.frames += 1;
                if self.max_frames.is_some_and(|m| self.frames >= m) {
                    println!("{} images rendues", self.frames);
                    el.exit();
                } else if let Some(w) = &self.window {
                    if let Some((pacer, spin)) = &mut self.pacer {
                        let deadline = pacer.next_deadline(self.t0.elapsed().as_secs_f64());
                        let sleep = deadline - *spin - self.t0.elapsed().as_secs_f64();
                        if sleep > 0.0 {
                            std::thread::sleep(Duration::from_secs_f64(sleep));
                        }
                        while self.t0.elapsed().as_secs_f64() < deadline {
                            std::hint::spin_loop();
                        }
                    }
                    w.request_redraw();
                }
            }
            _ => {}
        }
    }
}

/// `--display-rate <v>` and `--adapter <v>` (also `=` form); the first other argument is the archive.
fn parse_args() -> Result<(Option<PathBuf>, RateSetting, Pref), String> {
    let (mut ark, mut rate, mut adapter) = (None, None, None);
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        let (k, inline) = a.split_once('=').map_or((a.as_str(), None), |(k, v)| (k, Some(v.to_string())));
        let slot = match k {
            "--display-rate" => &mut rate,
            "--adapter" => &mut adapter,
            _ if a.starts_with("--") => return Err(format!("unknown option {a}")),
            _ => {
                ark.get_or_insert(PathBuf::from(a));
                continue;
            }
        };
        *slot = Some(inline.or_else(|| args.next()).ok_or(format!("{k} needs a value"))?);
    }
    let setting = rate.map_or(Ok(RateSetting::Original30), |r| RateSetting::parse(&r))?;
    Ok((ark, setting, Pref::from_sources(adapter.as_deref(), std::env::var("SS_ADAPTER").ok().as_deref())))
}

fn main() {
    let (ark, setting, pref) = parse_args().unwrap_or_else(|e| {
        eprintln!("{e}");
        std::process::exit(2)
    });
    if let Some(path) = ark {
        let storage = FileStorage(path.parent().map(PathBuf::from).unwrap_or_default());
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        match pollster::block_on(ss_engine::read_table(&storage, &name)) {
            Ok(t) => {
                println!("{name}: {} entrées", t.len());
                for e in &t {
                    println!("{:08x} flag={} offset={} stocké={} taille={}", e.hash, e.flag, e.offset, e.stored, e.size);
                }
            }
            Err(e) => eprintln!("{}", e.0),
        }
    }
    let max_frames = std::env::var("SS_FRAMES").ok().and_then(|v| v.parse().ok());
    let el = EventLoop::new().unwrap();
    el.run_app(&mut App { window: None, renderer: None, frames: 0, max_frames, setting, pref, pacer: None, t0: Instant::now() }).unwrap();
}
