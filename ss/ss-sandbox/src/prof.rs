//! Per-stage frame timers of `Visual::render` (`SS_PROFILE=<frames per report>`): CPU time of each stage, and the wait for the GPU to
//! finish the frame. No-ops on wasm32 (no `Instant`).
use std::cell::RefCell;

#[cfg(not(target_arch = "wasm32"))]
mod imp {
    use super::*;
    use std::time::Instant;

    pub struct Prof {
        every: u32,
        t: RefCell<Instant>,
        acc: RefCell<Vec<(&'static str, f64)>>,
        frames: RefCell<u32>,
    }

    impl Prof {
        pub fn from_env() -> Option<Prof> {
            let every = std::env::var("SS_PROFILE").ok()?.parse().ok().filter(|&n| n > 0).unwrap_or(30);
            Some(Prof { every, t: RefCell::new(Instant::now()), acc: RefCell::new(Vec::new()), frames: RefCell::new(0) })
        }

        pub fn start(&self) {
            *self.t.borrow_mut() = Instant::now();
        }

        pub fn lap(&self, name: &'static str) {
            let now = Instant::now();
            let dt = now.duration_since(*self.t.borrow()).as_secs_f64() * 1e3;
            *self.t.borrow_mut() = now;
            let mut a = self.acc.borrow_mut();
            match a.iter_mut().find(|x| x.0 == name) {
                Some(x) => x.1 += dt,
                None => a.push((name, dt)),
            }
        }

        pub fn end_frame(&self) {
            let mut f = self.frames.borrow_mut();
            *f += 1;
            if *f % self.every == 0 {
                let a = self.acc.borrow();
                let total: f64 = a.iter().map(|x| x.1).sum();
                let parts: Vec<String> = a.iter().map(|(n, t)| format!("{n} {:.2}", t / f64::from(self.every))).collect();
                eprintln!("profile {} frames, ms per frame: total {:.2} | {}", self.every, total / f64::from(self.every), parts.join(" | "));
                drop(a);
                self.acc.borrow_mut().clear();
            }
        }
    }
}

#[cfg(target_arch = "wasm32")]
mod imp {
    pub struct Prof;
    impl Prof {
        pub fn from_env() -> Option<Prof> {
            None
        }
        pub fn start(&self) {}
        pub fn lap(&self, _: &'static str) {}
        pub fn end_frame(&self) {}
    }
}

pub use imp::Prof;
#[allow(unused)]
fn _keep(_: &RefCell<()>) {}
