//! Menu phase of the worker (docs/45 section 10): the CPU menu of `ss-sandbox` (title, main menu, quick play, settings) drawn by the overlay
//! pass on the `OffscreenCanvas`, until a race is picked; then the same `launch` as `lap_start` takes the renderer over.
//! Keys come from the page (`lap_menu_key`), pads from the snapshot (`lap_input`); settings are stored through the page (`PostStorage`).
use std::cell::RefCell;

use js_sys::Array;
use ss_engine::{Pad, button};
use ss_game::{DisplayHost, DisplayLoop};
use ss_render::Renderer;
use ss_sandbox::menu::{MenuLayer, TRACKS};
use ss_sandbox::Options;
use ss_settings::{Key, Raw, RawEvent};
use wasm_bindgen::prelude::*;
use web_sys::{File, OffscreenCanvas};

use super::lap::{BlobArk, gpu, hook, launch, now_ms, say, scope};
use super::settings::PostStorage;
use ss_sandbox::menu::MenuLayer as Layer;
use super::{Loop, measure_refresh_mhz, raf, web_caps};

const KEYBOARD_PAD: u32 = 1000;

/// The levels of the menu whose three archives were picked.
fn available_levels(names: &[String]) -> Vec<&'static str> {
    let has = |n: String| names.iter().any(|x| *x == n);
    TRACKS.iter().map(|t| t.0).filter(|l| has(format!("{l}.ark")) && has(format!("{l}.static.ark")) && has(format!("{l}.stream.ark"))).collect()
}

fn find(files: &[File], name: &str) -> Result<File, String> {
    files.iter().find(|f| f.name() == name).cloned().ok_or_else(|| format!("{name} was not picked"))
}

struct MenuHost {
    menu: MenuLayer,
    renderer: Renderer,
    resident: BlobArk,
    files: Vec<File>,
    rate: ss_display::RateSetting,
    pads: Vec<Pad>,
    prev: Pad,
    picked: Option<ss_frontend::flow::Selection>,
    frames: u64,
}

impl MenuHost {
    /// Edges of the first pad as menu keys: stick or d-pad move, A accepts, B goes back.
    fn pad_keys(&mut self) {
        let now = self.pads.iter().find(|p| **p != Pad::default()).copied().unwrap_or_default();
        let (p, n) = (self.prev, now);
        let edge = |was: bool, is: bool| is && !was;
        let dir = |p: &Pad| [p.left[1] > 0.5 || p.buttons & button::UP != 0, p.left[1] < -0.5 || p.buttons & button::DOWN != 0, p.left[0] < -0.5 || p.buttons & button::LEFT != 0, p.left[0] > 0.5 || p.buttons & button::RIGHT != 0];
        for ((was, is), k) in dir(&p).into_iter().zip(dir(&n)).zip([Key::Up, Key::Down, Key::Left, Key::Right]) {
            if edge(was, is) {
                self.menu.menu.key(k);
            }
        }
        for (m, k) in [(button::A, Key::Accept), (button::B, Key::Back)] {
            if edge(p.buttons & m != 0, n.buttons & m != 0) {
                self.menu.menu.key(k);
            }
        }
        self.prev = now;
    }
}

impl DisplayHost for MenuHost {
    fn sleep_ms(&mut self, _: u32) {}

    fn pump(&mut self) {}

    fn update(&mut self, ticks: u32) {
        self.pad_keys();
        self.menu.menu.update(f64::from(ticks) / 60.0);
        if self.picked.is_none() {
            self.picked = self.menu.menu.selection();
        }
        if self.menu.menu.quit() {
            say("stage", "menu: quit chosen (a page has nothing to quit)");
        }
    }

    fn render(&mut self, _alpha: f32) {
        self.frames += 1;
        let m = &mut self.menu;
        let size = self.renderer.size();
        self.renderer.render_with(|d, q, view| m.draw(d, q, view, size, 0.0));
    }
}

thread_local! {
    static MENU: RefCell<Option<Loop<MenuHost>>> = const { RefCell::new(None) };
}

/// Worker: opens `resident.ark`, the GPU and the menu over the picked `files` (any number of the game's archives); `settings` is the stored
/// settings text of the page, `lang` the `LANG` number of the original (1 English, 2 French...), `setting` a display-rate override ("" = the settings').
/// Returns when the menu is on screen; the race starts later from the menu and ends with a `started` message.
#[wasm_bindgen]
pub async fn lap_menu_start(canvas: OffscreenCanvas, files: Array, bc: bool, setting: String, backend: String, lang: u32, settings: String, profile: String) -> Result<String, JsError> {
    hook();
    let t0 = now_ms();
    let fail = |e: String| JsError::new(&e);
    let files: Vec<File> = files.iter().filter_map(|f| f.dyn_into::<File>().ok()).collect();
    let names: Vec<String> = files.iter().map(File::name).collect();
    let levels = available_levels(&names);
    if levels.is_empty() {
        return Err(fail(format!("no level has its three archives among {} files", files.len())));
    }
    let mut resident = BlobArk::open(find(&files, "resident.ark").map_err(fail)?).map_err(fail)?;
    resident.scan_prefixes().ok_or_else(|| fail("resident.ark: prefix scan failed".into()))?;
    let renderer = gpu(canvas, bc, &backend).await?;
    say("stage", &format!("menu gpu: {:?}", renderer.adapter_info));
    let mhz = measure_refresh_mhz().await;
    let storage = PostStorage(RefCell::new((!settings.is_empty()).then_some(settings)), "settings");
    let (stored, warnings) = ss_settings::screen::load(&storage);
    for w in warnings {
        say("stage", &format!("settings: {w}"));
    }
    let rate = if setting.is_empty() { stored.display.rate } else { ss_display::RateSetting::parse(&setting).map_err(fail)? };
    let env = ss_settings::Env { caps: web_caps(mhz), ..Default::default() };
    let lang = ss_frontend::screens::Language::from_lang(lang);
    let mut menu = MenuLayer::with_tracks(renderer.device(), renderer.format(), &resident, lang, stored, env, Box::new(storage), &|t| levels.contains(&t)).map_err(fail)?;
    let store = PostStorage(RefCell::new((!profile.is_empty()).then_some(profile)), "profile");
    match menu.attach_career(&resident, Box::new(store), None) {
        Ok(w) => w.iter().for_each(|w| say("stage", &format!("profile: {w}"))),
        Err(e) => say("stage", &format!("no career: {e}")),
    }
    let host = MenuHost { menu, renderer, resident, files, rate, pads: Vec::new(), prev: Pad::default(), picked: None, frames: 0 };
    let mut lp = Loop { caps: web_caps(mhz), dloop: DisplayLoop::default(), pacer: None, due: 0.0, last: None, frames: 0, host };
    let plan = lp.apply(rate);
    MENU.with(|m| *m.borrow_mut() = Some(lp));
    spin();
    Ok(format!("{{\"levels\":{levels:?},\"plan\":{plan:?},\"menu_ms\":{:.0}}}", now_ms() - t0))
}

/// The menu's frame loop; when a race is picked it hands the renderer to `launch` and stops itself.
fn spin() {
    let slot: std::rc::Rc<RefCell<Option<Closure<dyn FnMut(f64)>>>> = Default::default();
    let again = slot.clone();
    *slot.borrow_mut() = Some(Closure::new(move |t_ms: f64| {
        let picked = MENU.with(|m| {
            let mut m = m.borrow_mut();
            let l = m.as_mut()?;
            l.step(t_ms / 1e3);
            l.host.picked.take()?;
            m.take()
        });
        match picked {
            Some(lp) => wasm_bindgen_futures::spawn_local(start_race(lp.host)),
            None if MENU.with(|m| m.borrow().is_some()) => raf(again.borrow().as_ref().unwrap()),
            None => {}
        }
    }));
    raf(slot.borrow().as_ref().unwrap());
    std::mem::forget(slot);
}

thread_local! {
    /// The menu layer and season event of the race being started, for the result hook of `LapHost`.
    static PENDING: RefCell<Option<(Layer, (usize, usize))>> = const { RefCell::new(None) };
}

pub(crate) fn take_pending() -> Option<(Layer, (usize, usize))> {
    PENDING.with(|p| p.borrow_mut().take())
}

async fn start_race(h: MenuHost) {
    let sel = h.menu.menu.selection();
    if let Some(ev) = sel.as_ref().and_then(|s| s.event) {
        PENDING.with(|p| *p.borrow_mut() = Some((h.menu, ev)));
    }
    let res = async {
        let sel = sel.ok_or("no selection")?;
        let t0 = now_ms();
        let main = BlobArk::open(find(&h.files, &format!("{}.ark", sel.track))?)?;
        let statics = BlobArk::open(find(&h.files, &format!("{}.static.ark", sel.track))?)?;
        let stream = BlobArk::open(find(&h.files, &format!("{}.stream.ark", sel.track))?)?;
        let t1 = now_ms();
        say("stage", &format!("race {} {}: tables {:.0} ms", sel.track, sel.car, t1 - t0));
        let options = Options { level: sel.track, car: sel.car, race: true, ..Options::default() };
        launch(h.renderer, [&h.resident, &main, &statics, &stream], &options, h.rate, [t0, t1, t1]).await.map_err(|e| format!("{e:?}"))
    }
    .await;
    let m = js_sys::Object::new();
    let _ = js_sys::Reflect::set(&m, &"type".into(), &if res.is_ok() { "started" } else { "error" }.into());
    let _ = js_sys::Reflect::set(&m, &"stats".into(), &res.clone().unwrap_or_default().into());
    let _ = js_sys::Reflect::set(&m, &"text".into(), &res.err().unwrap_or_default().into());
    let _ = scope().post_message(&m);
}

/// Pad snapshot of the page (7 floats per pad), called by `lap_input`.
pub(crate) fn input(pads: &[f32]) {
    MENU.with(|m| {
        if let Some(l) = m.borrow_mut().as_mut() {
            l.host.pads = pads.chunks_exact(7).map(|c| Pad { buttons: c[0] as u32, left: [c[1], c[2]], right: [c[3], c[4]], triggers: [c[5], c[6]] }).collect();
        }
    });
}

pub(crate) fn resize(w: u32, h: u32) {
    MENU.with(|m| {
        if let Some(l) = m.borrow_mut().as_mut() {
            l.host.renderer.resize(w, h);
        }
    });
}

pub(crate) fn stats() -> String {
    MENU.with(|m| match m.borrow().as_ref() {
        Some(l) => {
            let (w, h) = l.host.renderer.size();
            format!("{{\"phase\":\"menu\",\"frames\":{},\"canvas\":[{w},{h}],\"stage\":\"{:?}\"}}", l.host.frames, l.host.menu.menu.flow.stage)
        }
        None => "{}".into(),
    })
}

/// Worker: a DOM key code (`ArrowUp`, `Enter`, `KeyA`...) for the menu. Arrows or WASD move, Enter, NumpadEnter or Space accept, Escape goes back;
/// while a rebind runs every key is offered to it as a raw key.
#[wasm_bindgen]
pub fn lap_menu_key(code: &str, down: bool) {
    MENU.with(|m| {
        let mut m = m.borrow_mut();
        let Some(l) = m.as_mut() else { return };
        let menu = &mut l.host.menu.menu;
        let key = match code {
            "ArrowUp" | "KeyW" => Some(Key::Up),
            "ArrowDown" | "KeyS" => Some(Key::Down),
            "ArrowLeft" | "KeyA" => Some(Key::Left),
            "ArrowRight" | "KeyD" => Some(Key::Right),
            "Enter" | "NumpadEnter" | "Space" => Some(Key::Accept),
            "Escape" => Some(Key::Back),
            _ => None,
        };
        if !menu.learning() || key.is_none() {
            menu.raw(&RawEvent { pad: KEYBOARD_PAD, control: Raw::Key(code.to_string()), value: f32::from(down) });
        }
        if let (Some(k), true) = (key, down) {
            menu.key(k);
        }
    });
}
