//! Optional load-progress hook: the host (the browser worker) sets one function, `Visual::new` and friends report their phases to it.
use std::{future::Future, pin::Pin, sync::OnceLock};

static HOOK: OnceLock<fn(&str)> = OnceLock::new();

pub fn set(f: fn(&str)) {
    let _ = HOOK.set(f);
}

pub fn say(s: &str) {
    if let Some(f) = HOOK.get() {
        f(s);
    }
}

/// Lets the host run its event loop between two long steps (the browser worker keeps drawing while a powerplay loads).
pub type YieldFn = fn() -> Pin<Box<dyn Future<Output = ()>>>;

static YIELD: OnceLock<YieldFn> = OnceLock::new();

pub fn set_yield(f: YieldFn) {
    ss_scene::pipeline::set_yield(f);
    let _ = YIELD.set(f);
}

pub async fn yield_now() {
    if let Some(f) = YIELD.get() {
        f().await;
    }
}

/// The host's millisecond clock for the load profile (`ss_scene::pipeline::timings`).
pub fn set_clock(f: fn() -> f64) {
    ss_scene::pipeline::set_clock(f);
}

/// See `ss_scene::pipeline::set_unchecked`.
pub fn set_unchecked_pipelines(on: bool) {
    ss_scene::pipeline::set_unchecked(on);
}
