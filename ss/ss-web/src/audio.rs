//! Sound in the browser (docs/42 section 5.5). The simulation runs in a worker, which has no `AudioContext`, so the worker side ([`Tx`])
//! turns each tick into an `ss_audio::feed::Feed` and broadcasts it, and the page side (`audio_*` exports) owns the context: a
//! `ScriptProcessorNode` pulls blocks from `ss_audio::game::GameAudio`. The FMOD banks are not in the four archives the page receives,
//! so the sounds are synthesised stand-ins, except the engine: the worker also sends the car's Tonic bank (`Uint8Array`, preceded by
//! a tuning message whose first float is -1) and the page plays the granular engine from it (docs/42 section 6.5).
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use ss_assets::ark::ArkSource;
use ss_sandbox::archives::entry;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use ss_audio::events::EventBank;
use ss_audio::feed::Feed;
use ss_audio::game::{GameAudio, SoundSet};
use ss_audio::grain::{GrainEngine, Tuning};
use ss_audio::music::Music;
use ss_sandbox::audio::Feeder;
use ss_sandbox::{Archives, Session};
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::{AudioContext, AudioProcessingEvent, BroadcastChannel, MessageEvent, ScriptProcessorNode};
use crate::lap::say;

pub const CHANNEL: &str = "ss-audio";
const BLOCK: u32 = 2048;
/// Samples kept by the capture (left channel): 90 s at 48 kHz.
const CAPTURE_MAX: usize = 90 * 48_000;

fn obj(pairs: &[(&str, JsValue)]) -> js_sys::Object {
    let o = js_sys::Object::new();
    for (k, v) in pairs {
        let _ = js_sys::Reflect::set(&o, &(*k).into(), v);
    }
    o
}

fn field(o: &JsValue, k: &str) -> JsValue {
    js_sys::Reflect::get(o, &k.into()).unwrap_or(JsValue::UNDEFINED)
}

/// Worker side of the channel: the page asks for the setup (`hello`) when its context starts, whichever side came first.
pub(crate) struct Link {
    chan: BroadcastChannel,
    hello: Rc<Cell<bool>>,
    _on: Closure<dyn FnMut(MessageEvent)>,
    events: RefCell<Option<js_sys::Object>>,
}

thread_local! {
    static LINK: RefCell<Option<Rc<Link>>> = const { RefCell::new(None) };
}

impl Link {
    pub(crate) fn get() -> Option<Rc<Link>> {
        LINK.with(|l| {
            let mut l = l.borrow_mut();
            if l.is_none() {
                let chan = BroadcastChannel::new(CHANNEL).ok()?;
                let hello = Rc::new(Cell::new(true));
                let h = hello.clone();
                let on = Closure::<dyn FnMut(MessageEvent)>::new(move |_| h.set(true));
                chan.set_onmessage(Some(on.as_ref().unchecked_ref()));
                *l = Some(Rc::new(Link { chan, hello, _on: on, events: RefCell::new(None) }));
            }
            l.clone()
        })
    }

    /// True once per request of the page (and once at start).
    pub(crate) fn wanted(&self) -> bool {
        self.hello.replace(false)
    }

    /// The FMOD projects of `resident.ark` (docs/42 section 7), built once and posted on every request.
    pub(crate) fn send_events(&self, resident: &dyn ArkSource) {
        let mut slot = self.events.borrow_mut();
        let m = slot.get_or_insert_with(|| {
            let list = js_sys::Array::new();
            let mut bytes = 0usize;
            for p in ss_sandbox::audio::EVENT_PROJECTS {
                let stem = p.rsplit('/').next().unwrap_or(p);
                let (fev, fsb) = (entry(resident, &format!("audio/release/{p}.fev")), entry(resident, &format!("audio/release/{p}.fsb")));
                if let (Some(f), Some(b)) = (fev, fsb) {
                    bytes += f.len() + b.len();
                    list.push(&js_sys::Array::of3(&stem.into(), &js_sys::Uint8Array::from(&f[..]), &js_sys::Uint8Array::from(&b[..])));
                }
            }
            say("stage", &format!("audio: {} event projects, {:.1} MB sent to the page", list.length(), bytes as f64 / 1048576.0));
            obj(&[("kind", "events".into()), ("projects", list.into())])
        });
        let _ = self.chan.post_message(m);
    }

    pub(crate) fn resend(&self) {
        if let Some(m) = self.events.borrow().as_ref() {
            let _ = self.chan.post_message(m);
        }
    }

    /// Menu key sounds (`Menu/...` events) for the page to play.
    pub(crate) fn play(&self, paths: &[&str]) {
        let list = js_sys::Array::new();
        paths.iter().for_each(|p| {
            list.push(&(*p).into());
        });
        let _ = self.chan.post_message(&obj(&[("kind", "play".into()), ("paths", list.into())]));
    }
}

/// Worker side of the race: one feed per tick, sent as one `Float32Array` per update: `[n, len_0, feed_0..., len_1, feed_1...]`.
pub(crate) struct Tx {
    feeder: Feeder,
    link: Option<Rc<Link>>,
    engine: Option<js_sys::Object>,
    batch: Vec<f32>,
    n: u32,
}

impl Tx {
    pub(crate) fn new(a: &Archives, car: &str) -> Tx {
        let feeder = Feeder::new(a, car);
        let settings: String = ss_sandbox::audio::engine_settings(a, car).0.iter().map(|(k, v)| format!("{k}\t{v}\n")).collect();
        let bank: JsValue = feeder.tonic.as_ref().map_or(JsValue::UNDEFINED, |t| js_sys::Uint8Array::from(&t.bytes[..]).into());
        let engine = obj(&[("kind", "engine".into()), ("settings", settings.into()), ("tuning", js_sys::Float32Array::from(&feeder.tuning.to_floats()[..]).into()), ("bank", bank)]);
        let link = Link::get();
        if let Some(l) = &link {
            l.send_events(a.resident);
        }
        Tx { feeder, link, engine: Some(engine), batch: vec![0.0], n: 0 }
    }

    pub(crate) fn after_tick(&mut self, s: &Session, throttle: f32) {
        if let Some(f) = self.feeder.feed(s, throttle, Vec::new()) {
            let p = f.pack();
            self.batch.push(p.len() as f32);
            self.batch.extend(p);
            self.n += 1;
        }
    }

    pub(crate) fn flush(&mut self) {
        let Some(l) = self.link.clone() else { return };
        if l.wanted() {
            l.resend();
            if let Some(e) = &self.engine {
                let _ = l.chan.post_message(e);
            }
        }
        if self.n > 0 {
            self.batch[0] = self.n as f32;
            let _ = l.chan.post_message(&js_sys::Float32Array::from(&self.batch[..]));
        }
        self.batch.truncate(1);
        self.n = 0;
    }
}

#[derive(Default)]
struct Counters {
    callbacks: AtomicU64,
    frames: AtomicU64,
    mix_us_sum: AtomicU64,
    mix_us_max: AtomicU64,
    misses: AtomicU64,
    feeds: AtomicU64,
}

/// What the audio callback records when the capture is on: the left channel, and per callback `[first frame, player rpm, feed rpm, speed, gas]`.
#[derive(Default)]
struct Capture {
    on: bool,
    samples: Vec<f32>,
    marks: Vec<f32>,
}

struct Page {
    ctx: AudioContext,
    _node: ScriptProcessorNode,
    _cb: Closure<dyn FnMut(AudioProcessingEvent)>,
    game: GameAudio,
    counters: Arc<Counters>,
    capture: Arc<Mutex<Capture>>,
    /// `[player rpm, feed rpm, speed, gas]` after the last feed, read by the callback for the capture marks.
    live: Arc<Mutex<[f32; 4]>>,
    loops: bool,
}

/// What the worker sent, kept until the context exists.
#[derive(Default)]
struct Pending {
    bank: Option<Vec<u8>>,
    tuning: Option<Tuning>,
    settings: Option<String>,
    events: Vec<(String, Vec<u8>, Vec<u8>)>,
    engine_done: bool,
    events_done: bool,
    notes: Vec<String>,
}

thread_local! {
    static LIMITER: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static PAGE: RefCell<Option<Page>> = const { RefCell::new(None) };
    static PENDING: RefCell<Pending> = RefCell::new(Pending::default());
}

/// Builds the granular engine, its state machine and the event bank once the context and the data are there; an unreadable bank leaves the stand-in.
fn install() {
    PAGE.with(|p| {
        let mut p = p.borrow_mut();
        let Some(p) = p.as_mut() else { return };
        PENDING.with(|q| {
            let mut q = q.borrow_mut();
            let rate = p.ctx.sample_rate() as u32;
            if !q.engine_done {
                if let Some(bytes) = q.bank.clone() {
                    q.engine_done = true;
                    match GrainEngine::from_tonic_bytes(&bytes, rate) {
                        Some(mut e) => {
                            e.tuning = q.tuning.clone().unwrap_or_default();
                            p.game.use_grain_engine(e, "tonic");
                            if let Some(text) = q.settings.clone() {
                                let kv: Vec<(&str, f32)> = text.lines().filter_map(|l| l.split_once('\t')).filter_map(|(k, v)| Some((k, v.parse().ok()?))).collect();
                                let get = |n: &str| kv.iter().rev().find(|(k, _)| *k == n).map(|x| x.1);
                                p.game.use_state_engine(ss_audio::state::update::Engine::new(ss_audio::state::slot::Slot::parse(get)));
                                let n = kv.len();
                                q.notes.push(format!("state engine from {n} settings"));
                            }
                        }
                        None => q.notes.push("tonic bank unreadable".into()),
                    }
                }
            }
            if !q.events_done && !q.events.is_empty() {
                q.events_done = true;
                let mut bank = EventBank::new();
                for (stem, fev, fsb) in std::mem::take(&mut q.events) {
                    if let Err(e) = bank.add_project(&fev).and_then(|_| bank.add_bank(&stem, fsb)) {
                        q.notes.push(format!("{stem}: {e}"));
                    }
                }
                q.notes.push(format!("event bank: {}", bank.projects().join(", ")));
                p.game.use_event_bank(bank);
            }
        });
    });
}

fn bytes_of(v: &JsValue) -> Vec<u8> {
    js_sys::Uint8Array::new(v).to_vec()
}

/// An object message of the worker (`engine`, `events`, `play`); feeds go to [`audio_feed`].
#[wasm_bindgen]
pub fn audio_msg(m: JsValue) {
    match field(&m, "kind").as_string().as_deref() {
        Some("engine") => {
            PENDING.with(|p| {
                let mut p = p.borrow_mut();
                if p.engine_done {
                    return;
                }
                let bank = field(&m, "bank");
                p.bank = (!bank.is_undefined()).then(|| bytes_of(&bank));
                p.tuning = Tuning::from_floats(&js_sys::Float32Array::new(&field(&m, "tuning")).to_vec());
                p.settings = field(&m, "settings").as_string();
            });
        }
        Some("events") => {
            PENDING.with(|p| {
                let mut p = p.borrow_mut();
                if p.events_done {
                    return;
                }
                p.events = js_sys::Array::from(&field(&m, "projects")).iter().map(|e| (js_sys::Reflect::get_u32(&e, 0).ok().and_then(|s| s.as_string()).unwrap_or_default(), bytes_of(&js_sys::Reflect::get_u32(&e, 1).unwrap_or_default()), bytes_of(&js_sys::Reflect::get_u32(&e, 2).unwrap_or_default()))).collect();
            });
        }
        Some("play") => {
            let paths: Vec<String> = js_sys::Array::from(&field(&m, "paths")).iter().filter_map(|v| v.as_string()).collect();
            PAGE.with(|p| {
                if let Some(p) = p.borrow_mut().as_mut() {
                    for path in paths {
                        p.game.play_event(&Feed::default(), &path, 0.0, 1.0, [0.0; 3], None);
                    }
                }
            });
            return;
        }
        _ => return,
    }
    install();
}

fn now_ms() -> f64 {
    web_sys::window().and_then(|w| w.performance()).map_or(0.0, |p| p.now())
}

/// Opt-in output limiter with the DC high-pass (docs/42 section 12); off by default. Effective at the next [`audio_start`], or at once if the audio is running.
#[wasm_bindgen]
pub fn audio_limiter(on: bool) {
    LIMITER.set(on);
    PAGE.with(|p| {
        if let Some(p) = p.borrow().as_ref() {
            p.game.set_limiter(on.then_some(true));
        }
    });
}

/// Creates the context and starts pulling audio. Call it from a user gesture: without one the context stays `suspended` (autoplay policy).
/// Suspends (`true`) or resumes (`false`) the page's audio context, with the game's pause.
#[wasm_bindgen]
pub fn audio_pause(on: bool) {
    PAGE.with(|p| {
        if let Some(pg) = p.borrow().as_ref() {
            let _ = if on { pg.ctx.suspend() } else { pg.ctx.resume() };
        }
    });
}

#[wasm_bindgen]
pub fn audio_start() -> Result<String, JsError> {
    if let Some(s) = PAGE.with(|p| p.borrow().as_ref().map(|p| p.ctx.state())) {
        PAGE.with(|p| p.borrow().as_ref().map(|p| p.ctx.resume()));
        return Ok(format!("already started, state {s:?}"));
    }
    let ctx = AudioContext::new().map_err(|e| JsError::new(&format!("{e:?}")))?;
    let rate = ctx.sample_rate() as u32;
    let mut game = GameAudio::new(rate, SoundSet::stand_ins(rate), Music::default());
    game.stop_loops();
    game.event_log = Some(Vec::new());
    if LIMITER.get() {
        game.enable_limiter(true);
    }
    let mixer = game.mixer.clone();
    let counters = Arc::new(Counters::default());
    let capture = Arc::new(Mutex::new(Capture::default()));
    let live = Arc::new(Mutex::new([0.0f32; 4]));
    let (c, cap, lv) = (counters.clone(), capture.clone(), live.clone());
    let mut stereo = vec![0.0f32; BLOCK as usize * 2];
    let (mut left, mut right) = (vec![0.0f32; BLOCK as usize], vec![0.0f32; BLOCK as usize]);
    let cb = Closure::<dyn FnMut(AudioProcessingEvent)>::new(move |e: AudioProcessingEvent| {
        let t = now_ms();
        let Ok(out) = e.output_buffer() else { return };
        let n = out.length() as usize;
        stereo.resize(n * 2, 0.0);
        match mixer.lock() {
            Ok(mut m) => m.render(&mut stereo),
            Err(_) => stereo.fill(0.0),
        }
        left.resize(n, 0.0);
        right.resize(n, 0.0);
        for (i, f) in stereo.chunks(2).enumerate() {
            left[i] = f[0];
            right[i] = f[1];
        }
        if let Ok(mut k) = cap.lock() {
            if k.on && k.samples.len() < CAPTURE_MAX {
                let at = k.samples.len() as f32;
                let l = lv.lock().map_or([0.0; 4], |l| *l);
                k.marks.extend([at, l[0], l[1], l[2], l[3]]);
                k.samples.extend_from_slice(&left);
            }
        }
        let _ = out.copy_to_channel(&mut left, 0);
        let _ = out.copy_to_channel(&mut right, 1);
        let us = ((now_ms() - t) * 1000.0) as u64;
        c.callbacks.fetch_add(1, Relaxed);
        c.frames.fetch_add(n as u64, Relaxed);
        c.mix_us_sum.fetch_add(us, Relaxed);
        c.mix_us_max.fetch_max(us, Relaxed);
        if us as f64 > n as f64 / rate as f64 * 1e6 {
            c.misses.fetch_add(1, Relaxed);
        }
    });
    let node = ctx.create_script_processor_with_buffer_size_and_number_of_input_channels_and_number_of_output_channels(BLOCK, 1, 2).map_err(|e| JsError::new(&format!("{e:?}")))?;
    node.set_onaudioprocess(Some(cb.as_ref().unchecked_ref()));
    node.connect_with_audio_node(&ctx.destination()).map_err(|e| JsError::new(&format!("{e:?}")))?;
    let _ = ctx.resume();
    let state = format!("{:?}", ctx.state());
    PAGE.with(|p| *p.borrow_mut() = Some(Page { ctx, _node: node, _cb: cb, game, counters, capture, live, loops: false }));
    install();
    Ok(format!("started, {rate} Hz, block {BLOCK}, state {state}"))
}

/// A batch from [`Tx::flush`]; ignored until [`audio_start`] has run.
#[wasm_bindgen]
pub fn audio_feed(batch: &[f32]) {
    PAGE.with(|p| {
        let mut p = p.borrow_mut();
        let Some(p) = p.as_mut() else { return };
        if !p.loops {
            p.game.start_loops();
            p.loops = true;
        }
        let (n, mut at) = (batch.first().map_or(0, |&n| n as usize), 1);
        for _ in 0..n {
            let Some(len) = batch.get(at).map(|&l| l as usize) else { return };
            if let Some(f) = batch.get(at + 1..at + 1 + len).and_then(Feed::unpack) {
                p.game.update(&f);
                p.counters.feeds.fetch_add(1, Relaxed);
                if let Ok(mut l) = p.live.lock() {
                    *l = [p.game.player_rpm(), f.rpm, f.speed_mph, f.gas];
                }
            }
            at += 1 + len;
        }
    });
}

/// Steady render of the car's Tonic bank alone (no state engine, no DSP stage of the page) at `rpm` (0..1) and `load`, 44.1 kHz mono: the
/// browser's counterpart of the `tonic_check` example, for measuring the engine note against the rpm.
#[wasm_bindgen]
pub fn audio_probe(rpm: f32, load: f32, seconds: f32) -> Vec<f32> {
    let Some(bytes) = PENDING.with(|p| p.borrow().bank.clone()) else { return Vec::new() };
    let Some(mut e) = GrainEngine::from_tonic_bytes(&bytes, 44100) else { return Vec::new() };
    e.tuning.master = 0.4;
    let mut out = vec![0.0f32; (seconds * 44100.0) as usize];
    for chunk in out.chunks_mut(735) {
        e.render(rpm, load, chunk);
    }
    out
}

/// Starts or stops recording the mixed output (left channel) and the engine marks; starting clears the previous recording.
#[wasm_bindgen]
pub fn audio_capture(on: bool) {
    PAGE.with(|p| {
        if let Some(p) = p.borrow().as_ref() {
            if let Ok(mut k) = p.capture.lock() {
                if on {
                    k.samples.clear();
                    k.marks.clear();
                }
                k.on = on;
            }
        }
    });
}

/// `(samples, marks)` of the capture, as two flat lists (see [`Capture`]).
#[wasm_bindgen]
pub fn audio_capture_take() -> Vec<js_sys::Float32Array> {
    PAGE.with(|p| match p.borrow().as_ref().and_then(|p| p.capture.lock().ok()) {
        Some(k) => vec![js_sys::Float32Array::from(&k.samples[..]), js_sys::Float32Array::from(&k.marks[..])],
        None => Vec::new(),
    })
}

/// A scripted feed for time `t` seconds (countdown, a drive up the gears, a skid, two impacts), for testing the backend without a level.
#[wasm_bindgen]
pub fn audio_demo_feed(t: f32) -> Vec<f32> {
    use ss_audio::feed::{Impact, ImpactKind};
    let mut f = Feed { countdown: (t < 3.0).then(|| 3 - t as u8), racing: t >= 3.0, ..Feed::default() };
    f.speed_mph = ((t - 3.0).max(0.0) * 25.0).min(130.0);
    f.rpm = 1000.0 + (f.speed_mph % 40.0) / 40.0 * 4900.0;
    f.load = 1.0;
    f.skid = if (4.0..5.0).contains(&t) { 0.8 } else { 0.0 };
    if (6.0..6.02).contains(&t) {
        f.impacts.push(Impact { kind: ImpactKind::Hit, strength: 12.0, slip: 8.0, pan: 0.3 });
    }
    if (7.0..7.02).contains(&t) {
        f.impacts.push(Impact { kind: ImpactKind::Landing, strength: 6.0, slip: 0.0, pan: 0.0 });
    }
    let p = f.pack();
    let mut v = vec![1.0, p.len() as f32];
    v.extend(p);
    v
}

/// Context state and callback counters as JSON.
#[wasm_bindgen]
pub fn audio_stats() -> String {
    PAGE.with(|p| match p.borrow().as_ref() {
        None => "{\"started\":false}".into(),
        Some(p) => {
            let c = &p.counters;
            let cb = c.callbacks.load(Relaxed);
            format!(
                "{{\"started\":true,\"state\":\"{:?}\",\"sample_rate\":{},\"block\":{BLOCK},\"callbacks\":{cb},\"frames\":{},\"mix_us_mean\":{:.1},\"mix_us_max\":{},\"deadline_misses\":{},\"feeds\":{},\"updates\":{},\"cues\":{:?},\"engine\":\"{}\",\"events\":{},\"player_rpm\":{:.3},\"notes\":{:?},\"event_miss\":{},\"event_paths\":{:?}}}",
                p.ctx.state(),
                p.ctx.sample_rate(),
                c.frames.load(Relaxed),
                c.mix_us_sum.load(Relaxed) as f64 / cb.max(1) as f64,
                c.mix_us_max.load(Relaxed),
                c.misses.load(Relaxed),
                c.feeds.load(Relaxed),
                p.game.stats.updates,
                p.game.stats.played,
                if PENDING.with(|q| q.borrow().engine_done) { "tonic" } else { "stand-in" },
                p.game.event_bank().is_some(),
                p.game.player_rpm(),
                PENDING.with(|q| q.borrow().notes.clone()),
                p.game.event_bank().map_or(0, |b| b.misses.len()),
                {
                    let mut n: std::collections::BTreeMap<&str, usize> = Default::default();
                    p.game.event_log.iter().flatten().for_each(|e| *n.entry(e.path.as_str()).or_default() += 1);
                    n
                }
            )
        }
    })
}
