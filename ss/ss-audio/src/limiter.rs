//! Opt-in output limiter (docs/42 section 12, task U29). The original has none that is decoded; the port's default path never builds one.
//!
//! Look-ahead gain limiter on the stereo-linked peak: the gain needed to hold a frame at [`THRESHOLD`] is min-filtered over the look-ahead window, averaged over the
//! same window (linear attack ramp of [`LOOKAHEAD_S`]) and followed by a one-pole release of [`RELEASE_S`]. The signal is delayed by `latency()` frames, so the
//! gain is in place before the peak leaves; the output never exceeds [`THRESHOLD`]. While the gain is 1 the output is the input delayed, bit for bit.
//! An optional 5 Hz one-pole high-pass in front removes the engine's DC offset.

pub const THRESHOLD: f32 = 0.9;
pub const LOOKAHEAD_S: f32 = 0.002;
pub const RELEASE_S: f32 = 0.12;
pub const DC_CUTOFF_HZ: f32 = 5.0;
/// The release stops short of 1 by less than this and snaps to 1 (a step of 1e-5, -0.0001 dB).
const SNAP: f32 = 1e-5;

/// Gain reduction since the last [`Limiter::take_stats`].
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct LimiterStats {
    pub frames: u64,
    pub reduced_frames: u64,
    pub max_db: f32,
    /// Sum over all frames of the reduction in dB (a positive number); the mean is `sum_db / frames`.
    pub sum_db: f64,
}

pub struct Limiter {
    window: usize,
    delay: Vec<[f32; 2]>,
    pos: usize,
    need: Vec<f32>,
    held: Vec<f32>,
    at: usize,
    /// `1 - gain`, kept apart because near 1 a release step is below the resolution of `gain` itself.
    deficit: f32,
    gain: f32,
    release: f32,
    pub dc_block: bool,
    hp_r: f32,
    hp_x: [f32; 2],
    hp_y: [f32; 2],
    stats: LimiterStats,
}

impl Limiter {
    pub fn new(rate: u32, dc_block: bool) -> Self {
        let window = ((LOOKAHEAD_S * rate as f32).round() as usize).max(2);
        Limiter {
            window,
            delay: vec![[0.0; 2]; window - 1],
            pos: 0,
            need: vec![1.0; window],
            held: vec![1.0; window],
            at: 0,
            deficit: 0.0,
            gain: 1.0,
            release: 1.0 - (-1.0 / (RELEASE_S * rate as f32)).exp(),
            dc_block,
            hp_r: (-std::f32::consts::TAU * DC_CUTOFF_HZ / rate as f32).exp(),
            hp_x: [0.0; 2],
            hp_y: [0.0; 2],
            stats: LimiterStats::default(),
        }
    }

    /// Frames between a sample entering and leaving.
    pub fn latency(&self) -> usize {
        self.delay.len()
    }

    /// Processes interleaved stereo in place; state carries over between calls, so the block size does not change the result.
    pub fn process(&mut self, out: &mut [f32]) {
        for fr in out.chunks_exact_mut(2) {
            let mut x = [fr[0], fr[1]];
            if self.dc_block {
                for c in 0..2 {
                    let y = x[c] - self.hp_x[c] + self.hp_r * self.hp_y[c];
                    self.hp_x[c] = x[c];
                    self.hp_y[c] = y;
                    x[c] = y;
                }
            }
            let peak = x[0].abs().max(x[1].abs());
            self.need[self.at] = if peak > THRESHOLD { THRESHOLD / peak } else { 1.0 };
            self.held[self.at] = self.need.iter().copied().fold(1.0, f32::min);
            let boxed = self.held.iter().sum::<f32>() / self.window as f32;
            self.at = (self.at + 1) % self.window;
            self.deficit = (self.deficit * (1.0 - self.release)).max(1.0 - boxed);
            if self.deficit < SNAP {
                self.deficit = 0.0;
            }
            self.gain = 1.0 - self.deficit;
            let old = std::mem::replace(&mut self.delay[self.pos], x);
            self.pos = (self.pos + 1) % self.delay.len();
            fr[0] = old[0] * self.gain;
            fr[1] = old[1] * self.gain;
            self.stats.frames += 1;
            if self.gain < 1.0 {
                let db = -20.0 * self.gain.log10();
                self.stats.reduced_frames += 1;
                self.stats.max_db = self.stats.max_db.max(db);
                self.stats.sum_db += f64::from(db);
            }
        }
    }

    pub fn take_stats(&mut self) -> LimiterStats {
        std::mem::take(&mut self.stats)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: u32 = 48_000;

    fn sine(n: usize, amp: f32, hz: f32) -> Vec<f32> {
        (0..n).flat_map(|i| { let v = amp * (std::f32::consts::TAU * hz * i as f32 / RATE as f32).sin(); [v, v] }).collect()
    }

    #[test]
    fn identity_under_threshold_delayed_by_the_latency() {
        let x = sine(20_000, 0.85, 440.0);
        let mut l = Limiter::new(RATE, false);
        let mut y = x.clone();
        l.process(&mut y);
        let d = l.latency() * 2;
        assert!(y[..d].iter().all(|&v| v == 0.0));
        assert!(x[..x.len() - d].iter().zip(&y[d..]).all(|(a, b)| a.to_bits() == b.to_bits()));
        let s = l.take_stats();
        assert_eq!((s.reduced_frames, s.max_db), (0, 0.0));
    }

    #[test]
    fn never_exceeds_the_threshold_and_the_gain_is_continuous() {
        let mut x = sine(48_000, 1.9, 220.0);
        x.extend(sine(48_000, 0.3, 220.0));
        x.extend(sine(1000, 1.9, 1000.0));
        x.extend(vec![1.9; 2000]);
        x.extend(vec![-1.9; 2000]);
        x.extend(sine(20_000, 0.2, 440.0));
        let mut y = x.clone();
        Limiter::new(RATE, false).process(&mut y);
        assert!(y.iter().all(|v| v.abs() <= 1.0), "peak {}", y.iter().fold(0f32, |a, v| a.max(v.abs())));
        assert!(y.iter().all(|v| v.abs() <= THRESHOLD * 1.000_01));
        // gain recovered from the delayed input: continuous to 1e-3 per frame (attack ramp 1/96 at worst for a 6 dB step, release far slower)
        let d = Limiter::new(RATE, false).latency() * 2;
        let mut worst = 0f32;
        let mut last: Option<f32> = None;
        for i in (d..x.len()).step_by(2) {
            last = if x[i - d].abs() > 0.5 {
                let g = y[i] / x[i - d];
                if let Some(l) = last {
                    worst = worst.max((g - l).abs());
                }
                Some(g)
            } else {
                None
            };
        }
        assert!(worst < 0.01, "largest gain step {worst}");
    }

    #[test]
    fn block_size_does_not_change_the_result() {
        let x = sine(30_000, 1.6, 330.0);
        let (mut a, mut b) = (x.clone(), x);
        Limiter::new(RATE, true).process(&mut a);
        let mut l = Limiter::new(RATE, true);
        for c in b.chunks_mut(2 * 480) {
            l.process(c);
        }
        assert_eq!(a, b);
    }

    #[test]
    fn attack_and_release_follow_their_documented_times() {
        let mut x = vec![0.1f32; 2 * 4800];
        x.extend(vec![1.8f32; 2 * 4800]);
        x.extend(vec![0.1f32; 2 * 100_000]);
        let mut y = x.clone();
        let mut l = Limiter::new(RATE, false);
        l.process(&mut y);
        let d = l.latency();
        let gain = |n: usize| y[2 * (n + d)] / x[2 * n];
        let on = 4800;
        assert!((gain(on + 200) - 0.5).abs() < 0.01, "held at THRESHOLD/1.8");
        // the ramp lies inside the look-ahead window and is complete when the peak leaves
        assert_eq!(gain(on - d - 1), 1.0);
        assert!(gain(on - d / 2) < 1.0 && gain(on - d / 2) > 0.5);
        assert!((gain(on) - 0.5).abs() < 0.002);
        // release: 1 - 1/e of the way after RELEASE_S
        let off = on + 4800;
        let g = gain(off + (RELEASE_S * RATE as f32) as usize);
        let want = 0.5 + 0.5 * (1.0 - (-1.0f32).exp());
        assert!((g - want).abs() < 0.02, "{g} vs {want}");
        assert_eq!(gain(off + 96_000), 1.0);
    }

    #[test]
    fn dc_block_removes_the_offset() {
        let mut y: Vec<f32> = sine(96_000, 0.3, 200.0).iter().map(|v| v - 0.03).collect();
        Limiter::new(RATE, true).process(&mut y);
        let tail = &y[y.len() - 48_000..];
        let mean = tail.iter().sum::<f32>() / tail.len() as f32;
        assert!(mean.abs() < 1e-3, "{mean}");
    }

    #[test]
    fn stats_count_the_reduction() {
        let mut y = vec![1.8f32; 2 * 4800];
        let mut l = Limiter::new(RATE, false);
        l.process(&mut y);
        let s = l.take_stats();
        assert_eq!(s.frames, 4800);
        assert!((s.max_db - 6.02).abs() < 0.05, "{}", s.max_db);
        assert_eq!(l.take_stats(), LimiterStats::default());
    }
}
