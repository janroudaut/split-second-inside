//! The DSP the original runs on the summed grains of one engine (docs/42 section 8.2): a low-pass biquad, a band-pass biquad
//! and a saturator in series on the mono sum, then the speaker gains.
//!
//! Parameters: `0x8a1400` (cutoffs follow the pitch), biquad setters `0x8b22d0` / `0x8b2500`, saturator setters `0xb21d10`,
//! `0x7793b0`, `0xb21d60`. Per-sample code: effect node processor `0x8b4590` (blocks of 64 frames), biquads `0x8b10e0` /
//! `0x8b1860`, saturator `0x8afc50`, ramped mix `0x8ad520`. Speaker gains: `0x8a1300`, `0xa08100`, slew `0x8a8290`.
//!
//! Each unit mixes its input and its filtered copy with two gains that ramp linearly over a block from the value of the previous
//! block: `out = dry * x + gain * wet`. The ramp routine has a second path for 16-byte aligned buffers whose dry ramp restarts every
//! four samples (measured on the executable); the port takes the sequential path, which is the one that matters whenever the
//! gains do not change (docs/42 section 8.2).

const BLOCK: usize = 0x40;
const CHUNK: usize = 0x100;
const TAU: f32 = 6.283_185_5;
const ANTI_DENORMAL: f64 = 1e-26;
const SAT_SPAN: f32 = 0.999;
const SAT_FLOOR: f32 = 0.001;
const SPEAKER_SLEW: f32 = 0.05;
const DB_LIMIT: f32 = 60.0;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Shape {
    Unset,
    LowPass,
    BandPass,
}

/// One biquad unit (`0x8b0700` constructor): direct form with the coefficients of the RBJ cookbook.
#[derive(Clone, Debug)]
pub struct Biquad {
    shape: Shape,
    /// `x[n-1]`, `x[n-2]`, `y[n-1]`, `y[n-2]` (`+0x00 .. +0x0c`).
    state: [f32; 4],
    /// `b0`, `b1`, `b2`, `a1`, `a2` (`+0x10 .. +0x20`).
    coef: [f32; 5],
    /// `+0x24`: factor of the input in the output (clamped to 0..1); `+0x28`: factor of the filtered signal.
    dry: f32,
    gain: f32,
    dry_prev: f32,
    gain_prev: f32,
}

impl Default for Biquad {
    fn default() -> Self {
        Biquad { shape: Shape::Unset, state: [0.0; 4], coef: [0.0; 5], dry: 1.0, gain: 1.0, dry_prev: 1.0, gain_prev: 1.0 }
    }
}

fn cutoff(freq: f32, rate: u32) -> f32 {
    let nyquist = ((rate >> 1) as i32 as f32) - 30.0;
    let f = if freq > nyquist { nyquist } else { freq };
    if 0.0 > f {
        0.0
    } else {
        f
    }
}

impl Biquad {
    /// `0x8b22d0`.
    pub fn set_lowpass(&mut self, freq: f32, q: f32, rate: u32) {
        let w0 = (cutoff(freq, rate) * TAU) / rate as i32 as f32;
        let c = (w0 as f64).cos() as f32;
        let alpha = ((w0 as f64).sin() / (q + q) as f64) as f32;
        let inv = 1.0 / (alpha + 1.0);
        let b1 = (1.0 - c) * inv;
        let b0 = b1 * 0.5;
        self.coef = [b0, b1, b0, (inv * c) * -2.0, (1.0 - alpha) * inv];
        self.shape = Shape::LowPass;
    }

    /// `0x8b2500`: the cosine stays at 64 bits until the product with `1/a0`.
    pub fn set_bandpass(&mut self, freq: f32, q: f32, rate: u32) {
        let w0 = (cutoff(freq, rate) * TAU) / rate as i32 as f32;
        let alpha = ((w0 as f64).sin() / (q + q) as f64) as f32;
        let inv = 1.0 / (alpha + 1.0);
        let b0 = inv * alpha;
        let a1 = (((w0 as f64).cos() * inv as f64) as f32) * -2.0;
        self.coef = [b0, 0.0, -0.0 - b0, a1, (1.0 - alpha) * inv];
        self.shape = Shape::BandPass;
    }

    /// `0x8b0760` (filtered gain) and `0x8b2280` (input factor, clamped to 0..1).
    pub fn set_mix(&mut self, gain: f32, dry: f32) {
        self.gain = gain;
        self.dry = dry.max(0.0).min(1.0);
    }

    fn filter(&mut self, x: &[f32], wet: &mut [f32]) {
        let [b0, b1, b2, a1, a2] = self.coef;
        let [mut x1, mut x2, mut y1, mut y2] = self.state;
        for (&xn, w) in x.iter().zip(wet.iter_mut()) {
            let y = if self.shape == Shape::LowPass {
                (((xn + x2) * b0 + b1 * x1) - a1 * y1) - a2 * y2
            } else {
                ((((xn * b0) + b2 * x2) + b1 * x1) - a1 * y1) - a2 * y2
            };
            *w = y;
            (x2, x1, y2, y1) = (x1, xn, y1, y);
        }
        self.state = [x1, x2, (y1 as f64 + ANTI_DENORMAL) as f32, y2];
    }

    /// One effect-node call (`0x8b4590`): blocks of 64 frames, in place.
    pub fn process(&mut self, buf: &mut [f32]) {
        let mut wet = [0.0f32; BLOCK];
        for blk in buf.chunks_mut(BLOCK) {
            let n = blk.len();
            self.filter(blk, &mut wet[..n]);
            ramped_mix(blk, &wet[..n], (self.dry_prev, self.dry), (self.gain_prev, self.gain));
            (self.dry_prev, self.gain_prev) = (self.dry, self.gain);
        }
    }
}

/// `0x8ad520`, sequential path: `out[k] = w[k] * x[k] + g[k] * wet[k]`, both gains moving by `(to - from) / n` per frame.
fn ramped_mix(x: &mut [f32], wet: &[f32], w: (f32, f32), g: (f32, f32)) {
    let n = x.len() as f32;
    let (sw, sg) = ((w.1 - w.0) / n, (g.1 - g.0) / n);
    let (mut w, mut g) = (w.0, g.0);
    for (o, &y) in x.iter_mut().zip(wet) {
        *o = w * *o + g * y;
        w += sw;
        g += sg;
    }
}

/// The saturator unit (`0x8afc10` constructor, process `0x8afc50`): `|x| (k + 1) / (|x| + k)` capped at the limit, sign kept.
#[derive(Clone, Debug)]
pub struct Saturator {
    amount: f32,
    mix: f32,
    gain: f32,
    mix_prev: f32,
    gain_prev: f32,
    limit: f32,
}

impl Default for Saturator {
    fn default() -> Self {
        Saturator { amount: 0.0, mix: 0.5, gain: 0.5, mix_prev: 0.5, gain_prev: 0.5, limit: 1.0 }
    }
}

impl Saturator {
    /// `0xb21d10` (amount, clamped), `0x7793b0` (filtered gain), `0xb21d60` (input factor, clamped).
    pub fn set(&mut self, amount: f32, gain: f32, mix: f32) {
        self.amount = amount.max(0.0).min(1.0);
        self.gain = gain;
        self.mix = mix.max(0.0).min(1.0);
    }

    pub fn process(&mut self, buf: &mut [f32]) {
        let k = (1.0 - self.amount) * SAT_SPAN + SAT_FLOOR;
        let k1 = k + 1.0;
        let mut wet = [0.0f32; BLOCK];
        for blk in buf.chunks_mut(BLOCK) {
            let n = blk.len();
            for (x, w) in blk.iter().zip(wet.iter_mut()) {
                let y = x.abs() / (x.abs() + k) * k1;
                *w = f32::from_bits((if y.to_bits() > self.limit.to_bits() { self.limit } else { y }).to_bits() | (x.to_bits() & 0x8000_0000));
            }
            ramped_mix(blk, &wet[..n], (self.mix_prev, self.mix), (self.gain_prev, self.gain));
            (self.mix_prev, self.gain_prev) = (self.mix, self.gain);
        }
    }
}

/// The per-block values of the player's parameter block that drive the three units (block offsets `+0x228 .. +0x250`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct DspSettings {
    pub lp_gain: f32,
    pub lp_dry: f32,
    pub lp_q: f32,
    pub lp_base: f32,
    pub bp_gain: f32,
    pub bp_dry: f32,
    pub bp_q: f32,
    pub bp_base: f32,
    pub sat_gain: f32,
    pub sat_mix: f32,
    pub sat_amount: f32,
}

/// Low-pass, band-pass and saturator in the order the player links them (`0x8a1210`).
#[derive(Clone, Debug, Default)]
pub struct EngineDsp {
    pub lp: Biquad,
    pub bp: Biquad,
    pub sat: Saturator,
}

impl EngineDsp {
    /// `0x8a1400`, once per block: `largest` is the longest grain of the `Accel` sweeps and `block` the length of the block about
    /// to be played, so the cutoffs are `base * largest / block`, capped at half the rate.
    pub fn configure(&mut self, s: &DspSettings, largest: i32, block: i32, rate: u32) {
        let half = rate as i32 as f32 * 0.5;
        let follow = |base: f32| {
            let f = (largest as f32 * base) / block as f32;
            if f > half {
                half
            } else {
                f
            }
        };
        self.lp.set_lowpass(follow(s.lp_base), s.lp_q, rate);
        self.lp.set_mix(s.lp_gain, s.lp_dry);
        self.bp.set_bandpass(follow(s.bp_base), s.bp_q, rate);
        self.bp.set_mix(s.bp_gain, s.bp_dry);
        self.sat.set(s.sat_amount, s.sat_gain, s.sat_mix);
    }

    /// The player hands the chain at most 256 frames at a time (`0x8a0590`).
    pub fn process(&mut self, buf: &mut [f32]) {
        for chunk in buf.chunks_mut(CHUNK) {
            self.lp.process(chunk);
            self.bp.process(chunk);
            self.sat.process(chunk);
        }
    }
}

/// `0xa08100`: decibels (clamped to +-60) to a linear factor.
pub fn db_to_linear(db: f32) -> f32 {
    let d = db.max(-DB_LIMIT).min(DB_LIMIT);
    10f64.powf((d * 0.05) as f64) as f32
}

/// Speaker order of the six-channel bus: front left, front right, centre, LFE, rear left, rear right.
pub const SPEAKER_DB: [f32; 6] = [-4.0, -4.0, 0.0, 0.0, -60.0, -60.0];
/// The same for the bumper camera (`0xd47a98 ..`).
pub const SPEAKER_DB_BUMPER: [f32; 6] = [-7.0, -7.0, 0.0, 0.0, -5.0, -5.0];
/// `Audio/Tonic/Master Volume` (`0xd42128`), multiplied into the block's master by `0x8576e0`.
pub const MASTER_VOLUME: f32 = 0.5;

/// The six speaker gains: linear targets from decibels (`0x8a1300`), reached by steps of at most 0.05 per mixer call (`0x8a8290`);
/// the bus starts at unity and the first call snaps it to the targets.
#[derive(Clone, Debug)]
pub struct Speakers {
    pub gain: [f32; 6],
    target: [f32; 6],
    snap: bool,
}

impl Speakers {
    pub fn new(bumper: bool) -> Self {
        let mut s = Speakers { gain: [1.0; 6], target: [1.0; 6], snap: true };
        s.set_camera(bumper);
        s
    }

    /// `0x8a1300`: the table follows the camera (`+0x25c`, set when the input kind of the car is 1).
    pub fn set_camera(&mut self, bumper: bool) {
        let db = if bumper { &SPEAKER_DB_BUMPER } else { &SPEAKER_DB };
        self.target = db.map(db_to_linear);
    }

    /// `0x8a8290`, once per mixer call.
    pub fn step(&mut self) -> [f32; 6] {
        if self.snap {
            self.gain = self.target;
            self.snap = false;
            return self.gain;
        }
        for (g, &t) in self.gain.iter_mut().zip(&self.target) {
            let d = t - *g;
            let m = d.abs().min(SPEAKER_SLEW);
            *g = if d < 0.0 { *g - m } else { *g + m };
        }
        self.gain
    }

    /// Mono sum to the stereo pair: the front gains. Centre, LFE and rear are the fold-down of a six-channel output
    /// that the port does not have **[inf]**.
    pub fn stereo(&self, x: f32) -> [f32; 2] {
        [x * self.gain[0], x * self.gain[1]]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GOLDEN: &str = include_str!("../../../specs/data/audio-dsp-golden.tsv");

    fn hx(s: &str) -> f32 {
        f32::from_bits(u32::from_str_radix(s, 16).unwrap())
    }

    fn list(s: &str) -> Vec<f32> {
        s.split(',').map(hx).collect()
    }

    fn same(a: &[f32], b: &[f32]) -> bool {
        a.len() == b.len() && a.iter().zip(b).all(|(x, y)| x.to_bits() == y.to_bits())
    }

    /// `tools/audio/golden_dsp.py`: the setters run on the executable's bytes against the transcription.
    #[test]
    fn biquad_setters_match_the_executable() {
        let mut n = 0;
        for l in GOLDEN.lines().filter(|l| l.starts_with("coef ")) {
            let t: Vec<&str> = l.split(' ').collect();
            let (rate, freq, q): (u32, f32, f32) = (t[2].parse().unwrap(), hx(t[3]), hx(t[4]));
            let mut b = Biquad::default();
            if t[1] == "lp" {
                b.set_lowpass(freq, q, rate);
            } else {
                b.set_bandpass(freq, q, rate);
            }
            assert!(same(&b.coef, &list(t[5])), "{l}");
            n += 1;
        }
        assert_eq!(n, 120);
    }

    #[test]
    fn units_match_the_executable_block_by_block() {
        let mut rows = GOLDEN.lines().filter(|l| l.starts_with("unit ") || l.starts_with("blk ")).peekable();
        let (mut blocks, mut unit_q) = (0, usize::MAX);
        let (mut bq, mut sat) = (Biquad::default(), Saturator::default());
        let mut kind = "";
        while let Some(l) = rows.next() {
            let t: Vec<&str> = l.split(' ').collect();
            if t[0] == "unit" {
                kind = t[2];
                unit_q = t[1].parse().unwrap();
                bq = Biquad::default();
                sat = Saturator::default();
                match kind {
                    "lp" => bq.set_lowpass(hx(t[4]), hx(t[5]), t[3].parse().unwrap()),
                    "bp" => bq.set_bandpass(hx(t[4]), hx(t[5]), t[3].parse().unwrap()),
                    _ => {}
                }
                continue;
            }
            assert_eq!(t[1].parse::<usize>().unwrap(), unit_q);
            let parts: Vec<&str> = l.split(" | ").collect();
            let head: Vec<&str> = parts[0].split(' ').collect();
            let mut x = list(&parts[1].replace(' ', ","));
            let y = list(&parts[2].replace(' ', ","));
            if kind == "sat" {
                sat.set(hx(head[3]), hx(head[4]), hx(head[5]));
                sat.process(&mut x);
                let s = list(parts[3]);
                assert!(same(&[sat.amount, sat.mix, sat.gain, sat.mix_prev, sat.gain_prev], &s), "{} state", &parts[0]);
            } else {
                bq.set_mix(hx(head[3]), hx(head[4]));
                bq.process(&mut x);
                let (a, b) = parts[3].split_once(';').unwrap();
                assert!(same(&bq.state, &list(a)), "{} state", parts[0]);
                assert!(same(&[bq.dry, bq.gain, bq.dry_prev, bq.gain_prev], &list(b)), "{} mix", parts[0]);
            }
            assert!(same(&x, &y), "{kind} unit {unit_q} block {}", head[2]);
            blocks += 1;
        }
        assert_eq!(blocks, 96);
    }

    #[test]
    fn configure_matches_the_parameter_update_of_the_executable() {
        let mut dsp = EngineDsp::default();
        let (mut steps, mut args) = (0, (0, 0u32, DspSettings::default()));
        for l in GOLDEN.lines().filter(|l| l.starts_with("chain ") || l.starts_with("cstep ")) {
            let t: Vec<&str> = l.split(' ').collect();
            if t[0] == "chain" {
                dsp = EngineDsp::default();
                let v = |i: usize| hx(t[i]);
                args = (t[2].parse().unwrap(), t[3].parse().unwrap(), DspSettings {
                    lp_gain: v(4),
                    lp_dry: v(5),
                    lp_q: v(6),
                    lp_base: v(7),
                    bp_gain: v(8),
                    bp_dry: v(9),
                    bp_q: v(10),
                    bp_base: v(11),
                    sat_gain: v(12),
                    sat_mix: v(13),
                    sat_amount: v(14),
                });
                continue;
            }
            let block: i32 = t[3].parse().unwrap();
            dsp.configure(&args.2, args.0, block, args.1);
            let parts: Vec<&str> = l.split(" | ").collect();
            let lp: Vec<&str> = parts[1].split(' ').collect();
            let bp: Vec<&str> = parts[2].split(' ').collect();
            let sat = list(parts[3].split(' ').next().unwrap());
            assert!(same(&dsp.lp.coef, &list(lp[1])) && same(&[dsp.lp.dry, dsp.lp.gain, dsp.lp.dry_prev, dsp.lp.gain_prev], &list(lp[2])), "{l} lp");
            assert!(same(&dsp.bp.coef, &list(bp[0])) && same(&[dsp.bp.dry, dsp.bp.gain, dsp.bp.dry_prev, dsp.bp.gain_prev], &list(bp[1])), "{l} bp");
            assert!(same(&[dsp.sat.amount, dsp.sat.mix, dsp.sat.gain], &[sat[0], sat[1], sat[2]]), "{l} sat");
            steps += 1;
        }
        assert_eq!(steps, 80);
    }

    #[test]
    fn decibels_and_the_slew_match_the_executable() {
        let mut n = 0;
        for l in GOLDEN.lines().filter(|l| l.starts_with("db ")) {
            let t: Vec<&str> = l.split(' ').collect();
            assert_eq!(db_to_linear(hx(t[1])).to_bits(), hx(t[2]).to_bits(), "{l}");
            n += 1;
        }
        assert_eq!(n, 10);
        for l in GOLDEN.lines().filter(|l| l.starts_with("slew ")) {
            let p: Vec<&str> = l.split(" | ").collect();
            let head: Vec<&str> = p[0].split(' ').collect();
            let cur: [f32; 6] = list(head[3]).try_into().unwrap();
            let target: [f32; 6] = list(p[1]).try_into().unwrap();
            let mut s = Speakers { gain: cur, target, snap: head[2] == "1" };
            for row in p[2].split(' ') {
                assert!(same(&s.step(), &list(row)), "{l}");
            }
            n += 1;
        }
        assert_eq!(n, 22);
    }

    #[test]
    fn speaker_gains_follow_the_decibel_tables() {
        assert!((db_to_linear(-4.0) - 0.630_957).abs() < 1e-6);
        assert_eq!(db_to_linear(0.0), 1.0);
        assert!((db_to_linear(-60.0) - 0.001).abs() < 1e-9);
        assert_eq!(db_to_linear(-200.0), db_to_linear(-60.0));
        let mut s = Speakers::new(false);
        assert_eq!(s.step()[0], db_to_linear(-4.0));
        s.set_camera(true);
        let first = s.step()[0];
        assert!((first - (db_to_linear(-4.0) - SPEAKER_SLEW).max(db_to_linear(-7.0))).abs() < 1e-7);
        for _ in 0..40 {
            s.step();
        }
        assert_eq!(s.gain[4], db_to_linear(-5.0));
    }
}
