#![cfg(target_arch = "wasm32")]
#![forbid(unsafe_code)]

use std::{cell::RefCell, ops::Range, rc::Rc};

mod audio; // audio
mod lap;
mod menu;
mod settings;
mod touch;

use ss_display::{Caps, Pacer, Pacing, PresentMode, RateSetting};
use ss_engine::{Input, InputState, Storage, StorageError};
use ss_game::{DisplayHost, DisplayLoop, DisplayRate, clock::TICK_RATE_MAX};
use ss_render::{Renderer, wgpu};
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::JsFuture;
use web_sys::{Blob, File, HtmlCanvasElement};


/// Files picked by the user (`<input type=file>` or File System Access API), read via `Blob.slice`.
pub struct BlobStorage(pub Vec<File>);

impl Storage for BlobStorage {
    async fn read_range(&self, name: &str, range: Range<u64>) -> Result<Vec<u8>, StorageError> {
        let err = |e: JsValue| StorageError(format!("{name}: {e:?}"));
        let file = self.0.iter().find(|f| f.name() == name).ok_or_else(|| StorageError(format!("{name}: absent")))?;
        let part: Blob = file.slice_with_f64_and_f64(range.start as f64, range.end as f64).map_err(err)?;
        let buf = JsFuture::from(part.array_buffer()).await.map_err(err)?;
        Ok(js_sys::Uint8Array::new(&buf).to_vec())
    }
}

thread_local! {
    static RENDERER: RefCell<Option<Renderer>> = const { RefCell::new(None) };
}

#[wasm_bindgen]
pub async fn start(canvas: HtmlCanvasElement) -> Result<(), JsError> {
    let instance = wgpu::Instance::default();
    let (w, h) = (canvas.width(), canvas.height());
    let surface = instance.create_surface(wgpu::SurfaceTarget::Canvas(canvas)).map_err(|e| JsError::new(&format!("surface: {e}")))?;
    let adapter = instance
        .request_adapter(&wgpu::RequestAdapterOptions { compatible_surface: Some(&surface), power_preference: wgpu::PowerPreference::HighPerformance, ..Default::default() })
        .await
        .map_err(|e| JsError::new(&format!("no GPU adapter: {e}")))?;
    let mut renderer = Renderer::from_adapter(&adapter, surface, w, h, None).await.map_err(|e| JsError::new(&e.0))?;
    renderer.render();
    RENDERER.with(|r| *r.borrow_mut() = Some(renderer));
    Ok(())
}

#[wasm_bindgen]
pub fn resize(width: u32, height: u32) {
    RENDERER.with(|r| {
        if let Some(r) = r.borrow_mut().as_mut() {
            r.resize(width, height);
            r.render();
        }
    });
}

/// `requestAnimationFrame` of the page, or of the dedicated worker that owns an `OffscreenCanvas`.
fn raf(cb: &Closure<dyn FnMut(f64)>) {
    let f = cb.as_ref().unchecked_ref();
    match web_sys::window() {
        Some(w) => w.request_animation_frame(f),
        None => js_sys::global().unchecked_into::<web_sys::DedicatedWorkerGlobalScope>().request_animation_frame(f),
    }
    .unwrap();
}

/// Measured `requestAnimationFrame` cadence in mHz over 30 frames; 0 when it cannot be estimated.
/// A throttled tab or a battery-saver browser reports its own cap, which is the effective maximum there.
#[wasm_bindgen]
pub async fn measure_refresh_mhz() -> u32 {
    let ts = Rc::new(RefCell::new(Vec::<f64>::new()));
    let ts2 = ts.clone();
    let promise = js_sys::Promise::new(&mut |resolve, _| {
        let slot: Rc<RefCell<Option<Closure<dyn FnMut(f64)>>>> = Rc::default();
        let (slot2, ts) = (slot.clone(), ts2.clone());
        *slot.borrow_mut() = Some(Closure::new(move |t: f64| {
            ts.borrow_mut().push(t);
            if ts.borrow().len() >= 30 {
                resolve.call0(&JsValue::NULL).unwrap();
                slot2.borrow_mut().take();
            } else {
                raf(slot2.borrow().as_ref().unwrap());
            }
        }));
        raf(slot.borrow().as_ref().unwrap());
    });
    let _ = JsFuture::from(promise).await;
    let mhz = ss_display::refresh_mhz_from_timestamps(&ts.borrow());
    mhz.unwrap_or(0)
}

/// Display plan for a setting (`original`, `match`, `uncapped` or Hz) and a measured refresh rate (0 = unknown).
/// The browser only exposes FIFO presentation, so the cap is the measured cadence.
#[wasm_bindgen]
pub fn display_plan(setting: &str, refresh_mhz: u32) -> Result<String, JsError> {
    Ok(ss_display::plan(RateSetting::parse(setting).map_err(|e| JsError::new(&e))?, &web_caps(refresh_mhz)).describe())
}

/// Rates for a settings menu on a monitor of `refresh_mhz` (0 = unknown), see `ss_display::offered_rates`.
#[wasm_bindgen]
pub fn offered_rates(refresh_mhz: u32) -> Vec<f64> {
    ss_display::offered_rates(&web_caps(refresh_mhz))
}

fn web_caps(refresh_mhz: u32) -> Caps {
    Caps { monitor_mhz: (refresh_mhz > 0).then_some(refresh_mhz), variable_refresh: false, modes: vec![PresentMode::Fifo] }
}

struct Host {
    gilrs: Option<ss_pad::Gilrs>,
    state: InputState,
    ticks: u64,
}

impl DisplayHost for Host {
    fn sleep_ms(&mut self, _: u32) {}

    fn pump(&mut self) {
        if let Some(g) = &mut self.gilrs {
            touch::with_input(|i| ss_pad::pump(g, i));
        }
    }

    fn update(&mut self, ticks: u32) {
        self.ticks += u64::from(ticks);
        self.state = touch::with_input(|i| i.poll());
    }

    fn render(&mut self, _alpha: f32) {
        RENDERER.with(|r| {
            if let Some(r) = r.borrow_mut().as_mut() {
                r.render();
            }
        });
    }
}

struct Loop<H = Host> {
    caps: Caps,
    dloop: DisplayLoop,
    pacer: Option<(Pacer, f64)>,
    due: f64,
    last: Option<f64>,
    frames: u64,
    host: H,
}

impl<H: DisplayHost> Loop<H> {
    fn apply(&mut self, setting: RateSetting) -> String {
        let plan = ss_display::plan(setting, &self.caps);
        self.dloop = DisplayLoop::new(DisplayRate::for_target(plan.target_hz));
        self.pacer = match plan.pacing {
            Pacing::Timer { period_s, .. } => Some((Pacer::new(period_s), self.caps.monitor_mhz.map_or(0.004, |m| 0.5e3 / f64::from(m)))),
            _ => None,
        };
        plan.describe()
    }

    /// `t` in seconds, from `requestAnimationFrame`. A timer plan skips callbacks until half a monitor period before its deadline.
    fn step(&mut self, t: f64) {
        if let Some((pacer, tol)) = &mut self.pacer {
            if t + *tol < self.due {
                return;
            }
            self.due = pacer.next_deadline(t);
        }
        let dt = self.last.map_or(0.0, |p| t - p);
        self.last = Some(t);
        self.dloop.frame(dt as f32, TICK_RATE_MAX, &mut self.host);
        self.frames += 1;
    }
}

thread_local! {
    static LOOP: RefCell<Option<Loop>> = const { RefCell::new(None) };
}

/// Starts the `requestAnimationFrame` loop after `start`: fixed 1/60 s ticks, interpolated display, gamepad and touch input.
/// Returns the plan description. `setting` is `original`, `match`, `uncapped` or Hz.
#[wasm_bindgen]
pub async fn start_loop(setting: &str) -> Result<String, JsError> {
    let setting = RateSetting::parse(setting).map_err(|e| JsError::new(&e))?;
    let mhz = measure_refresh_mhz().await;
    let gilrs = ss_pad::open().map_err(|e| web_sys::console::warn_1(&format!("no gamepad backend: {e}").into())).ok();
    let mut state = Loop { caps: web_caps(mhz), dloop: DisplayLoop::default(), pacer: None, due: 0.0, last: None, frames: 0, host: Host { gilrs, state: InputState::default(), ticks: 0 } };
    let plan = state.apply(setting);
    LOOP.with(|l| *l.borrow_mut() = Some(state));
    let slot: Rc<RefCell<Option<Closure<dyn FnMut(f64)>>>> = Rc::default();
    let again = slot.clone();
    *slot.borrow_mut() = Some(Closure::new(move |t_ms: f64| {
        LOOP.with(|l| l.borrow_mut().as_mut().map(|l| l.step(t_ms / 1e3)));
        raf(again.borrow().as_ref().unwrap());
    }));
    raf(slot.borrow().as_ref().unwrap());
    std::mem::forget(slot);
    Ok(plan)
}

/// Applies a new display-rate setting to the running loop (settings menu hook); returns the plan description.
#[wasm_bindgen]
pub fn set_display_rate(setting: &str) -> Result<String, JsError> {
    let setting = RateSetting::parse(setting).map_err(|e| JsError::new(&e))?;
    LOOP.with(|l| l.borrow_mut().as_mut().map(|l| l.apply(setting))).ok_or_else(|| JsError::new("loop not started"))
}

/// `frames=<n> ticks=<n>` since `start_loop`, for the browser harness.
#[wasm_bindgen]
pub fn loop_stats() -> String {
    LOOP.with(|l| l.borrow().as_ref().map_or("not started".into(), |l| format!("frames={} ticks={}", l.frames, l.host.ticks)))
}
