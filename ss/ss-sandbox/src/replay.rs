//! Scripted input and the per-tick state file.
use crate::sim::{Sim, Tick};
use ss_driving::car::Controls;
use ss_game::{clock::TICK_RATE_MAX, DisplayHost, DisplayLoop, DisplayRate};
use std::fmt::Write;

/// Controls from `from` (tick index) on, until the next segment.
#[derive(Clone, Copy, Debug)]
pub struct Segment {
    pub from: u64,
    pub controls: Controls,
}

#[derive(Clone, Debug)]
pub struct Script(pub Vec<Segment>);

impl Script {
    /// Full throttle for 4 s, then a right turn with throttle, then braking.
    pub fn first_lap() -> Script {
        let c = |steer, throttle, brake| Controls { steer, throttle, brake, handbrake: false };
        Script(vec![
            Segment { from: 0, controls: c(0.0, 1.0, 0.0) },
            Segment { from: 240, controls: c(0.4, 1.0, 0.0) },
            Segment { from: 360, controls: c(-0.4, 1.0, 0.0) },
            Segment { from: 480, controls: c(0.0, 0.0, 1.0) },
        ])
    }

    pub fn at(&self, tick: u64) -> Controls {
        self.0.iter().rev().find(|s| s.from <= tick).map_or_else(Controls::default, |s| s.controls)
    }
}

pub const HEADER: &str = "tick\tx\ty\tz\tqx\tqy\tqz\tqw\tmph\tforward_mph\twheels\tsteer_angle\tsteer\tthrottle\tbrake\n";

pub fn row(tick: u64, t: &Tick, c: &Controls) -> String {
    let mut s = String::new();
    let _ = writeln!(
        s,
        "{tick}\t{:.5}\t{:.5}\t{:.5}\t{:.6}\t{:.6}\t{:.6}\t{:.6}\t{:.3}\t{:.3}\t{}\t{:.5}\t{:.2}\t{:.2}\t{:.2}",
        t.origin.x, t.origin.y, t.origin.z, t.rot[0], t.rot[1], t.rot[2], t.rot[3], t.report.speed_mph, t.report.forward_mph, t.report.wheels_on_ground, t.report.steer_angle, c.steer, c.throttle, c.brake
    );
    s
}

struct Host<'a> {
    sim: &'a mut Sim,
    script: &'a Script,
    limit: u64,
    out: String,
}

impl DisplayHost for Host<'_> {
    fn sleep_ms(&mut self, _: u32) {}
    fn pump(&mut self) {}
    fn update(&mut self, ticks: u32) {
        for _ in 0..ticks {
            if self.sim.ticks >= self.limit {
                return;
            }
            let c = self.script.at(self.sim.ticks);
            let t = self.sim.tick(&c);
            self.out.push_str(&row(self.sim.ticks, &t, &c));
        }
    }
    fn render(&mut self, _: f32) {}
}

/// Drives `sim` for `ticks` fixed steps through the `DisplayLoop` at `rate` with a constant frame time of `1 / hz`.
pub fn run(sim: &mut Sim, script: &Script, ticks: u64, rate: DisplayRate, hz: f32) -> String {
    let mut host = Host { sim, script, limit: ticks, out: HEADER.to_string() };
    let mut lp = DisplayLoop::new(rate);
    while host.sim.ticks < ticks {
        lp.frame(1.0 / hz, TICK_RATE_MAX, &mut host);
    }
    host.out
}
