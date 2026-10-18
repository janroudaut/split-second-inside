//! The sound director: turns the per-tick [`Feed`] of the simulation into voices on a [`Mixer`]. Every sound is looked up in a
//! [`SoundSet`]; a recording from the install wins, a synthesised stand-in ([`crate::synth`]) fills the rest, and each clip says which it is
//! ([`Origin`]) so the report of a run can list the stand-ins (docs/42 section 5).
use crate::engine::{engine_event, EngineVoiceMap};
use crate::event::EventInstance;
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
    grain_params: Arc<Mutex<(f32, f32)>>,
    grain: bool,
    voices: HashMap<Sfx, VoiceId>,
    last_countdown: Option<u8>,
    last_racing: bool,
    variant: u32,
}

const MASTER: f32 = 0.8;

impl GameAudio {
    pub fn new(rate: u32, sounds: SoundSet, music: Music) -> Self {
        let mut mixer = Mixer::new(rate);
        mixer.master = MASTER;
        let mut g = GameAudio {
            mixer: Arc::new(Mutex::new(mixer)),
            sounds,
            music,
            stats: Stats::default(),
            engine: EventInstance::new(engine_event(&engine_map(1000.0))),
            grain_params: Arc::new(Mutex::new((0.0, 0.0))),
            grain: false,
            voices: HashMap::new(),
            last_countdown: None,
            last_racing: false,
            variant: 0,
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
                let (rpm, load) = p.lock().map(|g| *g).unwrap_or_default();
                e.render(rpm, load, out);
            }));
            self.grain = true;
        }
        if let Some(s) = self.sounds.sounds.get_mut(&Sfx::Engine) {
            s.variants.iter_mut().for_each(|v| v.1 = Origin::Bank { bank: label.to_owned(), index: 0, name: "granular engine".to_owned() });
        }
    }

    fn start_loops(&mut self) {
        let Ok(mut m) = self.mixer.lock() else { return };
        for (sfx, gain) in [(Sfx::Engine, 0.0), (Sfx::Wind, 0.0), (Sfx::Skid, 0.0), (Sfx::Ambience, 0.35)] {
            if let Some(s) = self.sounds.sounds.get(&sfx) {
                let id = m.play(s.variants[0].0.clone(), VoiceParams { gain, pan: 0.0, pitch: 1.0 }, true);
                self.voices.insert(sfx, id);
            }
        }
    }

    fn count(&mut self, what: &str) {
        *self.stats.played.entry(what.to_owned()).or_default() += 1;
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
                *p = (((f.rpm - 1000.0) / 5000.0).clamp(0.0, 1.0), f.load);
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
        for Impact { kind, strength, pan } in &f.impacts {
            let gain = (strength / 15.0).clamp(0.15, 1.0);
            let p = VoiceParams { gain, pan: *pan, pitch: 1.0 };
            shots.push(match kind {
                ImpactKind::Landing => (Sfx::Landing, p, "landing"),
                ImpactKind::Hit if *strength > 8.0 => (Sfx::ImpactLarge, p, "impact_large"),
                ImpactKind::Hit => (Sfx::ImpactSmall, p, "impact_small"),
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
            (Sfx::Skid, VoiceParams { gain: skid * 0.6, pan: 0.0, pitch: 0.85 + 0.3 * f.skid.clamp(0.0, 1.0) }),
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
        for (clip, p, stand_in) in named {
            m.play(clip, p, false);
            self.count(if stand_in { "powerplay_cue_stand_in" } else { "powerplay_cue" });
        }
        self.music.update(&mut m, f);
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
        f.impacts = vec![Impact { kind: ImpactKind::Hit, strength: 12.0, pan: 0.0 }];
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
    fn stand_in_report_names_every_sound() {
        let r = SoundSet::stand_ins(8000).report();
        assert!(r.len() >= 9 && r.iter().all(|l| l.contains("STAND-IN")));
    }
}
