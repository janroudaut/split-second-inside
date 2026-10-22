#![forbid(unsafe_code)]
use std::{
    fs::File,
    io::{Read, Seek, SeekFrom},
    ops::Range,
    path::PathBuf,
    future::Future,
    pin::Pin,
    sync::Arc,
    task::{Context, Poll, Waker},
    time::{Duration, Instant},
};

#[cfg(feature = "audio")]
mod audio;
mod pads;
mod sandbox;
mod telemetry;

use ss_display::{AdapterDesc, Api, Caps, Kind, Pacer, Pacing, Pref, PresentMode, RateSetting};
use ss_engine::{EventInput, Input, InputOptions, InputState, PadAxis, PadEvent, Storage, StorageError, button};
use ss_game::{DisplayHost, DisplayLoop, DisplayRate, clock::TICK_RATE_MAX};
use ss_render::{Renderer, wgpu};
use winit::{
    application::ApplicationHandler,
    event::{ElementState, WindowEvent},
    keyboard::{KeyCode, PhysicalKey},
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

/// The first-lap slice running in the window (docs/39).
struct Game {
    session: ss_sandbox::Session,
    visual: ss_sandbox::visual::Visual,
    letterbox: ss_sandbox::letterbox::Letterbox,
    hud: Option<ss_sandbox::hud::HudLayer>,
    view: u32,
    /// Ticks since the race was built, the clock of `--script` in the window.
    ticks: u64,
    #[cfg(feature = "audio")]
    audio: Option<audio::NativeAudio>,
}

/// The keyboard is a virtual pad with this id.
const KEYBOARD_PAD: u32 = 1000;

/// A race started from the menu: the layer waits for the result hook, then comes back with the results screen.
struct RaceCtx {
    layer: ss_sandbox::menu::MenuLayer,
    event: Option<(usize, usize)>,
    track: String,
    subtrack: char,
    /// Game tick at which the result was recorded.
    done_at: Option<u64>,
}

/// Ticks between the player's finish and the results screen **[?]**: the exe's end-of-race sequence was not timed.
const RESULTS_DELAY_TICKS: u64 = 240;

/// The port's only game mode is the quick race; its leaderboard name is `QUICKRACE` (docs/49 section 5c).
const BOARD_MODE: &str = "QuickRace";

struct Host {
    game: Option<Game>,
    /// Front-end menus (`--menu`) until a race is picked.
    menu: Option<ss_sandbox::menu::MenuLayer>,
    /// The sounds of the menu keys (`--menu`): the event bank only, no level.
    #[cfg(feature = "audio")]
    menu_audio: Option<audio::NativeAudio>,
    /// `resident.ark`, kept open for the 3D layers of the menu.
    resident: Option<crate::sandbox::FileArk>,
    frame_at: Instant,
    /// The menu layer kept for the result hook while a race from the menu runs.
    career: Option<RaceCtx>,
    router: pads::PadRouter,
    /// What the settings screen offers; its `pads` follow the router.
    env: ss_settings::Env,
    sandbox: sandbox::Args,
    renderer: Renderer,
    gilrs: Option<ss_pad::Gilrs>,
    input: EventInput,
    state: InputState,
    ticks: u64,
    pad_debug: Option<Instant>,
    /// `--menu-keys` in the window: one key every `MENU_KEY_TICKS` ticks, as if typed.
    menu_keys: std::collections::VecDeque<ss_frontend::flow::Key>,
    /// `--script` in the window replaces the keyboard's controls.
    script: Option<ss_sandbox::replay::Script>,
    loading: Option<Loading>,
}

const MENU_KEY_TICKS: u64 = 45;

/// Wall time one frame spends advancing a level load.
const LOAD_SLICE: Duration = Duration::from_millis(50);

/// A level load started from the menu, advanced a slice per frame so the window keeps answering.
struct Loading {
    fut: Pin<Box<dyn Future<Output = Result<Game, String>>>>,
    event: Option<(usize, usize)>,
    track: String,
    subtrack: char,
    started: Instant,
    /// Start of the previous slice and the longest interval between two slice starts: the window's worst stall during the load.
    last: Instant,
    worst: Duration,
}

struct YieldOnce(bool);

impl Future for YieldOnce {
    type Output = ();
    fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<()> {
        if std::mem::replace(&mut self.0, true) {
            return Poll::Ready(());
        }
        cx.waker().wake_by_ref();
        Poll::Pending
    }
}

impl Host {
    fn advance_load(&mut self) {
        let Some(mut l) = self.loading.take() else { return };
        let slice = Instant::now();
        l.worst = l.worst.max(slice - l.last);
        l.last = slice;
        let mut cx = Context::from_waker(Waker::noop());
        let done = loop {
            if let Poll::Ready(r) = l.fut.as_mut().poll(&mut cx) {
                break Some(r);
            }
            if slice.elapsed() >= LOAD_SLICE {
                break None;
            }
        };
        let Some(r) = done else {
            self.loading = Some(l);
            return;
        };
        match r {
            Ok(g) => {
                telemetry::line(&format!("level loaded in {:.1} s, worst gap between two frames {:.0} ms: {:?}", l.started.elapsed().as_secs_f32(), l.worst.as_secs_f32() * 1e3, g.visual.stats));
                self.game = Some(g);
                #[cfg(feature = "audio")]
                {
                    self.menu_audio = None;
                }
                self.input.push(PadEvent::Connected(KEYBOARD_PAD));
                self.career = self.menu.take().map(|layer| RaceCtx { layer, event: l.event, track: l.track, subtrack: l.subtrack, done_at: None });
            }
            Err(e) => eprintln!("{e}"),
        }
    }
}

impl DisplayHost for Host {
    fn sleep_ms(&mut self, _: u32) {}

    fn pump(&mut self) {
        if let Some(g) = &mut self.gilrs {
            let pumped = self.router.pump(g, &mut self.input);
            if let Some(m) = &mut self.menu {
                if self.env.pads != self.router.pads {
                    self.env.pads = self.router.pads.clone();
                    m.menu.set_env(self.env.clone());
                }
                for e in &pumped.raw {
                    m.menu.raw(e);
                }
                if !m.menu.learning() {
                    for k in self.router.nav_keys() {
                        m.menu.key(k);
                    }
                }
            }
        }
        if let Some(m) = &self.menu {
            if m.menu.settings() != &self.router.settings {
                self.router.settings = m.menu.settings().clone();
            }
        }
    }

    fn update(&mut self, ticks: u32) {
        let _cost = telemetry::Cost::new(false);
        let before = self.ticks;
        self.ticks += u64::from(ticks);
        if let Some(m) = &mut self.menu {
            if self.ticks / MENU_KEY_TICKS > before / MENU_KEY_TICKS && self.loading.is_none() {
                if let Some(k) = self.menu_keys.pop_front() {
                    m.menu.key(k);
                }
            }
            m.menu.update(f64::from(ticks) / 60.0);
            #[cfg(feature = "audio")]
            {
                let sounds = m.menu.take_sounds();
                if let Some(a) = &mut self.menu_audio {
                    sounds.into_iter().for_each(|p| a.play_event(p));
                }
            }
            if let (Some(r), None) = (&self.resident, &self.loading) {
                m.pre_race(r, self.sandbox.options());
            }
            if let (Some(sel), None) = (m.menu.selection(), &self.loading) {
                let request = sel.event.and_then(|e| m.menu.career()?.season.rig_request(e).map(|(sub, rig)| (sub.to_ascii_lowercase(), rig.to_owned())));
                let base = self.sandbox.options();
                let (subtrack, light_rig) = request.map_or((base.subtrack, None), |(sub, rig)| (sub, Some(rig)));
                let options = ss_sandbox::Options { level: sel.track, car: sel.car, race: true, subtrack, light_rig, ..base };
                let options = match &self.resident {
                    Some(r) => ss_sandbox::mode::options(r, m.menu.career(), sel.event, options),
                    None => options,
                };
                let (event, track, subtrack) = (sel.event, options.level.clone(), options.subtrack);
                let r = &self.renderer;
                let fut = Box::pin(load_game(self.sandbox.clone(), r.device().clone(), r.queue().clone(), r.size(), r.format(), options));
                self.loading = Some(Loading { fut, event, track, subtrack, started: Instant::now(), last: Instant::now(), worst: Duration::ZERO });
            }
            if self.menu.as_ref().is_some_and(|m| m.menu.quit()) {
                std::process::exit(0);
            }
        }
        self.advance_load();
        self.router.synthesize(&mut self.input);
        self.state = self.input.poll();
        if let Some(g) = &mut self.game {
            let mut c = ss_sandbox::input::controls(&self.state);
            let b = ss_sandbox::input::buttons(&self.state);
            g.session.camera_button(ss_sandbox::input::camera_button(&self.state));
            for _ in 0..ticks {
                if let Some(sc) = &self.script {
                    c = sc.at(g.ticks);
                }
                g.ticks += 1;
                g.session.tick_with(&c, b);
                let sounds = g.session.sim.take_sounds();
                #[cfg(feature = "audio")]
                if let Some(a) = &mut g.audio {
                    sounds.into_iter().for_each(|p| a.play_event(p));
                }
                #[cfg(not(feature = "audio"))]
                drop(sounds);
                if let Some(ctx) = self.career.as_mut().filter(|c| c.done_at.is_none()) {
                    if let (Some(o), Some(r)) = (g.session.sim.outcome(), &self.resident) {
                        let played = ss_sandbox::menu::Played { event: ctx.event, track: &ctx.track, subtrack: ctx.subtrack, mode: BOARD_MODE };
                        let summary = ctx.layer.finish_race(r, &played, &o).cloned();
                        eprintln!("career: race {:?} finished {:?}, summary {:?}", ctx.event, o.order, summary.as_ref().map(|s| (s.reward, s.board.clone(), s.championship_written)));
                        ctx.layer.menu.warnings.iter().for_each(|w| eprintln!("profile: {w}"));
                        ctx.done_at = Some(g.ticks);
                    }
                }
                if let (Some(l), Some(t)) = (g.visual.powerplay.as_mut(), g.session.last.as_ref()) {
                    if let Some(ai) = &g.session.sim.ai {
                        l.attach_lane(&ai.shared.lane);
                    }
                    let racers = ss_sandbox::powerplay::Layer::racers(&g.session.sim, ss_sandbox::powerplay::Layer::player_vehicle(t));
                    l.tick(self.renderer.queue(), &mut g.session.sim.level.world, &racers, &[]);
                }
                #[cfg(feature = "audio")]
                if let Some(a) = &mut g.audio {
                    a.tick(&g.session, g.session.sim.last_drive.throttle, g.visual.powerplay.as_mut().map(|l| std::mem::take(&mut l.audio)).unwrap_or_default());
                }
            }
            if let (Some(last), Some(t)) = (&mut self.pad_debug, &g.session.last) {
                if last.elapsed() >= Duration::from_secs(1) {
                    *last = Instant::now();
                    let [x, _, z, w] = [t.rot[0], t.rot[1], t.rot[2], t.rot[3]];
                    let (fx, fz) = (2.0 * (x * z + t.rot[1] * w), 1.0 - 2.0 * (x * x + t.rot[1] * t.rot[1]));
                    println!("{}", ss_sandbox::input::diagnostic(&self.state, &c, t.report.speed_mph, fx.atan2(fz).to_degrees()));
                    if let Some(h) = g.session.sim.hud() {
                        println!("{}", h.line());
                    }
                }
            }
        }
        let back = matches!((&self.career, &self.game), (Some(RaceCtx { done_at: Some(t), .. }), Some(g)) if g.ticks >= t + RESULTS_DELAY_TICKS);
        if back {
            self.game = None;
            self.menu = self.career.take().map(|c| c.layer);
        }
    }

    fn render(&mut self, alpha: f32) {
        let _cost = telemetry::Cost::new(true);
        if let Some(m) = &mut self.menu {
            let size = self.renderer.size();
            let dt = self.frame_at.elapsed().as_secs_f32().min(0.1);
            self.frame_at = Instant::now();
            if let Some(r) = &self.resident {
                pollster::block_on(m.prepare(self.renderer.device(), self.renderer.queue(), r, size));
            }
            self.renderer.render_with(|d, q, view| m.draw(d, q, view, size, dt));
            return;
        }
        let dt = self.frame_at.elapsed().as_secs_f64();
        self.frame_at = Instant::now();
        match &mut self.game {
            Some(g) => {
                let (cam, car) = g.session.frame(alpha);
                let (bars, size) = (g.session.letterbox(), self.renderer.size());
                self.renderer.render_with(|d, q, view| {
                    g.visual.render(d, q, view, &cam, &car, g.view);
                    if let Some(h) = &mut g.hud {
                        h.frame(d, q, view, size, &g.session.sim, dt);
                    }
                    if bars > 0.0 {
                        let mut enc = d.create_command_encoder(&Default::default());
                        g.letterbox.draw(&mut enc, view, size, bars);
                        q.submit([enc.finish()]);
                    }
                });
            }
            None => self.renderer.render(),
        }
    }
}

struct App {
    window: Option<Arc<Window>>,
    host: Option<Host>,
    dloop: DisplayLoop,
    stamps: Vec<(f64, u64)>,
    max_frames: Option<u32>,
    setting: RateSetting,
    pref: Pref,
    sandbox: sandbox::Args,
    router: pads::PadRouter,
    pacer: Option<(Pacer, f64)>,
    t0: Instant,
}

/// Per-frame report: mean rate over all frames after the first ten, and the interval extremes.
fn report(stamps: &[(f64, u64)]) {
    let s = stamps.get(10..).filter(|s| s.len() > 1).unwrap_or(stamps);
    let n = s.len().saturating_sub(1);
    let (first, last) = (s.first().copied().unwrap_or_default(), s.last().copied().unwrap_or_default());
    let span = last.0 - first.0;
    let gaps = s.windows(2).map(|w| (w[1].0 - w[0].0) * 1e3);
    let (lo, hi) = gaps.fold((f64::MAX, 0.0f64), |(l, h), g| (l.min(g), h.max(g)));
    let summary = format!("{} frames; {:.2} fps, {:.2} ticks/s over {span:.2} s (intervals {lo:.2}..{hi:.2} ms)", stamps.len(), n as f64 / span, (last.1 - first.1) as f64 / span);
    println!("{summary}");
    telemetry::line(&summary);
}

/// Builds the game for `options` from the archives of its level.
async fn load_game(sb: sandbox::Args, device: wgpu::Device, queue: wgpu::Queue, size: (u32, u32), format: wgpu::TextureFormat, options: ss_sandbox::Options) -> Result<Game, String> {
    let options = &options;
    let (device, queue) = (&device, &queue);
    let files = sandbox::Files::open(&sb.game_dir()?, &options.level)?;
    let a = files.archives();
    let session = ss_sandbox::Session::new(&a, options)?;
    let mut visual = ss_sandbox::visual::Visual::new(device, queue, &a, size, format, options).await;
    let rest = sandbox::rest_filter(&options.level);
    if let Some(name) = sb.powerplay.as_deref().or(rest.is_some().then_some("")) {
        let mut layer = ss_sandbox::powerplay::Layer::load(device, queue, &a, &files.powerplay_archives(), &options.level, options.subtrack, name).await?;
        layer.passive = sb.powerplay.is_none();
        if let Some(only) = &rest {
            layer.load_rest(device, queue, &a, &files.powerplay_archives(), &options.level, options.subtrack, only.as_deref()).await;
        }
        visual.powerplay = Some(layer);
    }
    #[cfg(feature = "audio")]
    let audio = sb.game_dir().ok().and_then(|d| {
        let names = audio::pp_names(visual.powerplay.as_ref());
        let mut events = ss_sandbox::audio::event_bank(a.resident);
        // option, off by default (docs/42 section 9): `SS_AI_ENGINES=<seed>` plays the engines of the AI cars; the seed starts the recording picks (`ss_audio::ai_engine::SEED` if not a number)
        let ai = std::env::var("SS_AI_ENGINES").ok().map(|v| {
            let mut rng = v.parse().unwrap_or(ss_audio::ai_engine::SEED);
            ss_sandbox::audio::add_ai_engines(&mut events.0, &a, &options.car, session.sim.ai.as_ref().map_or(0, |x| x.cars.len()), &mut rng)
        });
        audio::NativeAudio::open(&d, &options.level, sb.music_track.unwrap_or(1), Some(ss_sandbox::audio::Feeder::new(&a, &options.car).with_level(&a, &options.level)), Some(events), &names)
            .map_err(|e| eprintln!("no sound: {e}{}", if cfg!(target_os = "linux") { " (on Linux the default ALSA device must exist: install libasound2-plugins or pipewire-alsa so that PulseAudio or PipeWire is reachable)" } else { "" }))
            .ok()
            .map(|mut au| {
                if let Some((picked, notes)) = ai {
                    au.notes.push(format!("AI engines: {}", picked.join(", ")));
                    au.notes.extend(notes);
                    au.game.use_ai_engines(picked);
                }
                au
            })
    });
    #[cfg(feature = "audio")]
    if let Some(au) = &audio {
        for l in &au.notes {
            println!("{l}");
        }
    }
    let lang = ss_frontend::screens::Language::from_lang(std::env::var("SS_LANG").ok().and_then(|v| v.parse().ok()).unwrap_or(1));
    let hud = ss_sandbox::hud::HudLayer::for_loop(device, format, a.resident, options.game_mode.as_deref(), lang).map(|mut h| {
        h.set_personal_best(options.personal_best);
        h
    });
    Ok(Game { session, visual, letterbox: ss_sandbox::letterbox::Letterbox::new(device, format), hud, view: sb.view.unwrap_or(0), ticks: 0, #[cfg(feature = "audio")] audio })
}

/// The settings file: `SS_CONFIG` or the user's config folder (`ss_settings::storage`); never the original game's folders.
fn config_storage() -> ss_settings::storage::FileStorage {
    std::env::var_os("SS_CONFIG")
        .map(|p| ss_settings::storage::FileStorage(p.into()))
        .or_else(|| ss_settings::storage::FileStorage::from_env(&|k| std::env::var(k).ok()))
        .unwrap_or_else(|| ss_settings::storage::FileStorage(PathBuf::from(ss_settings::storage::FILE_NAME)))
}

/// The port's profile text, next to the settings file (never in the original save folder: `FileStorage` refuses it).
fn profile_storage() -> ss_settings::storage::FileStorage {
    ss_settings::storage::FileStorage(config_storage().0.with_file_name("split-second-port-profile.ini"))
}

/// What the settings screen can offer on this machine (pads are added by the caller).
fn menu_env(r: &Renderer) -> ss_settings::Env {
    let size = r.size();
    let mut resolutions = vec![(1280, 720), (1600, 900), (1920, 1080), (2560, 1440), (3840, 2160)];
    resolutions.retain(|&(w, h)| w <= size.0.max(1280) * 2 && h <= size.1.max(720) * 2);
    ss_settings::Env { resolutions, ..Default::default() }
}

fn desc(a: &wgpu::Adapter, surface_ok: bool) -> AdapterDesc {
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
        surface_ok,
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
        let d = &self.router.settings.display;
        let mut attrs = Window::default_attributes().with_title("Split/Second");
        if d.width > 0 && d.height > 0 {
            attrs = attrs.with_inner_size(winit::dpi::PhysicalSize::new(d.width, d.height));
        }
        if d.fullscreen {
            attrs = attrs.with_fullscreen(Some(winit::window::Fullscreen::Borderless(None)));
        }
        let window = Arc::new(el.create_window(attrs).unwrap());
        // The frame-latency waitable object of a DXGI swap chain stalls `get_current_texture` for ~0.5 s every ~0.75 s on the hybrid NVIDIA path (docs/45 section 14).
        let mut idesc = wgpu::InstanceDescriptor::new_without_display_handle();
        idesc.backend_options.dx12.latency_waitable_object = wgpu::Dx12UseFrameLatencyWaitableObject::None;
        let instance = wgpu::Instance::new(idesc.with_env());
        let surface = instance.create_surface(window.clone()).unwrap();
        let size = window.inner_size();
        let mut adapters = pollster::block_on(instance.enumerate_adapters(wgpu::Backends::PRIMARY));
        if adapters.is_empty() {
            adapters = pollster::block_on(instance.enumerate_adapters(wgpu::Backends::GL));
        }
        let descs: Vec<_> = adapters.iter().map(|a| desc(a, a.is_surface_supported(&surface))).collect();
        for l in ss_display::listing(&descs) {
            println!("{l}");
            telemetry::line(&l);
        }
        let choice = ss_display::select(&descs, &self.pref).unwrap_or_else(|e| {
            eprintln!("no usable GPU adapter: {e:?}");
            telemetry::line(&format!("no usable GPU adapter: {e:?}"));
            std::process::exit(1)
        });
        println!("{}", choice.log);
        telemetry::line(&choice.log);
        let adapter = &adapters[choice.index];
        let caps = Caps {
            monitor_mhz: window.current_monitor().and_then(|m| m.refresh_rate_millihertz()),
            variable_refresh: false,
            modes: surface.get_capabilities(adapter).present_modes.into_iter().filter_map(from_wgpu).collect(),
        };
        let plan = ss_display::plan(self.setting, &caps);
        println!("monitor {:?} mHz, offered rates {:?}", caps.monitor_mhz, ss_display::offered_rates(&caps));
        println!("{}", plan.describe());
        telemetry::line(&format!("monitor {:?} mHz; {}", caps.monitor_mhz, plan.describe()));
        if let Pacing::Timer { period_s, spin_s } = plan.pacing {
            let spin = std::env::var("SS_SPIN_MS").ok().and_then(|v| v.parse::<f64>().ok()).map_or(spin_s, |ms| ms / 1e3);
            self.pacer = Some((Pacer::new(period_s), spin));
        }
        self.dloop = DisplayLoop::new(DisplayRate::for_target(plan.target_hz));
        let gilrs = ss_pad::open().map_err(|e| eprintln!("no gamepad backend: {e}")).ok();
        let game = self.sandbox.active();
        let renderer = pollster::block_on(Renderer::from_adapter_with(adapter, surface, size.width, size.height, Some(to_wgpu(plan.present)), game)).expect("renderer");
        println!("GPU initialisé : {:?}, surface {}x{}", renderer.adapter_info, size.width, size.height);
        telemetry::line(&format!("GPU: {:?}, surface {}x{}", renderer.adapter_info, size.width, size.height));
        let env = ss_settings::Env { caps: caps.clone(), adapters: descs.clone(), pads: Vec::new(), ..menu_env(&renderer) };
        let mut menu = None;
        let mut resident_ark = None;
        let game = if self.sandbox.menu {
            let r = self.sandbox.resident().and_then(|resident| {
                let lang = ss_frontend::screens::Language::from_lang(std::env::var("SS_LANG").ok().and_then(|v| v.parse().ok()).unwrap_or(1));
                let env = env.clone();
                let storage: Box<dyn ss_settings::Storage> = Box::new(config_storage());
                let mut layer = ss_sandbox::menu::MenuLayer::new(renderer.device(), renderer.format(), &resident, lang, self.router.settings.clone(), env, storage)?;
                let original = std::env::var_os("SS_IMPORT_SAVE").and_then(|p| std::fs::read(p).ok());
                if std::env::var_os("SS_FE_FLAT").is_none() {
                    let movies = self.sandbox.game_dir()?.join("data/movies");
                    layer.attach_backdrop(&resident, movies, renderer.format())?;
                }
                layer.attach_career(&resident, Box::new(profile_storage()), original.as_deref()).map(|w| w.iter().for_each(|w| eprintln!("profile: {w}"))).map(|_| layer)
            });
            resident_ark = self.sandbox.resident().ok();
            match r {
                Ok(m) => menu = Some(m),
                Err(e) => {
                    eprintln!("{e}");
                    telemetry::line(&format!("fatal: {e}"));
                    std::process::exit(1)
                }
            }
            None
        } else if game {
            let t0 = Instant::now();
            match pollster::block_on(load_game(self.sandbox.clone(), renderer.device().clone(), renderer.queue().clone(), renderer.size(), renderer.format(), ss_sandbox::Options { race: true, ..self.sandbox.options() })) {
                Ok(g) => {
                    println!("level loaded in {:.1} s: {:?}", t0.elapsed().as_secs_f32(), g.visual.stats);
                    telemetry::line(&format!("level loaded in {:.1} s: {:?}", t0.elapsed().as_secs_f32(), g.visual.stats));
                    Some(g)
                }
                Err(e) => {
                    eprintln!("{e}");
                    telemetry::line(&format!("fatal: {e}"));
                    std::process::exit(1)
                }
            }
        } else {
            None
        };
        let mut input = EventInput::new(InputOptions::default());
        if game.is_some() {
            input.push(PadEvent::Connected(KEYBOARD_PAD));
        }
        let menu_keys = sandbox::menu_key_list(self.sandbox.menu_keys.as_deref().unwrap_or_default()).unwrap_or_else(|e| {
            eprintln!("{e}");
            Default::default()
        });
        let router = std::mem::replace(&mut self.router, pads::PadRouter::new(Default::default()));
        #[cfg(feature = "audio")]
        let menu_audio = if menu.is_some() { self.sandbox.game_dir().ok().and_then(|d| self.sandbox.resident().ok().and_then(|r| audio::NativeAudio::open(&d, "downtown", 1, None, Some(ss_sandbox::audio::event_bank(&r)), &[]).map_err(|e| eprintln!("no menu sound: {e}")).ok())).map(|mut a| { a.menu_only(); a }) } else { None };
        self.host = Some(Host { game, menu, #[cfg(feature = "audio")] menu_audio, resident: resident_ark, frame_at: Instant::now(), career: None, router, env, sandbox: self.sandbox.clone(), renderer, gilrs, input, state: InputState::default(), ticks: 0, pad_debug: self.sandbox.pad_debug.then(Instant::now), loading: None, menu_keys, script: self.sandbox.script.as_deref().and_then(|t| ss_sandbox::replay::Script::parse(t).map_err(|e| eprintln!("{e}")).ok()) });
        self.t0 = Instant::now();
        window.request_redraw();
        self.window = Some(window);
    }

    fn window_event(&mut self, el: &ActiveEventLoop, _: WindowId, ev: WindowEvent) {
        match ev {
            WindowEvent::CloseRequested => {
                telemetry::line("window closed by the user");
                el.exit()
            }
            WindowEvent::Resized(s) => {
                if let Some(h) = &mut self.host {
                    h.renderer.resize(s.width, s.height);
                    if let Some(g) = &mut h.game {
                        g.visual.resize(h.renderer.device(), h.renderer.format(), h.renderer.size());
                    }
                }
            }
            WindowEvent::KeyboardInput { event, .. } => {
                if let (Some(h), PhysicalKey::Code(code)) = (&mut self.host, event.physical_key) {
                    let down = event.state == ElementState::Pressed;
                    if let (KeyCode::KeyP, true, Some(l)) = (code, down, h.game.as_mut().and_then(|g| g.visual.powerplay.as_mut())) {
                        l.trigger();
                    }
                    match &mut h.menu {
                        Some(m) if h.loading.is_none() => menu_keyboard(&mut m.menu, code, down),
                        Some(_) => {}
                        None => keyboard(&mut h.input, code, down),
                    }
                }
            }
            WindowEvent::RedrawRequested => {
                let Some(host) = &mut self.host else { return };
                let now = self.t0.elapsed().as_secs_f64();
                let dt = self.stamps.last().map_or(0.0, |p| now - p.0);
                self.dloop.frame(dt as f32, TICK_RATE_MAX, host);
                self.stamps.push((now, host.ticks));
                telemetry::frame(now);
                if self.max_frames.is_some_and(|m| self.stamps.len() as u32 >= m) {
                    report(&self.stamps);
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

/// Menu keys: arrows and WASD move, Enter or Space accepts, Escape goes back. While a rebind runs, the other keys are offered to it as raw keys.
fn menu_keyboard(menu: &mut ss_frontend::menu::Menu, code: KeyCode, down: bool) {
    use ss_frontend::flow::Key;
    let key = match code {
        KeyCode::ArrowUp | KeyCode::KeyW => Some(Key::Up),
        KeyCode::ArrowDown | KeyCode::KeyS => Some(Key::Down),
        KeyCode::ArrowLeft | KeyCode::KeyA => Some(Key::Left),
        KeyCode::ArrowRight | KeyCode::KeyD => Some(Key::Right),
        KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Space => Some(Key::Accept),
        KeyCode::Escape => Some(Key::Back),
        _ => None,
    };
    let control = ss_settings::Raw::Key(format!("{code:?}"));
    if !menu.learning() || key.is_none() {
        menu.raw(&ss_settings::RawEvent { pad: KEYBOARD_PAD, control, value: f32::from(down) });
    }
    if let (Some(k), true) = (key, down) {
        menu.key(k);
    }
}

/// Arrows or WASD steer and drive, Space is the handbrake, R rewinds (pad Y) and T respawns (pad Back). Opposite keys held together cancel.
fn keyboard(input: &mut EventInput, code: KeyCode, down: bool) {
    let v = if down { 1.0 } else { 0.0 };
    let axis = |axis, value| PadEvent::Axis { pad: KEYBOARD_PAD, axis, value };
    match code {
        KeyCode::ArrowLeft | KeyCode::KeyA => input.push(axis(PadAxis::LeftX, -v)),
        KeyCode::ArrowRight | KeyCode::KeyD => input.push(axis(PadAxis::LeftX, v)),
        KeyCode::ArrowUp | KeyCode::KeyW => input.push(axis(PadAxis::RightTrigger, v)),
        KeyCode::ArrowDown | KeyCode::KeyS => input.push(axis(PadAxis::LeftTrigger, v)),
        KeyCode::Space => input.push(PadEvent::Button { pad: KEYBOARD_PAD, mask: button::X, down }),
        KeyCode::KeyR => input.push(PadEvent::Button { pad: KEYBOARD_PAD, mask: button::Y, down }),
        KeyCode::KeyT => input.push(PadEvent::Button { pad: KEYBOARD_PAD, mask: button::BACK, down }),
        KeyCode::KeyC => input.push(PadEvent::Button { pad: KEYBOARD_PAD, mask: button::RB, down }),
        _ => {}
    }
}

/// `--display-rate <v>` and `--adapter <v>` (also `=` form); the first other argument is the archive. The sandbox options
/// (`--level`, `--game-dir`, `--png`, `--replay`, ... see `sandbox.rs`) start the first-lap slice.
fn parse_args() -> Result<(Option<PathBuf>, Option<RateSetting>, Pref, sandbox::Args), String> {
    let (mut ark, mut rate, mut adapter) = (None, None, None);
    let mut sb = sandbox::Args::default();
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        let (k, inline) = a.split_once('=').map_or((a.as_str(), None), |(k, v)| (k, Some(v.to_string())));
        let slot = match k {
            "--display-rate" => &mut rate,
            "--adapter" => &mut adapter,
            "--no-log" => {
                telemetry::disable();
                continue;
            }
            _ if a.starts_with("--") => {
                let mut value = || inline.clone().or_else(|| args.next()).ok_or(format!("{k} needs a value"));
                if !sb.take(k, &mut value)? {
                    return Err(format!("unknown option {a}"));
                }
                continue;
            }
            _ => {
                ark.get_or_insert(PathBuf::from(a));
                continue;
            }
        };
        *slot = Some(inline.or_else(|| args.next()).ok_or(format!("{k} needs a value"))?);
    }
    let setting = rate.map(|r| RateSetting::parse(&r)).transpose()?;
    Ok((ark, setting, Pref::from_sources(adapter.as_deref(), std::env::var("SS_ADAPTER").ok().as_deref()), sb))
}

fn main() {
    let (ark, setting, pref, sandbox) = parse_args().unwrap_or_else(|e| {
        eprintln!("{e}");
        std::process::exit(2)
    });
    if let Some(p) = telemetry::init() {
        println!("session log: {} (local only; --no-log or SS_LOG=0 turns it off)", p.display());
    }
    let (stored, warnings) = ss_settings::screen::load(&config_storage());
    for w in warnings {
        eprintln!("settings: {w}");
    }
    #[cfg(feature = "audio")]
    audio::LIMITER.store(sandbox.audio_limiter || stored.audio_limiter, std::sync::atomic::Ordering::Relaxed);
    let setting = setting.unwrap_or(stored.display.rate);
    let pref = if pref == Pref::Auto { stored.display.adapter.clone() } else { pref };
    if let Some(r) = sandbox::headless(&sandbox, &pref) {
        r.unwrap_or_else(|e| {
            eprintln!("{e}");
            std::process::exit(1)
        });
        return;
    }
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
    ss_sandbox::progress::set_yield(|| Box::pin(YieldOnce(false)));
    ss_sandbox::progress::set_clock(|| {
        static START: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
        START.get_or_init(Instant::now).elapsed().as_secs_f64() * 1e3
    });
    ss_sandbox::progress::set(|s| telemetry::line(&format!("load: {s}")));
    let max_frames = std::env::var("SS_FRAMES").ok().and_then(|v| v.parse().ok());
    let el = EventLoop::new().unwrap();
    el.run_app(&mut App { window: None, host: None, dloop: DisplayLoop::default(), stamps: Vec::new(), max_frames, setting, pref, sandbox, router: pads::PadRouter::new(stored), pacer: None, t0: Instant::now() }).unwrap();
}
