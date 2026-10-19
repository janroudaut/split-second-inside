//! Sound in the browser (docs/42 section 5.5). The simulation runs in a worker, which has no `AudioContext`, so the worker side ([`Tx`])
//! turns each tick into an `ss_audio::feed::Feed` and broadcasts it, and the page side (`audio_*` exports) owns the context: a
//! `ScriptProcessorNode` pulls blocks from `ss_audio::game::GameAudio`. The FMOD banks are not in the four archives the page receives,
//! so the sounds are synthesised stand-ins, except the engine: the worker also sends the car's Tonic bank (`Uint8Array`, preceded by
//! a tuning message whose first float is -1) and the page plays the granular engine from it (docs/42 section 6.5).
use std::cell::RefCell;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::Arc;
use ss_audio::feed::Feed;
use ss_audio::game::{GameAudio, SoundSet};
use ss_audio::grain::{GrainEngine, Tuning};
use ss_audio::music::Music;
use ss_sandbox::audio::Feeder;
use ss_sandbox::{Archives, Session};
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::{AudioContext, AudioProcessingEvent, BroadcastChannel, ScriptProcessorNode};

pub const CHANNEL: &str = "ss-audio";
const BLOCK: u32 = 2048;
/// The page may open its context after the worker started, so the bank is sent again every 300 ticks, 12 times at most.
const BANK_EVERY: u32 = 300;
const BANK_SENDS: u32 = 12;

/// Worker side: one feed per tick, sent as one `Float32Array` per update: `[n, len_0, feed_0..., len_1, feed_1...]`.
pub(crate) struct Tx {
    feeder: Feeder,
    chan: Option<BroadcastChannel>,
    batch: Vec<f32>,
    n: u32,
    ticks: u32,
    sent: u32,
}

impl Tx {
    pub(crate) fn new(a: &Archives, car: &str) -> Tx {
        Tx { feeder: Feeder::new(a, car), chan: BroadcastChannel::new(CHANNEL).ok(), batch: vec![0.0], n: 0, ticks: 0, sent: 0 }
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
        if let (Some(t), Some(c)) = (&self.feeder.tonic, &self.chan) {
            if self.sent < BANK_SENDS && self.ticks % BANK_EVERY == 0 {
                let mut m = vec![-1.0];
                m.extend(self.feeder.tuning.to_floats());
                let _ = c.post_message(&js_sys::Float32Array::from(&m[..]));
                let _ = c.post_message(&js_sys::Uint8Array::from(&t.bytes[..]));
                self.sent += 1;
            }
        }
        self.ticks += 1;
        if self.n > 0 {
            self.batch[0] = self.n as f32;
            if let Some(c) = &self.chan {
                let _ = c.post_message(&js_sys::Float32Array::from(&self.batch[..]));
            }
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

struct Page {
    ctx: AudioContext,
    _node: ScriptProcessorNode,
    _cb: Closure<dyn FnMut(AudioProcessingEvent)>,
    game: GameAudio,
    counters: Arc<Counters>,
}

/// What the worker sent for the engine, kept until the context exists.
#[derive(Default)]
struct Pending {
    bank: Option<Vec<u8>>,
    tuning: Option<Tuning>,
    installed: bool,
}

thread_local! {
    static PAGE: RefCell<Option<Page>> = const { RefCell::new(None) };
    static PENDING: RefCell<Pending> = RefCell::new(Pending::default());
}

/// Builds the granular engine once both the context and the bank are there; an unreadable bank leaves the stand-in.
fn install_engine() {
    let Some((bytes, tuning)) = PENDING.with(|p| {
        let p = p.borrow();
        (!p.installed).then(|| p.bank.clone().map(|b| (b, p.tuning.clone().unwrap_or_default()))).flatten()
    }) else {
        return;
    };
    let done = PAGE.with(|p| {
        let mut p = p.borrow_mut();
        let Some(p) = p.as_mut() else { return false };
        let rate = p.ctx.sample_rate() as u32;
        if let Some(mut e) = GrainEngine::from_tonic_bytes(&bytes, rate) {
            e.tuning = tuning;
            p.game.use_grain_engine(e, "tonic");
        }
        true
    });
    if done {
        PENDING.with(|p| p.borrow_mut().installed = true);
    }
}

/// The car's Tonic bank (`Audio/Tonic/_OutputFiles/<car>.tonic`) from the worker; later copies are ignored.
#[wasm_bindgen]
pub fn audio_bank(bytes: &[u8]) {
    PENDING.with(|p| {
        let mut p = p.borrow_mut();
        if !p.installed {
            p.bank = Some(bytes.to_vec());
        }
    });
    install_engine();
}

fn now_ms() -> f64 {
    web_sys::window().and_then(|w| w.performance()).map_or(0.0, |p| p.now())
}

/// Creates the context and starts pulling audio. Call it from a user gesture: without one the context stays `suspended` (autoplay policy).
#[wasm_bindgen]
pub fn audio_start() -> Result<String, JsError> {
    if let Some(s) = PAGE.with(|p| p.borrow().as_ref().map(|p| p.ctx.state())) {
        PAGE.with(|p| p.borrow().as_ref().map(|p| p.ctx.resume()));
        return Ok(format!("already started, state {s:?}"));
    }
    let ctx = AudioContext::new().map_err(|e| JsError::new(&format!("{e:?}")))?;
    let rate = ctx.sample_rate() as u32;
    let game = GameAudio::new(rate, SoundSet::stand_ins(rate), Music::default());
    let mixer = game.mixer.clone();
    let counters = Arc::new(Counters::default());
    let c = counters.clone();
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
    PAGE.with(|p| *p.borrow_mut() = Some(Page { ctx, _node: node, _cb: cb, game, counters }));
    install_engine();
    Ok(format!("started, {rate} Hz, block {BLOCK}, state {state}"))
}

/// A batch from [`Tx::flush`]; ignored until [`audio_start`] has run.
#[wasm_bindgen]
pub fn audio_feed(batch: &[f32]) {
    if batch.first().is_some_and(|&n| n < 0.0) {
        PENDING.with(|p| p.borrow_mut().tuning = Tuning::from_floats(&batch[1..]));
        return;
    }
    PAGE.with(|p| {
        let mut p = p.borrow_mut();
        let Some(p) = p.as_mut() else { return };
        let (n, mut at) = (batch.first().map_or(0, |&n| n as usize), 1);
        for _ in 0..n {
            let Some(len) = batch.get(at).map(|&l| l as usize) else { return };
            if let Some(f) = batch.get(at + 1..at + 1 + len).and_then(Feed::unpack) {
                p.game.update(&f);
                p.counters.feeds.fetch_add(1, Relaxed);
            }
            at += 1 + len;
        }
    });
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
                "{{\"started\":true,\"state\":\"{:?}\",\"sample_rate\":{},\"block\":{BLOCK},\"callbacks\":{cb},\"frames\":{},\"mix_us_mean\":{:.1},\"mix_us_max\":{},\"deadline_misses\":{},\"feeds\":{},\"updates\":{},\"cues\":{:?},\"engine\":\"{}\"}}",
                p.ctx.state(),
                p.ctx.sample_rate(),
                c.frames.load(Relaxed),
                c.mix_us_sum.load(Relaxed) as f64 / cb.max(1) as f64,
                c.mix_us_max.load(Relaxed),
                c.misses.load(Relaxed),
                c.feeds.load(Relaxed),
                p.game.stats.updates,
                p.game.stats.played,
                if PENDING.with(|q| q.borrow().installed) { "tonic" } else { "stand-in" }
            )
        }
    })
}
