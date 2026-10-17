#![cfg(target_arch = "wasm32")]
#![forbid(unsafe_code)]

use std::{cell::RefCell, ops::Range, rc::Rc};

mod touch;

use ss_display::{Caps, PresentMode, RateSetting};
use ss_engine::{Storage, StorageError};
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

fn raf(cb: &Closure<dyn FnMut(f64)>) {
    web_sys::window().unwrap().request_animation_frame(cb.as_ref().unchecked_ref()).unwrap();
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
    let caps = Caps { monitor_mhz: (refresh_mhz > 0).then_some(refresh_mhz), variable_refresh: false, modes: vec![PresentMode::Fifo] };
    Ok(ss_display::plan(RateSetting::parse(setting).map_err(|e| JsError::new(&e))?, &caps).describe())
}
