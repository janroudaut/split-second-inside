//! Granular engine sound from a Tonic bank, transcribed from the executable (docs/42 section 6.4): player `0x8a1740`,
//! per-sweep scheduler `0x8a2d70`, nearest grain `0x8a29f0`, length smoothing `0x8a3d20`, rpm filter `0x8a1590`.
//!
//! One update produces one block of `n` output samples at the bank rate. Every sweep (`Accel`, `OverRun`) adds the
//! length of its chosen grain times its mix to `n`, and each scheduled grain channel is stretched to `n` samples by linear
//! interpolation under a linear gain ramp, so the pitch follows the grain lengths the rpm asks for. Channel 0 of a
//! grain is the exhaust and channel 1 the engine **[inf]**; the original sums them with the other jobs into one buffer
//! that its DSP chain (`tonic_dsp`) filters before the speaker spread.
use crate::tonic_dsp::{DspSettings, EngineDsp, Speakers};
use ss_audio_formats::TonicBank;

const MAX_JOBS: usize = 32;
const MAX_SHOTS: usize = 16;
const SMOOTH: i32 = 30;

/// The multiplicative generator of the engine (`0x576500`/`0x576540`, state `0xd47ae4`, multiplier `0xd47ae8`).
#[derive(Clone, Debug)]
pub struct Lcg(pub u32);

impl Lcg {
    pub const SEED: u32 = 123_456_789;
    const MUL: u32 = 31_415_821;
    const MASK: u32 = 0x3fff_ffff;

    pub fn next(&mut self) -> u32 {
        self.0 = self.0.wrapping_mul(Self::MUL).wrapping_add(1) & Self::MASK;
        self.0
    }

    pub fn below(&mut self, n: i32) -> i32 {
        (((self.next() >> 15) as i32) * n) >> 15
    }

    pub fn unit(&mut self, k: f32) -> f32 {
        ((self.next() as f64 * k as f64) as f32) * (1.0 / 1_073_741_824.0)
    }
}

/// The part of the original's engine state (`this` of `0x8a1740`) the port needs; offsets in the comments.
#[derive(Clone, Debug)]
pub struct Tuning {
    /// `+0x220`, `SettingsTonicGrainWindow` of `Engine_States.xml` (5.0).
    pub window: i32,
    /// `+4` and `+0x18`: largest change of rpm and load per update. The original takes them from its state machine; 1.0 here.
    pub rpm_rate: f32,
    pub load_rate: f32,
    /// `+8`, `+0xc`, `+0x10`.
    pub exhaust: f32,
    pub engine: f32,
    pub master: f32,
    /// `[exhaust, engine]` gains of the sweep types (`+0x208`, `+0x210`) and of the idle loops (`+0x218`).
    pub accel: [f32; 2],
    pub over_run: [f32; 2],
    pub idle: [f32; 2],
    /// `+0x20` / `+0x24`: pitch offset in semitones and its rate.
    pub pitch: f32,
    pub pitch_rate: f32,
}

impl Default for Tuning {
    fn default() -> Self {
        Tuning {
            window: 5,
            rpm_rate: 1.0,
            load_rate: 1.0,
            exhaust: 1.0,
            engine: 1.0,
            master: 1.0,
            accel: [1.0; 2],
            over_run: [1.0; 2],
            idle: [1.0; 2],
            pitch: 0.0,
            pitch_rate: 0.1,
        }
    }
}

impl Tuning {
    /// Reads the settings of a car's bundle (`Engine_States.xml`, `<Type>_States.xml`, `<Car>_Specific.xml`); the pairing of the
    /// settings with the state fields follows the order of `0x8560e0` and the offsets of `0x89f880` **[inf]**.
    pub fn from_settings(get: impl Fn(&str) -> Option<f32>) -> Self {
        let d = Tuning::default();
        let g = |n: &str, v: f32| get(n).unwrap_or(v);
        Tuning {
            window: g("SettingsTonicGrainWindow", d.window as f32) as i32,
            exhaust: g("SettingExhaustVolume", d.exhaust),
            engine: g("SettingEngineVolume", d.engine),
            master: g("SettingMasterVolume", d.master),
            accel: [g("SettingAccelExhaustVolume", 1.0), g("SettingAccelEngineVolume", 1.0)],
            over_run: [g("SettingOverRunExhaustVolume", 1.0), g("SettingOverRunEngineVolume", 1.0)],
            idle: [g("SettingIdleExhaustVolume", 1.0), g("SettingIdleEngineVolume", 1.0)],
            ..d
        }
    }
}

impl Tuning {
    /// The ten fields a bank message carries (window, exhaust, engine, master, accel, over-run and idle pairs).
    pub fn to_floats(&self) -> [f32; 10] {
        [self.window as f32, self.exhaust, self.engine, self.master, self.accel[0], self.accel[1], self.over_run[0], self.over_run[1], self.idle[0], self.idle[1]]
    }

    pub fn from_floats(v: &[f32]) -> Option<Self> {
        let v: &[f32; 10] = v.get(..10)?.try_into().ok()?;
        Some(Tuning { window: v[0] as i32, exhaust: v[1], engine: v[2], master: v[3], accel: [v[4], v[5]], over_run: [v[6], v[7]], idle: [v[8], v[9]], ..Tuning::default() })
    }
}

/// How a one-shot is chosen inside its kind (`0x8a02c0`).
#[derive(Clone, Copy, Debug)]
pub enum Pick {
    /// `trunc(count * f)`.
    Fraction(f32),
    Random,
}

#[derive(Clone, Debug, Default)]
struct Voice {
    k: i32,
    len: i32,
    base: i32,
    level: f32,
}

struct Grain {
    ch: Vec<Vec<f32>>,
    len: i32,
    smooth: f32,
}

/// One scheduled grain channel: linear gain ramp from `start` to `end` over the block.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Job {
    pub sweep: usize,
    pub grain: usize,
    pub channel: usize,
    pub start: f32,
    pub end: f32,
}

/// `J` of `0x8a2d70`.
#[derive(Clone, Copy, Debug)]
pub struct Params {
    pub rpm: f32,
    pub start_mix: f32,
    pub end_mix: f32,
    pub target: f32,
    pub free: bool,
    pub window: i32,
    pub gain: [f32; 2],
}

/// Player of one sweep (the 100-byte object `P` of `0x8a2980`).
pub struct Sweep {
    kind: u32,
    grains: Vec<Grain>,
    channels: usize,
    gain_prev: [f32; 2],
    repeat: i32,
    cur: i32,
    last: i32,
    fade: f32,
    voices: [Voice; 2],
    prev_mix: f32,
}

fn clamp_idx(i: i32, n: i32) -> i32 {
    i.max(0).min(n - 1)
}

impl Sweep {
    pub fn new(kind: u32, channels: usize, lens: Vec<i32>, pcm: Vec<Vec<Vec<f32>>>) -> Self {
        let n = lens.len() as i32;
        let grains = pcm
            .into_iter()
            .enumerate()
            .map(|(i, ch)| {
                let sum: f32 = (-SMOOTH..=SMOOTH).map(|o| lens[clamp_idx(i as i32 + o, n) as usize] as f32).sum();
                Grain { ch, len: lens[i], smooth: sum * (1.0 / 61.0) }
            })
            .collect();
        Sweep {
            kind,
            grains,
            channels,
            gain_prev: [0.0; 2],
            repeat: 0,
            cur: -1,
            last: -1,
            fade: 0.0,
            voices: [Voice::default(), Voice::default()],
            prev_mix: 0.0,
        }
    }

    pub fn grain_count(&self) -> usize {
        self.grains.len()
    }

    /// Raw lengths of the first and last grain, smallest first (`P[6]`, `P[7]`).
    fn extent(&self) -> (i32, i32) {
        let (a, b) = (self.grains[0].len, self.grains[self.grains.len() - 1].len);
        (a.min(b), a.max(b))
    }

    /// `0x8a29f0`: the grain whose smoothed length is nearest `target` (first one on ties).
    fn nearest(&self, target: f32) -> i32 {
        let (mut best, mut d) = (0, 9_999_999.0f32);
        for (i, g) in self.grains.iter().enumerate() {
            let e = (g.smooth - target).abs();
            if e < d {
                (best, d) = (i as i32, e);
            }
        }
        best
    }

    fn emit(&self, jobs: &mut Vec<Job>, si: usize, grain: i32, p: &Params, start: f32, end: f32) {
        if (start == 0.0 && end == 0.0) || jobs.len() == MAX_JOBS {
            return;
        }
        for c in 0..self.channels {
            let g = p.gain.get(c).copied().unwrap_or(0.0);
            if self.gain_prev[c.min(1)] > 0.0 || g > 0.0 {
                jobs.push(Job { sweep: si, grain: grain as usize, channel: c, start: self.gain_prev[c.min(1)] * start, end: g * end });
            }
        }
    }

    /// `0x8a2d70`: appends the grain jobs of one update and returns the length it adds to the block.
    pub fn schedule(&mut self, si: usize, p: &Params, rng: &mut Lcg, jobs: &mut Vec<Job>) -> i32 {
        let n = self.grains.len() as i32;
        let mut cand = self.nearest(p.target);
        let mix_avg = (p.end_mix + p.start_mix) * 0.5;
        self.repeat = if self.last == cand { self.repeat + 1 } else { 0 };
        self.last = cand;
        if self.cur == -1 {
            self.cur = cand;
        }
        let succ = clamp_idx(self.cur + 1, n);
        let hi = clamp_idx(succ + p.window, n);
        let lo = clamp_idx(succ - p.window, n);
        let base;
        if p.free {
            base = cand;
        } else {
            base = succ;
            if cand <= hi {
                if lo <= cand && cand < self.cur {
                    cand = succ;
                }
                if cand <= hi && lo <= cand && self.cur < cand {
                    cand = succ;
                }
            }
        }
        let (mut g0, mut g1) = (p.start_mix, p.end_mix);
        let mut mf = 0.0f32;
        self.fade = if self.repeat < 1 { (self.fade - 0.1).max(0.0) } else { (self.fade + 0.1).min(1.0) };
        if self.fade > 0.0 {
            let coin = ((rng.next() >> 15) as i32 * 2) >> 15;
            let r = ((rng.next() >> 15) as i32 * 3) >> 15;
            let tgt = clamp_idx(if coin == 0 { cand - r - 1 } else { cand + r + 1 }, n);
            mf = self.fade * rng.unit(0.1) + 0.1;
            let k = mf * 1.5;
            self.emit(jobs, si, tgt, p, 0.0, k * g1);
            self.emit(jobs, si, clamp_idx(tgt + 1, n), p, k * g0, 0.0);
        }
        g0 = (1.0 - mf) * g0;
        g1 = (1.0 - mf) * g1;
        for v in 0..2 {
            let d = (self.fade - self.voices[v].level).min(0.1).max(-0.1);
            self.voices[v].level += d;
            let vo = self.voices[v].clone();
            if vo.level > 0.0 && vo.len > 0 {
                let l = vo.len as f32;
                let a = clamp_idx(vo.base + vo.k, n);
                let b = clamp_idx(vo.base - vo.len + vo.k, n);
                let c = vo.level * 0.5;
                let fb = (vo.k as f32 / l) * c * 1.5;
                let fb1 = ((vo.k + 1) as f32 / l) * c * 1.5;
                self.emit(jobs, si, a, p, ((vo.len - vo.k) as f32 / l) * c * 1.5 * g0, ((vo.len - vo.k - 1) as f32 / l) * c * 1.5 * g1);
                self.emit(jobs, si, b, p, fb * g0, fb1 * g1);
                mf += c;
            }
            let vo = &mut self.voices[v];
            vo.k += 1;
            if vo.len <= vo.k {
                let w = 2 + (p.rpm * 4.0) as i32;
                let s = rng.next();
                vo.k = 0;
                vo.len = w + (((s >> 15) as i32 * w) >> 15);
                vo.base = cand.max(vo.len).min(n - vo.len);
            }
        }
        let mf = mf.min(1.0).max(0.0);
        g0 = (1.0 - mf) * g0;
        g1 = (1.0 - mf) * g1;
        if cand != base {
            self.emit(jobs, si, base, p, g0, 0.0);
            g0 = 0.0;
        }
        self.emit(jobs, si, cand, p, g0, g1);
        let len = self.grains[clamp_idx(cand, n) as usize].len;
        self.cur = cand;
        self.gain_prev = p.gain;
        (mix_avg * len as f32) as i32
    }
}

fn dequantise(items: &[ss_audio_formats::TonicItem]) -> Vec<Vec<f32>> {
    items.iter().map(|it| it.decode().into_iter().map(|s| s as f32 / 32768.0).collect()).collect()
}

struct Update {
    n: i32,
    idle: [f32; 2],
    on: bool,
}

struct Shot {
    pcm: Vec<f32>,
    pos: usize,
    /// gain on the front speakers (added after the filters) and send to the engine bus (through them)
    direct: f32,
    send: f32,
}

/// One of the ten trigger structures of the player's parameter block (docs/42 section 8.4).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Trigger {
    pub armed: bool,
    pub strength: f32,
    pub random: bool,
    pub fraction: f32,
    pub kind: u32,
    pub front: f32,
    pub send: f32,
}

/// What the state engine hands the player each frame (the parameter block `0x8a0ed0` copies, docs/42 section 8.4).
#[derive(Clone, Debug, PartialEq)]
pub struct PlayerParams {
    pub rpm: f32,
    pub rpm_rate: f32,
    pub load: f32,
    pub load_rate: f32,
    pub exhaust: f32,
    pub engine: f32,
    pub master: f32,
    pub pitch: f32,
    pub pitch_rate: f32,
    pub accel: [f32; 2],
    pub over_run: [f32; 2],
    pub idle: [f32; 2],
    pub window: i32,
    pub dsp: DspSettings,
    pub master_post: f32,
    pub bumper: bool,
    pub triggers: [Trigger; 10],
}

impl PlayerParams {
    /// The triggers the player starts a one-shot for: armed with a strength above 0, in the slots `0x8a0ef0` polls (the boost slots 6..=8 are not).
    pub fn shots(&self) -> impl Iterator<Item = Trigger> + '_ {
        self.triggers.iter().enumerate().filter(|(k, t)| !(6..9).contains(k) && t.armed && t.strength > 0.0).map(|(_, t)| *t)
    }
}

pub struct GrainEngine {
    sweeps: Vec<Sweep>,
    loops: Vec<Vec<f32>>,
    shots: Vec<(u32, Vec<f32>)>,
    playing: Vec<Shot>,
    idle_on: bool,
    idle_cur: [f32; 2],
    loop_pos: [usize; 2],
    pub tuning: Tuning,
    pub rng: Lcg,
    rpm_cur: f32,
    rpm_vel: f32,
    load_cur: f32,
    primed: bool,
    pitch_cur: f32,
    smallest: i32,
    largest: i32,
    rate: u32,
    step: f64,
    buf: Vec<f32>,
    pos: f64,
    /// Scheduled jobs of the last block, for the checks.
    pub last_jobs: Vec<Job>,
    pub last_len: usize,
    pub gain: f32,
    dsp: Option<(EngineDsp, DspSettings)>,
    /// targets of the rpm and load filters once [`GrainEngine::drive`] is used
    driven: Option<(f32, f32)>,
    /// One-shots started so far, for the checks.
    pub started: u64,
    speakers: Speakers,
    master_post: f32,
}

impl GrainEngine {
    /// `out_rate` is the rate of the buffers given to [`GrainEngine::render`].
    pub fn from_bank(bank: &TonicBank, out_rate: u32) -> Option<Self> {
        let sweeps: Vec<Sweep> = bank
            .sweeps
            .iter()
            .filter(|s| !s.grains.is_empty())
            .map(|s| {
                let lens = s.grains.iter().map(|g| g[0].samples as i32).collect();
                Sweep::new(s.kind, s.channels as usize, lens, s.grains.iter().map(|g| dequantise(g)).collect())
            })
            .collect();
        let mut e = Self::from_sweeps(sweeps, bank.sample_rate, out_rate)?;
        e.loops = dequantise(&bank.loops);
        e.shots = bank.one_shots.iter().map(|it| (it.words[2], dequantise(std::slice::from_ref(it)).remove(0))).collect();
        Some(e)
    }

    /// A `.tonic` / `.tonic2` file as bytes; `None` when it does not parse.
    pub fn from_tonic_bytes(bytes: &[u8], out_rate: u32) -> Option<Self> {
        Self::from_bank(&TonicBank::parse(bytes).ok()?, out_rate)
    }

    /// Engine without loops or one-shots; `0x8a0fe0` takes the length range from the `Accel` sweeps.
    pub fn from_sweeps(sweeps: Vec<Sweep>, bank_rate: u32, out_rate: u32) -> Option<Self> {
        if sweeps.is_empty() {
            return None;
        }
        let accel: Vec<&Sweep> = sweeps.iter().filter(|s| s.kind == 0).collect();
        let used: Vec<&Sweep> = if accel.is_empty() { sweeps.iter().collect() } else { accel };
        let smallest = used.iter().map(|s| s.extent().0).min().unwrap_or(1);
        let largest = used.iter().map(|s| s.extent().1).max().unwrap_or(1);
        Some(GrainEngine {
            loops: Vec::new(),
            shots: Vec::new(),
            playing: Vec::new(),
            idle_on: false,
            idle_cur: [0.0; 2],
            loop_pos: [0; 2],
            sweeps,
            tuning: Tuning::default(),
            rng: Lcg(Lcg::SEED),
            rpm_cur: -1.0,
            rpm_vel: 0.0,
            load_cur: -1.0,
            primed: false,
            pitch_cur: 0.0,
            smallest,
            largest,
            rate: bank_rate,
            step: bank_rate as f64 / out_rate as f64,
            buf: Vec::new(),
            pos: 0.0,
            last_jobs: Vec::new(),
            last_len: 0,
            gain: 1.0,
            dsp: None,
            driven: None,
            started: 0,
            speakers: Speakers::new(false),
            master_post: 1.0,
        })
    }

    pub fn bank_rate(&self) -> u32 {
        self.rate
    }

    /// Runs the post-sum filters (`tonic_dsp`) on every block with these settings; `None` keeps the dry sum.
    pub fn set_dsp(&mut self, settings: Option<DspSettings>) {
        match (&mut self.dsp, settings) {
            (Some((_, s)), Some(new)) => *s = new,
            (slot, Some(new)) => *slot = Some((EngineDsp::default(), new)),
            (slot, None) => *slot = None,
        }
    }

    /// Starts the one-shot `index` of `kind` (0..=9, docs/42 6.4) at `gain`; at most 16 play at once.
    pub fn trigger(&mut self, kind: u32, pick: Pick, gain: f32) -> bool {
        self.trigger_voice(kind, pick, gain, 0.0)
    }

    /// Like [`GrainEngine::trigger`] with the two paths of the original's voice: `direct` on the front speakers, `send` through the filters.
    pub fn trigger_voice(&mut self, kind: u32, pick: Pick, direct: f32, send: f32) -> bool {
        let idx: Vec<usize> = self.shots.iter().enumerate().filter(|(_, s)| s.0 == kind).map(|(i, _)| i).collect();
        if idx.is_empty() || self.playing.len() >= MAX_SHOTS {
            return false;
        }
        let n = idx.len() as i32;
        let k = if n > 1 {
            match pick {
                Pick::Fraction(f) => (n as f32 * f) as i32,
                Pick::Random => self.rng.below(n - 1),
            }
            .min(n - 1)
            .max(0)
        } else {
            0
        };
        self.playing.push(Shot { pcm: self.shots[idx[k as usize]].1.clone(), pos: 0, direct, send });
        self.started += 1;
        true
    }

    /// `0x8a1590`: second-order smoothing, slew limit, clamp.
    fn smooth_rpm(&mut self, target: f32) -> f32 {
        let c = self.rpm_cur;
        let t = ((target - c) + self.rpm_vel * 2.0) * (1.0 / 3.0);
        self.rpm_vel = t;
        let mut n = t + c;
        if c >= 0.0 {
            n = if n <= c { (c - self.tuning.rpm_rate).max(n) } else { (c + self.tuning.rpm_rate).min(n) };
        }
        self.rpm_cur = n.max(0.0).min(1.0);
        self.rpm_cur
    }

    fn smooth_load(&mut self, target: f32) -> f32 {
        let c = self.load_cur;
        let mut n = target;
        if c >= 0.0 {
            n = if target > c { (c + self.tuning.load_rate).min(target) } else { (c - self.tuning.load_rate).max(target) };
        }
        self.load_cur = n.max(0.0).min(1.0);
        self.load_cur
    }

    /// `0x8a1740`: one update. Returns the block length in bank samples, the jobs are in `last_jobs`.
    fn update(&mut self, rpm_t: f32, load_t: f32) -> Update {
        let rpm = self.smooth_rpm(rpm_t);
        let load = self.smooth_load(load_t);
        let single = self.sweeps.len() == 1;
        let t = self.tuning.clone();
        let mut jobs = Vec::new();
        let mut block = 0i32;
        let mut idle = 0.0f32;
        let (inv_small, inv_large) = (1.0 / self.smallest as f32, 1.0 / self.largest as f32);
        for si in 0..self.sweeps.len() {
            let kind = self.sweeps[si].kind;
            let (mut a, free, type_gain) = match kind {
                0 => (load, load < 0.1, t.accel),
                1 => {
                    let a0 = 1.0 - load;
                    let mut a = a0;
                    if rpm < 0.1 {
                        idle = (1.0 - rpm * 10.0) * a0;
                        block += (self.largest as f32 * a0 * idle) as i32;
                        a = rpm * 10.0 * a0;
                    }
                    (a, load > 0.9, t.over_run)
                }
                _ => {
                    self.sweeps[si].prev_mix = 0.0;
                    continue;
                }
            };
            if single {
                a = 1.0;
            }
            a = a.min(1.0).max(0.0);
            let f = (inv_large - inv_small) * (1.0 - rpm) + inv_small;
            let want = if f > 0.0 { 1.0 / f } else { self.smallest as f32 };
            let p = Params {
                rpm,
                start_mix: self.sweeps[si].prev_mix.max(1e-4),
                end_mix: a.max(1e-4),
                target: want.min(self.largest as f32),
                free,
                window: t.window,
                gain: [t.exhaust * t.master * type_gain[0], t.engine * t.master * type_gain[1]],
            };
            block += self.sweeps[si].schedule(si, &p, &mut self.rng, &mut jobs);
            self.sweeps[si].prev_mix = a;
        }
        let d = (t.pitch - self.pitch_cur).max(-t.pitch_rate).min(t.pitch_rate);
        self.pitch_cur = d + t.pitch;
        if self.pitch_cur != 0.0 {
            block = (block as f64 * 2f64.powf((self.pitch_cur * (-1.0 / 12.0)) as f64)) as i32;
        }
        self.last_jobs = jobs;
        let idle = [t.idle[0] * t.exhaust * t.master * idle, t.idle[1] * t.engine * t.master * idle];
        Update { n: block, idle, on: idle[0] > 0.01 || idle[1] > 0.01 }
    }

    /// One update of the original and its block of audio, at the bank rate; [`GrainEngine::render`] chains these.
    pub fn next_block(&mut self, rpm: f32, load: f32) -> Vec<f32> {
        if !self.primed {
            (self.rpm_cur, self.load_cur, self.primed) = (rpm.max(0.0).min(1.0), load.max(0.0).min(1.0), true);
        }
        let Update { n, idle, on } = self.update(rpm, load);
        self.last_len = n.max(0) as usize;
        let n = self.last_len;
        let mut out = vec![0.0f32; n];
        if n == 0 {
            return out;
        }
        for j in &self.last_jobs {
            let g = &self.sweeps[j.sweep].grains[j.grain];
            let Some(src) = g.ch.get(j.channel) else { continue };
            let ratio = g.len as f32 / n as f32;
            let step = (j.end - j.start) / n as f32;
            let mut pos = 0.0f32;
            for (i, o) in out.iter_mut().enumerate() {
                let k = pos as usize;
                let f = pos - k as f32;
                let s = match (src.get(k), src.get(k + 1)) {
                    (Some(a), Some(b)) => (1.0 - f) * a + b * f,
                    _ => src.last().copied().unwrap_or(0.0),
                };
                *o += (j.start + step * i as f32) * s;
                pos += ratio;
            }
        }
        self.idle_on = on && self.loops.len() >= 2;
        if self.idle_on {
            for c in 0..2 {
                let l = &self.loops[c];
                if l.is_empty() {
                    continue;
                }
                let step = (idle[c] - self.idle_cur[c]) / n as f32;
                for (i, o) in out.iter_mut().enumerate() {
                    *o += (self.idle_cur[c] + step * i as f32) * l[self.loop_pos[c]];
                    self.loop_pos[c] = (self.loop_pos[c] + 1) % l.len();
                }
                self.idle_cur[c] = idle[c];
            }
        }
        let mut direct = vec![0.0f32; n];
        self.playing.retain_mut(|s| {
            for (o, d) in out.iter_mut().zip(direct.iter_mut()) {
                if s.pos >= s.pcm.len() {
                    return false;
                }
                *o += s.send * s.pcm[s.pos];
                *d += s.direct * s.pcm[s.pos];
                s.pos += 1;
            }
            s.pos < s.pcm.len()
        });
        if let Some((dsp, settings)) = &mut self.dsp {
            dsp.configure(settings, self.largest, n as i32, self.rate);
            dsp.process(&mut out);
        }
        if self.driven.is_some() {
            let front = self.speakers.step()[0] * self.master_post;
            for (o, d) in out.iter_mut().zip(&direct) {
                *o = *o * front + *d * self.master_post;
            }
        } else {
            out.iter_mut().zip(&direct).for_each(|(o, d)| *o += d);
        }
        out
    }

    /// The state engine's parameter block for the next blocks (`0x8a0ed0`): the rpm and load targets, the gains, the filter settings
    /// and the one-shots that were triggered since the last call.
    pub fn drive(&mut self, p: &PlayerParams) {
        self.driven = Some((p.rpm, p.load));
        let t = &mut self.tuning;
        t.rpm_rate = p.rpm_rate;
        t.load_rate = p.load_rate;
        t.exhaust = p.exhaust;
        t.engine = p.engine;
        t.master = p.master;
        t.pitch = p.pitch;
        t.pitch_rate = p.pitch_rate;
        t.accel = p.accel;
        t.over_run = p.over_run;
        t.idle = p.idle;
        t.window = p.window;
        self.set_dsp(Some(p.dsp));
        self.master_post = p.master_post;
        self.speakers.set_camera(p.bumper);
        for tr in p.shots() {
            self.fire(&tr);
        }
    }

    /// Starts the one-shot of an armed trigger structure.
    pub fn fire(&mut self, tr: &Trigger) {
        let pick = if tr.random { Pick::Random } else { Pick::Fraction(tr.fraction) };
        self.trigger_voice(tr.kind, pick, tr.strength * tr.front, tr.strength * tr.send);
    }

    /// The rpm the player is playing, 0..1 (`0x89f870`), which the state engine reads back each frame.
    pub fn player_rpm(&self) -> f32 {
        self.rpm_cur
    }

    /// [`GrainEngine::render`] with the targets of the last [`GrainEngine::drive`]; silent until the first one (the device callback can run before the first state frame).
    pub fn render_driven(&mut self, out: &mut [f32]) {
        if let Some((rpm, load)) = self.driven {
            self.render(rpm, load, out);
        }
    }

    /// `rpm` in 0..1 from idle to the limiter, `load` in 0..1; both are the targets of the updates that fall inside this
    /// call (one per block of grains). Adds the engine to `out` (mono) at the output rate.
    pub fn render(&mut self, rpm: f32, load: f32, out: &mut [f32]) {
        for o in out.iter_mut() {
            while self.pos + 1.0 >= self.buf.len() as f64 {
                let drop = (self.pos as usize).min(self.buf.len());
                self.buf.drain(..drop);
                self.pos -= drop as f64;
                let b = self.next_block(rpm, load);
                self.buf.extend(b);
            }
            let i = self.pos as usize;
            let f = (self.pos - i as f64) as f32;
            *o += self.gain * (self.buf[i] + (self.buf[i + 1] - self.buf[i]) * f);
            self.pos += self.step;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn params(rpm: f32, target: f32) -> Params {
        Params { rpm, start_mix: 1.0, end_mix: 1.0, target, free: false, window: 5, gain: [1.0, 1.0] }
    }

    /// 200 grains whose lengths fall from 400 to about 100.
    fn sweep(kind: u32) -> Sweep {
        let lens: Vec<i32> = (0..200).map(|i| 400 - i * 3 / 2).collect();
        let pcm = lens
            .iter()
            .map(|&l| (0..2).map(|_| (0..l).map(|k| (std::f32::consts::TAU * k as f32 / l as f32).sin()).collect()).collect())
            .collect();
        Sweep::new(kind, 2, lens, pcm)
    }

    #[test]
    fn lcg_is_the_multiplicative_generator_mod_2_30() {
        let mut r = Lcg(Lcg::SEED);
        assert_eq!(r.next() as u64, (123_456_789u64 * 31_415_821 + 1) % (1 << 30));
        assert!((0..1000).all(|_| r.below(3) < 3));
    }

    #[test]
    fn tuning_survives_a_message_and_reads_the_bundle_settings() {
        let t = Tuning::from_settings(|n| match n {
            "SettingMasterVolume" => Some(0.5),
            "SettingAccelExhaustVolume" => Some(0.9),
            "SettingsTonicGrainWindow" => Some(5.0),
            _ => None,
        });
        assert_eq!((t.master, t.accel, t.window, t.over_run), (0.5, [0.9, 1.0], 5, [1.0; 2]));
        let u = Tuning::from_floats(&t.to_floats()).unwrap();
        assert_eq!((u.master, u.accel, u.window), (t.master, t.accel, t.window));
        assert!(Tuning::from_floats(&[0.0; 9]).is_none());
    }

    #[test]
    fn smoothing_window_repeats_the_edge_grains() {
        let s = sweep(0);
        let n = s.grains.len() as i32;
        let want: f32 = (-30..=30).map(|o| s.grains[clamp_idx(o, n) as usize].len as f32).sum::<f32>() * (1.0 / 61.0);
        assert_eq!(s.grains[0].smooth, want);
        assert!(s.grains[0].smooth > s.grains[0].len as f32 - 40.0 && s.grains[0].smooth < s.grains[0].len as f32);
    }

    #[test]
    fn steady_target_plays_the_recording_forward() {
        let mut s = sweep(0);
        let (mut rng, mut seen) = (Lcg(Lcg::SEED), Vec::new());
        for _ in 0..10 {
            let mut jobs = Vec::new();
            s.schedule(0, &params(0.5, 250.0), &mut rng, &mut jobs);
            seen.push(s.cur);
        }
        assert!(seen.windows(2).all(|w| w[1] >= w[0] && w[1] - w[0] <= 6), "{seen:?}");
    }

    #[test]
    fn jump_fades_the_old_successor_out() {
        let mut s = sweep(0);
        let mut rng = Lcg(Lcg::SEED);
        let mut jobs = Vec::new();
        s.schedule(0, &params(0.5, 390.0), &mut rng, &mut jobs);
        jobs.clear();
        s.schedule(0, &params(0.5, 130.0), &mut rng, &mut jobs);
        let last = jobs.last().unwrap();
        assert_eq!((last.start, last.grain as i32), (0.0, s.cur));
        assert!(jobs.iter().any(|j| j.end == 0.0 && j.start > 0.0));
    }

    #[test]
    fn full_job_list_takes_no_more() {
        let mut s = sweep(0);
        let mut rng = Lcg(Lcg::SEED);
        let mut jobs = vec![Job { sweep: 0, grain: 0, channel: 0, start: 1.0, end: 1.0 }; 32];
        s.schedule(0, &params(0.5, 250.0), &mut rng, &mut jobs);
        assert_eq!(jobs.len(), 32);
    }

    fn bank() -> Vec<u8> {
        let mut f = Vec::new();
        let le = |v: &mut Vec<u8>, w: &[u32]| w.iter().for_each(|x| v.extend(x.to_le_bytes()));
        let mut grains = 0;
        le(&mut f, &[8, 0, 2, 0, 2, 44100, 0]);
        for kind in 0..2 {
            let n = 80u32;
            le(&mut f, &[n, 2, kind]);
            for g in 0..n {
                grains += 1;
                le(&mut f, &[2]);
                for c in 0..2 {
                    let len = 300 - g * 2;
                    let blocks = len.div_ceil(56);
                    le(&mut f, &[len, blocks * 32, 0, 0, 0]);
                    for b in 0..blocks {
                        let step = (b * 3 + c) as u16 % 40;
                        f.extend(step.to_be_bytes());
                        f.extend(0i16.to_be_bytes());
                        f.extend((0..28).map(|i| if i % 2 == 0 { 0x37u8 } else { 0xB5 }));
                    }
                }
            }
        }
        assert!(grains > 0);
        for c in 0..2u32 {
            le(&mut f, &[224, 4 * 32, 0, 0, 0]);
            for b in 0..4u32 {
                f.extend(((b + c) as u16 * 5).to_be_bytes());
                f.extend(0i16.to_be_bytes());
                f.extend((0..28).map(|i| if i % 3 == 0 { 0x4Au8 } else { 0xC5 }));
            }
        }
        f
    }

    #[test]
    fn idle_loops_play_below_ten_percent_rpm_when_off_load_only() {
        let data = bank();
        let b = TonicBank::parse(&data).unwrap();
        let blocks = |rpm: f32, load: f32| {
            let mut e = GrainEngine::from_bank(&b, 44100).unwrap();
            let out: Vec<f32> = (0..30).flat_map(|_| e.next_block(rpm, load)).collect();
            (e.loop_pos, e.idle_cur, out.len())
        };
        let (pos, cur, _) = blocks(0.0, 0.0);
        assert!(pos[0] > 0 && pos[1] > 0 && cur[0] > 0.9 && cur[1] > 0.9, "{pos:?} {cur:?}");
        assert_eq!(blocks(0.0, 1.0).0, [0, 0], "under load the idle layer is off");
        assert_eq!(blocks(0.5, 0.0).0, [0, 0], "above 10 % of the rpm range it is off");
    }

    #[test]
    fn one_shots_are_picked_by_kind() {
        let mut f = Vec::new();
        let le = |v: &mut Vec<u8>, w: &[u32]| w.iter().for_each(|x| v.extend(x.to_le_bytes()));
        le(&mut f, &[8, 0, 1, 3, 0, 44100, 0, 1, 2, 0, 2]);
        le(&mut f, &[56, 32, 0, 0, 0]);
        f.extend(std::iter::repeat_n(0u8, 32));
        le(&mut f, &[56, 32, 0, 0, 0]);
        f.extend(std::iter::repeat_n(0u8, 32));
        for kind in [2u32, 7, 7] {
            le(&mut f, &[56, 32, 2, 44100, kind]);
            f.extend([0, 0, 0, 0]);
            f.extend([0x77u8; 28]);
        }
        let b = TonicBank::parse(&f).unwrap();
        let mut e = GrainEngine::from_bank(&b, 44100).unwrap();
        assert!(e.trigger(7, Pick::Fraction(0.9), 1.0) && e.trigger(2, Pick::Random, 0.5) && !e.trigger(4, Pick::Random, 1.0));
        assert_eq!(e.playing.len(), 2);
        let out = e.next_block(0.5, 1.0);
        assert!(out.len() > 0 && e.playing.iter().all(|s| s.pos > 0 || s.pcm.is_empty()) || e.playing.is_empty());
    }

    #[test]
    fn engine_renders_finite_audio_and_blocks_follow_the_grain_length() {
        let data = bank();
        let b = TonicBank::parse(&data).unwrap();
        let mut e = GrainEngine::from_bank(&b, 44100).unwrap();
        let mut out = vec![0.0f32; 20000];
        e.render(0.3, 1.0, &mut out);
        assert!(out.iter().all(|x| x.is_finite()) && out.iter().any(|x| x.abs() > 0.01));
        assert!(e.last_len > 100 && e.last_len < 310, "{}", e.last_len);
    }

    const GOLDEN: &str = include_str!("../../../specs/data/audio-grain-golden.tsv");

    fn hf(s: &str) -> f32 {
        f32::from_bits(u32::from_str_radix(s, 16).unwrap())
    }

    fn hu(s: &str) -> u32 {
        u32::from_str_radix(s, 16).unwrap()
    }

    fn jobs_text(j: &[Job]) -> String {
        if j.is_empty() {
            return "-".into();
        }
        j.iter().map(|j| format!("{}:{}:{}:{:08x}:{:08x}", j.sweep, j.grain, j.channel, j.start.to_bits(), j.end.to_bits())).collect::<Vec<_>>().join(";")
    }

    fn blank(kind: u32, lens: &[i32]) -> Sweep {
        Sweep::new(kind, 2, lens.to_vec(), vec![vec![Vec::new(); 2]; lens.len()])
    }

    /// `tools/audio/golden_grain.py`: `0x8a2d70` run on the executable's bytes, compared field by field with the transcription.
    #[test]
    fn scheduler_matches_the_executable() {
        let (mut sw, mut rng, mut rows) = (None::<Sweep>, Lcg(Lcg::SEED), 0);
        for l in GOLDEN.lines() {
            let t: Vec<&str> = l.split(' ').collect();
            if t[0] == "sweep" {
                let lens: Vec<i32> = t[3..].iter().map(|x| x.parse().unwrap()).collect();
                sw = Some(blank(0, &lens));
                rng = Lcg(Lcg::SEED);
            } else if t[0] == "step" && t.len() > 20 && t[3] == "in" && t[12] == "out" {
                let s = sw.as_mut().unwrap();
                let p = Params { rpm: hf(t[4]), start_mix: hf(t[5]), end_mix: hf(t[6]), target: hf(t[7]), free: t[8] == "1", window: t[9].parse().unwrap(), gain: [hf(t[10]), hf(t[11])] };
                let mut jobs = Vec::new();
                let add = s.schedule(0, &p, &mut rng, &mut jobs);
                let at = format!("sequence {} step {}", t[1], t[2]);
                assert_eq!(add as u32, hu(t[13]), "block {at}");
                assert_eq!(jobs_text(&jobs), t[14], "jobs {at}");
                assert_eq!((s.cur as u32, s.repeat as u32, s.last as u32, s.fade.to_bits()), (hu(t[15]), hu(t[16]), hu(t[17]), hu(t[18])), "state {at}");
                assert_eq!((s.gain_prev[0].to_bits(), s.gain_prev[1].to_bits()), (hu(t[19]), hu(t[20])), "gains {at}");
                let v: Vec<String> = s.voices.iter().map(|v| format!("{:08x},{:08x},{:08x},{:08x}", v.k, v.len, v.base, v.level.to_bits())).collect();
                assert_eq!(v.join(";"), t[21], "voices {at}");
                assert_eq!(rng.0, hu(t[22]), "rng {at}");
                rows += 1;
            }
        }
        assert!(rows >= 500, "{rows}");
    }

    /// Same file, `0x8a1740`: rpm and load filters, mix of the sweeps, idle layer, block length, pitch.
    #[test]
    fn engine_update_matches_the_executable() {
        let (mut e, mut rows) = (None::<GrainEngine>, 0);
        for l in GOLDEN.lines() {
            let t: Vec<&str> = l.split(' ').collect();
            if t[0] == "engine" {
                let bar: Vec<usize> = t.iter().enumerate().filter(|(_, x)| **x == "|").map(|(i, _)| i).collect();
                let kinds: Vec<u32> = t[2..bar[0]].iter().map(|x| x.parse().unwrap()).collect();
                let sweeps = t[bar[0] + 1..bar[1]]
                    .iter()
                    .zip(&kinds)
                    .map(|(x, &k)| blank(k, &x.split_once(':').unwrap().1.split(',').map(|n| n.parse().unwrap()).collect::<Vec<i32>>()))
                    .collect();
                let mut g = GrainEngine::from_sweeps(sweeps, 44100, 44100).unwrap();
                let u = &t[bar[1] + 1..];
                let pair = |s: &str| -> [f32; 2] {
                    let (a, b) = s.split_once(',').unwrap();
                    [hf(a), hf(b)]
                };
                g.tuning = Tuning {
                    rpm_rate: hf(u[0]),
                    load_rate: hf(u[1]),
                    exhaust: hf(u[2]),
                    engine: hf(u[3]),
                    master: hf(u[4]),
                    accel: pair(u[5]),
                    over_run: pair(u[6]),
                    idle: pair(u[7]),
                    window: u[8].parse().unwrap(),
                    pitch: hf(u[9]),
                    pitch_rate: hf(u[10]),
                };
                e = Some(g);
            } else if t[0] == "step" && t.len() > 12 && t[3] == "in" && t[6] == "out" && t.len() == 14 {
                let g = e.as_mut().unwrap();
                let at = format!("sequence {} step {}", t[1], t[2]);
                let u = g.update(hf(t[4]), hf(t[5]));
                assert_eq!(u.n.to_string(), t[7], "block {at}");
                assert_eq!(jobs_text(&g.last_jobs), t[8], "jobs {at}");
                let flags = format!("{0:x},{0:x}", u.on as u8);
                assert_eq!(flags, t[9], "idle flags {at}");
                let ramps = t[10].split(';').map(|r| r.split(':').skip(2).collect::<Vec<_>>().join(":")).collect::<Vec<_>>().join(";");
                let want = if u.on { u.idle } else { [0.0, 0.0] };
                assert_eq!(ramps, format!("{:08x}:{};{:08x}:{}", want[0].to_bits(), u.n, want[1].to_bits(), u.n), "idle ramps {at}");
                let st: Vec<&str> = t[11].split(',').collect();
                assert_eq!((g.rpm_vel.to_bits(), g.rpm_cur.to_bits(), g.load_cur.to_bits(), g.pitch_cur.to_bits()), (hu(st[0]), hu(st[1]), hu(st[2]), hu(st[3])), "filters {at}");
                let mixes: Vec<String> = g.sweeps.iter().map(|s| format!("{:08x}", s.prev_mix.to_bits())).collect();
                assert_eq!(mixes.join(","), t[12], "mixes {at}");
                assert_eq!(g.rng.0, hu(t[13]), "rng {at}");
                rows += 1;
            }
        }
        assert!(rows >= 300, "{rows}");
    }
}
