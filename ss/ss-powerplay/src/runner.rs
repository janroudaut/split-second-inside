//! Timeline execution: powerplay instances, their timeline players and the per-tick output (docs/46 section 5).
//! Time is advanced only by [`Runner::tick`] with the fixed step, so the state does not depend on the display rate.
use crate::library::{timeline_path, Library};
use crate::pose::{self, Affine};
use ss_level::powerplay::{Effect, EffectKind};
use std::sync::Arc;

pub const STEP: f64 = 1.0 / 60.0;

/// Row-vector 4x3 matrix of the data (rows 0..2 rotation, row 3 translation) as an [`Affine`].
pub fn affine_of(m: &[[f32; 3]; 4]) -> Affine {
    Affine { rot: [m[0], m[1], m[2]], t: m[3] }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    /// An entry became active: particle (0), light (1), geometry particle (3), audio (8), area of effect (9), danger zone (13), camera helper (12)...
    Start { instance: usize, timeline: String, entry: usize, kind: i32, name: String, event_id: String, placement: Affine },
    /// A scripting event (`HideAnimation`, `EnableTrigger`, `ShowPostTimelineModels`...) with its parameters.
    Script { instance: usize, name: String, params: Vec<(String, String)> },
    End { instance: usize, timeline: String, entry: usize, kind: i32 },
}

/// One animated model drawn this tick.
#[derive(Debug, Clone, PartialEq)]
pub struct Piece {
    pub instance: usize,
    pub timeline: String,
    pub entry: usize,
    pub event_id: String,
    pub model: String,
    pub system: Option<usize>,
    pub placement: Affine,
    /// Model-space matrix of every bone (`pose::palette`); empty for a model without an animated system.
    pub palette: Vec<Affine>,
    /// Matrices for the vertex shader ([`pose::skin`] of `palette` with the entry's `ModelOffset`); empty as `palette` is.
    pub skin: Vec<Affine>,
    /// Seconds into the clip.
    pub clip_time: f32,
    /// Pre and standard/post visibility of the timeline events: a pre model starts shown, a post model hidden, an animated model shown.
    pub visible: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum State {
    Idle,
    Active,
    Done,
}

#[derive(Debug, Clone)]
struct Player {
    path: String,
    base: Affine,
    t0: f64,
    stretch: f64,
    looping: bool,
    state: Vec<State>,
    cycle: u64,
}

#[derive(Debug, Clone)]
struct Instance {
    players: Vec<Player>,
    /// Visibility set by `Show*/Hide*TimelineModels` events, by the `Effect_EventIDString` of the model entry.
    shown: std::collections::HashMap<String, bool>,
}

pub struct Runner {
    lib: Arc<Library>,
    instances: Vec<Instance>,
    pub ticks: u64,
}

impl Runner {
    pub fn new(lib: Arc<Library>) -> Runner {
        Runner { lib, instances: Vec::new(), ticks: 0 }
    }

    pub fn now(&self) -> f64 {
        self.ticks as f64 * STEP
    }

    /// An instance has a timeline that has not finished.
    pub fn running(&self, instance: usize) -> bool {
        self.instances.get(instance).is_some_and(|i| !i.players.is_empty())
    }

    pub fn instances(&self) -> usize {
        self.instances.len()
    }

    /// Starts every timeline of a powerplay definition (`only`: the timeline ids a trigger names, all when empty).
    pub fn start(&mut self, def: usize, only: &[u32]) -> Option<usize> {
        let d = self.lib.defs.get(def)?;
        let mut players = Vec::new();
        for t in d.timelines.iter().filter(|t| only.is_empty() || only.contains(&t.id_crc)) {
            let path = timeline_path(&t.name);
            let Some(tl) = self.lib.timelines.get(&path) else { continue };
            let base = affine_of(&t.transform).after_chain(&affine_of(&d.world));
            players.push(Player { path, base, t0: self.now(), stretch: 1.0, looping: tl.looping, state: vec![State::Idle; tl.effects.len()], cycle: 0 });
        }
        self.instances.push(Instance { players, shown: Default::default() });
        Some(self.instances.len() - 1)
    }

    /// One fixed step; returns the events and the pieces drawn at the end of it.
    pub fn tick(&mut self) -> (Vec<Event>, Vec<Piece>) {
        self.ticks += 1;
        let now = self.now();
        let (mut events, mut pieces) = (Vec::new(), Vec::new());
        for i in 0..self.instances.len() {
            let mut p = 0;
            while p < self.instances[i].players.len() {
                let pl = self.instances[i].players[p].clone();
                let (new_players, st) = self.step_player(i, &pl, now, &mut events, &mut pieces);
                for e in &events {
                    if let Event::Script { instance, name, params } = e {
                        let on = match name.as_str() {
                            "ShowStandardTimelineModels" | "ShowPostTimelineModels" => Some(true),
                            "HideStandardTimelineModels" | "HidePreTimelineModels" => Some(false),
                            _ => None,
                        };
                        if let (Some(on), true) = (on, *instance == i) {
                            for (k, v) in params.iter().filter(|(k, _)| k.starts_with("Model")) {
                                let _ = k;
                                self.instances[i].shown.insert(v.clone(), on);
                            }
                        }
                    }
                }
                let slot = &mut self.instances[i].players[p];
                slot.state = st.0;
                slot.cycle = st.1;
                self.instances[i].players.extend(new_players);
                p += 1;
            }
            self.instances[i].players.retain(|pl| pl.looping || pl.state.iter().any(|s| *s != State::Done) || pl.t0 > now);
        }
        for pc in &mut pieces {
            pc.visible = self.instances[pc.instance].shown.get(&pc.event_id).copied().unwrap_or(!pc.model.contains("/post/"));
        }
        (events, pieces)
    }

    fn step_player(&self, inst: usize, pl: &Player, now: f64, events: &mut Vec<Event>, pieces: &mut Vec<Piece>) -> (Vec<Player>, (Vec<State>, u64)) {
        let tl = &self.lib.timelines[&pl.path];
        let mut local = ((now - pl.t0) / pl.stretch) as f32;
        let (mut state, mut cycle) = (pl.state.clone(), pl.cycle);
        if pl.looping && tl.total_time > 0.0 {
            let c = (local / tl.total_time).floor() as u64;
            if c != cycle {
                cycle = c;
                state.iter_mut().for_each(|s| *s = State::Idle);
            }
            local -= c as f32 * tl.total_time;
        }
        let mut spawned = Vec::new();
        for (k, e) in tl.effects.iter().enumerate() {
            if is_event(e) {
                // Scripted events (`Event` child, built as EventEntry by 0x57e0b0) fire once when the clock passes their start; their end is not a window [inf].
                if state[k] == State::Idle && e.start <= local {
                    state[k] = State::Done;
                    self.activate(inst, pl, k, e, now, events, &mut spawned);
                }
                continue;
            }
            // The exe's entry update (0x589270 and its siblings) tests `start <= t < end` while idle and `end <= t` while active.
            if state[k] == State::Idle && e.start <= local && local < e.end {
                state[k] = State::Active;
                self.activate(inst, pl, k, e, now, events, &mut spawned);
            } else if state[k] == State::Active && e.end <= local && !is_post(e) {
                state[k] = State::Done;
                events.push(Event::End { instance: inst, timeline: pl.path.clone(), entry: k, kind: e.kind });
            }
            if state[k] == State::Active && e.kind == 5 {
                pieces.push(self.piece(inst, pl, k, e, (local - e.start) / e.stretch.max(f32::MIN_POSITIVE)));
            }
        }
        (spawned, (state, cycle))
    }

    fn activate(&self, inst: usize, pl: &Player, k: usize, e: &Effect, now: f64, events: &mut Vec<Event>, spawned: &mut Vec<Player>) {
        let placement = affine_of(&e.transform).after_chain(&pl.base);
        events.push(Event::Start { instance: inst, timeline: pl.path.clone(), entry: k, kind: e.kind, name: e.name.clone(), event_id: e.event_id_string.clone(), placement });
        for ev in e.extra.iter().filter(|c| c.name == "Event") {
            let params = ev.children_named("Param").map(|p| (p.attr("Name").unwrap_or("").to_owned(), p.attr("Value").unwrap_or("").to_owned())).collect();
            events.push(Event::Script { instance: inst, name: ev.attr("Type").unwrap_or("").to_owned(), params });
        }
        if e.effect_kind() == EffectKind::Timeline {
            let path = timeline_path(&e.name);
            if let Some(child) = self.lib.timelines.get(&path) {
                spawned.push(Player { path, base: placement, t0: now, stretch: f64::from(e.stretch.max(f32::MIN_POSITIVE)), looping: child.looping, state: vec![State::Idle; child.effects.len()], cycle: 0 });
            }
        }
    }

    fn piece(&self, inst: usize, pl: &Player, k: usize, e: &Effect, clip_time: f32) -> Piece {
        let placement = affine_of(&e.transform).after_chain(&pl.base);
        let system = self.lib.system_for(&e.name);
        let palette = system
            .and_then(|si| {
                let s = &self.lib.pack.systems[si];
                let (sk, clip) = (s.skeleton.as_ref()?, s.clips.first()?);
                let sp = self.lib.splines.get(si)?.as_ref()?;
                Some(pose::palette(sk, &sp.sample(clip_time), &clip.bone_of_track))
            })
            .unwrap_or_default();
        let skin = match (system.and_then(|si| self.lib.pack.systems[si].skeleton.as_ref()), palette.is_empty()) {
            (Some(sk), false) => pose::skin(sk, &palette, model_offset(e)),
            _ => Vec::new(),
        };
        Piece { skin, instance: inst, timeline: pl.path.clone(), entry: k, event_id: e.event_id_string.clone(), visible: true, model: ss_level::names::model_path(&e.name), system, placement, palette, clip_time }
    }
}

/// `ModelOffset` child of a type-5 entry (zero when absent).
pub fn model_offset(e: &Effect) -> [f32; 3] {
    let n = e.extra.iter().find(|c| c.name == "ModelOffset");
    ["X", "Y", "Z"].map(|k| n.and_then(|n| n.attr(k)).and_then(|v| v.parse::<f32>().ok()).unwrap_or(0.0))
}

/// A post model stays once shown: the exe's finish call switches the instance to its post model for good (`0x7a7610(handle, 1)`).
fn is_post(e: &Effect) -> bool {
    e.kind == 5 && e.name.to_ascii_lowercase().replace('\\', "/").contains("/post/")
}

fn is_event(e: &Effect) -> bool {
    e.extra.iter().any(|c| c.name == "Event")
}

impl Affine {
    /// `self` first, then `outer` (row-vector chain `p * self * outer`).
    pub fn after_chain(&self, outer: &Affine) -> Affine {
        outer.after(self)
    }
}
