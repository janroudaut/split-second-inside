//! The powerplay system as the game loop sees it: triggers, timelines, keyframed bodies and areas of effect, stepped once per fixed tick.
use crate::bodies::{self, Area, Link};
use crate::decision::Decider;
use crate::library::Library;
use crate::pose;
use crate::runner::{Event, Piece, Runner, STEP};
use crate::trigger::{Fired, Triggers, Vehicle};
use ss_physics::{BodyId, World};
use std::collections::HashMap;
use std::sync::Arc;

#[derive(Default)]
pub struct Output {
    pub fired: Vec<Fired>,
    pub events: Vec<Event>,
    pub pieces: Vec<Piece>,
    /// Power the requests of this tick cost (`docs/46` section 5.3); the caller takes it off the driver's bar.
    pub spent: f32,
}

pub struct Powerplays {
    pub lib: Arc<Library>,
    pub runner: Runner,
    pub triggers: Triggers,
    pub decider: Decider,
    links: HashMap<(usize, String, usize), Vec<Link>>,
    areas: HashMap<String, Area>,
    /// `(tick, area event id)` of areas whose delay has not elapsed.
    pending: Vec<(u64, String)>,
    instance_trigger: HashMap<usize, usize>,
}

impl Powerplays {
    pub fn new(lib: Arc<Library>) -> Powerplays {
        let areas = lib.parts.areas.iter().filter_map(|a| Some((a.event_name.split(',').nth(2)?.to_owned(), Area::from_data(a)?))).collect();
        Powerplays { runner: Runner::new(lib.clone()), triggers: Triggers::new(&lib), decider: Decider::default(), lib, links: HashMap::new(), areas, pending: Vec::new(), instance_trigger: HashMap::new() }
    }

    /// One fixed step. `dynamic` are the bodies the areas of effect may push.
    pub fn step(&mut self, world: &mut World, vehicles: &[Vehicle], dynamic: &[BodyId]) -> Output {
        let mut out = Output::default();
        let (requests, spent) = self.decider.step(&self.lib, &self.triggers, &self.runner, vehicles, STEP as f32);
        out.spent = spent;
        for r in requests {
            let only: Vec<u32> = self.lib.triggers[r.trigger].timelines.iter().map(|x| x.id_crc).collect();
            if only.is_empty() {
                continue;
            }
            if let Some(instance) = self.runner.start(r.def, &only) {
                self.decider.started(&self.lib, &r, instance);
                self.instance_trigger.insert(instance, r.trigger);
                out.fired.push(Fired { trigger: r.trigger, def: r.def, instance });
            }
        }
        let (events, pieces) = self.runner.tick();
        let now = self.runner.ticks;
        for e in &events {
            match e {
                Event::Script { instance, .. } => self.triggers.apply(&self.lib, e, self.instance_trigger.get(instance).copied()),
                Event::Start { kind: 9, event_id, .. } => {
                    if let Some(a) = self.areas.get(event_id) {
                        self.pending.push((now + (a.delay / STEP as f32).round() as u64, event_id.clone()));
                    }
                }
                _ => {}
            }
        }
        let due: Vec<String> = self.pending.iter().filter(|p| p.0 <= now).map(|p| p.1.clone()).collect();
        self.pending.retain(|p| p.0 > now);
        for id in due {
            self.areas[&id].push(world, dynamic);
        }
        for p in &pieces {
            let (Some(si), false) = (p.system, p.palette.is_empty()) else { continue };
            let key = (p.instance, p.timeline.clone(), p.entry);
            if !self.links.contains_key(&key) {
                let s = &self.lib.pack.systems[si];
                let pose0 = match (&s.skeleton, self.lib.splines.get(si).and_then(Option::as_ref), s.clips.first()) {
                    (Some(sk), Some(sp), Some(c)) => pose::palette(sk, &sp.sample(0.0), &c.bone_of_track),
                    _ => continue,
                };
                let l = bodies::bind(world, &self.lib, si, p.placement, &pose0);
                self.links.insert(key.clone(), l);
            }
            for l in &self.links[&key] {
                l.drive(world, &p.palette);
            }
        }
        // Bodies of finished entries stay where their clip left them and are released to the world.
        let live: std::collections::HashSet<(usize, String, usize)> = pieces.iter().map(|p| (p.instance, p.timeline.clone(), p.entry)).collect();
        let gone: Vec<_> = self.links.keys().filter(|k| !live.contains(*k)).cloned().collect();
        for k in gone {
            for l in self.links.remove(&k).unwrap_or_default() {
                world.set_velocity(l.body, ss_physics::V3::ZERO, ss_physics::V3::ZERO);
            }
        }
        out.events = events;
        out.pieces = pieces;
        out
    }
}
