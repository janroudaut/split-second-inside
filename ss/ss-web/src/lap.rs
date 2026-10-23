//! The first lap (docs/45): a worker owns the level, the simulation and the GPU; the page owns the pickers, the keyboard, the pads and the touch overlay.
//! The worker reads the four archives with `FileReaderSync` (ranged `Blob.slice`, never a whole file); the page posts one pad snapshot per frame.
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, VecDeque};
use std::rc::Rc;
use std::sync::atomic::{AtomicU32, Ordering};

use js_sys::{Array, Uint8Array};
use ss_assets::ark::{ArkSource, Entry, decode_head, head_stored_len};
use ss_display::RateSetting;
use ss_engine::{Input, InputState, Pad, PadAxis, PadEvent, button};
use ss_game::{DisplayHost, DisplayLoop};
use ss_render::{Renderer, wgpu};
use ss_sandbox::{Archives, Options, Session, visual::Visual};
use wasm_bindgen::prelude::*;
use web_sys::{DedicatedWorkerGlobalScope, File, FileReaderSync, OffscreenCanvas};

use super::{Loop, measure_refresh_mhz, raf, web_caps};

/// A read of any size costs about 2 ms in `FileReaderSync` (measured, docs/45), a 1 MB read 4 ms: small reads are served from aligned blocks.
const BLOCK: usize = 256 << 10;
const CACHED_BLOCKS: usize = 64;
/// Stored bytes kept per entry by `scan_prefixes`: enough for the sniff of `Textures::new`, which heads every entry of `resident.ark`.
const PREFIX: usize = 1024;
const SCAN_CHUNK: usize = 8 << 20;

#[derive(Default)]
struct Blocks {
    map: HashMap<usize, Rc<Vec<u8>>>,
    order: VecDeque<usize>,
}

/// One `.ark` over a `File`: the table once, then the stored range of each entry on demand.
pub struct BlobArk {
    file: File,
    reader: FileReaderSync,
    entries: Vec<Entry>,
    blocks: RefCell<Blocks>,
    /// Stored prefix of each entry (same order as `entries`), empty until `scan_prefixes`.
    prefixes: Vec<Vec<u8>>,
    /// (reads, bytes, milliseconds spent in `FileReaderSync`).
    reads: Cell<(u64, u64, f64)>,
}

impl BlobArk {
    pub(crate) fn open(file: File) -> Result<BlobArk, String> {
        let reader = FileReaderSync::new().map_err(|e| format!("FileReaderSync: {e:?}"))?;
        let mut a = BlobArk { file, reader, entries: Vec::new(), blocks: RefCell::default(), prefixes: Vec::new(), reads: Cell::default() };
        let name = a.file.name();
        let head = a.raw(0, ssark::TABLE_START).ok_or_else(|| format!("{name}: no header"))?;
        let n = u32::from_le_bytes(head.get(8..12).ok_or_else(|| format!("{name}: short header"))?.try_into().unwrap()) as usize;
        let table = a.raw(0, ssark::TABLE_START + n * ssark::ENTRY_SIZE).ok_or_else(|| format!("{name}: no table"))?;
        a.entries = ssark::parse_table(&table).ok_or_else(|| format!("{name}: bad table"))?;
        Ok(a)
    }

    /// (reads, bytes, milliseconds in `FileReaderSync`) so far.
    pub(crate) fn read_stats(&self) -> (u64, u64, f64) {
        self.reads.get()
    }

    fn raw(&self, start: usize, len: usize) -> Option<Vec<u8>> {
        let t = now_ms();
        let part = self.file.slice_with_f64_and_f64(start as f64, (start + len) as f64).ok()?;
        let buf = self.reader.read_as_array_buffer(&part).ok()?;
        let out = Uint8Array::new(&buf).to_vec();
        let (n, b, ms) = self.reads.get();
        self.reads.set((n + 1, b + out.len() as u64, ms + now_ms() - t));
        Some(out)
    }

    fn block(&self, b: usize) -> Option<Rc<Vec<u8>>> {
        if let Some(x) = self.blocks.borrow().map.get(&b) {
            return Some(x.clone());
        }
        let start = b * BLOCK;
        let x = Rc::new(self.raw(start, BLOCK.min((self.file.size() as usize).saturating_sub(start)))?);
        let mut c = self.blocks.borrow_mut();
        c.map.insert(b, x.clone());
        c.order.push_back(b);
        if c.order.len() > CACHED_BLOCKS {
            let old = c.order.pop_front().unwrap();
            c.map.remove(&old);
        }
        Some(x)
    }

    fn bytes(&self, start: usize, len: usize) -> Option<Vec<u8>> {
        if len >= BLOCK || len == 0 {
            return self.raw(start, len);
        }
        let mut out = Vec::with_capacity(len);
        for b in start / BLOCK..=(start + len - 1) / BLOCK {
            let x = self.block(b)?;
            let (lo, hi) = (start.max(b * BLOCK) - b * BLOCK, (start + len).min((b + 1) * BLOCK) - b * BLOCK);
            out.extend_from_slice(x.get(lo..hi.min(x.len()))?);
        }
        Some(out)
    }

    fn stored(&self, e: &Entry, max: usize) -> Option<Vec<u8>> {
        let r = ssark::stored_range(e);
        self.bytes(r.start, (r.end - r.start).min(max))
    }

    /// One sequential pass in `SCAN_CHUNK` reads that keeps the first `PREFIX` stored bytes of every entry: 17,000 random heads of
    /// `resident.ark` cost 34 s one by one and about 2 s this way. Memory stays at one chunk plus the prefixes.
    pub(crate) fn scan_prefixes(&mut self) -> Option<()> {
        let size = self.file.size() as usize;
        let mut order: Vec<usize> = (0..self.entries.len()).collect();
        order.sort_by_key(|&i| ssark::stored_range(&self.entries[i]).start);
        let mut prefixes = vec![Vec::new(); self.entries.len()];
        let (mut buf, mut at) = (Vec::new(), 0usize);
        for i in order {
            let r = ssark::stored_range(&self.entries[i]);
            let want = r.start..r.start + PREFIX.min(r.end - r.start);
            if want.is_empty() {
                continue;
            }
            if want.start < at || want.end > at + buf.len() {
                buf = self.raw(want.start, SCAN_CHUNK.min(size.saturating_sub(want.start)))?;
                at = want.start;
            }
            prefixes[i] = buf.get(want.start - at..want.end - at)?.to_vec();
        }
        self.prefixes = prefixes;
        Some(())
    }
}

impl ArkSource for BlobArk {
    fn entries(&self) -> &[Entry] {
        &self.entries
    }

    fn read(&self, e: &Entry) -> Option<Vec<u8>> {
        ssark::decode(e, &self.stored(e, usize::MAX)?)
    }

    fn head(&self, e: &Entry, n: usize) -> Option<Vec<u8>> {
        let need = head_stored_len(n).min(ssark::stored_range(e).len());
        if let Some(p) = self.entries.binary_search_by_key(&e.hash, |x| x.hash).ok().and_then(|i| self.prefixes.get(i)) {
            if p.len() >= need {
                return decode_head(e, &p[..need], n);
            }
        }
        decode_head(e, &self.stored(e, need)?, n)
    }
}

/// Tallest HUD raster in pixels (`hud=N`, 0 = no HUD): the movies are rasterised on the CPU, so the cost follows the canvas area.
static HUD_MAX: AtomicU32 = AtomicU32::new(720);
/// `LANG` of the page, set by `lap_menu_start`; `lap_start` alone keeps English.
pub static LANG: AtomicU32 = AtomicU32::new(1);

fn hud_size((w, h): (u32, u32)) -> (u32, u32) {
    let m = HUD_MAX.load(Ordering::Relaxed);
    if h <= m { (w, h) } else { ((((w as f32 * m as f32 / h as f32) as u32 + 15) / 16 * 16).min(w), m) }
}

/// Page options of a race as `key=value&...`: `flying=1` (docs/41 section 10), `intro=1`, `laps=N`, `ai=N` opponents, `car=<id>`, `drive=1` the AI also drives the player's car.
pub(crate) fn tune(o: &mut Options, q: &str) {
    for kv in q.split('&').filter_map(|kv| kv.split_once('=')) {
        match kv {
            ("flying", "1") => o.flying_start = true,
            ("intro", "1") => o.intro = true,
            ("car", c) => o.car = c.to_string(),
            ("laps", n) => o.laps = n.parse().unwrap_or(o.laps),
            ("fast", "1") => ss_sandbox::progress::set_unchecked_pipelines(true),
            ("hud", n) => HUD_MAX.store(n.parse().unwrap_or(720), Ordering::Relaxed),
            ("ai", n) => o.ai = n.parse().ok().filter(|&c| c > 0).map(|count| ss_sandbox::ai::AiOptions { count, ..Default::default() }),
            _ => {}
        }
    }
    if let (true, Some(a)) = (q.split('&').any(|kv| kv == "drive=1"), o.ai.as_mut()) {
        a.drive_player = true;
    }
}

pub(crate) fn scope() -> DedicatedWorkerGlobalScope {
    js_sys::global().unchecked_into()
}

pub(crate) fn now_ms() -> f64 {
    scope().performance().map_or(0.0, |p| p.now())
}

pub(crate) fn say(kind: &str, text: &str) {
    let m = js_sys::Object::new();
    let _ = js_sys::Reflect::set(&m, &"type".into(), &kind.into());
    let _ = js_sys::Reflect::set(&m, &"text".into(), &text.into());
    let _ = scope().post_message(&m);
}

fn wasm_mb() -> f64 {
    wasm_bindgen::memory().unchecked_into::<js_sys::WebAssembly::Memory>().buffer().unchecked_into::<js_sys::ArrayBuffer>().byte_length() as f64 / 1048576.0
}

struct LapHost {
    session: Session,
    visual: Visual,
    renderer: Renderer,
    probe: Option<std::sync::Arc<ss_render::Probe>>,
    state: InputState,
    ticks: u64,
    peak_mph: f32,
    /// Milliseconds spent in `DisplayLoop::frame`, newest last (at most `WINDOW` frames).
    cpu_ms: Vec<f64>,
    stamps: Vec<f64>,
    hud: Option<ss_sandbox::hud::HudLayer>,
    audio: crate::audio::Tx, // audio
    /// The menu layer handed over by the menu: it records the result when the player finishes, then comes back with the renderer once the race has run on
    /// for `RESULTS_DELAY_TICKS` (docs/45 section 16).
    career: Option<crate::menu::Pending>,
    /// Tick count at which the result was recorded.
    done_at: Option<u64>,
}

const WINDOW: usize = 600;
/// Same delay as `ss-native` between the finish and the race-end strip.
const RESULTS_DELAY_TICKS: u64 = 240;

impl DisplayHost for LapHost {
    fn sleep_ms(&mut self, _: u32) {}

    fn pump(&mut self) {}

    fn update(&mut self, ticks: u32) {
        self.ticks += u64::from(ticks);
        let (c, b) = (ss_sandbox::input::controls(&self.state), ss_sandbox::input::buttons(&self.state));
        for _ in 0..ticks {
            let t = self.session.tick_with(&c, b);
            self.peak_mph = self.peak_mph.max(t.report.speed_mph);
            if let (Some(l), Some(last)) = (self.visual.powerplay.as_mut(), self.session.last.as_ref()) {
                if let Some(ai) = &self.session.sim.ai {
                    l.attach_lane(&ai.shared.lane);
                }
                let racers = ss_sandbox::powerplay::Layer::racers(&self.session.sim, ss_sandbox::powerplay::Layer::player_vehicle(last));
                l.tick(self.renderer.queue(), &mut self.session.sim.level.world, &racers, &[]);
            }
            self.audio.after_tick(&self.session, self.session.sim.last_drive.throttle); // audio
            if let (None, Some(p)) = (self.done_at, self.career.as_mut()) {
                if let Some(o) = self.session.sim.outcome() {
                    let played = ss_sandbox::menu::Played { event: p.event, track: &p.track, subtrack: p.subtrack, mode: "QuickRace" };
                    let s = p.layer.finish_race(&*p.resident, &played, &o).cloned();
                    say("stage", &format!("career: race {:?} finished {:?}, reward {:?}, board {:?}", p.event, o.order, s.as_ref().map(|s| s.reward), s.as_ref().and_then(|s| s.board.clone())));
                    self.done_at = Some(self.ticks);
                }
            }
        }
        self.audio.flush(); // audio
    }

    fn render(&mut self, alpha: f32) {
        let (cam, car) = self.session.frame(alpha);
        let visual = &self.visual;
        let (hud, sim, size) = (&mut self.hud, &self.session.sim, self.renderer.size());
        let dt = self.stamps.last().map_or(0.0, |t| (now_ms() - t) / 1e3);
        self.renderer.render_with(|d, q, view| {
            visual.render(d, q, view, &cam, &car, 0);
            if let Some(h) = hud {
                h.frame(d, q, view, hud_size(size), sim, dt);
            }
        });
    }
}

type FrameSlot = Rc<RefCell<Option<Closure<dyn FnMut(f64)>>>>;

thread_local! {
    static LAP: RefCell<Option<Loop<LapHost>>> = const { RefCell::new(None) };
    /// Pause: the frame callback stops asking for the next frame (no CPU or GPU use), and [`lap_pause`] restarts it.
    static PAUSED: Cell<bool> = const { Cell::new(false) };
    static STOPPED: Cell<bool> = const { Cell::new(false) };
    static SLOT: RefCell<Option<FrameSlot>> = const { RefCell::new(None) };
}

/// Stops (`true`) or restarts (`false`) the frame loop; the clock does not catch up on the paused time.
#[wasm_bindgen]
pub fn lap_pause(on: bool) {
    PAUSED.with(|p| p.set(on));
    if on || !STOPPED.with(Cell::take) {
        return;
    }
    LAP.with(|l| {
        if let Some(l) = l.borrow_mut().as_mut() {
            l.last = None;
            l.due = 0.0;
        }
    });
    SLOT.with(|s| {
        if let Some(slot) = s.borrow().as_ref() {
            raf(slot.borrow().as_ref().unwrap());
        }
    });
}

/// The powerplay archives of the level (`<level>powerplays.ark`), after the four of `archives`; none when the page did not pick it.
fn extra_archives(files: &Array) -> Result<Vec<BlobArk>, String> {
    (4..files.length()).filter_map(|i| files.get(i).dyn_into::<File>().ok()).map(BlobArk::open).collect()
}

thread_local! {
    /// What the on-demand powerplays need to reopen the archives: the picked files, the level and the subtrack.
    static PP: RefCell<Option<(Array, String, char)>> = const { RefCell::new(None) };
}

fn pp_context() -> Result<(Array, String, char), JsError> {
    PP.with(|p| p.borrow().clone()).ok_or_else(|| JsError::new("no level is running"))
}

async fn names_of(files: &Array, level: &str, sub: char) -> Result<String, JsError> {
    let [resident, main, statics, stream] = archives(files).map_err(|e| JsError::new(&e))?;
    let extra = extra_archives(files).map_err(|e| JsError::new(&e))?;
    if extra.is_empty() {
        return Err(JsError::new("the powerplay archive of this level was not picked"));
    }
    let a = Archives { resident: &resident, main: &main, statics: &statics, stream: &stream };
    let pps: Vec<&dyn ArkSource> = extra.iter().map(|b| b as &dyn ArkSource).collect();
    let names = ss_sandbox::powerplay::Layer::names(&a, &pps, level, sub).map_err(|e| JsError::new(&e))?;
    Ok(format!("[{}]", names.iter().map(|n| format!("{n:?}")).collect::<Vec<_>>().join(",")))
}

/// Names of the powerplays of a level (JSON array), for a helper worker that has no game running: the running worker is not blocked by the parse.
#[wasm_bindgen]
pub async fn lap_pp_names(files: Array, level: String) -> Result<String, JsError> {
    names_of(&files, &level, Options::default().subtrack).await
}

thread_local! {
    /// Powerplays loaded ahead of their trigger, by name.
    static PENDING: RefCell<HashMap<String, ss_sandbox::powerplay::Layer>> = RefCell::new(HashMap::new());
}

async fn load_layer(name: &str) -> Result<ss_sandbox::powerplay::Layer, JsError> {
    let (files, level, sub) = pp_context()?;
    let [resident, main, statics, stream] = archives(&files).map_err(|e| JsError::new(&e))?;
    let extra = extra_archives(&files).map_err(|e| JsError::new(&e))?;
    let a = Archives { resident: &resident, main: &main, statics: &statics, stream: &stream };
    let pps: Vec<&dyn ArkSource> = extra.iter().map(|b| b as &dyn ArkSource).collect();
    let (device, queue) = LAP
        .with(|l| l.borrow().as_ref().map(|l| (l.host.renderer.device().clone(), l.host.renderer.queue().clone())))
        .ok_or_else(|| JsError::new("no level is running"))?;
    let mut layer = ss_sandbox::powerplay::Layer::load(&device, &queue, &a, &pps, &level, sub, name).await.map_err(|e| JsError::new(&e))?;
    layer.passive = false;
    Ok(layer)
}

/// Loads the powerplay whose name contains `name` without starting it; the game keeps running while the models are read.
#[wasm_bindgen]
pub async fn lap_pp_preload(name: String) -> Result<String, JsError> {
    let t0 = now_ms();
    let layer = load_layer(&name).await?;
    let msg = format!("powerplay {name:?} loaded in {:.0} ms ({} models, {} missing)", now_ms() - t0, layer.draws_len(), layer.missing_models.len());
    PENDING.with(|p| p.borrow_mut().insert(name, layer));
    Ok(msg)
}

/// Starts the powerplay as a trigger would: the one loaded by [`lap_pp_preload`] if any, else it is loaded now.
#[wasm_bindgen]
pub async fn lap_pp_fire(name: String) -> Result<String, JsError> {
    let t0 = now_ms();
    let pre = PENDING.with(|p| p.borrow_mut().remove(&name));
    let mut layer = match pre {
        Some(l) => l,
        None => load_layer(&name).await?,
    };
    layer.trigger();
    let msg = format!("powerplay {name:?} started ({:.0} ms, {} models, {} missing)", now_ms() - t0, layer.draws_len(), layer.missing_models.len());
    LAP.with(|l| {
        if let Some(l) = l.borrow_mut().as_mut() {
            l.host.visual.powerplay = Some(layer);
        }
    });
    say("stage", &msg);
    Ok(msg)
}

fn archives(files: &Array) -> Result<[BlobArk; 4], String> {
    let mut v = Vec::new();
    for i in 0..4 {
        let mut a = BlobArk::open(files.get(i).dyn_into::<File>().map_err(|_| format!("file {i} is not a File"))?)?;
        if i == 0 {
            a.scan_prefixes().ok_or("resident.ark: prefix scan failed")?;
        }
        v.push(a);
    }
    v.try_into().map_err(|_| "four archives".to_string())
}

/// One turn of the worker's event loop (`setTimeout(0)`): frames and messages run between two models of a powerplay.
fn yield_js() -> std::pin::Pin<Box<dyn std::future::Future<Output = ()>>> {
    Box::pin(async {
        let p = js_sys::Promise::new(&mut |res, _| {
            let _ = scope().set_timeout_with_callback_and_timeout_and_arguments_0(&res, 0);
        });
        let _ = wasm_bindgen_futures::JsFuture::from(p).await;
    })
}

pub(crate) fn hook() {
    ss_sandbox::progress::set(|s| say("progress", s));
    ss_sandbox::progress::set_yield(yield_js);
    ss_sandbox::progress::set_clock(now_ms);
    std::panic::set_hook(Box::new(|i| {
        web_sys::console::error_1(&i.to_string().into());
        say("panic", &i.to_string());
    }));
}

/// The device and surface on the offscreen canvas; `bc` false drops `TEXTURE_COMPRESSION_BC` so that the CPU decoders run.
pub(crate) async fn gpu(canvas: OffscreenCanvas, bc: bool, backend: &str) -> Result<Renderer, JsError> {
    let (w, h) = (canvas.width(), canvas.height());
    let backends = match backend {
        "gl" => wgpu::Backends::GL,
        "webgpu" => wgpu::Backends::BROWSER_WEBGPU,
        _ => wgpu::Backends::all(),
    };
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor { backends, ..wgpu::InstanceDescriptor::new_without_display_handle() });
    let surface = instance.create_surface(wgpu::SurfaceTarget::OffscreenCanvas(canvas)).map_err(|e| JsError::new(&format!("surface: {e}")))?;
    let adapter = instance
        .request_adapter(&wgpu::RequestAdapterOptions { compatible_surface: Some(&surface), power_preference: wgpu::PowerPreference::HighPerformance, ..Default::default() })
        .await
        .map_err(|e| JsError::new(&format!("no GPU adapter: {e}")))?;
    let skip = skip_features(bc);
    let renderer = Renderer::from_adapter_without(&adapter, surface, w, h, None, true, skip).await.map_err(|e| JsError::new(&e.0))?;
    watch(&renderer);
    ADAPTER.with(|a| *a.borrow_mut() = Some((adapter, skip)));
    Ok(renderer)
}

fn skip_features(bc: bool) -> wgpu::Features {
    if bc { wgpu::Features::empty() } else { wgpu::Features::TEXTURE_COMPRESSION_BC }
}

/// A device error that no scope caught is logged for the report instead of stopping the worker.
fn watch(r: &Renderer) {
    r.device().on_uncaptured_error(std::sync::Arc::new(|e| say("stage", &format!("GPU error: {e}"))));
    r.device().set_device_lost_callback(|reason, m| {
        if reason != wgpu::DeviceLostReason::Destroyed {
            say("stage", &format!("GPU device lost: {reason:?} {m}"));
        }
    });
}

thread_local! {
    /// The adapter and the skipped features of `gpu`, to build the next device (`recycle`).
    static ADAPTER: RefCell<Option<(wgpu::Adapter, wgpu::Features)>> = const { RefCell::new(None) };
}

/// A new device on the same canvas between two phases (menu, race): see `Renderer::recycled`.
pub(crate) async fn recycle(r: Renderer) -> Result<Renderer, String> {
    let (adapter, skip) = ADAPTER.with(|a| a.borrow().clone()).ok_or("no adapter kept")?;
    let r = r.recycled(&adapter, skip).await.map_err(|e| e.0)?;
    watch(&r);
    Ok(r)
}

/// Runs in the worker. `files` is `[resident.ark, <level>.ark, <level>.static.ark, <level>.stream.ark]`; `bc` false drops
/// `TEXTURE_COMPRESSION_BC` so that the CPU decoders run; `setting` is a display-rate setting. Returns a JSON summary and starts the frame loop.
#[wasm_bindgen]
pub async fn lap_start(canvas: OffscreenCanvas, files: Array, level: String, bc: bool, setting: String, backend: String, tune: String) -> Result<String, JsError> {
    hook();
    let t0 = now_ms();
    let fail = |e: String| JsError::new(&e);
    let [resident, main, statics, stream] = archives(&files).map_err(fail)?;
    let subtrack = Options::default().subtrack;
    PP.with(|p| *p.borrow_mut() = Some((files.clone(), level.clone(), subtrack)));
    let t_tables = now_ms();
    say("stage", &format!("tables {:.0} ms", t_tables - t0));
    let renderer = gpu(canvas, bc, &backend).await?;
    let t_gpu = now_ms();
    say("stage", &format!("gpu {:.0} ms: {:?}", t_gpu - t_tables, renderer.adapter_info));
    let mut options = Options { race: true, level, ..Options::default() };
    self::tune(&mut options, &tune);
    launch(renderer, [&resident, &main, &statics, &stream], &options, RateSetting::parse(&setting).map_err(fail)?, [t0, t_tables, t_gpu]).await
}

/// Loads the level of `options` from the four archives and starts the game loop on `renderer` (`LAP`). `t` holds the start, tables and GPU instants.
pub(crate) async fn launch(mut renderer: Renderer, arks: [&BlobArk; 4], options: &Options, rate: RateSetting, t: [f64; 3]) -> Result<String, JsError> {
    let fail = |e: String| JsError::new(&e);
    let [t0, t_tables, t_gpu] = t;
    let [resident, main, statics, stream] = arks;
    let a = Archives { resident, main, statics, stream };
    let info = format!("{:?}", renderer.adapter_info);
    let has_bc = renderer.device().features().contains(wgpu::Features::TEXTURE_COMPRESSION_BC);
    let session = Session::new(&a, options).map_err(fail)?;
    let t_sim = now_ms();
    say("stage", &format!("simulation {:.0} ms", t_sim - t_gpu));
    let visual = Visual::new(renderer.device(), renderer.queue(), &a, renderer.size(), renderer.format(), options).await;
    let t_visual = now_ms();
    let s = visual.stats.clone();
    let reads: Vec<(u64, u64, f64)> = [resident, main, statics, stream].iter().map(|f| f.reads.get()).collect();
    let by_ark = format!("[{}]", reads.iter().map(|r| format!("[{},{:.1},{:.0}]", r.0, r.1 as f64 / 1048576.0, r.2)).collect::<Vec<_>>().join(","));
    let mut stats = format!(
        "{{\"adapter\":{:?},\"bc\":{has_bc},\"tables_ms\":{:.0},\"gpu_ms\":{:.0},\"sim_ms\":{:.0},\"visual_ms\":{:.0},\"models\":{},\"draws\":{},\"pipelines\":{},\"build_errors\":{},\"meshes_skipped\":{},\"textures_requested\":{},\"textures_uploaded\":{},\"first_error\":{:?},\"read_mb\":{:.1},\"reads\":{},\"read_ms\":{:.0},\"by_ark\":{by_ark},\"wasm_mb\":{:.0}}}",
        info,
        t_tables - t0,
        t_gpu - t_tables,
        t_sim - t_gpu,
        t_visual - t_sim,
        s.models,
        s.draws,
        s.pipelines,
        s.build_errors,
        s.meshes_skipped,
        s.textures_requested,
        s.textures_uploaded,
        s.first_error.as_deref().unwrap_or(""),
        reads.iter().map(|r| r.1).sum::<u64>() as f64 / 1048576.0,
        reads.iter().map(|r| r.0).sum::<u64>(),
        reads.iter().map(|r| r.2).sum::<f64>(),
        wasm_mb()
    );
    let mhz = measure_refresh_mhz().await;
    let hud = if HUD_MAX.load(Ordering::Relaxed) == 0 { None } else { ss_sandbox::hud::HudLayer::for_loop(renderer.device(), renderer.format(), a.resident, options.game_mode.as_deref(), ss_frontend::screens::Language::from_lang(LANG.load(Ordering::Relaxed))).map(|mut h| {
        h.frames_between = 3;
        h.set_personal_best(options.personal_best);
        h
    }) };
    let host = LapHost { probe: renderer.enable_probe(), session, visual, renderer, state: InputState::default(), ticks: 0, peak_mph: 0.0, cpu_ms: Vec::new(), stamps: Vec::new(), hud, audio: crate::audio::Tx::new(&a, &options.car), career: crate::menu::take_pending(), done_at: None };
    let mut lp = Loop { caps: web_caps(mhz), dloop: DisplayLoop::default(), pacer: None, due: 0.0, last: None, frames: 0, host };
    let p = lp.apply(rate);
    stats.pop();
    stats.push_str(&format!(",\"refresh_mhz\":{mhz},\"plan\":{p:?}}}"));
    LAP.with(|l| *l.borrow_mut() = Some(lp));
    let slot: FrameSlot = Default::default();
    let again = slot.clone();
    SLOT.with(|s| *s.borrow_mut() = Some(slot.clone()));
    *slot.borrow_mut() = Some(Closure::new(move |t_ms: f64| {
        if PAUSED.with(Cell::get) {
            STOPPED.with(|s| s.set(true));
            return;
        }
        let back = LAP.with(|l| {
            let mut l = l.borrow_mut();
            let Some(l) = l.as_mut() else { return false };
            let t = now_ms();
            l.step(t_ms / 1e3);
            let h = &mut l.host;
            h.cpu_ms.push(now_ms() - t);
            h.stamps.push(t_ms);
            if h.stamps.len() > WINDOW {
                h.stamps.remove(0);
                h.cpu_ms.remove(0);
            }
            h.career.is_some() && h.done_at.is_some_and(|d| h.ticks >= d + RESULTS_DELAY_TICKS)
        });
        if back {
            if let Some(Loop { caps, host: LapHost { renderer, career: Some(p), .. }, .. }) = LAP.with(|l| l.borrow_mut().take()) {
                wasm_bindgen_futures::spawn_local(super::menu::resume(renderer, caps, p));
            }
            return;
        }
        raf(again.borrow().as_ref().unwrap());
    }));
    raf(slot.borrow().as_ref().unwrap());
    std::mem::forget(slot);
    Ok(stats)
}

/// Pad snapshot from the page: 7 floats per pad (buttons, left x y, right x y, left trigger, right trigger).
#[wasm_bindgen]
pub fn lap_input(pads: &[f32]) {
    super::menu::input(pads);
    LAP.with(|l| {
        if let Some(l) = l.borrow_mut().as_mut() {
            l.host.state.pads = pads.chunks_exact(7).map(|c| Pad { buttons: c[0] as u32, left: [c[1], c[2]], right: [c[3], c[4]], triggers: [c[5], c[6]] }).collect();
        }
    });
}

#[wasm_bindgen]
pub fn lap_resize(width: u32, height: u32) {
    super::menu::resize(width, height);
    LAP.with(|l| {
        if let Some(l) = l.borrow_mut().as_mut() {
            let h = &mut l.host;
            h.renderer.resize(width, height);
            h.visual.resize(h.renderer.device(), h.renderer.format(), h.renderer.size());
        }
    });
}

/// JSON: frames, ticks, rates and per-frame cost over the last frames, wasm memory.
#[wasm_bindgen]
pub fn lap_stats() -> String {
    LAP.with(|l| {
        let l = l.borrow();
        let Some(l) = l.as_ref() else { return super::menu::stats() };
        let h = &l.host;
        let gaps: Vec<f64> = h.stamps.windows(2).map(|w| w[1] - w[0]).collect();
        let span = h.stamps.last().zip(h.stamps.first()).map_or(0.0, |(a, b)| a - b);
        let mut sorted = gaps.clone();
        sorted.sort_by(f64::total_cmp);
        let pct = |p: f64| sorted.get(((sorted.len() as f64 * p) as usize).min(sorted.len().saturating_sub(1))).copied().unwrap_or(0.0);
        let mut cpu = h.cpu_ms.clone();
        cpu.sort_by(f64::total_cmp);
        let car = h.session.last.as_ref().map_or(0.0, |t| f64::from(t.report.speed_mph));
        format!(
            "{{\"frames\":{},\"ticks\":{},\"fps\":{:.1},\"gap_p50_ms\":{:.1},\"gap_p95_ms\":{:.1},\"gap_max_ms\":{:.1},\"cpu_mean_ms\":{:.2},\"cpu_max_ms\":{:.2},\"speed_mph\":{car:.1},\"peak_mph\":{:.1},\"wasm_mb\":{:.0},\"phase\":\"game\",\"picture\":{},\"canvas\":[{},{}]}}",
            l.frames,
            h.ticks,
            if span > 0.0 { (h.stamps.len() - 1) as f64 / span * 1e3 } else { 0.0 },
            pct(0.5),
            pct(0.95),
            sorted.last().copied().unwrap_or(0.0),
            h.cpu_ms.iter().sum::<f64>() / h.cpu_ms.len().max(1) as f64,
            cpu.last().copied().unwrap_or(0.0),
            h.peak_mph,
            wasm_mb(),
            h.probe.as_ref().map_or(-2, |p| p.permille()),
            h.renderer.size().0,
            h.renderer.size().1
        )
    })
}

const KEYBOARD_PAD: u32 = 1000;

/// Main thread: the keyboard is a virtual pad, as in `ss-native`. Arrows or WASD drive, Space is the handbrake, R rewinds, T respawns.
#[wasm_bindgen]
pub fn lap_key(code: &str, down: bool) {
    let v = if down { 1.0 } else { 0.0 };
    let axis = |axis, value| PadEvent::Axis { pad: KEYBOARD_PAD, axis, value };
    let ev = match code {
        "ArrowLeft" | "KeyA" => axis(PadAxis::LeftX, -v),
        "ArrowRight" | "KeyD" => axis(PadAxis::LeftX, v),
        "ArrowUp" | "KeyW" => axis(PadAxis::RightTrigger, v),
        "ArrowDown" | "KeyS" => axis(PadAxis::LeftTrigger, v),
        "Space" => PadEvent::Button { pad: KEYBOARD_PAD, mask: button::X, down },
        "KeyR" => PadEvent::Button { pad: KEYBOARD_PAD, mask: button::Y, down },
        "KeyT" => PadEvent::Button { pad: KEYBOARD_PAD, mask: button::BACK, down },
        _ => return,
    };
    super::touch::with_input(|i| i.push(ev));
}

thread_local! {
    static GILRS: RefCell<Option<ss_pad::Gilrs>> = const { RefCell::new(None) };
}

/// Main thread, once: opens the Gamepad API backend and declares the keyboard pad.
#[wasm_bindgen]
pub fn lap_pads_open() -> bool {
    super::touch::with_input(|i| i.push(PadEvent::Connected(KEYBOARD_PAD)));
    let g = ss_pad::open().map_err(|e| web_sys::console::warn_1(&format!("no gamepad backend: {e}").into())).ok();
    let ok = g.is_some();
    GILRS.with(|c| *c.borrow_mut() = g);
    ok
}

/// Main thread, once per frame: pumps the gamepads, folds keyboard, pads and touch overlay, returns the snapshot for `lap_input`.
#[wasm_bindgen]
pub fn lap_pads_poll() -> Vec<f32> {
    super::touch::with_input(|i| {
        GILRS.with(|c| {
            if let Some(g) = c.borrow_mut().as_mut() {
                ss_pad::pump(g, i);
            }
        });
        let mut pads = i.poll().pads;
        // The sandbox drives from the first pad, and the keyboard (1000) would sort before the touch pad (65536): the pad in use goes first.
        pads.sort_by_key(|p| *p == Pad::default());
        pads.iter().flat_map(|p| [p.buttons as f32, p.left[0], p.left[1], p.right[0], p.right[1], p.triggers[0], p.triggers[1]]).collect()
    })
}
