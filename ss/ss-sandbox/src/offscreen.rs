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
    /// Draws the race HUD (`Options::race` must be on).
    pub hud: bool,
    /// The powerplay layer is the system of a race of AI cars (`Options::ai`): the drivers fire (docs/46 section 5.12).
    pub pp_race: bool,
    /// First frame that can be kept as a picture.
    pub from: u32,
}

impl Default for Config {
    fn default() -> Self {
        Config { size: (1280, 720), frames: 120, every: 60, view: 0, rate: DisplayRate::Hz60, hz: 60.0, hud: false, pp_race: false, from: 0 }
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
    hud: Option<crate::hud::HudLayer>,
    letterbox: crate::letterbox::Letterbox,
    pp_view: Option<crate::powerplay::View>,
    frame: u32,
    prev: Option<Vec<u8>>,
    /// `SS_BENCH=1`: every frame is rendered and nothing is read back; the run prints the mean frame time (native only).
    bench: bool,
    shots: Vec<Shot>,
}

impl DisplayHost for Host<'_> {
    fn sleep_ms(&mut self, _: u32) {}
    fn pump(&mut self) {}
    fn update(&mut self, ticks: u32) {
        for _ in 0..ticks {
            let c = self.script.at(self.session.sim.ticks);
            self.session.tick(&c);
            if let Some(l) = self.visual.powerplay.as_mut().filter(|l| l.drivers.is_some()) {
                l.tick_race(self.queue, &mut self.session.sim);
            } else if let (Some(l), Some(v)) = (self.visual.powerplay.as_mut(), self.pp_view) {
                if self.session.sim.ticks == v.at_tick && l.drive.is_none() {
                    l.trigger();
                }
                let car = l.driven_vehicle(self.session.sim.ticks);
                l.tick(self.queue, &mut self.session.sim.level.world, car.as_slice(), &[]);
            }
        }
    }
    fn render(&mut self, alpha: f32) {
        self.frame += 1;
        if let Some(h) = &mut self.hud {
            h.update_sim(&self.session.sim, 1.0 / f64::from(self.cfg.hz));
        }
        if self.bench {
            let (cam, car) = self.session.frame(alpha);
            let view = self.target.create_view(&Default::default());
            self.visual.render(self.device, self.queue, &view, &cam, &car, self.cfg.view);
            return;
        }
        if self.frame < self.cfg.from || (self.frame % self.cfg.every.max(1) != 0 && self.frame != self.cfg.frames) {
            return;
        }
        let (mut cam, mut car) = self.session.frame(alpha);
        if let (Some(l), Some(v)) = (&self.visual.powerplay, self.pp_view.filter(|v| v.dist > 0.0)) {
            cam = l.camera(&cam, v.yaw, v.dist, v.height);
        }
        let view = self.target.create_view(&Default::default());
        if let Some(f) = self.visual.powerplay.as_ref().and_then(|l| l.fx.as_ref()) {
            car.particles.extend(f.sprites(cam.pos));
        }
        self.visual.render(self.device, self.queue, &view, &cam, &car, self.cfg.view);
        if let Some(h) = &mut self.hud {
            let mut enc = self.device.create_command_encoder(&Default::default());
            h.draw(self.queue, &mut enc, &view, self.cfg.size);
            self.queue.submit([enc.finish()]);
        }
        let bars = self.session.letterbox();
        if bars > 0.0 {
            let mut enc = self.device.create_command_encoder(&Default::default());
            self.letterbox.draw(&mut enc, &view, self.cfg.size, bars);
            self.queue.submit([enc.finish()]);
        }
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
    run_with(device, queue, a, o, script, cfg, None).await
}

/// [`run`] with a powerplay layer (docs/46): the camera looks at its site and the powerplay starts at `View::at_tick`.
pub async fn run_with(device: &wgpu::Device, queue: &wgpu::Queue, a: &Archives<'_>, o: &Options, script: &Script, cfg: &Config, powerplay: Option<(crate::powerplay::Layer, crate::powerplay::View)>) -> Result<Output, String> {
    let format = wgpu::TextureFormat::Rgba8Unorm;
    let mut session = Session::new(a, o)?;
    let mut visual = Visual::new(device, queue, a, cfg.size, format, o).await;
    let pp_view = powerplay.as_ref().map(|p| p.1);
    visual.powerplay = powerplay.map(|p| p.0);
    if let (true, Some(l)) = (cfg.pp_race, visual.powerplay.as_mut()) {
        l.enable_race(a, 0, o.laps, &mut session.sim)?;
    }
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
    let hud = if cfg.hud { Some(crate::hud::HudLayer::for_mode(device, format, a.resident, ss_hud::feed::Labels::french(), o.game_mode.as_deref(), ss_frontend::screens::Language::French)?) } else { None };
    let letterbox = crate::letterbox::Letterbox::new(device, format);
    let mut host = Host { device, queue, session, visual, target, script, cfg, hud, letterbox, pp_view, frame: 0, prev: None, bench: std::env::var_os("SS_BENCH").is_some(), shots: Vec::new() };
    let mut lp = DisplayLoop::new(cfg.rate);
    #[cfg(not(target_arch = "wasm32"))]
    let mut started = None;
    while host.frame < cfg.frames {
        #[cfg(not(target_arch = "wasm32"))]
        if host.bench && host.frame == 20 && started.is_none() {
            let _ = device.poll(wgpu::PollType::wait_indefinitely());
            started = Some(std::time::Instant::now());
        }
        lp.frame(1.0 / cfg.hz, TICK_RATE_MAX, &mut host);
    }
    #[cfg(not(target_arch = "wasm32"))]
    if let Some(t) = started {
        let _ = device.poll(wgpu::PollType::wait_indefinitely());
        let n = cfg.frames - 20;
        let ms = t.elapsed().as_secs_f64() * 1e3 / f64::from(n);
        eprintln!("bench {}x{}: {n} frames, {ms:.2} ms per frame, {:.1} fps (simulation included, nothing read back)", cfg.size.0, cfg.size.1, 1e3 / ms);
    }
    Ok(Output { stats, shots: host.shots })
}
