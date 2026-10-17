//! Headless rendering of the scripted drive: N frames through the `DisplayLoop`, PNGs of the chosen frames.
use crate::archives::Archives;
use crate::png;
use crate::replay::Script;
use crate::session::Session;
use crate::sim::Options;
use crate::visual::{LoadStats, ViewMode, Visual};
use ss_game::{clock::TICK_RATE_MAX, DisplayHost, DisplayLoop, DisplayRate};

#[derive(Clone, Debug)]
pub struct Config {
    pub size: (u32, u32),
    pub frames: u32,
    /// Only every `every`-th frame (and the last) is rendered and kept as a PNG; the others only advance the simulation.
    pub every: u32,
    pub view: ViewMode,
    pub rate: DisplayRate,
    pub hz: f32,
}

impl Default for Config {
    fn default() -> Self {
        Config { size: (1280, 720), frames: 120, every: 60, view: 0, rate: DisplayRate::Hz60, hz: 60.0 }
    }
}

pub struct Shot {
    pub frame: u32,
    pub tick: u64,
    pub png: Vec<u8>,
    /// Fraction of pixels that are not black.
    pub lit: f32,
    /// Mean absolute RGB difference with the previous shot (0 for the first).
    pub change: f32,
}

pub struct Output {
    pub stats: LoadStats,
    pub shots: Vec<Shot>,
}

struct Host<'a> {
    device: &'a wgpu::Device,
    queue: &'a wgpu::Queue,
    session: Session,
    visual: Visual,
    target: wgpu::Texture,
    script: &'a Script,
    cfg: &'a Config,
    frame: u32,
    prev: Option<Vec<u8>>,
    shots: Vec<Shot>,
}

impl DisplayHost for Host<'_> {
    fn sleep_ms(&mut self, _: u32) {}
    fn pump(&mut self) {}
    fn update(&mut self, ticks: u32) {
        for _ in 0..ticks {
            let c = self.script.at(self.session.sim.ticks);
            self.session.tick(&c);
        }
    }
    fn render(&mut self, alpha: f32) {
        self.frame += 1;
        if self.frame % self.cfg.every.max(1) != 0 && self.frame != self.cfg.frames {
            return;
        }
        let (cam, car) = self.session.frame(alpha);
        let view = self.target.create_view(&Default::default());
        self.visual.render(self.device, self.queue, &view, &cam, &car, self.cfg.view);
        {
            let rgba = png::read_rgba(self.device, self.queue, &self.target);
            let lit = rgba.chunks_exact(4).filter(|p| p[0] | p[1] | p[2] != 0).count() as f32 / (rgba.len() / 4) as f32;
            let change = self.prev.as_ref().map_or(0.0, |p| rgba.iter().zip(p).map(|(a, b)| (i32::from(*a) - i32::from(*b)).unsigned_abs() as f32).sum::<f32>() / rgba.len() as f32);
            let (w, h) = self.cfg.size;
            self.shots.push(Shot { frame: self.frame, tick: self.session.sim.ticks, png: png::encode(w, h, &rgba), lit, change });
            self.prev = Some(rgba);
        }
    }
}

pub async fn run(device: &wgpu::Device, queue: &wgpu::Queue, a: &Archives<'_>, o: &Options, script: &Script, cfg: &Config) -> Result<Output, String> {
    let format = wgpu::TextureFormat::Rgba8Unorm;
    let session = Session::new(a, o)?;
    let visual = Visual::new(device, queue, a, cfg.size, format, o).await;
    let target = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("offscreen"),
        size: wgpu::Extent3d { width: cfg.size.0, height: cfg.size.1, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let stats = visual.stats.clone();
    let mut host = Host { device, queue, session, visual, target, script, cfg, frame: 0, prev: None, shots: Vec::new() };
    let mut lp = DisplayLoop::new(cfg.rate);
    while host.frame < cfg.frames {
        lp.frame(1.0 / cfg.hz, TICK_RATE_MAX, &mut host);
    }
    Ok(Output { stats, shots: host.shots })
}
