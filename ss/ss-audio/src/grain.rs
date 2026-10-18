//! Granular engine sound from a Tonic bank (docs/42 section 6): each sweep is one recorded run cut into grains whose
//! length falls as the revs rise. The player picks the grain whose smoothed length is nearest the length the RPM asks
//! for and plays consecutive grains back to back; `Accel` is weighted by the load and `OverRun` by its complement.
use ss_audio_formats::TonicBank;

/// Smoothing window of the grain lengths: 30 grains each side (`0x8a3d20`).
const SMOOTH: usize = 30;
/// Overlap, in source samples, when the next grain is not the successor of the current one.
const XFADE: usize = 64;

struct SweepPcm {
    grains: Vec<Vec<f32>>,
    smooth: Vec<f32>,
    min: f32,
    max: f32,
    cur: usize,
    pos: f64,
    /// `(grain, position)` of the grain fading in during a jump.
    next: Option<(usize, f64)>,
}

impl SweepPcm {
    fn new(grains: Vec<Vec<f32>>) -> Self {
        let n = grains.len();
        let smooth: Vec<f32> = (0..n)
            .map(|i| {
                let (lo, hi) = (i.saturating_sub(SMOOTH), (i + SMOOTH).min(n - 1));
                (lo..=hi).map(|j| grains[j].len() as f32).sum::<f32>() / (hi - lo + 1) as f32
            })
            .collect();
        let min = smooth.iter().copied().fold(f32::MAX, f32::min);
        let max = smooth.iter().copied().fold(0.0, f32::max);
        SweepPcm { grains, smooth, min, max, cur: 0, pos: 0.0, next: None }
    }

    fn pick(&self, rpm: f32) -> usize {
        let want = (self.max - self.min) * (1.0 - rpm) + self.min;
        let d = |i: usize| (self.smooth[i] - want).abs();
        let best = (0..self.grains.len()).min_by(|&a, &b| d(a).total_cmp(&d(b))).unwrap_or(0);
        let succ = self.cur + 1;
        if succ < self.grains.len() && d(succ) <= d(best) + 0.03 * want { succ } else { best }
    }

    fn at(g: &[f32], pos: f64) -> f32 {
        let i = pos as usize;
        let f = (pos - i as f64) as f32;
        let a = g.get(i).copied().unwrap_or(0.0);
        a + (g.get(i + 1).copied().unwrap_or(a) - a) * f
    }

    fn sample(&mut self, rpm: f32, step: f64) -> f32 {
        let len = self.grains[self.cur].len() as f64;
        if self.next.is_none() && self.pos >= len - XFADE as f64 {
            let g = self.pick(rpm);
            if g == self.cur + 1 {
                if self.pos >= len {
                    self.cur = g;
                    self.pos -= len;
                }
            } else {
                self.next = Some((g, 0.0));
            }
        }
        let mut s = Self::at(&self.grains[self.cur], self.pos);
        if let Some((g, p)) = self.next {
            let w = (p / XFADE as f64).min(1.0) as f32;
            s = s * (1.0 - w) + Self::at(&self.grains[g], p) * w;
            self.next = Some((g, p + step));
            if self.pos >= len || p >= XFADE as f64 {
                self.cur = g;
                self.pos = p + step;
                self.next = None;
                return s;
            }
        }
        self.pos += step;
        s
    }
}

pub struct GrainEngine {
    sweeps: Vec<(u32, SweepPcm)>,
    step: f64,
    pub gain: f32,
}

impl GrainEngine {
    /// Mono mix of the channels of every grain, played at `out_rate`.
    pub fn from_bank(bank: &TonicBank, out_rate: u32) -> Option<Self> {
        let sweeps: Vec<_> = bank
            .sweeps
            .iter()
            .filter(|s| !s.grains.is_empty())
            .map(|s| {
                let grains = s
                    .grains
                    .iter()
                    .map(|g| {
                        let ch: Vec<Vec<i16>> = g.iter().map(|it| it.decode()).collect();
                        (0..ch[0].len())
                            .map(|i| ch.iter().map(|c| c.get(i).copied().unwrap_or(0) as f32).sum::<f32>() / (32768.0 * ch.len() as f32))
                            .collect()
                    })
                    .collect();
                (s.kind, SweepPcm::new(grains))
            })
            .collect();
        (!sweeps.is_empty()).then(|| GrainEngine { sweeps, step: bank.sample_rate as f64 / out_rate as f64, gain: 1.0 })
    }

    /// `rpm` in 0..1 from idle to the limiter, `load` in 0..1. Adds the engine to `out` (mono).
    pub fn render(&mut self, rpm: f32, load: f32, out: &mut [f32]) {
        let (rpm, load) = (rpm.clamp(0.0, 1.0), load.clamp(0.0, 1.0));
        for (kind, sw) in &mut self.sweeps {
            let w = self.gain * if *kind == 0 { load } else { 1.0 - load };
            for o in out.iter_mut() {
                *o += w * sw.sample(rpm, self.step);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Grain i is a sine of one cycle per `len` samples; lengths fall from 400 to 100 over 200 grains.
    fn sweep() -> SweepPcm {
        SweepPcm::new(
            (0..200)
                .map(|i| {
                    let len = 400 - i * 3 / 2;
                    (0..len).map(|k| (std::f32::consts::TAU * k as f32 / len as f32).sin()).collect()
                })
                .collect(),
        )
    }

    fn crossings(sw: &mut SweepPcm, rpm: f32, n: usize) -> usize {
        let v: Vec<f32> = (0..n).map(|_| sw.sample(rpm, 1.0)).collect();
        v.windows(2).filter(|w| w[0] < 0.0 && w[1] >= 0.0).count()
    }

    #[test]
    fn higher_rpm_plays_shorter_grains() {
        let (lo, hi) = (crossings(&mut sweep(), 0.0, 20_000), crossings(&mut sweep(), 1.0, 20_000));
        assert!(hi > 2 * lo, "{lo} {hi}");
    }

    #[test]
    fn output_has_no_jump_when_the_rpm_changes() {
        let mut sw = sweep();
        let mut prev = 0.0;
        let mut worst = 0.0f32;
        for i in 0..40_000 {
            let s = sw.sample(if (i / 5000) % 2 == 0 { 0.1 } else { 0.9 }, 1.0);
            worst = worst.max((s - prev).abs());
            prev = s;
        }
        assert!(worst < 0.5, "{worst}");
    }
}
