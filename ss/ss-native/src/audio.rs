//! Sound of the first-lap slice on the default output device (WASAPI through `cpal`), feature `audio`, Windows only (docs/42 section 5).
//! Recordings come from the install's banks where they exist; everything else is a tagged synthesised stand-in (`SoundSet::report`).
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use ss_audio::backend::{AudioBackend, RenderFn};
use ss_audio::bank::{Catalog, Found, FsbFile};
use ss_audio::feed::{name_id, Cue, Feed};
use ss_audio::game::{GameAudio, Origin, Sfx, Sound, SoundSet};
use ss_audio::mixer::Clip;
use ss_audio::music::{Music, MusicCue};
use ss_audio_formats::Fev;
use ss_sandbox::audio::Feeder;
use ss_sandbox::Session;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::Arc;
use std::time::Instant;

/// Counters of the audio callback, written there and read by the report.
#[derive(Default)]
pub struct Stats {
    pub callbacks: AtomicU64,
    pub frames: AtomicU64,
    pub render_ns_sum: AtomicU64,
    pub render_ns_max: AtomicU64,
    /// Callbacks whose mix took longer than the audio it produced lasts.
    pub deadline_misses: AtomicU64,
    pub gap_ns_max: AtomicU64,
    pub errors: AtomicU64,
}

pub struct CpalBackend {
    rate: u32,
    channels: usize,
    device: cpal::Device,
    stream: Option<cpal::Stream>,
    pub stats: Arc<Stats>,
}

impl CpalBackend {
    pub fn new() -> Result<Self, String> {
        let device = cpal::default_host().default_output_device().ok_or("no output device")?;
        let cfg = device.default_output_config().map_err(|e| e.to_string())?;
        if cfg.sample_format() != cpal::SampleFormat::F32 {
            return Err(format!("output format {} is not f32", cfg.sample_format()));
        }
        Ok(CpalBackend { rate: cfg.sample_rate(), channels: cfg.channels() as usize, device, stream: None, stats: Arc::default() })
    }

    pub fn describe(&self) -> String {
        format!("{} Hz, {} channels", self.rate, self.channels)
    }
}

impl AudioBackend for CpalBackend {
    fn sample_rate(&self) -> u32 {
        self.rate
    }

    fn start(&mut self, mut render: RenderFn) -> Result<(), String> {
        let config = cpal::StreamConfig { channels: self.channels as u16, sample_rate: self.rate, buffer_size: cpal::BufferSize::Default };
        let (ch, rate) = (self.channels, self.rate as f64);
        let (st, st_err) = (self.stats.clone(), self.stats.clone());
        let mut stereo = Vec::new();
        let mut last: Option<Instant> = None;
        let stream = self
            .device
            .build_output_stream(
                config,
                move |out: &mut [f32], _| {
                    let t0 = Instant::now();
                    if let Some(l) = last {
                        st.gap_ns_max.fetch_max(t0.duration_since(l).as_nanos() as u64, Relaxed);
                    }
                    last = Some(t0);
                    let frames = out.len() / ch;
                    stereo.resize(frames * 2, 0.0);
                    render(&mut stereo);
                    for (o, s) in out.chunks_mut(ch).zip(stereo.chunks(2)) {
                        o.fill(0.0);
                        o[0] = s[0];
                        if ch > 1 {
                            o[1] = s[1];
                        }
                    }
                    let ns = t0.elapsed().as_nanos() as u64;
                    st.callbacks.fetch_add(1, Relaxed);
                    st.frames.fetch_add(frames as u64, Relaxed);
                    st.render_ns_sum.fetch_add(ns, Relaxed);
                    st.render_ns_max.fetch_max(ns, Relaxed);
                    if ns as f64 > frames as f64 / rate * 1e9 {
                        st.deadline_misses.fetch_add(1, Relaxed);
                    }
                },
                move |e| {
                    st_err.errors.fetch_add(1, Relaxed);
                    eprintln!("audio: {e}");
                },
                None,
            )
            .map_err(|e| e.to_string())?;
        stream.play().map_err(|e| e.to_string())?;
        self.stream = Some(stream);
        Ok(())
    }
}

fn find_file(dir: &Path, name: &str) -> Option<PathBuf> {
    for e in std::fs::read_dir(dir).ok()?.flatten() {
        let p = e.path();
        if p.is_dir() {
            if let Some(f) = find_file(&p, name) {
                return Some(f);
            }
        } else if p.file_name().is_some_and(|n| n.eq_ignore_ascii_case(name)) {
            return Some(p);
        }
    }
    None
}

struct Banks {
    dir: PathBuf,
    open: Vec<(String, FsbFile<File>)>,
}

impl Banks {
    fn get(&mut self, stem: &str) -> Result<&mut FsbFile<File>, String> {
        if let Some(i) = self.open.iter().position(|(s, _)| s == stem) {
            return Ok(&mut self.open[i].1);
        }
        let p = find_file(&self.dir, &format!("{stem}.fsb")).ok_or_else(|| format!("bank {stem} not found"))?;
        let f = FsbFile::open(File::open(&p).map_err(|e| format!("{}: {e}", p.display()))?)?;
        self.open.push((stem.to_owned(), f));
        Ok(&mut self.open.last_mut().unwrap().1)
    }

    /// Sample `index` of `stem`, expected to be called `name` (case-insensitive prefix); a stale index falls back to the first sample of that name.
    fn sample(&mut self, stem: &str, index: Option<usize>, name: &str) -> Result<(Clip, Origin), String> {
        let b = self.get(stem)?;
        let want = name.to_ascii_lowercase();
        let ok = |n: &str| n.to_ascii_lowercase().starts_with(&want);
        let i = match index.filter(|&i| b.fsb.samples.get(i).is_some_and(|s| ok(&s.name))) {
            Some(i) => i,
            None => b.find(ok).ok_or_else(|| format!("{stem}: no sample {name}"))?,
        };
        let origin = Origin::Bank { bank: stem.to_owned(), index: i, name: b.fsb.samples[i].name.clone() };
        Ok((b.clip(i)?, origin))
    }
}

/// The level's streamed bank stem (`downtown_streamed`, ...): the bank whose name starts like the level or the other way round.
fn level_bank(release: &Path, level: &str) -> Option<String> {
    std::fs::read_dir(release.join("locales"))
        .ok()?
        .flatten()
        .flat_map(|d| std::fs::read_dir(d.path()).into_iter().flatten().flatten())
        .filter_map(|f| f.path().file_stem().map(|s| s.to_string_lossy().into_owned()))
        .find(|s| s.strip_suffix("_streamed").is_some_and(|b| level.starts_with(b) || b.starts_with(level)))
}

pub struct Loaded {
    pub sounds: SoundSet,
    pub music: Music,
    pub notes: Vec<String>,
    pub load_ms: u128,
}

/// Reads what the install has for this level; every failure is a note and leaves the stand-in in place.
pub fn load(game: &Path, level: &str, rate: u32, track: u32, pp_sound_names: &[String]) -> Loaded {
    let t0 = Instant::now();
    let release = game.join("data/audio/release");
    let mut banks = Banks { dir: release.clone(), open: Vec::new() };
    let mut sounds = SoundSet::stand_ins(rate);
    let mut notes = Vec::new();
    let set_variants = |sounds: &mut SoundSet, sfx: Sfx, v: Vec<Result<(Clip, Origin), String>>, looped: bool, notes: &mut Vec<String>| {
        let mut ok = Vec::new();
        for r in v {
            match r {
                Ok((c, o)) => ok.push((if looped { c.crossfade_looped(4000) } else { c }, o)),
                Err(e) => notes.push(e),
            }
        }
        sounds.set(sfx, ok);
    };
    let mut n = Vec::new();
    let small: Vec<_> = (1..=5).map(|k| banks.sample("debug_collision", None, &format!("small{k}.wav"))).collect();
    let large: Vec<_> = (1..=5).map(|k| banks.sample("debug_collision", None, &format!("large{k}.wav"))).collect();
    set_variants(&mut sounds, Sfx::ImpactSmall, small, false, &mut n);
    set_variants(&mut sounds, Sfx::ImpactLarge, large, false, &mut n);
    set_variants(&mut sounds, Sfx::Skid, vec![banks.sample("debug_surface", None, "DryTarmac_Skid1")], true, &mut n);
    set_variants(&mut sounds, Sfx::Landing, (1..=3).map(|k| banks.sample("debug_surface", None, &format!("ONE_SHOT_{k}"))).collect(), false, &mut n);
    if let Some(stem) = level_bank(&release, level) {
        if let Ok(b) = banks.get(&stem) {
            let wind = b.find(|s| s.to_ascii_lowercase().starts_with("wind loop"));
            let amb = b.find(|s| s.to_ascii_lowercase().contains("general ambience"));
            if let Some(i) = wind {
                set_variants(&mut sounds, Sfx::Wind, vec![banks.sample(&stem, Some(i), "wind loop")], true, &mut n);
            }
            if let Some(i) = amb {
                set_variants(&mut sounds, Sfx::Ambience, vec![banks.sample(&stem, Some(i), "")], true, &mut n);
            }
        }
    } else {
        n.push(format!("no streamed bank for level {level}"));
    }
    if !sounds.sounds.contains_key(&Sfx::Ambience) {
        set_variants(&mut sounds, Sfx::Ambience, vec![banks.sample("global_streamed", None, "generic general ambience")], true, &mut n);
    }

    let mut fevs = Vec::new();
    if let Ok(d) = std::fs::read_dir(&release) {
        for sub in d.flatten().filter(|e| e.path().is_dir()) {
            for f in std::fs::read_dir(sub.path()).into_iter().flatten().flatten().filter(|f| f.path().extension().is_some_and(|x| x == "fev")) {
                match std::fs::read(f.path()).map_err(|e| e.to_string()).and_then(|b| Fev::parse(&b).map_err(|e| format!("{e:?}"))) {
                    Ok(fev) => fevs.push(fev),
                    Err(e) => n.push(format!("{}: {e}", f.path().display())),
                }
            }
        }
    }
    let cat = Catalog::new(fevs);
    let load_found = |banks: &mut Banks, f: Found, n: &mut Vec<String>| -> Option<(Clip, Origin)> {
        let r = match f {
            Found::Wave { bank, index, file } => banks.sample(&bank, Some(index), &file),
            Found::Leaf { bank, leaf } => banks.sample(&bank, None, &leaf),
            Found::None => return None,
        };
        r.map_err(|e| n.push(e)).ok()
    };
    let mut music = Music::default();
    let t = format!("InGame_Track_{track:02}");
    for (cue, path) in [
        (MusicCue::Race1, format!("{t}/RaceSection01")),
        (MusicCue::Race2, format!("{t}/RaceSection02")),
        (MusicCue::Race3, format!("{t}/RaceSection03")),
        (MusicCue::Dash, format!("{t}/RaceSectionDash")),
        (MusicCue::Result, format!("{t}/ResultScreen")),
        (MusicCue::Win1, "FinishStingers/1st_place".into()),
        (MusicCue::Win2, "FinishStingers/2nd_place".into()),
        (MusicCue::Win3, "FinishStingers/3rd_place".into()),
        (MusicCue::Lose, "FinishStingers/loose".into()),
    ] {
        match load_found(&mut banks, cat.locate(&format!("Music/{path}")), &mut n) {
            Some((c, o)) => {
                notes.push(format!("music {cue:?} = {path}: {}", match &o { Origin::Bank { name, .. } => name.clone(), Origin::StandIn(s) => s.to_string() }));
                music.clips.insert(cue, c);
            }
            None => notes.push(format!("music {cue:?} = {path}: not loaded")),
        }
    }
    for full in pp_sound_names {
        if let Some(c) = load_found(&mut banks, cat.locate(full), &mut n) {
            sounds.named.insert(name_id(full), Sound { variants: vec![c] });
        }
    }
    notes.extend(n);
    Loaded { sounds, music, notes, load_ms: t0.elapsed().as_millis() }
}

pub struct NativeAudio {
    pub game: GameAudio,
    feeder: Option<Feeder>,
    backend: CpalBackend,
    started: Instant,
    pub notes: Vec<String>,
}

impl NativeAudio {
    /// `feeder` is `None` for the device self-test, which supplies its own feeds.
    pub fn open(game_dir: &Path, level: &str, track: u32, feeder: Option<Feeder>, events: Option<(ss_audio::events::EventBank, Vec<String>)>, pp_names: &[String]) -> Result<Self, String> {
        let mut backend = CpalBackend::new()?;
        let l = load(game_dir, level, backend.sample_rate(), track, pp_names);
        let mut game = GameAudio::new(backend.sample_rate(), l.sounds, l.music);
        let engine_note = match feeder.as_ref().map(|f| (f.tonic.as_ref(), f.grain_engine(backend.sample_rate()))) {
            Some((Some(t), Some(e))) => {
                let note = format!("engine: Tonic bank {} ({} Hz)", t.path, e.bank_rate());
                game.use_grain_engine(e, &t.path);
                if let Some(f) = feeder.as_ref() {
                    game.use_state_engine(f.state_engine());
                }
                note
            }
            Some((Some(t), None)) => format!("engine: {} cannot be read, stand-in", t.path),
            Some((None, _)) => "engine: no Tonic bank for the car in resident.ark, stand-in".to_owned(),
            None => "engine: no feeder, stand-in".to_owned(),
        };
        let mut notes_events = Vec::new();
        if let Some((bank, n)) = events {
            notes_events.push(format!("events: {} projects from resident.ark ({})", bank.projects().len(), bank.projects().join(", ")));
            notes_events.extend(n);
            game.use_event_bank(bank);
        }
        let mixer = game.mixer.clone();
        backend.start(Box::new(move |out| match mixer.lock() {
            Ok(mut m) => m.render(out),
            Err(_) => out.fill(0.0),
        }))?;
        let mut notes = l.notes;
        notes.insert(0, format!("loaded in {} ms; device {}", l.load_ms, backend.describe()));
        notes.insert(1, engine_note);
        notes.extend(notes_events);
        notes.extend(game.sounds.report().into_iter().map(|s| format!("sound {s}")));
        Ok(NativeAudio { game, feeder, backend, started: Instant::now(), notes })
    }

    pub fn tick(&mut self, s: &Session, throttle: f32, cues: Vec<Cue>) {
        if let Some(f) = self.feeder.as_mut().and_then(|f| f.feed(s, throttle, cues)) {
            self.game.update(&f);
        }
    }

    pub fn update(&mut self, f: &Feed) {
        self.game.update(f);
    }

    /// Keeps only the one-shots of the event bank (the menu has no ambience).
    pub fn menu_only(&mut self) {
        self.game.stop_loops();
    }

    /// A flat one-shot of the event bank (the menu sounds).
    pub fn play_event(&mut self, path: &str) {
        self.game.play_event(&Feed::default(), path, 0.0, 1.0, [0.0; 3], None);
    }

    /// Measured facts of the run so far, one per line.
    pub fn report(&self) -> Vec<String> {
        let s = &self.backend.stats;
        let (cb, fr) = (s.callbacks.load(Relaxed), s.frames.load(Relaxed));
        let secs = self.started.elapsed().as_secs_f64();
        let expected = secs * self.backend.sample_rate() as f64;
        let mut v = vec![
            format!("audio: {cb} callbacks, {fr} frames in {secs:.2} s ({:.1} callbacks/s; frames / (elapsed x rate) = {:.3})", cb as f64 / secs, fr as f64 / expected),
            format!("audio: mix time per callback mean {:.1} us, max {:.1} us; deadline misses {}; longest gap between callbacks {:.1} ms; stream errors {}", s.render_ns_sum.load(Relaxed) as f64 / cb.max(1) as f64 / 1e3, s.render_ns_max.load(Relaxed) as f64 / 1e3, s.deadline_misses.load(Relaxed), s.gap_ns_max.load(Relaxed) as f64 / 1e6, s.errors.load(Relaxed)),
            format!("audio: director {} updates, cues {:?}, powerplay cues without a recording {}", self.game.stats.updates, self.game.stats.played, self.game.stats.missing_cues),
        ];
        v.extend(self.game.music.started.iter().map(|(c, n)| format!("audio: music {c:?} started {n}")));
        v
    }
}

impl Drop for NativeAudio {
    fn drop(&mut self) {
        for l in self.report() {
            println!("{l}");
        }
    }
}

/// `--audio-test <seconds>`: drives the director with a scripted feed in real time and prints the device counters. No window, no level.
pub fn self_test(game_dir: &Path, level: &str, secs: f32) -> Result<(), String> {
    use ss_audio::feed::{Impact, ImpactKind};
    let mut a = NativeAudio::open(game_dir, level, 1, None, None, &[])?;
    for n in &a.notes {
        println!("{n}");
    }
    let t0 = Instant::now();
    let mut k = 0u32;
    while t0.elapsed().as_secs_f32() < secs {
        let t = k as f32 / 60.0;
        let mut f = Feed { dt: 1.0 / 60.0, ..Feed::default() };
        f.countdown = (t < 3.0).then(|| 3 - t as u8);
        f.racing = t >= 3.0;
        let drive = (t - 3.0).max(0.0);
        f.speed_mph = (drive * 25.0).min(130.0);
        f.rpm = 1000.0 + (f.speed_mph % 40.0) / 40.0 * 4900.0;
        f.load = 1.0;
        f.skid = if (4.0..5.0).contains(&t) { 0.8 } else { 0.0 };
        if k == 60 * 6 {
            f.impacts.push(Impact { kind: ImpactKind::Hit, strength: 12.0, slip: 8.0, pan: 0.3 });
        }
        if k == 60 * 7 {
            f.impacts.push(Impact { kind: ImpactKind::Landing, strength: 6.0, slip: 0.0, pan: 0.0 });
        }
        a.update(&f);
        k += 1;
        let next = t0 + std::time::Duration::from_secs_f64(k as f64 / 60.0);
        if let Some(d) = next.checked_duration_since(Instant::now()) {
            std::thread::sleep(d);
        }
    }
    Ok(())
}

pub fn pp_names(layer: Option<&ss_sandbox::powerplay::Layer>) -> Vec<String> {
    layer.map(|l| ss_sandbox::audio::powerplay_sound_names(&l.pp.lib)).unwrap_or_default()
}
