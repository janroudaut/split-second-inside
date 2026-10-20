//! The sound director: turns the per-tick [`Feed`] of the simulation into voices on a [`Mixer`]. Every sound is looked up in a
//! [`SoundSet`]; a recording from the install wins, a synthesised stand-in ([`crate::synth`]) fills the rest, and each clip says which it is
//! ([`Origin`]) so the report of a run can list the stand-ins (docs/42 section 5).
use crate::ai_engine::{event_path, AiEngines};
use crate::carfx::{CarAudio, CarEvent, CarFrame, Contact, SCRAPE_EVENT};
use crate::engine::{engine_event, EngineVoiceMap};
use crate::event::EventInstance;
use crate::events::EventBank;
use crate::feed::{Cue, Feed, Impact, ImpactKind};
use crate::grain::GrainEngine;
use crate::mixer::{Clip, Mixer, VoiceId, VoiceParams};
use crate::music::Music;
use crate::spatial::{spatialize, Emitter};
use crate::synth;
use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Sfx {
    Engine,
    Wind,
    Skid,
    ImpactSmall,
    ImpactLarge,
    Landing,
    CountBeep,
    GoBeep,
    Ambience,
    /// Played for a powerplay cue whose recording is not in the install.
    Blast,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Origin {
    /// `bank` sample `index` of the install, by `name`.
    Bank { bank: String, index: usize, name: String },
    StandIn(&'static str),
}

#[derive(Clone)]
pub struct Sound {
    pub variants: Vec<(Clip, Origin)>,
}

pub struct SoundSet {
    pub sounds: HashMap<Sfx, Sound>,
    /// Powerplay events by [`crate::feed::name_id`] of their `sound_name`.
    pub named: HashMap<u32, Sound>,
}

impl SoundSet {
    /// Everything synthesised: what the web build plays, and the base the native build overrides from the banks.
    pub fn stand_ins(rate: u32) -> Self {
        let one = |c: Clip, why: &'static str| Sound { variants: vec![(c, Origin::StandIn(why))] };
        let mut sounds = HashMap::new();
        sounds.insert(Sfx::Engine, one(synth::engine_loop(rate), "harmonic stack, no grain recording in the install"));
        sounds.insert(Sfx::Wind, one(synth::noise_loop(rate, 2.0, 900.0, 0x77), "low-passed noise"));
        sounds.insert(Sfx::Skid, one(synth::skid_loop(rate), "band noise and tone"));
        sounds.insert(Sfx::ImpactSmall, Sound { variants: (0..3).map(|i| (synth::thump(rate, 0.15, 11 + i), Origin::StandIn("decaying thump"))).collect() });
        sounds.insert(Sfx::ImpactLarge, Sound { variants: (0..3).map(|i| (synth::thump(rate, 0.9, 31 + i), Origin::StandIn("decaying thump"))).collect() });
        sounds.insert(Sfx::Landing, one(synth::thump(rate, 0.5, 91), "decaying thump"));
        sounds.insert(Sfx::CountBeep, one(synth::beep(rate, 440.0, 0.3), "port addition: the original start has no 3-2-1 sound"));
        sounds.insert(Sfx::GoBeep, one(synth::beep(rate, 880.0, 0.7), "port addition: the original start has no 3-2-1 sound"));
        sounds.insert(Sfx::Blast, one(synth::blast(rate, 1.6, 5), "noise burst"));
        SoundSet { sounds, named: HashMap::new() }
    }

    pub fn set(&mut self, sfx: Sfx, variants: Vec<(Clip, Origin)>) {
        if !variants.is_empty() {
            self.sounds.insert(sfx, Sound { variants });
        }
    }

    /// Lines `sfx: stand-in (why)` or `sfx: bank sample name` for the run report.
    pub fn report(&self) -> Vec<String> {
        let mut keys: Vec<_> = self.sounds.keys().copied().collect();
        keys.sort();
        let mut out = Vec::new();
        for k in keys {
            let kinds: Vec<String> = self.sounds[&k]
                .variants
                .iter()
                .map(|(_, o)| match o {
                    Origin::Bank { bank, name, .. } => format!("{bank}/{name}"),
                    Origin::StandIn(why) => format!("STAND-IN ({why})"),
                })
                .collect();
            out.push(format!("{k:?}: {}", kinds.join(", ")));
        }
        out
    }
}

fn pick(s: &Sound, n: &mut u32) -> Clip {
    *n = n.wrapping_add(1);
    s.variants[*n as usize % s.variants.len()].0.clone()
}

/// Engine sound parameters of the stand-in: the loop stands for `ENGINE_LOOP_RPM`; the pitch follows the RPM.
fn engine_map(idle: f32) -> EngineVoiceMap {
    EngineVoiceMap { ref_rpm: synth::ENGINE_LOOP_RPM, idle_rpm: idle, max_rpm: 6500.0, min_pitch: 0.5, max_pitch: 6.5, off_load_gain: 0.55, full_load_gain: 1.0 }
}

/// Counters of what the director did, for the run report.
#[derive(Clone, Debug, Default)]
pub struct Stats {
    pub updates: u64,
    pub played: BTreeMap<String, u32>,
    pub missing_cues: u32,
}

pub struct GameAudio {
    pub mixer: Arc<Mutex<Mixer>>,
    pub sounds: SoundSet,
    pub music: Music,
    pub stats: Stats,
    engine: EventInstance,
    /// `(rpm 0..1, load)` read by the Tonic grain source once [`GameAudio::use_grain_engine`] is called.
    grain_params: Arc<Mutex<GrainLink>>,
    /// The state engine that drives the grains once [`GameAudio::use_state_engine`] is called.
    state: Option<crate::state::update::Engine>,
    grain: bool,
    voices: HashMap<Sfx, VoiceId>,
    last_countdown: Option<u8>,
    last_racing: bool,
    variant: u32,
    /// The shipped collision, scrape and landing events (docs/42 section 7); without it the stand-in thumps play.
    events: Option<EventBank>,
    carfx: CarAudio,
    event_ids: HashMap<u32, &'static str>,
    scrape: Option<ScrapeVoices>,
    tyres: [Option<EventLoop>; 2],
    ai_rolls: Vec<Option<EventLoop>>,
    ai_was: Vec<bool>,
    ai_engines: Option<AiEngines>,
    ai_engine_loops: Vec<Option<EventLoop>>,
    pub event_log: Option<Vec<EventLogEntry>>,
}

/// What one started event played (a record kept only when [`GameAudio::event_log`] is `Some`): for the offline checks of the render.
#[derive(Clone, Debug, PartialEq)]
pub struct EventLogEntry {
    pub tick: u64,
    pub path: String,
    pub size: f32,
    /// `(bank, index in the bank, file, gain given to the mixer, pitch, pan)` of each recording started.
    pub shots: Vec<(String, usize, String, f32, f32, f32)>,
}

/// The running `Scrapes/Looping/Sparks` event: its looped voices, the time since it started and, once stopped, the fade-out left.
struct ScrapeVoices {
    voices: HashMap<(String, usize), VoiceId>,
    age: f32,
    fade_out: Option<f32>,
    value: f32,
    pos: [f32; 3],
}

/// Shared between the update tick and the mixer's grain source.
#[derive(Default)]
struct GrainLink {
    rpm: f32,
    load: f32,
    /// Parameters of the next state frame; taken by the source so the one-shots fire once.
    params: Option<crate::grain::PlayerParams>,
    /// The player's filtered rpm, 0..1, read back by the next state frame.
    player_rpm: f32,
    driven: bool,
    /// One-shots of frames whose block was replaced before the source took it.
    spill: Vec<crate::grain::Trigger>,
}

/// Replaces the pending block by `new`, keeping the one-shots of the block it replaces (several state frames can land between two audio callbacks).
fn replace_pending(link: &mut GrainLink, new: crate::grain::PlayerParams) {
    if let Some(old) = link.params.take() {
        let room = 64usize.saturating_sub(link.spill.len());
        link.spill.extend(old.shots().take(room));
    }
    link.params = Some(new);
}

/// A running looped event: the voices of its recordings.
struct EventLoop {
    path: String,
    voices: HashMap<(String, usize), VoiceId>,
}

/// The listener's focus attenuation of a voice at `pos` (`FocusLaw`): 1 when the feed carries no forward vector.
fn focus_gain(f: &Feed, pos: [f32; 3], d: f32) -> f32 {
    let w = f.listener_forward;
    let len = (w[0] * w[0] + w[1] * w[1] + w[2] * w[2]).sqrt();
    if len < 0.5 {
        return 1.0;
    }
    let u = if d * d > 1e-6 { [(pos[0] - f.listener.pos[0]) / d, (pos[1] - f.listener.pos[1]) / d, (pos[2] - f.listener.pos[2]) / d] } else { [0.0, 0.0, 1.0] };
    let cos = (w[0] * u[0] + w[1] * u[1] + w[2] * u[2]) / len;
    crate::voice3d::FocusLaw::default().gain(d, cos)
}

/// Event surface ids of the tyre table `0xd42a64` (0 means no event).
const TYRE_SURFACES: [&str; 5] = ["", "Tarmac", "Gravel", "Sand", "Water"];

const MASTER: f32 = 0.8;

impl GameAudio {
    /// Opt-in (docs/42 section 12): soft limiter on the output, with the DC high-pass when `dc_block`.
    pub fn enable_limiter(&self, dc_block: bool) {
        if let Ok(mut m) = self.mixer.lock() {
            let rate = m.sample_rate();
            m.set_limiter(Some(crate::limiter::Limiter::new(rate, dc_block)));
        }
    }

    /// `Some(dc_block)` turns the limiter on, `None` off.
    pub fn set_limiter(&self, on: Option<bool>) {
        match on {
            Some(dc) => self.enable_limiter(dc),
            None => {
                if let Ok(mut m) = self.mixer.lock() {
                    m.set_limiter(None);
                }
            }
        }
    }

    pub fn new(rate: u32, sounds: SoundSet, music: Music) -> Self {
        let mut mixer = Mixer::new(rate);
        mixer.master = MASTER;
        let mut g = GameAudio {
            mixer: Arc::new(Mutex::new(mixer)),
            sounds,
            music,
            stats: Stats::default(),
            engine: EventInstance::new(engine_event(&engine_map(1000.0))),
            grain_params: Arc::new(Mutex::new(GrainLink::default())),
            state: None,
            grain: false,
            voices: HashMap::new(),
            last_countdown: None,
            last_racing: false,
            variant: 0,
            events: None,
            carfx: CarAudio::default(),
            event_ids: crate::world::known_paths().map(|p| (crate::feed::name_id(p), p)).collect(),
            scrape: None,
            tyres: [None, None],
            ai_rolls: Vec::new(),
            ai_was: Vec::new(),
            ai_engines: None,
            ai_engine_loops: Vec::new(),
            event_log: None,
        };
        g.start_loops();
        g
    }

    /// Replaces the looped stand-in engine by the Tonic grains of the car (RPM mapped from idle to the 6000 rpm limiter);
    /// `label` names the bank in the report.
    pub fn use_grain_engine(&mut self, mut e: GrainEngine, label: &str) {
        let p = self.grain_params.clone();
        if let Ok(mut m) = self.mixer.lock() {
            m.add_source(Box::new(move |out| {
                let Ok(mut g) = p.lock() else { return };
                for t in std::mem::take(&mut g.spill) {
                    e.fire(&t);
                }
                if let Some(params) = g.params.take() {
                    e.drive(&params);
                }
                if g.driven {
                    e.render_driven(out);
                } else {
                    e.render(g.rpm, g.load, out);
                }
                g.player_rpm = e.player_rpm();
            }));
            self.grain = true;
        }
        if let Some(s) = self.sounds.sounds.get_mut(&Sfx::Engine) {
            s.variants.iter_mut().for_each(|v| v.1 = Origin::Bank { bank: label.to_owned(), index: 0, name: "granular engine".to_owned() });
        }
    }

    /// The engine sound follows the Tonic state machine (docs/42 section 8) instead of the plain rpm and load of the feed.
    pub fn use_state_engine(&mut self, e: crate::state::update::Engine) {
        self.state = Some(e);
        if let Ok(mut g) = self.grain_params.lock() {
            g.driven = true;
        }
    }

    /// Collisions, landings and scrapes then play the recordings of the original's events instead of the stand-ins.
    pub fn use_event_bank(&mut self, bank: EventBank) {
        self.events = Some(bank);
    }

    pub fn event_bank(&self) -> Option<&EventBank> {
        self.events.as_ref()
    }

    /// Plays the engine of each AI car: `names[k]` is the recording of the k-th entry of the feed's `ai_cars` (docs/42 section 9). The projects
    /// `<name>/Tonic/<name>` must be in the event bank. Off until called.
    pub fn use_ai_engines(&mut self, names: Vec<String>) {
        self.ai_engines = Some(AiEngines::new(names));
        self.ai_engine_loops.clear();
    }

    /// The `0x85bda0` mute of the cars' engines (AI included).
    pub fn mute_ai_engines(&mut self, muted: bool) {
        if let Some(a) = self.ai_engines.as_mut() {
            a.muted = muted;
        }
    }

    pub fn start_loops(&mut self) {
        let Ok(mut m) = self.mixer.lock() else { return };
        for (sfx, gain) in [(Sfx::Engine, 0.0), (Sfx::Wind, 0.0), (Sfx::Skid, 0.0), (Sfx::Ambience, 0.35)] {
            if let Some(s) = self.sounds.sounds.get(&sfx) {
                let id = m.play(s.variants[0].0.clone(), VoiceParams { gain, pan: 0.0, pitch: 1.0 }, true);
                self.voices.insert(sfx, id);
            }
        }
    }

    /// Stops the engine, wind, skid and ambience loops: a director used for one-shots only (the menu).
    /// The player engine's filtered rpm unit (0..1) as the grain source last read it back.
    pub fn player_rpm(&self) -> f32 {
        self.grain_params.lock().map_or(0.0, |g| g.player_rpm)
    }

    pub fn stop_loops(&mut self) {
        if let Ok(mut m) = self.mixer.lock() {
            self.voices.drain().for_each(|(_, id)| m.stop(id));
        }
    }

    fn count(&mut self, what: &str) {
        *self.stats.played.entry(what.to_owned()).or_default() += 1;
    }

    /// The car's events of this tick (`carfx`), started on the event bank: one-shots as `(clip, params, stat name)`, the scrape loop updated in place.
    fn car_events(&mut self, f: &Feed) -> Vec<(Clip, VoiceParams, Option<String>)> {
        let strongest = |kind: fn(ImpactKind) -> bool| {
            f.impacts
                .iter()
                .filter(|i| kind(i.kind))
                .max_by(|a, b| a.strength.total_cmp(&b.strength))
                .map(|i| Contact { closing: i.strength, slip: i.slip, pos: f.car_pos })
        };
        let frame = CarFrame {
            crash_cam: false,
            env: strongest(|k| k == ImpactKind::Hit),
            car: strongest(|k| k == ImpactKind::CarHit),
            object: strongest(|k| k == ImpactKind::ObjectHit),
            airborne: f.wheels_down == 0,
            pos: f.car_pos,
        };
        let mut shots = Vec::new();
        let evs = self.carfx.update(&frame, f.dt);
        let Some(bank) = self.events.as_mut() else { return shots };
        for e in evs {
            match e {
                CarEvent::OneShot { path, size, pos, radii } => {
                    let tag = path.rsplit('/').next().unwrap_or(path).to_ascii_lowercase();
                    let min_max = radii.or_else(|| bank.plan(path).map(|p| (p.min_distance, p.max_distance))).unwrap_or((1.0, 10000.0));
                    let mut entry = EventLogEntry { tick: self.stats.updates, path: path.to_owned(), size, shots: Vec::new() };
                    for (i, (shot, clip)) in bank.start(path, &[("size", size)]).into_iter().enumerate() {
                        let sp = spatialize(&f.listener, &Emitter { pos, vel: [0.0; 3], inner_radius: min_max.0, outer_radius: min_max.1 }, 0.0);
                        let p = VoiceParams { gain: shot.gain * sp.gain, pan: sp.pan, pitch: shot.pitch };
                        entry.shots.push((shot.wave.bank.clone(), shot.wave.index, shot.wave.file.clone(), p.gain, p.pitch, p.pan));
                        shots.push((clip, p, (i == 0).then(|| format!("event_{tag}"))));
                    }
                    if let Some(log) = self.event_log.as_mut() {
                        log.push(entry);
                    }
                }
                CarEvent::ScrapeStart { pos } => self.scrape = Some(ScrapeVoices { voices: HashMap::new(), age: 0.0, fade_out: None, value: 0.0, pos }),
                CarEvent::ScrapeSet { value, pos } => {
                    if let Some(sv) = self.scrape.as_mut() {
                        sv.value = value;
                        sv.pos = pos;
                    }
                }
                CarEvent::ScrapeStop => {
                    if let Some(sv) = self.scrape.as_mut() {
                        sv.fade_out = Some(1.0);
                    }
                }
            }
        }
        shots
    }

    /// Drives the voices of the scrape loop from its parameter value and fades (the event's own `fade_in` / `fade_out`, 500 ms).
    fn update_scrape(&mut self, f: &Feed) {
        let (Some(sv), Some(bank)) = (self.scrape.as_mut(), self.events.as_mut()) else { return };
        sv.age += f.dt;
        let (fade_in, fade_out, min_max) = bank.plan(SCRAPE_EVENT).map_or((0.5, 0.5, (1.0, 10000.0)), |p| (p.fade_in_ms as f32 / 1000.0, p.fade_out_ms as f32 / 1000.0, (p.min_distance, p.max_distance)));
        let mut out_gain = 1.0;
        if let Some(rest) = sv.fade_out.as_mut() {
            *rest -= f.dt / fade_out.max(1e-3);
            out_gain = rest.max(0.0);
        }
        let in_gain = if fade_in > 0.0 { (sv.age / fade_in).min(1.0) } else { 1.0 };
        let sp = spatialize(&f.listener, &Emitter { pos: sv.pos, vel: [0.0; 3], inner_radius: min_max.0, outer_radius: min_max.1 }, 0.0);
        let mut live = Vec::new();
        let mut entry = EventLogEntry { tick: self.stats.updates, path: format!("{SCRAPE_EVENT}#tick"), size: sv.value, shots: Vec::new() };
        for (shot, clip) in bank.start_fixed(SCRAPE_EVENT, &[("Scrape", sv.value)]) {
            let key = (shot.wave.bank.clone(), shot.wave.index);
            let p = VoiceParams { gain: shot.gain * in_gain * out_gain * sp.gain, pan: sp.pan, pitch: shot.pitch };
            entry.shots.push((shot.wave.bank.clone(), shot.wave.index, shot.wave.file.clone(), p.gain, p.pitch, p.pan));
            let Ok(mut m) = self.mixer.lock() else { return };
            match sv.voices.get(&key) {
                Some(&id) => m.set(id, p),
                None => {
                    let id = m.play(clip, p, true);
                    sv.voices.insert(key.clone(), id);
                }
            }
            live.push(key);
        }
        if let Some(log) = self.event_log.as_mut() {
            log.push(entry);
        }
        if let Ok(mut m) = self.mixer.lock() {
            for (k, &id) in &sv.voices {
                if !live.contains(k) {
                    m.set(id, VoiceParams { gain: 0.0, pan: 0.0, pitch: 1.0 });
                }
            }
            if sv.fade_out.is_some_and(|r| r <= 0.0) {
                sv.voices.values().for_each(|&id| m.stop(id));
                self.scrape = None;
            }
        }
    }

    /// The tyre events of the two sides (`0x85bab0`): the event of a side's surface runs while the car is on it and its five parameters follow the
    /// wheels; a new surface stops the old event and starts the new one.
    fn update_tyres(&mut self, f: &Feed) {
        for side in 0..2 {
            let t = f.tyres[side];
            let want = TYRE_SURFACES.get(t.surface as usize).filter(|s| !s.is_empty()).map(|s| format!("Surface/{s}/Tyre_{}", ["Left", "Right"][side]));
            let params = [("Peel", t.peel), ("Skid", t.skid), ("WheelSpin", t.wheelspin), ("Speed", t.speed), ("Lockup", t.lockup)];
            let mut slot = self.tyres[side].take();
            self.drive_loop(f, &mut slot, want, &params, f.car_pos, 1.0, t.skid, false);
            self.tyres[side] = slot;
        }
    }

    /// The AI cars' crash and roll events (`0x83f030`): when a car starts rolling, `AI_CAR/CRASH` plays once and `AI_CAR/ROLL` loops with
    /// `rollspeed` = half the sum of the absolute velocity components; the `_TAKEDOWN` pair is used for a car taken down by the player.
    fn update_ai_cars(&mut self, f: &Feed) {
        // with the AI-audio option on, these events follow their own 3D law as well (AI_CAR/*: radii 15 / 80, 50 / 150 for the take-downs)
        let own_law = self.ai_engines.is_some();
        self.ai_rolls.resize_with(f.ai_cars.len(), || None);
        self.ai_was.resize(f.ai_cars.len(), false);
        for (k, c) in f.ai_cars.iter().enumerate() {
            let suffix = if c.takedown { "_TAKEDOWN" } else { "" };
            if c.rolling && !self.ai_was[k] {
                self.play_event_with(f, &format!("GenericPowerPlays/AI_CAR/CRASH{suffix}"), 0.0, 1.0, c.pos, None, own_law);
            }
            self.ai_was[k] = c.rolling;
            let want = c.rolling.then(|| format!("GenericPowerPlays/AI_CAR/ROLL{suffix}"));
            let mut slot = self.ai_rolls[k].take();
            self.drive_loop(f, &mut slot, want, &[("rollspeed", c.speed_sum * 0.5)], c.pos, 1.0, c.speed_sum, own_law);
            self.ai_rolls[k] = slot;
        }
    }

    /// The engine events of the AI cars (`0x85c170` creation, `0x85bda0` update): the recording loops for as long as the race runs; its volume follows
    /// the car's speed (`AiVoice`) and its 3D law is the event's own. The event's `rpm` and `load` are never set, so they do not drive anything.
    fn update_ai_engines(&mut self, f: &Feed) {
        let Some(mut ai) = self.ai_engines.take() else { return };
        let n = f.ai_cars.len().min(ai.names.len());
        self.ai_engine_loops.resize_with(ai.names.len(), || None);
        for k in 0..n {
            let c = f.ai_cars[k];
            let vol = ai.voices[k].update(c.speed_mph, c.rolling, ai.muted, f.dt);
            let mut slot = self.ai_engine_loops[k].take();
            self.drive_loop(f, &mut slot, Some(event_path(&ai.names[k])), &[], c.pos, vol, c.speed_mph, true);
            self.ai_engine_loops[k] = slot;
        }
        self.ai_engines = Some(ai);
    }

    /// One looped event: `want` names the event that should run (stopping a different one), its voices follow the parameters `params` each tick.
    #[allow(clippy::too_many_arguments)]
    fn drive_loop(&mut self, f: &Feed, slot: &mut Option<EventLoop>, want: Option<String>, params: &[(&str, f32)], pos: [f32; 3], gain: f32, log_size: f32, own_law: bool) {
        let Some(bank) = self.events.as_mut() else { return };
        if slot.as_ref().map(|l| &l.path) != want.as_ref() {
            if let (Some(old), Ok(mut m)) = (slot.take(), self.mixer.lock()) {
                old.voices.values().for_each(|&id| m.stop(id));
            }
            *slot = want.map(|path| EventLoop { path, voices: HashMap::new() });
        }
        let Some(l) = slot.as_mut() else { return };
        let min_max = bank.plan(&l.path).map_or((1.0, 10000.0), |p| (p.min_distance, p.max_distance));
        let sp = spatialize(&f.listener, &Emitter { pos, vel: [0.0; 3], inner_radius: min_max.0, outer_radius: min_max.1 }, 0.0);
        // the event's own voice law (docs/42 section 9.3): distance gain from its radii, point-source panning reduced by the omni mix **[inf]**
        let (dist_gain, pan) = match own_law.then(|| bank.voice_law(&l.path)).flatten() {
            Some(law) => {
                let d = crate::spatial::distance(f.listener.pos, pos);
                (law.gain(d) * focus_gain(f, pos, d), sp.pan * (1.0 - law.omni(d)))
            }
            None => (sp.gain, sp.pan),
        };
        let mut live = Vec::new();
        let mut entry = EventLogEntry { tick: self.stats.updates, path: format!("{}#tick", l.path), size: log_size, shots: Vec::new() };
        for (shot, clip) in bank.start_fixed(&l.path, params) {
            let key = (shot.wave.bank.clone(), shot.wave.index);
            let p = VoiceParams { gain: shot.gain * gain * dist_gain, pan, pitch: shot.pitch };
            entry.shots.push((shot.wave.bank.clone(), shot.wave.index, shot.wave.file.clone(), p.gain, p.pitch, p.pan));
            let Ok(mut m) = self.mixer.lock() else { return };
            match l.voices.get(&key) {
                Some(&id) => m.set(id, p),
                None => {
                    let id = m.play(clip, p, true);
                    l.voices.insert(key.clone(), id);
                }
            }
            live.push(key);
        }
        if let Ok(mut m) = self.mixer.lock() {
            for (k, &id) in &l.voices {
                if !live.contains(k) {
                    m.set(id, VoiceParams { gain: 0.0, pan: 0.0, pitch: 1.0 });
                }
            }
        }
        if let Some(log) = self.event_log.as_mut() {
            log.push(entry);
        }
    }

    /// Starts the FMOD event `path` once: its single parameter (if any) at `param`, at `pos` with the 3D law `radii` or, without radii, flat in the mix.
    /// Returns the recordings started.
    pub fn play_event(&mut self, f: &Feed, path: &str, param: f32, volume: f32, pos: [f32; 3], radii: Option<(f32, f32)>) -> usize {
        self.play_event_with(f, path, param, volume, pos, radii, false)
    }

    /// [`GameAudio::play_event`]; with `own_law` the event's own 3D law (docs/42 section 9.3) replaces `radii` and the linear fall-off.
    #[allow(clippy::too_many_arguments)]
    fn play_event_with(&mut self, f: &Feed, path: &str, param: f32, volume: f32, pos: [f32; 3], radii: Option<(f32, f32)>, own_law: bool) -> usize {
        let Some(bank) = self.events.as_mut() else { return 0 };
        let law = own_law.then(|| bank.voice_law(path)).flatten();
        let name = bank.plan(path).and_then(|p| p.params.first().map(|q| q.name.clone()));
        let params: Vec<(&str, f32)> = name.iter().map(|n| (n.as_str(), param)).collect();
        let mut entry = EventLogEntry { tick: self.stats.updates, path: path.to_owned(), size: param, shots: Vec::new() };
        let mut started = Vec::new();
        for (shot, clip) in bank.start(path, &params) {
            let sp = match (law, radii) {
                (Some(l), _) => {
                    let sp = spatialize(&f.listener, &Emitter { pos, vel: [0.0; 3], inner_radius: l.inner, outer_radius: l.outer }, 0.0);
                    let d = crate::spatial::distance(f.listener.pos, pos);
                    crate::spatial::Spatial { gain: l.gain(d) * focus_gain(f, pos, d), pan: sp.pan * (1.0 - l.omni(d)), doppler: 1.0 }
                }
                (None, Some((inner, outer))) => spatialize(&f.listener, &Emitter { pos, vel: [0.0; 3], inner_radius: inner, outer_radius: outer }, 0.0),
                (None, None) => crate::spatial::Spatial { gain: 1.0, pan: 0.0, doppler: 1.0 },
            };
            let p = VoiceParams { gain: shot.gain * volume * sp.gain, pan: sp.pan, pitch: shot.pitch * sp.doppler };
            entry.shots.push((shot.wave.bank.clone(), shot.wave.index, shot.wave.file.clone(), p.gain, p.pitch, p.pan));
            started.push((clip, p));
        }
        let n = started.len();
        if let Ok(mut m) = self.mixer.lock() {
            for (clip, p) in started {
                m.play(clip, p, false);
            }
        }
        if n > 0 {
            self.count(&format!("event_{}", path.rsplit('/').next().unwrap_or(path).to_ascii_lowercase()));
        }
        if let Some(log) = self.event_log.as_mut() {
            log.push(entry);
        }
        n
    }

    /// One tick: loops follow the vehicle state, one-shots fire on the edges and events of the feed.
    pub fn update(&mut self, f: &Feed) {
        self.stats.updates += 1;
        let mut shots: Vec<(Sfx, VoiceParams, &'static str)> = Vec::new();
        let mut named: Vec<(Clip, VoiceParams, bool)> = Vec::new();
        let mph = f.speed_mph.abs();
        self.engine.set("rpm", f.rpm);
        self.engine.set("load", f.load);
        let (eg, ep) = (self.engine.volume(), self.engine.pitch());
        if self.grain {
            if let Ok(mut p) = self.grain_params.lock() {
                p.rpm = ((f.rpm - 1000.0) / 5000.0).clamp(0.0, 1.0);
                p.load = f.load;
                if let Some(st) = self.state.as_mut() {
                    use crate::state::update::Input;
                    let silent = !f.racing && f.countdown.is_none();
                    let slip = f.tyres[0].wheelspin.max(f.tyres[1].wheelspin).clamp(0.0, 1.0);
                    let grip = (1.0 - slip) * (0.5 * (f.tyres[0].grip + f.tyres[1].grip)) + slip * 0.5;
                    let input = Input {
                        camera: f.camera as u32,
                        gas: f.gas,
                        brake: f.brake,
                        steer: f.steer,
                        speed_mph: f.speed_mph.abs(),
                        slip,
                        grip,
                        f14: f.wheel_min,
                        f18: f.wheel_max,
                        reverse: f.reverse as u8 as f32,
                        silent,
                        ..Input::default()
                    };
                    let player_rpm = p.player_rpm;
                    replace_pending(&mut p, st.update(&input, f.dt, player_rpm).player_params());
                }
            }
        }
        let eg = if self.grain { 0.0 } else { eg };
        let wind = ((mph - 30.0) / 100.0).clamp(0.0, 1.0).powf(1.5);
        // SettingsSkid threshold 0.2 (Engine_States.xml): below it the tyres are silent
        let skid = ((f.skid - 0.2) / 0.5).clamp(0.0, 1.0) * (f.wheels_down.min(4) as f32 / 4.0);
        let countdown_edge = f.countdown.filter(|c| Some(*c) != self.last_countdown);
        let go_edge = f.racing && !self.last_racing;
        self.last_countdown = f.countdown;
        self.last_racing = f.racing;
        if countdown_edge.is_some() {
            shots.push((Sfx::CountBeep, VoiceParams::default(), "countdown_beep"));
        }
        if go_edge {
            shots.push((Sfx::GoBeep, VoiceParams::default(), "go_beep"));
        }
        let car_events = if self.events.as_ref().is_some_and(|b| b.has_event(crate::carfx::ENV_EVENTS[0])) { Some(self.car_events(f)) } else { None };
        for Impact { kind, strength, pan, .. } in f.impacts.iter().filter(|_| car_events.is_none()) {
            let gain = (strength / 15.0).clamp(0.15, 1.0);
            let p = VoiceParams { gain, pan: *pan, pitch: 1.0 };
            shots.push(match kind {
                ImpactKind::Landing => (Sfx::Landing, p, "landing"),
                ImpactKind::Hit | ImpactKind::CarHit | ImpactKind::ObjectHit if *strength > 8.0 => (Sfx::ImpactLarge, p, "impact_large"),
                ImpactKind::Hit | ImpactKind::CarHit | ImpactKind::ObjectHit => (Sfx::ImpactSmall, p, "impact_small"),
            });
        }
        for Cue { name_id, pos, inner, outer } in &f.cues {
            let sp = spatialize(&f.listener, &Emitter { pos: *pos, vel: [0.0; 3], inner_radius: *inner, outer_radius: *outer }, 0.0);
            let p = VoiceParams { gain: sp.gain, pan: sp.pan, pitch: 1.0 };
            match self.sounds.named.get(name_id) {
                Some(s) => named.push((pick(s, &mut self.variant), p, false)),
                None => match self.sounds.sounds.get(&Sfx::Blast) {
                    Some(s) => {
                        self.stats.missing_cues += 1;
                        named.push((pick(s, &mut self.variant), p, true));
                    }
                    None => self.stats.missing_cues += 1,
                },
            }
        }
        let mx = self.mixer.clone();
        let Ok(mut m) = mx.lock() else { return };
        for (sfx, p) in [
            (Sfx::Engine, VoiceParams { gain: eg * 0.55, pan: 0.0, pitch: ep }),
            (Sfx::Wind, VoiceParams { gain: wind * 0.5, pan: 0.0, pitch: 0.8 + mph / 250.0 }),
            (Sfx::Skid, VoiceParams { gain: if self.events.as_ref().is_some_and(|b| b.has_event("Surface/Tarmac/Tyre_Left")) { 0.0 } else { skid * 0.6 }, pan: 0.0, pitch: 0.85 + 0.3 * f.skid.clamp(0.0, 1.0) }),
        ] {
            if let Some(id) = self.voices.get(&sfx) {
                m.set(*id, p);
            }
        }
        for (sfx, p, name) in shots {
            if let Some(s) = self.sounds.sounds.get(&sfx) {
                m.play(pick(s, &mut self.variant), p, false);
                self.count(name);
            }
        }
        for (clip, p, tag) in car_events.into_iter().flatten() {
            m.play(clip, p, false);
            if let Some(tag) = tag {
                self.count(&tag);
            }
        }
        for (clip, p, stand_in) in named {
            m.play(clip, p, false);
            self.count(if stand_in { "powerplay_cue_stand_in" } else { "powerplay_cue" });
        }
        self.music.update(&mut m, f);
        drop(m);
        for e in &f.events {
            if let Some(&path) = self.event_ids.get(&e.path_id) {
                self.play_event(f, path, e.param, e.volume, e.pos, (e.outer > 0.0).then_some((e.inner, e.outer)));
            }
        }
        self.update_scrape(f);
        self.update_tyres(f);
        self.update_ai_cars(f);
        self.update_ai_engines(f);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(g: &mut GameAudio, f: &Feed, n: usize) -> f32 {
        let mut out = vec![0.0; 2 * 735];
        let mut peak = 0.0f32;
        for _ in 0..n {
            g.update(f);
            g.mixer.lock().unwrap().render(&mut out);
            peak = out.iter().fold(peak, |a, x| a.max(x.abs()));
        }
        peak
    }

    #[test]
    fn engine_is_louder_with_rpm_and_one_shots_fire_once() {
        let mut g = GameAudio::new(44100, SoundSet::stand_ins(44100), Music::default());
        let idle = run(&mut g, &Feed { rpm: 1000.0, ..Feed::default() }, 30);
        let fast = run(&mut g, &Feed { rpm: 5500.0, load: 1.0, speed_mph: 100.0, ..Feed::default() }, 30);
        assert!(fast > idle && idle > 0.0, "{idle} {fast}");
        let mut f = Feed { countdown: Some(3), ..Feed::default() };
        run(&mut g, &f, 5);
        f.countdown = Some(2);
        run(&mut g, &f, 5);
        f.countdown = None;
        f.racing = true;
        run(&mut g, &f, 5);
        assert_eq!((g.stats.played["countdown_beep"], g.stats.played["go_beep"]), (2, 1));
        f.impacts = vec![Impact { kind: ImpactKind::Hit, strength: 12.0, slip: 0.0, pan: 0.0 }];
        run(&mut g, &f, 1);
        assert_eq!(g.stats.played["impact_large"], 1);
    }

    #[test]
    fn grain_engine_replaces_the_stand_in_loop() {
        use ss_audio_formats::TonicBank;
        let mut f = Vec::new();
        let le = |v: &mut Vec<u8>, w: &[u32]| w.iter().for_each(|x| v.extend(x.to_le_bytes()));
        le(&mut f, &[8, 0, 1, 0, 0, 44100, 0, 1, 1, 0, 1]);
        le(&mut f, &[50, 32, 0, 0, 0]);
        f.extend([0, 0, 0, 0]);
        f.extend([0x77; 28]);
        let bank = TonicBank::parse(&f).unwrap();
        let mut g = GameAudio::new(44100, SoundSet::stand_ins(44100), Music::default());
        g.use_grain_engine(GrainEngine::from_bank(&bank, 44100).unwrap(), "test.tonic");
        assert!(run(&mut g, &Feed { rpm: 3000.0, load: 1.0, ..Feed::default() }, 5) > 0.0);
        assert!(g.sounds.report().iter().any(|l| l.starts_with("Engine: test.tonic/granular engine")));
    }

    #[test]
    fn unknown_powerplay_cue_plays_the_blast_stand_in_and_is_counted() {
        let mut g = GameAudio::new(44100, SoundSet::stand_ins(44100), Music::default());
        let f = Feed { cues: vec![Cue { name_id: 1, pos: [10.0, 0.0, 0.0], inner: 5.0, outer: 50.0 }], ..Feed::default() };
        run(&mut g, &f, 1);
        assert_eq!((g.stats.missing_cues, g.stats.played["powerplay_cue_stand_in"]), (1, 1));
    }

    #[test]
    fn a_block_replaced_before_it_is_taken_keeps_its_one_shots() {
        use crate::grain::{PlayerParams, Trigger};
        use crate::tonic_dsp::DspSettings;
        let block = |armed: &[usize]| {
            let mut triggers = [Trigger::default(); 10];
            for &k in armed {
                triggers[k] = Trigger { armed: true, strength: 1.0, kind: k as u32, ..Trigger::default() };
            }
            PlayerParams { rpm: 0.0, rpm_rate: 1.0, load: 0.0, load_rate: 1.0, exhaust: 1.0, engine: 1.0, master: 1.0, pitch: 0.0, pitch_rate: 1.0, accel: [1.0; 2], over_run: [1.0; 2], idle: [1.0; 2], window: 5, dsp: DspSettings::default(), master_post: 1.0, bumper: false, triggers }
        };
        let mut link = GrainLink::default();
        replace_pending(&mut link, block(&[1, 7]));
        replace_pending(&mut link, block(&[]));
        replace_pending(&mut link, block(&[3]));
        assert_eq!(link.spill.iter().map(|t| t.kind).collect::<Vec<_>>(), [1], "the boost slot is not polled and the empty block adds nothing");
        assert_eq!(link.params.as_ref().unwrap().shots().map(|t| t.kind).collect::<Vec<_>>(), [3]);
    }

    #[test]
    fn stand_in_report_names_every_sound() {
        let r = SoundSet::stand_ins(8000).report();
        assert!(r.len() >= 9 && r.iter().all(|l| l.contains("STAND-IN")));
    }
}
