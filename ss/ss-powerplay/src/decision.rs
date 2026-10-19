//! From "a car is in a trigger volume" to "a timeline starts" (docs/46 section 5): the candidate list of a driver, the eligibility of a
//! candidate for the human player, the choice of the powerplay a button press fires, and the power it costs.
//!
//! Transcribed from the executable (`0x544980` frame order, `0x545af0` / `0x545ba0` / `0x5458e0` candidate slots, `0x545c00` candidates,
//! `0x435280` eligibility and firing, `0x436cb0` automatic firing, `0x435060` request, `0x543fd0` / `0x543300` start). What is not read
//! is named in the docs as [inf] / [?]; the stand-ins are the fields of [`Switches`] and [`Race`] that the sandbox sets.
use crate::library::{timeline_path, Library};
use crate::estimate;
use crate::pose::Affine;
use crate::runner::{affine_of, Runner};
use crate::trigger::{Triggers, Vehicle};
use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;

/// Power (percent of the bar) a level 1, 2, 3 powerplay needs: the tweaks `RaceSetup/Powerbar/Power required to activate level N (percentage)`
/// that `0x791380` reads (`0xd36be8`, `0xd36bf0`, `0xd36bf8`). The image holds 35, 70, 100; the 25 race setups of the data set 33, 66, 100.
pub const EXE_COST: [f32; 3] = [35.0, 70.0, 100.0];
pub const SHIPPED_COST: [f32; 3] = [33.0, 66.0, 100.0];
/// Seconds a candidate stays after the car left its volume (`0x545ba0` stores `0xbcb7f8`, `0x5458e0` counts it down).
pub const LEAVE_GRACE: f32 = 0.5;
/// Candidate slots of a driver (`0x545af0` refuses past 20).
pub const SLOTS: usize = 20;
/// Delay of a request that fires at once (`0xba0d54`); a positive delay would advance the timeline clock (`0xa1fa10`).
pub const NO_DELAY: f32 = -1.0;
/// Powerplays that `0x435280` leaves out in the game modes 6 and 7 and with more than one human.
pub const FOOTBRIDGE: [&str; 4] = ["PP13_Footbridge_Building_L", "PP13_Footbridge_Building_R", "PP13_Footbridge_LTrain_Exit_L", "PP13_Footbridge_LTrain_Exit_R"];

/// The `RaceSetup/Powerplays` tweaks (`0xd36af0`..`0xd36c10`, all 1 in the image) and the `cTriggeredPowerPlay` tweaks (`0x436580`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Switches {
    pub system: bool,
    pub environmental: bool,
    pub route_changers: bool,
    pub levels: [bool; 3],
    pub costs: [f32; 3],
    /// `Powerplay Always Triggerable` (`0xd6ac75`, 0 in the exe): an environmental candidate needs no victim.
    pub always_triggerable: bool,
    /// `Do Wrong Way Check` (`0xd04184`, 1 in the exe).
    pub wrong_way_check: bool,
}

impl Default for Switches {
    fn default() -> Switches {
        Switches { system: true, environmental: true, route_changers: true, levels: [true; 3], costs: SHIPPED_COST, always_triggerable: false, wrong_way_check: true }
    }
}

impl Switches {
    /// Level 0 (and anything above 3) is free.
    pub fn cost(&self, level: i32) -> f32 {
        match level {
            1..=3 => self.costs[level as usize - 1],
            _ => 0.0,
        }
    }
}

/// The restriction bytes `+4`, `+8`, `+0x10`, `+0x11` of a player state read before the candidate loop of `0x435280`: with `active` set, `any` clear
/// skips the loop, `l1` clear skips the level 1 candidates, `l23` clear the level 2 and 3 ones (the meaning of the bytes is [inf]).
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Restriction {
    pub active: bool,
    pub any: bool,
    pub l1: bool,
    pub l23: bool,
}

/// Race facts the eligibility reads.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Race {
    /// The player's state is one of 1, 2, 3 (`0x431a20` answers yes): nothing is offered.
    pub blocked: bool,
    /// The wrong-way value of the player (`state + 0xc`); with `Do Wrong Way Check` it must be below 1.0.
    pub wrong_way: f32,
    pub restriction: Restriction,
    /// Zero-based lap of the player and number of laps (`notActiveOnLastLap` needs `lap < laps - 1`).
    pub lap: u32,
    pub laps: u32,
    /// Game mode 6 or 7, or more than one human: the four footbridge powerplays are left out.
    pub restricted_mode: bool,
}

/// Tests of `0x435280` before its candidate loop, then the per-level restriction (level 0 always passes).
pub fn open(sw: &Switches, race: &Race, level: i32) -> bool {
    let r = &race.restriction;
    !race.blocked
        && !(sw.wrong_way_check && race.wrong_way >= 1.0)
        && !(r.active && !r.any)
        && match level {
            0 => true,
            1 => !(r.active && !r.l1),
            _ => !(r.active && !r.l23),
        }
}

/// `0x435280` test chain of one candidate, in the exe's order.
pub fn eligible(sw: &Switches, race: &Race, power: f32, level: i32, route_changing: bool, not_on_last_lap: bool, names: &[&str]) -> bool {
    let level_on = match level {
        1..=3 => sw.levels[level as usize - 1],
        _ => true,
    };
    let kind_on = sw.system && if route_changing { sw.route_changers } else { sw.environmental };
    level_on
        && sw.cost(level) <= power
        && kind_on
        && (!not_on_last_lap || race.lap + 1 < race.laps)
        && !(race.restricted_mode && names.iter().any(|n| FOOTBRIDGE.iter().any(|f| n.eq_ignore_ascii_case(f))))
}

/// A box of a `DangerZone` entry (type 13) in world space: the rows of `rot` are the axes scaled by the half extents.
#[derive(Clone, Debug, PartialEq)]
pub struct Zone {
    pub rot: [[f32; 3]; 3],
    pub centre: [f32; 3],
    pub start: f32,
    pub end: f32,
}

impl Zone {
    pub fn contains(&self, p: [f32; 3]) -> bool {
        let d = [p[0] - self.centre[0], p[1] - self.centre[1], p[2] - self.centre[2]];
        self.rot.iter().all(|r| {
            let l2 = r[0] * r[0] + r[1] * r[1] + r[2] * r[2];
            l2 > 0.0 && (d[0] * r[0] + d[1] * r[1] + d[2] * r[2]).abs() <= l2
        })
    }
}

/// Danger zones of the timelines a trigger starts (nested timelines included), placed like their entries.
pub fn zones(lib: &Library, def: usize, ids: &[u32]) -> Vec<Zone> {
    fn walk(lib: &Library, path: &str, base: &Affine, out: &mut Vec<Zone>, depth: usize) {
        let Some(tl) = lib.timelines.get(path).filter(|_| depth < 8) else { return };
        for e in &tl.effects {
            let placed = affine_of(&e.transform).after_chain(base);
            match e.kind {
                13 => out.push(Zone { rot: placed.rot, centre: placed.t, start: e.start, end: e.end }),
                4 => walk(lib, &timeline_path(&e.name), &placed, out, depth + 1),
                _ => {}
            }
        }
    }
    let Some(d) = lib.defs.get(def) else { return Vec::new() };
    let world = affine_of(&d.world);
    let mut out = Vec::new();
    for t in d.timelines.iter().filter(|t| ids.is_empty() || ids.contains(&t.id_crc)) {
        walk(lib, &timeline_path(&t.name), &affine_of(&t.transform).after_chain(&world), &mut out, 0);
    }
    out
}

/// The danger zones of a trigger as `0x5416d0` stores them in a candidate (`estimate::Zone`): the entry's `Transform` (unit axes) placed by the chain of
/// the definition and of the nested timelines, its `HalfExtents`, and the time window of the entry plus the start times of the nested entries. The
/// exe's shift of every window by the start of a `type 7` anchor entry (`0x541912`) is not applied **[?]**.
pub fn danger_zones(lib: &Library, def: usize, ids: &[u32]) -> Vec<estimate::Zone> {
    fn walk(lib: &Library, path: &str, base: &Affine, t0: f32, out: &mut Vec<estimate::Zone>, depth: usize) {
        let Some(tl) = lib.timelines.get(path).filter(|_| depth < 8) else { return };
        for e in &tl.effects {
            match e.kind {
                13 => {
                    let m = e.extra.iter().find(|n| n.name == "Transform").and_then(|n| n.matrix4x3());
                    let h = e.extra.iter().find(|n| n.name == "HalfExtents").and_then(|n| Some([n.f32("X")?, n.f32("Y")?, n.f32("Z")?]));
                    let (Some(m), Some(ext)) = (m, h) else { continue };
                    let placed = affine_of(&m).after_chain(base);
                    out.push(estimate::Zone { start: e.start + t0, end: e.end + t0, centre: placed.t, rot: placed.rot, ext, is_box: true, radius: 0.0 });
                }
                4 => walk(lib, &timeline_path(&e.name), &affine_of(&e.transform).after_chain(base), t0 + e.start, out, depth + 1),
                _ => {}
            }
        }
    }
    let Some(d) = lib.defs.get(def) else { return Vec::new() };
    let world = affine_of(&d.world);
    let mut out = Vec::new();
    for t in d.timelines.iter().filter(|t| ids.is_empty() || ids.contains(&t.id_crc)) {
        walk(lib, &timeline_path(&t.name), &affine_of(&t.transform).after_chain(&world), 0.0, &mut out, 0);
    }
    out
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Slot {
    trigger: usize,
    /// Seconds left once the car left the volume.
    leaving: Option<f32>,
}

/// The candidate slots of one driver (`0x545af0`, `0x545ba0`, `0x5458e0`).
#[derive(Clone, Debug, Default)]
pub struct Presence {
    slots: Vec<Slot>,
}

impl Presence {
    /// An existing slot is left as it is, even a leaving one.
    pub fn enter(&mut self, trigger: usize) {
        if self.slots.len() < SLOTS && !self.slots.iter().any(|s| s.trigger == trigger) {
            self.slots.push(Slot { trigger, leaving: None });
        }
    }

    pub fn leave(&mut self, trigger: usize) {
        if let Some(s) = self.slots.iter_mut().find(|s| s.trigger == trigger) {
            s.leaving = Some(LEAVE_GRACE);
        }
    }

    pub fn step(&mut self, dt: f32) {
        for s in &mut self.slots {
            if let Some(t) = &mut s.leaving {
                *t -= dt;
            }
        }
        self.slots.retain(|s| s.leaving.is_none_or(|t| t > 0.0));
    }

    pub fn triggers(&self) -> impl Iterator<Item = usize> + '_ {
        self.slots.iter().map(|s| s.trigger)
    }
}

/// A powerplay start the decision asks for (`0x435060` -> `0x79c290` -> `0x543fd0`).
#[derive(Clone, Debug, PartialEq)]
pub struct Request {
    pub driver: usize,
    pub trigger: usize,
    pub def: usize,
    pub delay: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Tls {
    Running(usize),
    Finished,
}

/// Why a candidate of the player is or is not offered; the HUD and the tests read it.
#[derive(Clone, Debug, PartialEq)]
pub struct Offer {
    pub trigger: usize,
    pub def: usize,
    pub level: i32,
}

#[derive(Default)]
pub struct Decider {
    pub switches: Switches,
    pub race: Race,
    presence: HashMap<usize, Presence>,
    inside: HashMap<usize, BTreeSet<usize>>,
    state: HashMap<(usize, u32), Tls>,
    owner: HashMap<usize, usize>,
    zones: HashMap<usize, Vec<Zone>>,
    est_zones: HashMap<usize, Vec<estimate::Zone>>,
    /// The AI track the estimator runs on (`0x448fe0`, the new dynamic trigger system the shipped `gameplayparameters.params` turns on); without it a
    /// victim is a car whose position is inside a zone (the stand-in of the first transcription).
    pub lane: Option<Arc<ss_ai::lane::Lane>>,
    /// `Extra extent to add on the danger zones` (0.0 in the shipped parameters).
    pub extra_extent: f32,
    /// `Allow trigger even if own player could be a victim` turned off (it is on in the shipped parameters).
    pub deny_self_victim: bool,
    /// `Allow rear-firing` (`0xd6ac77`, 0 in the image): cars behind the driver can be victims.
    pub rear_firing: bool,
    /// `id_crc` of the definitions that `RaceSetupOverlay/Powerplays/<name>/Enabled = false` switches off (`0x436b40` -> byte `+0x1ec` of the powerplay).
    pub disabled: BTreeSet<u32>,
    /// `id_crc` of the definitions with `Auto Triggered = true` (table `0xd6acd0`, read by `0x436c40`).
    pub auto_triggered: BTreeSet<u32>,
    /// Requests made in the last step; the exe applies them at the start of the next frame (`0x543fd0` runs before `0x543d70` and `0x543990`).
    pending: Vec<Request>,
    /// Offers of the last step for the human driver, level 1 then level 2 and 3 (the order of the two firing loops).
    pub offers: Vec<Offer>,
    /// The AI drivers' starter (`0x4360f0` and the action, docs/46 section 5.12); `None` keeps every non-human driver passive.
    pub ai: Option<crate::ai::AiLogic>,
    /// Power the AI drivers' requests of the last step cost, per driver.
    pub spent_by: Vec<(usize, f32)>,
    /// The self-firing starter (docs/46 section 5.11): human driver in game mode 6 only; `None` keeps it off.
    pub self_fire: Option<crate::selffire::Starter>,
}

impl Decider {
    /// Driver that last fired the definition (`0x541c60`), if any.
    pub fn owner_of(&self, def: usize) -> Option<usize> {
        self.owner.get(&def).copied()
    }

    pub fn presence(&self, driver: usize) -> Vec<usize> {
        self.presence.get(&driver).map(|p| p.triggers().collect()).unwrap_or_default()
    }

    /// `0x543160`: a trigger without timeline, or with one that is idle or paused, can start; a finished one cannot until it is reset.
    fn available(&self, lib: &Library, trigger: usize) -> bool {
        let t = &lib.triggers[trigger];
        let Some(def) = lib.defs.iter().position(|d| d.id_crc == t.powerplay_id_crc) else { return false };
        t.timelines.is_empty() || t.timelines.iter().any(|x| !self.state.contains_key(&(def, x.id_crc)))
    }

    /// The cars a candidate would hit; `None` when the driver's own car would be hit and `deny_self_victim` is set (`0x435280` drops the candidate).
    fn victims(&mut self, lib: &Library, trigger: usize, def: usize, driver: usize, cars: &[Vehicle]) -> Option<usize> {
        let ids: Vec<u32> = lib.triggers[trigger].timelines.iter().map(|x| x.id_crc).collect();
        let Some(lane) = self.lane.clone() else {
            let z = self.zones.entry(trigger).or_insert_with(|| zones(lib, def, &ids));
            return Some(cars.iter().filter(|c| c.index != driver && z.iter().any(|z| z.contains(c.position))).count());
        };
        let z = self.est_zones.entry(trigger).or_insert_with(|| danger_zones(lib, def, &ids));
        let hit = |c: &Vehicle, margin: f32| {
            let link = lane.locate_point(c.position)?;
            estimate::estimate(&lane, &estimate::Car { pos: c.position, link, speed: c.speed, target_speed: c.speed, margin }, z)
        };
        let own = cars.iter().find(|c| c.index == driver);
        if self.deny_self_victim && own.is_some_and(|c| hit(c, 0.0).is_some()) {
            return None;
        }
        let behind = |c: &Vehicle| matches!((own.and_then(|o| o.progress), c.progress), (Some(a), Some(b)) if a > b);
        Some(cars.iter().filter(|c| c.index != driver && (self.rear_firing || !behind(c)) && hit(c, self.extra_extent).is_some()).count())
    }

    /// `0x4360f0` victims of an AI driver: the other drivers (not behind it unless rear-firing) whose predicted path crosses a zone with enough weight.
    fn ai_victims(&mut self, lib: &Library, trigger: usize, def: usize, driver: usize, cars: &[Vehicle]) -> Vec<usize> {
        let Some(lane) = self.lane.clone() else { return Vec::new() };
        let ids: Vec<u32> = lib.triggers[trigger].timelines.iter().map(|x| x.id_crc).collect();
        let z = self.est_zones.entry(trigger).or_insert_with(|| danger_zones(lib, def, &ids));
        let own = cars.iter().find(|c| c.index == driver);
        let behind = |c: &Vehicle| matches!((own.and_then(|o| o.progress), c.progress), (Some(a), Some(b)) if a > b);
        cars.iter()
            .filter(|c| c.index != driver && (self.rear_firing || !behind(c)))
            .filter(|c| {
                let Some(link) = lane.locate_point(c.position) else { return false };
                let car = estimate::Car { pos: c.position, link, speed: c.speed, target_speed: c.speed, margin: 0.0 };
                estimate::estimate(&lane, &car, z).is_some_and(|h| crate::ai::victim_ok(h.weight, z[h.index].end - z[h.index].start))
            })
            .map(|c| c.index)
            .collect()
    }

    /// One AI driver of the step (`cTriggeredPowerPlay` slot 4 with the human bytes clear): request the trigger the context asks for, else build the
    /// candidate records and let the action choose.
    fn ai_driver(&mut self, lib: &Library, c: &Vehicle, list: &[(usize, usize)], cars: &[Vehicle], dt: f32, out: &mut Vec<Request>) {
        let Some(mut ai) = self.ai.take() else { return };
        if let Some(w) = ai.wanted(c.index) {
            ai.took(c.index);
            if let Some(&(t, d)) = list.iter().find(|x| x.0 == w) {
                let level = lib.defs[d].power_level;
                if level == 0 || self.switches.levels.get(level as usize - 1).copied().unwrap_or(true) {
                    self.spent_by.push((c.index, self.switches.cost(level)));
                    out.push(Request { driver: c.index, trigger: t, def: d, delay: NO_DELAY });
                    self.ai = Some(ai);
                    return;
                }
            }
        }
        let mut cands = Vec::new();
        for &(t, d) in list {
            let (tr, def) = (&lib.triggers[t], &lib.defs[d]);
            let names = [def.nice_name.as_str(), def.name.rsplit('\\').next().unwrap_or("")];
            if !eligible(&self.switches, &self.race, f32::MAX, def.power_level, def.route_changing, tr.not_active_on_last_lap, &names) || self.switches.cost(def.power_level) > c.power {
                continue;
            }
            let victims = self.ai_victims(lib, t, d, c.index, cars);
            if victims.is_empty() && !def.route_changing {
                continue;
            }
            let flags = def.repeatable as u8 | (def.ai_can_trigger as u8) << 1 | (def.route_changing as u8) << 2 | (def.open_shortcut as u8) << 3;
            cands.push(crate::ai::Candidate { trigger: t, def: d, name: if def.nice_name.is_empty() { def.name.rsplit('\\').next().unwrap_or("").to_owned() } else { def.nice_name.clone() }, flags, level: def.power_level, victims });
        }
        let reference = cars.iter().find(|x| x.player);
        let place = reference.and_then(|r| r.progress).map_or(1, |p| 1 + cars.iter().filter(|x| x.progress.is_some_and(|q| q > p)).count());
        let dist = reference.map_or(0.0, |r| {
            let d = [r.position[0] - c.position[0], r.position[1] - c.position[1], r.position[2] - c.position[2]];
            (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt()
        });
        let ctx = crate::ai::Context { driver: c.index, skill: c.skill, race_fraction: c.race_fraction, reference: reference.map(|r| r.index), reference_place: place, reference_bar: reference.map_or(0.0, |r| r.power), reference_distance: dist, dt, finished: c.finished };
        let holds = |t: usize| cars.iter().any(|x| x.player && self.presence(x.index).contains(&t));
        if let Some(t) = ai.act(&ctx, &cands, &holds) {
            if let Some(k) = cands.iter().find(|k| k.trigger == t) {
                self.spent_by.push((c.index, self.switches.cost(k.level)));
            }
        }
        self.ai = Some(ai);
    }

    /// One fixed step. Returns the requests to start now (made by the previous step) and the power spent by the requests made in this one
    /// (the largest cost among them, `0x435280` end).
    pub fn step(&mut self, lib: &Library, trg: &Triggers, runner: &Runner, cars: &[Vehicle], dt: f32) -> (Vec<Request>, f32) {
        let live: Vec<_> = self.state.iter().map(|(k, v)| (*k, *v)).collect();
        for (k, v) in live {
            if let Tls::Running(i) = v {
                if !runner.running(i) {
                    if lib.defs[k.0].repeatable {
                        self.state.remove(&k);
                    } else {
                        self.state.insert(k, Tls::Finished);
                    }
                }
            }
        }
        let due = std::mem::take(&mut self.pending);
        for r in &due {
            self.begin(lib, r.driver, r.trigger, r.def);
        }
        for c in cars {
            let now = trg.overlapping(c.position);
            let was = self.inside.remove(&c.index).unwrap_or_default();
            let pr = self.presence.entry(c.index).or_default();
            now.difference(&was).for_each(|t| pr.enter(*t));
            was.difference(&now).for_each(|t| pr.leave(*t));
            pr.step(dt);
            self.inside.insert(c.index, now);
        }
        self.offers.clear();
        self.spent_by.clear();
        let mut self_fired = Vec::new();
        if let (Some(mut sf), Some(lane)) = (self.self_fire.take(), self.lane.clone()) {
            if let Some(c) = cars.iter().find(|c| c.player) {
                if let Some(link) = lane.locate_point(c.position) {
                    let car = crate::selffire::Car { pos: c.position, link, speed: c.speed, target_speed: c.speed };
                    let dist = sf.rd.distance(&lane, link, c.position);
                    let state_of = |def: usize| -> u8 {
                        let ids: Vec<_> = lib.defs[def].timelines.iter().map(|t| self.state.get(&(def, t.id_crc)).copied()).collect();
                        if ids.iter().any(|s| matches!(s, Some(Tls::Running(_)))) {
                            1
                        } else if !ids.is_empty() && ids.iter().all(|s| matches!(s, Some(Tls::Finished))) {
                            2
                        } else {
                            0
                        }
                    };
                    for r in crate::selffire::step(&mut sf.entries, &sf.settings, &lane, &sf.rd, &car, c.power, dist, &state_of) {
                        self_fired.push(Request { driver: c.index, trigger: r.trigger, def: r.def, delay: NO_DELAY });
                    }
                }
            }
            self.self_fire = Some(sf);
        }

        if let Some(ai) = &mut self.ai {
            ai.tick_cooldowns(dt);
        }
        let (mut out, mut spent) = (Vec::new(), 0.0f32);
        for c in cars {
            let list: Vec<(usize, usize)> = self
                .presence(c.index)
                .into_iter()
                .filter(|&t| trg.enabled[t] && self.available(lib, t))
                .filter_map(|t| Some((t, lib.defs.iter().position(|d| d.id_crc == lib.triggers[t].powerplay_id_crc)?)))
                .filter(|&(_, d)| !self.disabled.contains(&lib.defs[d].id_crc))
                .collect();
            let (mut l1, mut l23) = (Vec::new(), Vec::new());
            if c.player {
                for &(t, d) in &list {
                    let (tr, def) = (&lib.triggers[t], &lib.defs[d]);
                    let names = [def.nice_name.as_str(), def.name.rsplit('\\').next().unwrap_or("")];
                    if !open(&self.switches, &self.race, def.power_level) || !eligible(&self.switches, &self.race, c.power, def.power_level, def.route_changing, tr.not_active_on_last_lap, &names) {
                        continue;
                    }
                    let offered = def.route_changing || self.switches.always_triggerable || self.victims(lib, t, d, c.index, cars).is_some_and(|n| n > 0);
                    match (offered, def.power_level) {
                        (true, 1) => l1.push((t, d)),
                        (true, 2 | 3) => l23.push((t, d)),
                        _ => {}
                    }
                }
                self.offers = l1.iter().chain(&l23).map(|&(trigger, def)| Offer { trigger, def, level: lib.defs[def].power_level }).collect();
            }
            let fire = |ts: &[(usize, usize)], out: &mut Vec<Request>, spent: &mut f32, me: &Decider| {
                for &(t, d) in ts {
                    if out.iter().any(|r| r.driver == c.index && r.trigger == t) {
                        continue;
                    }
                    *spent = spent.max(me.switches.cost(lib.defs[d].power_level));
                    out.push(Request { driver: c.index, trigger: t, def: d, delay: NO_DELAY });
                    return true;
                }
                false
            };
            let fired = c.player && c.l2 && fire(&l23, &mut out, &mut spent, &*self);
            if c.player && c.l1 && !fired {
                fire(&l1, &mut out, &mut spent, &*self);
            }
            if !c.player && self.ai.is_some() {
                self.ai_driver(lib, c, &list, cars, dt, &mut out);
            }
            // Automatic pass (`0x436cb0`): any candidate of an auto trigger, with no power test; an unowned powerplay needs no ownership flag.
            if c.player || self.ai.is_some() {
                for &(t, d) in &list {
                    let tr = &lib.triggers[t];
                    let owner_ok = match self.owner.get(&d) {
                        None => true,
                        Some(&o) if o == c.index => tr.enable_for_owning_player,
                        Some(_) => tr.enable_for_opponents,
                    };
                    if (tr.auto_trigger || self.auto_triggered.contains(&lib.defs[d].id_crc)) && owner_ok && !out.iter().any(|r| r.driver == c.index && r.trigger == t) {
                        out.push(Request { driver: c.index, trigger: t, def: d, delay: NO_DELAY });
                    }
                }
            }
        }
        out.extend(self_fired);
        self.pending = out;
        (due, spent)
    }

    /// `0x543300`: the driver becomes the owner unless the trigger says `dontSetOwner`; the trigger's timelines are no longer idle.
    fn begin(&mut self, lib: &Library, driver: usize, trigger: usize, def: usize) {
        let t = &lib.triggers[trigger];
        if !t.dont_set_owner {
            self.owner.insert(def, driver);
        }
        for x in &t.timelines {
            self.state.insert((def, x.id_crc), Tls::Running(usize::MAX));
        }
    }

    /// Binds a started instance to the timelines of the request, so that their end is noticed.
    pub fn started(&mut self, lib: &Library, r: &Request, instance: usize) {
        for x in &lib.triggers[r.trigger].timelines {
            self.state.insert((r.def, x.id_crc), Tls::Running(instance));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn costs_follow_the_levels() {
        let sw = Switches::default();
        assert_eq!([sw.cost(0), sw.cost(1), sw.cost(2), sw.cost(3), sw.cost(4)], [0.0, 33.0, 66.0, 100.0, 0.0]);
        assert_eq!(Switches { costs: EXE_COST, ..sw }.cost(2), 70.0);
    }

    #[test]
    fn eligibility_chain() {
        let (sw, race) = (Switches::default(), Race { lap: 0, laps: 3, ..Default::default() });
        assert!(eligible(&sw, &race, 33.0, 1, false, false, &[]));
        assert!(!eligible(&sw, &race, 32.9, 1, false, false, &[]));
        assert!(!eligible(&sw, &race, 65.9, 2, false, false, &[]));
        assert!(eligible(&sw, &race, 0.0, 0, false, false, &[]));
        assert!(!eligible(&Switches { levels: [true, false, true], ..sw }, &race, 100.0, 2, false, false, &[]));
        assert!(!eligible(&Switches { route_changers: false, ..sw }, &race, 100.0, 1, true, false, &[]));
        assert!(eligible(&Switches { route_changers: false, ..sw }, &race, 100.0, 1, false, false, &[]));
        assert!(!eligible(&Switches { system: false, ..sw }, &race, 100.0, 1, false, false, &[]));
        let last = Race { lap: 2, ..race };
        assert!(!eligible(&sw, &last, 100.0, 1, false, true, &[]));
        assert!(eligible(&sw, &Race { lap: 1, ..race }, 100.0, 1, false, true, &[]));
        let m = Race { restricted_mode: true, ..race };
        assert!(!eligible(&sw, &m, 100.0, 1, false, false, &["pp13_footbridge_building_l"]));
        assert!(eligible(&sw, &race, 100.0, 1, false, false, &["pp13_footbridge_building_l"]));
    }

    #[test]
    fn gates_before_the_loop_and_per_level() {
        let sw = Switches::default();
        let ok = Race::default();
        assert!([0, 1, 2, 3].iter().all(|&l| open(&sw, &ok, l)));
        assert!(!open(&sw, &Race { blocked: true, ..ok }, 1));
        assert!(!open(&sw, &Race { wrong_way: 1.0, ..ok }, 1));
        assert!(open(&Switches { wrong_way_check: false, ..sw }, &Race { wrong_way: 1.0, ..ok }, 1));
        let r = |any, l1, l23| Race { restriction: Restriction { active: true, any, l1, l23 }, ..ok };
        assert!(!open(&sw, &r(false, true, true), 0));
        assert!(open(&sw, &r(true, false, true), 0) && !open(&sw, &r(true, false, true), 1) && open(&sw, &r(true, false, true), 3));
        assert!(open(&sw, &r(true, true, false), 1) && !open(&sw, &r(true, true, false), 2));
        assert!(open(&sw, &Race { restriction: Restriction { active: false, ..Default::default() }, ..ok }, 1));
    }

    #[test]
    fn slots_keep_a_leaving_candidate_for_half_a_second() {
        let mut p = Presence::default();
        p.enter(3);
        p.enter(3);
        assert_eq!(p.triggers().collect::<Vec<_>>(), [3]);
        p.leave(3);
        for _ in 0..29 {
            p.step(1.0 / 60.0);
        }
        assert_eq!(p.triggers().count(), 1);
        p.enter(3);
        for _ in 0..2 {
            p.step(1.0 / 60.0);
        }
        assert_eq!(p.triggers().count(), 0);
        for t in 0..40 {
            p.enter(t);
        }
        assert_eq!(p.triggers().count(), SLOTS);
    }

    #[test]
    fn zone_box_uses_scaled_axes() {
        let z = Zone { rot: [[2.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 3.0]], centre: [10.0, 0.0, 0.0], start: 0.0, end: 1.0 };
        assert!(z.contains([11.9, 0.9, -2.9]));
        assert!(!z.contains([12.1, 0.0, 0.0]));
        assert!(!z.contains([10.0, 0.0, 3.1]));
    }
}
