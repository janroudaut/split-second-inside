//! The self-firing starter (`cSelfFiringPowerPlay`, vtable `0xba77cc`, docs/46 section 5.11): a powerplay of the race setup's `Self Firing` list fires when the
//! predicted route distance of the player's car reaches that of one of its danger zones. It runs only for a human driver in game mode 6 (the Time Trial
//! race setup is the one whose `SelfFiringPowerPlay/Enabled` is true), never in a race of AI cars.
//!
//! Transcribed: the route distance (`0x447930`, `0x447a10` on the object `[0xd6c260]` built by `0x448160`), the replacement of the car's link (`0xa1d2d0`)
//! and the check (`0x432a40`), each compared with the interpreter by `tools/ai/golden_selffire.py` (`tests/selffire.rs`). The entry state machine of
//! `0x433950` and the setup of `0x432fa0` follow the disassembly; their glue is marked **[inf]**.
use crate::estimate::advance;
use ss_ai::lane::Lane;
use ss_ai::obstacle::{sweep, Obb, MISS};

/// `Target Danger Zone Time` (`0xd04030`): where in the window of a zone the car is looked for.
pub const TARGET_TIME: f32 = 0.35;
/// The record distance minus this is where a zone starts to be watched (`0xbc3c84`, `0x432fa0`).
pub const WATCH_M: f32 = 100.0;
/// Curve cap limits of `0x49be40` (`0xd0dd4c`, `0xd0dd54`), as in the estimator.
const CAP: [f32; 4] = [70.0, 120.0, 70.0, 120.0];

type V3 = [f32; 3];

fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn dot_zyx(n: V3, d: V3) -> f32 {
    (n[2] * d[2] + n[1] * d[1]) + n[0] * d[0]
}

/// The route-distance object (`[0xd6c260]`, `0xd6c25c`, `0xd6c264`).
#[derive(Clone, Debug, PartialEq)]
pub struct RouteDistance {
    /// `.linkorigins`: distance of the start of every link along the lap.
    pub origins: Vec<f32>,
    /// `0xd6c264`: circuit length.
    pub circuit: f32,
    /// `0xd6c25c`: offset of the start line, `-(length of its link x its hit fraction)` (`0x448160`).
    pub line_offset: f32,
}

impl RouteDistance {
    /// `0x447930`: fraction of `p` along `link`, 0 below a summed plane distance of 1.
    pub fn along(lane: &Lane, link: usize, p: V3) -> f32 {
        let l = &lane.links[link];
        let ds = dot_zyx(l.start_plane, sub(p, lane.nodes[l.start].edge(-0.5)));
        let de = dot_zyx(l.end_plane, sub(p, lane.nodes[l.end].edge(0.5)));
        let sum = de + ds;
        if sum < 1.0 { 0.0 } else { ds / sum }
    }

    /// `0x447a10`: route distance of `p` on `link`, `NaN` when the link has no origin (the exe reads past the table).
    pub fn distance(&self, lane: &Lane, link: usize, p: V3) -> f32 {
        let base = self.origins.get(link).copied().unwrap_or(f32::NAN);
        let a = Self::along(lane, link, p);
        let frac = if 0.0 > a { 0.0 } else if a > 1.0 { 1.0 } else { a };
        let r = (lane.links[link].lengths[2] * frac + self.line_offset) + base;
        if 0.0 > r { r + self.circuit } else { r }
    }
}

/// `0xa1d2d0`: the link of the section of `link` nearest to `p` (the first of equal distances), the walk stopping at a distance below `0xc4ae34`.
pub fn link_in_section(lane: &Lane, link: usize, p: V3) -> Option<usize> {
    let sec = &lane.sections[lane.links[link].section];
    let (mut cur, last) = (sec.first, sec.last);
    let (mut best, mut best_d) = (None, -3.4028235e38f32);
    loop {
        let d = lane.dist2(cur, p);
        if best.is_none() || best_d > d {
            best = Some(cur);
            best_d = d;
            let a = if 0.0 > d { -0.0 - d } else { d };
            if 1e-6 > a {
                break;
            }
        }
        if cur == last {
            break;
        }
        cur = lane.links[cur].next.first().copied().unwrap_or(last);
    }
    best
}

/// One zone of a self-firing entry (`0x432fa0`, record of 0x14 bytes plus the box object).
#[derive(Clone, Debug, PartialEq)]
pub struct Record {
    pub start: f32,
    pub end: f32,
    pub zone: Obb,
    /// Route distance of the box (`0x447a10` at the link under its centre, 0 without a link) and that minus 100.
    pub distance: f32,
    pub watch_from: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Car {
    pub pos: V3,
    pub link: usize,
    pub speed: f32,
    /// The second speed of the route advance (`+0x78` of the component).
    pub target_speed: f32,
}

/// `0x432a40`: 0 not yet (the car's predicted route distance has not reached the zone's), 1 the swept path misses the box, 2 it meets it.
pub fn check(lane: &Lane, rd: &RouteDistance, car: &Car, rec: &Record, offset: f32) -> u8 {
    let mut link = car.link;
    if !lane.quad_contains(link, car.pos) {
        if let Some(l) = link_in_section(lane, link, car.pos) {
            link = l;
        }
    }
    let w = 1.0f32 - TARGET_TIME;
    let t = w * rec.start + TARGET_TIME * rec.end;
    let lat = lane.lateral(link, car.pos);
    let (p1, l1) = advance(lane, car.pos, link, lat, t, car.speed, car.target_speed, CAP);
    let reached = rd.distance(lane, l1, p1);
    if rec.distance + offset > reached {
        return 0;
    }
    let (p0, _) = advance(lane, car.pos, link, lat, rec.start, car.speed, car.target_speed, CAP);
    let d = sub(p1, p0);
    let s = sweep(&rec.zone, p0, d);
    if 9.0e30 > s && s != MISS { 2 } else { 1 }
}

/// State of one entry (`+0x2b0`): 0 watching, 1 done, 2 followed until its powerplay finished.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Watching,
    Done,
    Following,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    /// The powerplay (definition index) and its trigger.
    pub def: usize,
    pub trigger: usize,
    pub records: Vec<Record>,
    /// `Trigger Offset (in meters)` of the powerplay (table `0xd6ab84`; 0 when absent).
    pub offset: f32,
    /// A route changer (`0x541510`), and the flag of the third table (`0xd6ab60`: a fired entry keeps being followed) **[inf]**.
    pub route_changer: bool,
    pub follow: bool,
    pub state: State,
}

/// The tweaks of `0x432cd0`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Settings {
    pub min_power: f32,
    pub max_power: f32,
    pub always_route_changers: bool,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings { min_power: 0.0, max_power: 100.0, always_route_changers: false }
    }
}

/// What the starter asks for: `0x79c290(player, trigger, -1.0, 1)`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Request {
    pub def: usize,
    pub trigger: usize,
}

/// The state of its powerplay as `0x5424c0` answers it: 2 finished, 1 running, 0 idle again.
pub type PowerplayState = u8;

/// `0x433950` for one frame. `power_pct` is the player's power (`+8` of its component), `distance` its route distance (`+0x30` of the race state).
pub fn step(entries: &mut [Entry], set: &Settings, lane: &Lane, rd: &RouteDistance, car: &Car, power_pct: f32, distance: f32, state_of: &dyn Fn(usize) -> PowerplayState) -> Vec<Request> {
    let in_range = !(set.min_power > power_pct) && set.max_power >= power_pct;
    let mut out = Vec::new();
    for e in entries.iter_mut() {
        match e.state {
            State::Watching => {
                if !in_range && !(e.route_changer && set.always_route_changers) {
                    continue;
                }
                let hit = e.records.iter().find_map(|r| {
                    let lo = r.watch_from + e.offset;
                    let hi = r.distance + e.offset;
                    (distance > lo && hi > distance).then(|| check(lane, rd, car, r, e.offset)).filter(|&a| a != 0)
                });
                if hit.is_some() {
                    out.push(Request { def: e.def, trigger: e.trigger });
                    e.state = if e.follow { State::Following } else { State::Done };
                }
            }
            State::Following => match state_of(e.def) {
                2 => e.state = State::Done,
                0 => out.push(Request { def: e.def, trigger: e.trigger }),
                _ => {}
            },
            State::Done => {}
        }
    }
    out
}

/// A starter ready to run: its entries, the tweaks and the route-distance object.
#[derive(Clone, Debug)]
pub struct Starter {
    pub entries: Vec<Entry>,
    pub settings: Settings,
    pub rd: RouteDistance,
}

/// `0x433910` / `0x432fa0`: one entry per powerplay named in the race setup's `Self Firing` list (`(name, Trigger Offset, keep following)`), each zone of its
/// timelines (box zones; the area-of-effect branch of the builder is not reproduced **[?]**) a record whose distance is `0x447a10` at the link under the
/// box centre (0 without a link) and whose watch starts [`WATCH_M`] before it. The trigger is the first one that names the powerplay **[inf]**.
pub fn build(lib: &crate::library::Library, lane: &Lane, rd: &RouteDistance, wanted: &[(String, f32, bool)]) -> Vec<Entry> {
    let mut out = Vec::new();
    for (name, offset, follow) in wanted {
        let Some(def) = lib.defs.iter().position(|d| d.nice_name.eq_ignore_ascii_case(name) || d.name.rsplit('\\').next().is_some_and(|n| n.eq_ignore_ascii_case(name))) else { continue };
        let Some(trigger) = lib.triggers.iter().position(|t| t.powerplay_id_crc == lib.defs[def].id_crc) else { continue };
        let records = crate::decision::danger_zones(lib, def, &[])
            .into_iter()
            .map(|z| {
                let distance = lane.locate_point(z.centre).map_or(0.0, |l| rd.distance(lane, l, z.centre));
                Record { start: z.start, end: z.end, zone: Obb { center: z.centre, axes: z.rot, half: z.ext }, distance, watch_from: distance - WATCH_M }
            })
            .collect();
        out.push(Entry { def, trigger, records, offset: *offset, route_changer: lib.defs[def].route_changing, follow: *follow, state: State::Watching });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_zone_is_watched_in_the_hundred_metres_before_it() {
        let r = Record { start: 0.0, end: 1.0, zone: Obb::default(), distance: 500.0, watch_from: 500.0 - WATCH_M };
        assert_eq!((r.distance - r.watch_from) as i32, 100);
    }
}
