//! Settings storage in the browser (docs/47 section 7.2). The page owns `localStorage`; the worker has none, so it keeps the text the page
//! gave it at start and posts every store back to the page, which writes it.
use ss_settings::storage::FILE_NAME;
use ss_settings::{Settings, Storage};
use wasm_bindgen::prelude::*;

/// `localStorage` key of the port profile (docs/49).
pub const PROFILE_KEY: &str = "split-second-port-profile.ini";

fn local() -> Result<web_sys::Storage, String> {
    web_sys::window().ok_or("no window")?.local_storage().map_err(|e| format!("localStorage: {e:?}"))?.ok_or_else(|| "localStorage is unavailable".to_string())
}

/// The settings file as text in `localStorage` under the file's own name.
pub struct LocalStorage;

impl Storage for LocalStorage {
    fn load(&self) -> Option<String> {
        local().ok()?.get_item(FILE_NAME).ok().flatten()
    }

    fn store(&mut self, text: &str) -> Result<(), String> {
        local()?.set_item(FILE_NAME, text).map_err(|e| format!("localStorage: {e:?}"))
    }
}

/// Worker side: `text` is what the page loaded; a store updates it and posts `{type: <kind>, text}` to the page (`kind` is "settings" or "profile").
pub struct PostStorage(pub std::cell::RefCell<Option<String>>, pub &'static str);

impl Storage for PostStorage {
    fn load(&self) -> Option<String> {
        self.0.borrow().clone()
    }

    fn store(&mut self, text: &str) -> Result<(), String> {
        *self.0.borrow_mut() = Some(text.to_string());
        let m = js_sys::Object::new();
        let _ = js_sys::Reflect::set(&m, &"type".into(), &self.1.into());
        let _ = js_sys::Reflect::set(&m, &"text".into(), &text.into());
        js_sys::global().unchecked_into::<web_sys::DedicatedWorkerGlobalScope>().post_message(&m).map_err(|e| format!("post: {e:?}"))
    }
}

/// Page: the stored settings text (empty when nothing was stored or `localStorage` is blocked).
#[wasm_bindgen]
pub fn settings_load() -> String {
    LocalStorage.load().unwrap_or_default()
}

/// Page: stores the text the worker posted; returns an error message, empty on success.
#[wasm_bindgen]
pub fn settings_save(text: &str) -> String {
    LocalStorage.store(text).err().unwrap_or_default()
}

/// Page: the stored profile text (empty when nothing was stored or `localStorage` is blocked).
#[wasm_bindgen]
pub fn profile_load() -> String {
    local().ok().and_then(|l| l.get_item(PROFILE_KEY).ok().flatten()).unwrap_or_default()
}

/// Page: stores the profile text the worker posted; returns an error message, empty on success.
#[wasm_bindgen]
pub fn profile_save(text: &str) -> String {
    local().and_then(|l| l.set_item(PROFILE_KEY, text).map_err(|e| format!("localStorage: {e:?}"))).err().unwrap_or_default()
}

/// Settings parsed from `localStorage`, defaults when absent or unparsable.
pub fn current() -> Settings {
    Settings::parse(&settings_load()).0
}
