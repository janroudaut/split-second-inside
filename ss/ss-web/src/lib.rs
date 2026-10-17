#![cfg(target_arch = "wasm32")]
#![forbid(unsafe_code)]

use std::{cell::RefCell, ops::Range};

mod touch;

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
    let mut renderer = Renderer::new(&instance, surface, w, h).await.map_err(|e| JsError::new(&e.0))?;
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
