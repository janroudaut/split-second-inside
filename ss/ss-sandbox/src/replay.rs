//! Scripted input and the per-tick state file.
use crate::sim::{Buttons, Sim, Tick};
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

    /// `"t:steer,throttle,brake;..."`, `t` in seconds (60 ticks per second).
    pub fn parse(text: &str) -> Result<Script, String> {
        let bad = || format!("--script: expected t:steer,throttle,brake segments, got {text:?}");
        let mut v = Vec::new();
        for seg in text.split(';').filter(|s| !s.trim().is_empty()) {
            let (t, c) = seg.split_once(':').ok_or_else(bad)?;
            let n: Vec<f32> = c.split(',').map(|x| x.trim().parse().map_err(|_| bad())).collect::<Result<_, _>>()?;
            let [steer, throttle, brake] = n[..] else { return Err(bad()) };
            let from = (t.trim().parse::<f32>().map_err(|_| bad())? * 60.0).round() as u64;
            v.push(Segment { from, controls: Controls { steer, throttle, brake, handbrake: false } });
        }
        if v.is_empty() {
            return Err(bad());
        }
        Ok(Script(v))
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

/// Button levels from tick `.0` on, until the next entry.
pub type Presses<'a> = &'a [(u64, Buttons)];

pub const RACE_HEADER: &str = "tick\tx\ty\tz\tqx\tqy\tqz\tqw\tmph\tforward_mph\twheels\tsteer_angle\tsteer\tthrottle\tbrake\tphase\tlaps_done\tprogress\treplaying\n";

/// The race columns of a tick: phase, laps done, progress along the lap, replay flag.
pub fn race_row(sim: &Sim, t: &Tick) -> String {
    let r = sim.race.as_ref();
    format!("\t{}\t{}\t{:.3}\t{}", r.map_or(0, |r| r.phase as u8), r.map_or(0, |r| r.laps_done), r.map_or(0.0, |r| r.progress), u8::from(t.replaying))
}

struct Host<'a> {
    sim: &'a mut Sim,
    script: &'a Script,
    presses: Presses<'a>,
    race: bool,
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
            let b = self.presses.iter().rev().find(|p| p.0 <= self.sim.ticks).map_or_else(Buttons::default, |p| p.1);
            let t = self.sim.tick_with(&c, b);
            let mut line = row(self.sim.ticks, &t, &c);
            if self.race {
                line.truncate(line.len() - 1);
                line.push_str(&race_row(self.sim, &t));
                line.push('\n');
            }
            self.out.push_str(&line);
        }
    }
    fn render(&mut self, _: f32) {}
}

/// Drives `sim` for `ticks` fixed steps through the `DisplayLoop` at `rate` with a constant frame time of `1 / hz`.
pub fn run(sim: &mut Sim, script: &Script, ticks: u64, rate: DisplayRate, hz: f32) -> String {
    drive(sim, script, &[], false, ticks, rate, hz)
}

/// [`run`] with button presses and the race columns.
pub fn run_race(sim: &mut Sim, script: &Script, presses: Presses, ticks: u64, rate: DisplayRate, hz: f32) -> String {
    drive(sim, script, presses, true, ticks, rate, hz)
}

fn drive(sim: &mut Sim, script: &Script, presses: Presses, race: bool, ticks: u64, rate: DisplayRate, hz: f32) -> String {
    let header = if race { RACE_HEADER } else { HEADER };
    let mut host = Host { sim, script, presses, race, limit: ticks, out: header.to_string() };
    let mut lp = DisplayLoop::new(rate);
    while host.sim.ticks < ticks {
        lp.frame(1.0 / hz, TICK_RATE_MAX, &mut host);
    }
    host.out
}
