use std::cell::RefCell;

use gilrs::Gilrs;
use ss_engine::{EventInput, Input, InputOptions};
use wasm_bindgen::prelude::*;

thread_local! {
    static G: RefCell<Option<(Gilrs, EventInput)>> = const { RefCell::new(None) };
}

#[wasm_bindgen]
pub fn tick() -> String {
    G.with(|g| {
        let mut g = g.borrow_mut();
        if g.is_none() {
            match ss_pad::open() {
                Ok(x) => *g = Some((x, EventInput::new(InputOptions::default()))),
                Err(e) => return format!("open failed: {e}"),
            }
        }
        let (gilrs, input) = g.as_mut().unwrap();
        let mut out = String::new();
        for (id, p) in gilrs.gamepads() {
            out += &format!("pad {} {:?} mapping={:?}\n", usize::from(id), p.name(), p.mapping_source());
        }
        while let Some(e) = gilrs.next_event() {
            out += &format!("event pad {} {:?}\n", usize::from(e.id), e.event);
            for ev in ss_pad::translate(usize::from(e.id) as u32, e.event.into()) {
                input.push(ev);
            }
        }
        out += &format!("state {:?}\n", input.poll().pads);
        out
    })
}
