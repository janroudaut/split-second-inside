//! FMOD projects and banks held in memory: events resolved by path, their recordings decoded on first use.
//! Bytes in, no I/O: the caller reads the `.fev` and `.fsb` files (from the install or from `resident.ark`).
use crate::bank::{Catalog, FsbFile};
use crate::fevplay::{EventPlan, Shot, WaveRef};
use crate::mixer::Clip;
use ss_audio_formats::Fev;
use std::collections::HashMap;
use std::io::Cursor;

type Bank = FsbFile<Cursor<Vec<u8>>>;

#[derive(Default)]
pub struct EventBank {
    catalog: Option<Catalog>,
    banks: HashMap<String, Bank>,
    clips: HashMap<(String, usize), Option<Clip>>,
    plans: HashMap<String, Option<EventPlan>>,
    rng: u32,
    /// Recordings that could not be decoded or found, for the run report.
    pub misses: Vec<String>,
}

impl EventBank {
    pub fn new() -> Self {
        EventBank { rng: 0x2545_f491, ..Default::default() }
    }

    pub fn add_project(&mut self, fev_bytes: &[u8]) -> Result<(), String> {
        let fev = Fev::parse(fev_bytes).map_err(|e| e.to_string())?;
        self.catalog.get_or_insert_with(|| Catalog::new(Vec::new())).fevs.push(fev);
        self.plans.clear();
        Ok(())
    }

    /// `stem` is the bank's file stem in lower case (`collision`).
    pub fn add_bank(&mut self, stem: &str, bytes: Vec<u8>) -> Result<(), String> {
        self.banks.insert(stem.to_ascii_lowercase(), Bank::open(Cursor::new(bytes))?);
        Ok(())
    }

    pub fn projects(&self) -> Vec<&str> {
        self.catalog.iter().flat_map(|c| c.fevs.iter().map(|f| f.project.as_str())).collect()
    }

    pub fn plan(&mut self, path: &str) -> Option<&EventPlan> {
        let key = path.to_ascii_lowercase();
        if !self.plans.contains_key(&key) {
            let p = self.catalog.as_ref().and_then(|c| c.event(path)).map(|(f, e)| EventPlan::from_event(f, e));
            self.plans.insert(key.clone(), p);
        }
        self.plans[&key].as_ref()
    }

    pub fn clip(&mut self, w: &WaveRef) -> Option<Clip> {
        let key = (w.bank.clone(), w.index);
        if let Some(c) = self.clips.get(&key) {
            return c.clone();
        }
        let c = match self.banks.get_mut(&w.bank) {
            None => Err(format!("bank {} not loaded", w.bank)),
            Some(b) => b.clip(w.index),
        };
        if let Err(e) = &c {
            self.misses.push(format!("{}#{} {}: {e}", w.bank, w.index, w.file));
        }
        self.clips.insert(key, c.clone().ok());
        c.ok()
    }

    /// The 3D law of the event's voice (its `InnerRadius`, `OuterRadius`, ... properties).
    pub fn voice_law(&self, path: &str) -> Option<crate::voice3d::VoiceLaw> {
        self.catalog.as_ref()?.event(path).map(|(_, e)| crate::voice3d::VoiceLaw::from_event(e))
    }

    pub fn has_event(&self, path: &str) -> bool {
        self.catalog.as_ref().is_some_and(|c| c.event(path).is_some())
    }

    /// The recordings of the event `path` for the parameter values `params` (by name; unnamed parameters keep their minimum), decoded.
    pub fn start(&mut self, path: &str, params: &[(&str, f32)]) -> Vec<(Shot, Clip)> {
        let seed = self.rng;
        let (shots, next) = self.start_seeded(path, params, seed);
        self.rng = next;
        shots
    }

    /// Like [`EventBank::start`] with the same picks at every call: a running loop re-evaluates its parameter each tick without changing recordings.
    pub fn start_fixed(&mut self, path: &str, params: &[(&str, f32)]) -> Vec<(Shot, Clip)> {
        self.start_seeded(path, params, 1).0
    }

    fn start_seeded(&mut self, path: &str, params: &[(&str, f32)], seed: u32) -> (Vec<(Shot, Clip)>, u32) {
        let Some(plan) = self.plan(path) else { return (Vec::new(), seed) };
        let values: Vec<f32> = plan.params.iter().map(|p| params.iter().find(|(n, _)| n.eq_ignore_ascii_case(&p.name)).map_or(p.min, |(_, v)| v.clamp(p.min, p.max))).collect();
        let plan = plan.clone();
        let mut rng = seed;
        let shots = plan.shots(&values, &mut rng);
        (shots.into_iter().filter_map(|s| self.clip(&s.wave).map(|c| (s, c))).collect(), rng)
    }
}
