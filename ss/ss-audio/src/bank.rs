//! Reading the shipped banks into [`Clip`]s: an `.fsb` through any `Read + Seek`, and the `.fev` projects as a catalogue
//! from event path to waves (bank, index in the bank), so an event name resolves to its recordings the way the game's
//! sound definitions do. Event layers that the FEV reader leaves empty (docs/42 section 1.2) fall back to a sample-name search.
use crate::mixer::Clip;
use ss_audio_formats::{decode_mpeg, EventGroup, Fev, Fsb, Wave};
use std::io::{Read, Seek, SeekFrom};

pub struct FsbFile<R: Read + Seek> {
    pub fsb: Fsb,
    r: R,
}

impl<R: Read + Seek> FsbFile<R> {
    pub fn open(mut r: R) -> Result<Self, String> {
        let mut head = [0u8; 12];
        r.seek(SeekFrom::Start(0)).and_then(|_| r.read_exact(&mut head)).map_err(|e| e.to_string())?;
        let n = Fsb::headers_len(&head).ok_or("short FSB header")?;
        let mut buf = vec![0u8; n];
        r.seek(SeekFrom::Start(0)).and_then(|_| r.read_exact(&mut buf)).map_err(|e| e.to_string())?;
        Ok(FsbFile { fsb: Fsb::parse(&buf).map_err(|e| format!("{e:?}"))?, r })
    }

    pub fn find(&self, pred: impl Fn(&str) -> bool) -> Option<usize> {
        self.fsb.samples.iter().position(|s| pred(&s.name))
    }

    /// Decoded sample `i`, with the bank's loop points when the sample is flagged as a loop.
    pub fn clip(&mut self, i: usize) -> Result<Clip, String> {
        let range = self.fsb.sample_range(i).ok_or("sample index out of range")?;
        let mut payload = vec![0u8; (range.end - range.start) as usize];
        self.r.seek(SeekFrom::Start(range.start)).and_then(|_| self.r.read_exact(&mut payload)).map_err(|e| e.to_string())?;
        let d = decode_mpeg(&payload).map_err(|e| format!("{}: {e:?}", self.fsb.samples[i].name))?;
        let s = &self.fsb.samples[i];
        let loop_frames = (s.is_looping() && s.loop_end > s.loop_start).then_some((s.loop_start as usize, s.loop_end as usize));
        Ok(Clip { data: d.samples.into(), channels: d.channels, rate: d.sample_rate, loop_frames })
    }
}

/// `path` is `Group/Sub/Event` (a leading slash is ignored); the project name is compared without case, leading underscores and a `debug_` prefix.
pub struct Catalog {
    pub fevs: Vec<Fev>,
}

pub(crate) fn walk<'a>(groups: &'a [EventGroup], parts: &[&str]) -> Option<&'a ss_audio_formats::Event> {
    let first = parts.first()?;
    let (g, rest) = (groups.iter().find(|g| g.name.eq_ignore_ascii_case(first))?, &parts[1..]);
    if rest.len() == 1 {
        g.events.iter().find(|e| e.name.eq_ignore_ascii_case(rest[0]))
    } else {
        walk(&g.children, rest)
    }
}

pub(crate) fn bare(project: &str) -> String {
    let p = project.to_ascii_lowercase();
    let p = p.trim_start_matches('_');
    p.strip_prefix("debug_").unwrap_or(p).to_owned()
}

impl Catalog {
    pub fn new(fevs: Vec<Fev>) -> Self {
        Catalog { fevs }
    }

    /// The event `Project/Group/.../Event` with the project it belongs to; the project name is compared as in [`Catalog::locate`].
    pub fn event(&self, full: &str) -> Option<(&Fev, &ss_audio_formats::Event)> {
        let (project, path) = full.split_once('/')?;
        let parts: Vec<&str> = path.split('/').filter(|s| !s.is_empty()).collect();
        if parts.len() < 2 {
            return None;
        }
        self.fevs.iter().filter(|f| bare(&f.project) == bare(project)).find_map(|f| walk(&f.groups, &parts).map(|e| (f, e)))
    }

    /// The waves of the event's sound definitions, in definition order. `project` may be empty to search every project.
    pub fn waves(&self, project: &str, path: &str) -> Vec<&Wave> {
        let parts: Vec<&str> = path.split('/').filter(|s| !s.is_empty()).collect();
        if parts.len() < 2 {
            return Vec::new();
        }
        for fev in self.fevs.iter().filter(|f| project.is_empty() || bare(&f.project) == bare(project)) {
            if let Some(e) = walk(&fev.groups, &parts) {
                return e.sound_def_refs().iter().filter_map(|&i| fev.sound_defs.get(i as usize)).flat_map(|d| d.waves.iter()).collect();
            }
        }
        Vec::new()
    }
}

/// Where the recording of an event named `Project/Group/Event` is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Found {
    /// A sound definition of the event lists it.
    Wave { bank: String, index: usize, file: String },
    /// The event has no decoded layer: the first sample of the project's bank whose name starts with the event name.
    Leaf { bank: String, leaf: String },
    None,
}

impl Catalog {
    pub fn locate(&self, full: &str) -> Found {
        let (project, path) = full.split_once('/').unwrap_or(("", full));
        if let Some(w) = self.waves(project, path).first() {
            let file = w.file.rsplit(['/', '\\']).next().unwrap_or("").trim_end_matches(".wav").to_owned();
            return Found::Wave { bank: bank_stem(w), index: w.fsb_index as usize, file };
        }
        let known = self.fevs.iter().any(|f| bare(&f.project) == bare(project));
        match path.rsplit('/').next() {
            Some(leaf) if known => Found::Leaf { bank: format!("debug_{}", bare(project)), leaf: leaf.to_owned() },
            _ => Found::None,
        }
    }
}

/// Lower-case bank name of a wave (the `.fsb` file stem), whatever path the FEV stores.
pub fn bank_stem(wave: &Wave) -> String {
    wave.bank.rsplit(['/', '\\']).next().unwrap_or("").trim_end_matches(".fsb").to_ascii_lowercase()
}
