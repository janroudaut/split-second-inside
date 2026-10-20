//! Places of a Time Trial (docs/51 section 5): the car races alone, the other seven results are generated times (`0x78d110`, called by `0x79cae0`
//! with the player's DCB plus the episode modifier) and the human's place is its rank among them.
use crate::setup::Setup;

/// The piecewise-linear curve of `0x579220` over evenly spaced samples on `[0, abscissa_max]`; the product is associated as the code does
/// (`(next - this) x (x - i x step) x (1 / step)`), checked on 500 golden rows (`tests/heli.rs`).
#[derive(Clone, Debug, PartialEq)]
pub struct Curve {
    pub samples: Vec<f32>,
    pub abscissa_max: f32,
    pub ordinate_scale: f32,
}

impl Curve {
    /// The `DCB/TimeTrial` group of a track overlay (`gamelogic/tracks/<track>/params/racesetupoverlay_<subtrack>[<variation>].params`).
    pub fn from_overlay(s: &Setup) -> Option<Curve> {
        let g = "RaceSetupOverlay/DCB/TimeTrial";
        let k = "000;Time difference for last AI vs DCB";
        let samples = s.list(g, k);
        (samples.len() >= 2).then(|| Curve { samples, abscissa_max: s.num(g, &format!("{k}_AbscissaMax")).unwrap_or(1.0), ordinate_scale: s.num(g, &format!("{k}_OrdinateScale")).unwrap_or(1.0) })
    }

    pub fn eval(&self, x: f32) -> f32 {
        let n = self.samples.len();
        if x <= 0.0 {
            return self.samples[0] * self.ordinate_scale;
        }
        if x >= self.abscissa_max {
            return self.samples[n - 1] * self.ordinate_scale;
        }
        let step = self.abscissa_max / (n - 1) as f32;
        let inv = 1.0 / step;
        let i = (x * inv) as usize;
        if i == n - 1 {
            return self.samples[n - 1] * self.ordinate_scale;
        }
        let (lo, hi) = (self.samples[i], self.samples[i + 1]);
        (lo + (hi - lo) * (x - i as f32 * step) * inv) * self.ordinate_scale
    }
}

/// Resource path of the overlay of a season event: the exe formats `RaceSetupOverlay_%s%d` (subtrack letter and variation) and `RaceSetupOverlay_%s`;
/// the variation is appended from 2 on **[inf]** (the files `a2`, `b2`, `c2`, `d2` exist, no `a1`).
pub fn overlay_path(track: &str, subtrack: &str, variation: u32) -> String {
    let v = if variation > 1 { variation.to_string() } else { String::new() };
    format!("gamelogic/tracks/{}/params/racesetupoverlay_{}{v}.params", track.to_ascii_lowercase(), subtrack.to_ascii_lowercase())
}

/// `Time to beat in Season Mode (in seconds)` of an overlay.
pub fn time_to_beat(s: &Setup) -> Option<f32> {
    s.num("RaceSetupOverlay/DCB/TimeTrial", "002;Time to beat in Season Mode (in seconds)")
}

/// `Time trial max randomness (in seconds)` of an overlay.
pub fn randomness(s: &Setup) -> Option<f32> {
    s.num("RaceSetupOverlay/DCB/TimeTrial", "001;Time trial max randomness (in seconds)")
}

/// `0xba86ac`, one seventh, the spacing of the seven generated drivers.
const SEVENTH: f32 = 0.142_857_15;
/// `0xba0ec4`.
const HALF: f32 = 0.5;

/// The eight entries of `0x78d110`: entry 0 is the human's placeholder (-1), entry 1 the time to beat, entries 2..=7 the time to beat plus a growing share of
/// `max_diff` (the curve at `skill = DCB + episode modifier`) plus `rand() * randomness` seconds. `rand` returns a float in `[0, 1)` (`0x576540` with maximum 1).
pub fn ai_times(time_to_beat: f32, max_diff: f32, randomness: f32, rand: &mut dyn FnMut() -> f32) -> [f32; 8] {
    let mut out = [-1.0; 8];
    out[1] = time_to_beat;
    for (i, slot) in out.iter_mut().enumerate().skip(2) {
        let lo = (i - 1) as f32 * SEVENTH;
        let share = ((i as f32 * SEVENTH - lo) * HALF + lo).clamp(0.0, 1.0);
        *slot = share * max_diff + rand() * randomness + time_to_beat;
    }
    out
}

/// 0-based place of a human time among the generated times; a generated time equal to the human's does not beat it **[?]**.
pub fn place(human: f32, times: &[f32; 8]) -> usize {
    times[1..].iter().filter(|&&t| t < human).count()
}

/// Order for `Career::finish_race`: the human (racer 0) at its place, the seven others by generated time.
pub fn order(human: f32, times: &[f32; 8]) -> Vec<usize> {
    let mut others: Vec<usize> = (1..8).collect();
    others.sort_by(|&a, &b| times[a].total_cmp(&times[b]));
    others.insert(place(human, times), 0);
    others
}

#[cfg(test)]
mod tests {
    use super::*;

    const OVERLAY: &str = "/RaceSetupOverlay/DCB/TimeTrial:\n\t'000;Time difference for last AI vs DCB' = [ 56.0 53.0 50.0 47.0 44.0 41.0 38.0 35.0 32.0 29.0 ] (0.0, 90.0);\n\t'000;Time difference for last AI vs DCB_AbscissaMax' = 1.0 (0.0, 1.0);\n\t'000;Time difference for last AI vs DCB_OrdinateScale' = 1.0 (0.0, 1.0);\n";

    #[test]
    fn the_curve_is_linear_between_samples_and_clamped_at_both_ends() {
        let c = Curve::from_overlay(&Setup::parse(OVERLAY)).unwrap();
        assert_eq!((c.eval(-1.0), c.eval(0.0), c.eval(1.0), c.eval(2.0)), (56.0, 56.0, 29.0, 29.0));
        assert!((c.eval(0.5) - 44.0 + 1.5).abs() < 1e-4, "{}", c.eval(0.5));
        assert!((c.eval(1.0 / 18.0) - 54.5).abs() < 1e-3);
    }

    #[test]
    fn the_generated_times_grow_from_the_time_to_beat_and_the_human_is_placed_among_them() {
        let t = ai_times(77.0, 50.0, 0.5, &mut || 0.0);
        assert_eq!(t[0], -1.0);
        assert_eq!(t[1], 77.0);
        assert!((t[2] - (77.0 + 50.0 * 0.214_285_72)).abs() < 1e-3 && (t[7] - (77.0 + 50.0 * 0.928_571_4)).abs() < 1e-3, "{t:?}");
        assert!(t[1..].windows(2).all(|w| w[0] < w[1]));
        assert_eq!((place(70.0, &t), place(77.0, &t), place(90.0, &t), place(500.0, &t)), (0, 0, 2, 7));
        assert_eq!(order(90.0, &t), vec![1, 2, 0, 3, 4, 5, 6, 7]);
        let r = ai_times(77.0, 50.0, 0.5, &mut || 0.999);
        assert!((r[3] - t[3] - 0.4995).abs() < 1e-3);
    }
}
