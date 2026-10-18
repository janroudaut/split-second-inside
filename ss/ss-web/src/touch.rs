use std::cell::RefCell;
use std::f64::consts::TAU;

use ss_engine::{Control, EventInput, Input, InputOptions, Insets, LayoutOptions, PadAxis, PadEvent, Shape, StickMode, TouchPad, button};
use ss_settings::{TouchMode, TouchSettings};
use wasm_bindgen::prelude::*;
use web_sys::{CanvasRenderingContext2d, Event, EventTarget, HtmlCanvasElement, HtmlElement, PointerEvent, Window};

struct Ui {
    canvas: HtmlCanvasElement,
    ctx: CanvasRenderingContext2d,
    pad: TouchPad,
    forced: bool,
    coarse: bool,
    gamepads: i32,
    visible: bool,
    haptics: bool,
    opts: TouchSettings,
}

thread_local! {
    static UI: RefCell<Option<Ui>> = const { RefCell::new(None) };
    static INPUT: RefCell<EventInput> = RefCell::new(EventInput::new(InputOptions::default()));
}

/// Shared pad input: touch overlay and gamepad events end up in the same `EventInput`.
pub(crate) fn with_input<R>(f: impl FnOnce(&mut EventInput) -> R) -> R {
    INPUT.with(|i| f(&mut i.borrow_mut()))
}

fn with_ui(f: impl FnOnce(&mut Ui)) {
    UI.with(|u| {
        if let Some(ui) = u.borrow_mut().as_mut() {
            f(ui)
        }
    });
}

fn listen(target: &EventTarget, name: &str, f: impl FnMut(Event) + 'static) {
    let cb = Closure::<dyn FnMut(Event)>::new(f);
    target.add_event_listener_with_callback(name, cb.as_ref().unchecked_ref()).expect("add_event_listener");
    cb.forget();
}

fn window() -> Window {
    web_sys::window().expect("window")
}

/// Safe-area insets in CSS pixels; non-zero only when the page uses `viewport-fit=cover`.
fn read_insets(w: &Window) -> Insets {
    let doc = w.document().expect("document");
    let probe: HtmlElement = doc.create_element("div").expect("div").unchecked_into();
    let _ = probe.set_attribute(
        "style",
        "position:fixed;visibility:hidden;padding:env(safe-area-inset-top) env(safe-area-inset-right) env(safe-area-inset-bottom) env(safe-area-inset-left)",
    );
    let _ = doc.body().expect("body").append_child(&probe);
    let px = |side: &str| {
        let style = w.get_computed_style(&probe).ok().flatten();
        style.and_then(|s| s.get_property_value(&format!("padding-{side}")).ok()).and_then(|v| v.trim_end_matches("px").parse().ok()).unwrap_or(0.0)
    };
    let insets = Insets { left: px("left"), top: px("top"), right: px("right"), bottom: px("bottom") };
    probe.remove();
    insets
}

fn viewport(w: &Window) -> (f32, f32) {
    let n = |v: Result<JsValue, JsValue>| v.ok().and_then(|v| v.as_f64()).unwrap_or(0.0) as f32;
    (n(w.inner_width()), n(w.inner_height()))
}

fn make_pad(w: &Window, o: &TouchSettings) -> TouchPad {
    let (vw, vh) = viewport(w);
    TouchPad::with_options(vw, vh, read_insets(w), StickMode::default(), LayoutOptions { scale: o.scale, left_handed: o.left_handed })
}

/// Applies the touch options of the stored settings to the running overlay: layout (`scale`, `left_handed`), `opacity`, `mode`, `haptics`.
fn apply_settings(ui: &mut Ui, o: TouchSettings) {
    let w = window();
    let was_visible = ui.visible;
    if was_visible {
        let off = ui.pad.disconnect();
        push([off], false);
    }
    ui.opts = o;
    ui.haptics = o.haptics;
    ui.pad = make_pad(&w, &o);
    ui.visible = false;
    sync_visibility(ui);
    draw(ui);
}

/// Re-reads the settings from `localStorage` (the page calls it after the worker saved a change).
#[wasm_bindgen]
pub fn touch_reload_settings() {
    let o = crate::settings::current().touch;
    with_ui(|ui| apply_settings(ui, o));
}

fn fit_canvas(ui: &Ui, w: &Window) {
    let dpr = w.device_pixel_ratio();
    let (vw, vh) = viewport(w);
    ui.canvas.set_width((vw as f64 * dpr) as u32);
    ui.canvas.set_height((vh as f64 * dpr) as u32);
    let _ = ui.ctx.set_transform(dpr, 0.0, 0.0, dpr, 0.0, 0.0);
}

fn push(ev: impl IntoIterator<Item = PadEvent>, haptics: bool) {
    INPUT.with(|i| {
        let mut input = i.borrow_mut();
        for e in ev {
            if haptics && matches!(e, PadEvent::Button { down: true, .. }) {
                let nav = window().navigator();
                if js_sys::Reflect::has(&nav, &"vibrate".into()).unwrap_or(false) {
                    nav.vibrate_with_duration(12);
                }
            }
            input.push(e);
        }
    });
}

fn apply(ui: &mut Ui, ev: Vec<PadEvent>) {
    push(ev, ui.haptics);
    draw(ui);
}

/// Shown when forced, or on a coarse primary pointer with no gamepad connected.
fn sync_visibility(ui: &mut Ui) {
    let show = ui.opts.mode != TouchMode::Off && (ui.forced || ui.opts.mode == TouchMode::On || (ui.coarse && ui.gamepads == 0));
    if show == ui.visible {
        return;
    }
    ui.visible = show;
    let _ = ui.canvas.style().set_property("display", if show { "block" } else { "none" });
    if show {
        push([ui.pad.connect()], false);
        draw(ui);
    } else {
        push([ui.pad.disconnect()], false);
    }
}

fn label(c: Control) -> &'static str {
    match c {
        Control::Stick => "",
        Control::Button(m) => match m {
            button::A => "A",
            button::B => "B",
            button::X => "X",
            button::Y => "Y",
            button::LB => "LB",
            button::RB => "RB",
            button::BACK => "BACK",
            button::START => "START",
            _ => "",
        },
        Control::Trigger(PadAxis::LeftTrigger) => "BRAKE",
        Control::Trigger(_) => "GAS",
        Control::LookBack => "REAR",
    }
}

fn circle(ctx: &CanvasRenderingContext2d, c: [f32; 2], r: f32) {
    ctx.begin_path();
    let _ = ctx.arc(c[0] as f64, c[1] as f64, r as f64, 0.0, TAU);
}

/// White at `a` of the default look, scaled by the opacity setting (0.6 draws as it always did).
fn white(ui: &Ui, a: f32) -> String {
    format!("rgba(255,255,255,{:.3})", (a * ui.opts.opacity / TouchSettings::default().opacity).min(1.0))
}

fn draw(ui: &Ui) {
    if !ui.visible {
        return;
    }
    let ctx = &ui.ctx;
    let (w, h) = (ui.canvas.width() as f64, ui.canvas.height() as f64);
    ctx.save();
    let _ = ctx.reset_transform();
    ctx.clear_rect(0.0, 0.0, w, h);
    ctx.restore();
    ctx.set_text_align("center");
    ctx.set_text_baseline("middle");
    ctx.set_line_width(2.0);
    ctx.set_stroke_style_str(&white(ui, 0.7));
    let l = ui.pad.layout();
    for (c, shape) in &l.regions {
        if *c == Control::Stick {
            continue;
        }
        ctx.set_fill_style_str(&white(ui, if ui.pad.is_held(*c) { 0.55 } else { 0.18 }));
        let centre = match *shape {
            Shape::Circle { c, r } => {
                circle(ctx, c, r);
                ctx.fill();
                ctx.stroke();
                c
            }
            Shape::Rect { min, max } => {
                ctx.fill_rect(min[0] as f64, min[1] as f64, (max[0] - min[0]) as f64, (max[1] - min[1]) as f64);
                ctx.stroke_rect(min[0] as f64, min[1] as f64, (max[0] - min[0]) as f64, (max[1] - min[1]) as f64);
                [(min[0] + max[0]) / 2.0, (min[1] + max[1]) / 2.0]
            }
        };
        ctx.set_fill_style_str(&white(ui, 0.9));
        ctx.set_font("bold 14px sans-serif");
        let _ = ctx.fill_text(label(*c), centre[0] as f64, centre[1] as f64);
    }
    let (base, thumb) = ui.pad.stick_view().unwrap_or((l.stick_center, l.stick_center));
    let held = ui.pad.stick_view().is_some();
    ctx.set_fill_style_str(&white(ui, if held { 0.15 } else { 0.08 }));
    circle(ctx, base, l.stick_radius);
    ctx.fill();
    ctx.stroke();
    ctx.set_fill_style_str(&white(ui, if held { 0.6 } else { 0.3 }));
    circle(ctx, thumb, l.stick_radius * 0.4);
    ctx.fill();
}

fn pointer(ev: &Event, f: impl FnOnce(&mut Ui, i32, [f32; 2]) -> Vec<PadEvent>) {
    let Ok(p) = ev.clone().dyn_into::<PointerEvent>() else { return };
    ev.prevent_default();
    with_ui(|ui| {
        if ui.visible {
            let out = f(ui, p.pointer_id(), [p.client_x() as f32, p.client_y() as f32]);
            apply(ui, out);
        }
    });
}

/// Creates the overlay once. `force` shows it regardless of the pointer type (desktop testing).
#[wasm_bindgen]
pub fn touch_start(force: bool) -> Result<(), JsError> {
    let w = window();
    let doc = w.document().ok_or_else(|| JsError::new("no document"))?;
    let canvas: HtmlCanvasElement = doc.create_element("canvas").map_err(|_| JsError::new("canvas"))?.unchecked_into();
    let _ = canvas.set_attribute(
        "style",
        "position:fixed;left:0;top:0;width:100vw;height:100vh;z-index:10;touch-action:none;user-select:none;-webkit-user-select:none;display:none",
    );
    doc.body().ok_or_else(|| JsError::new("no body"))?.append_child(&canvas).map_err(|_| JsError::new("append"))?;
    let ctx: CanvasRenderingContext2d = canvas
        .get_context("2d")
        .ok()
        .flatten()
        .ok_or_else(|| JsError::new("no 2d context"))?
        .unchecked_into();
    let coarse = w.match_media("(pointer: coarse)").ok().flatten().is_some_and(|m| m.matches());
    let opts = crate::settings::current().touch;
    let ui = Ui {
        canvas: canvas.clone(),
        ctx,
        pad: make_pad(&w, &opts),
        forced: force,
        coarse,
        gamepads: 0,
        visible: false,
        haptics: opts.haptics,
        opts,
    };
    fit_canvas(&ui, &w);
    UI.with(|u| *u.borrow_mut() = Some(ui));

    let target: &EventTarget = canvas.as_ref();
    listen(target, "pointerdown", |e| {
        if let Some(c) = e.target().and_then(|t| t.dyn_into::<HtmlCanvasElement>().ok()) {
            if let Ok(p) = e.clone().dyn_into::<PointerEvent>() {
                let _ = c.set_pointer_capture(p.pointer_id());
            }
        }
        pointer(&e, |ui, id, p| ui.pad.down(id, p));
    });
    listen(target, "pointermove", |e| pointer(&e, |ui, id, p| ui.pad.moved(id, p)));
    for name in ["pointerup", "pointercancel"] {
        listen(target, name, |e| pointer(&e, |ui, id, _| ui.pad.release(id)));
    }
    listen(w.as_ref(), "resize", |_| {
        let w = window();
        with_ui(|ui| {
            fit_canvas(ui, &w);
            let (vw, vh) = viewport(&w);
            let out = ui.pad.resize(vw, vh, read_insets(&w));
            apply(ui, out);
        });
    });
    for (name, delta) in [("gamepadconnected", 1), ("gamepaddisconnected", -1)] {
        listen(w.as_ref(), name, move |_| {
            with_ui(|ui| {
                ui.gamepads = (ui.gamepads + delta).max(0);
                sync_visibility(ui);
            })
        });
    }
    with_ui(sync_visibility);
    Ok(())
}

#[wasm_bindgen]
pub fn touch_set_haptics(on: bool) {
    with_ui(|ui| ui.haptics = on);
}

/// Folded state of the shared `EventInput`, one line, for the browser harness: the last pad, which is the touch pad (id 65536) when a keyboard pad exists.
#[wasm_bindgen]
pub fn touch_state() -> String {
    let visible = UI.with(|u| u.borrow().as_ref().is_some_and(|u| u.visible));
    let pads = INPUT.with(|i| i.borrow_mut().poll().pads);
    match pads.last() {
        Some(p) => format!("visible={visible} pads={} left={:?} right={:?} triggers={:?} buttons={:#x}", pads.len(), p.left, p.right, p.triggers, p.buttons),
        None => format!("visible={visible} pads=0"),
    }
}
