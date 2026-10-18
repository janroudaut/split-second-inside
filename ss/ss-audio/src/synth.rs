//! Synthesised stand-ins for recordings the install does not contain (docs/42 section 5.1). Deterministic: the same
//! call returns the same samples, so a render can be compared across runs.
use crate::mixer::Clip;
use std::f32::consts::TAU;

/// xorshift32 noise in [-1, 1).
pub struct Noise(u32);

impl Noise {
    pub fn new(seed: u32) -> Self {
        Noise(seed.max(1))
    }
    pub fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0 as f32 / 2_147_483_648.0 - 1.0
    }
}

fn mono(data: Vec<f32>, rate: u32) -> Clip {
    Clip { data: data.into(), channels: 1, rate, loop_frames: None }
}

/// Firing frequency of the loop, in Hz: it stands for `ENGINE_LOOP_RPM` of an eight-cylinder four-stroke (rpm / 60 * 4).
pub const ENGINE_LOOP_HZ: f32 = 60.0;
pub const ENGINE_LOOP_RPM: f32 = 900.0;

/// One second (60 whole firing periods, so the loop is seamless) of harmonics with a slow amplitude flutter.
pub fn engine_loop(rate: u32) -> Clip {
    let n = rate as usize;
    let mut v = vec![0.0f32; n];
    let mut ph = Noise::new(0x51ed);
    let phases: Vec<f32> = (0..24).map(|_| (ph.next() + 1.0) * 0.5 * TAU).collect();
    for (i, s) in v.iter_mut().enumerate() {
        let t = i as f32 / rate as f32;
        let flutter = 1.0 + 0.25 * (TAU * ENGINE_LOOP_HZ * 0.5 * t).sin();
        let mut x = 0.0;
        for (h, p) in phases.iter().enumerate() {
            let k = (h + 1) as f32;
            x += (TAU * ENGINE_LOOP_HZ * k * t + p).sin() / k.powf(0.85);
        }
        *s = x * flutter * 0.22;
    }
    let mut c = mono(v, rate);
    c.loop_frames = Some((0, n - 1));
    c
}

/// Low-passed noise (one pole at `cutoff` Hz) made seamless by a cross-fade.
pub fn noise_loop(rate: u32, seconds: f32, cutoff: f32, seed: u32) -> Clip {
    let mut n = Noise::new(seed);
    let a = (TAU * cutoff / rate as f32).min(1.0);
    let mut y = 0.0;
    let v: Vec<f32> = (0..(seconds * rate as f32) as usize + 4000)
        .map(|_| {
            y += a * (n.next() - y);
            y * (1.0 + 1.0 / a.max(0.01)).sqrt() * 0.6
        })
        .collect();
    mono(v, rate).crossfade_looped(4000)
}

/// Tyre scrub: band noise with a faint tone at `tone` Hz.
pub fn skid_loop(rate: u32) -> Clip {
    let base = noise_loop(rate, 1.5, 3000.0, 0xc0ffee);
    let mut v = base.data.to_vec();
    for (i, s) in v.iter_mut().enumerate() {
        *s = *s * 0.5 + 0.12 * (TAU * 1100.0 * (i as f32 / rate as f32) * (1.0 + 0.02 * (TAU * 6.0 * i as f32 / rate as f32).sin())).sin();
    }
    Clip { data: v.into(), ..base }
}

/// A sine beep with a 5 ms attack and an exponential release.
pub fn beep(rate: u32, hz: f32, seconds: f32) -> Clip {
    let n = (seconds * rate as f32) as usize;
    mono(
        (0..n)
            .map(|i| {
                let t = i as f32 / rate as f32;
                (TAU * hz * t).sin() * (t / 0.005).min(1.0) * (-4.0 * t / seconds).exp() * 0.5
            })
            .collect(),
        rate,
    )
}

/// A decaying thump: low sine plus noise, `weight` 0 (light) to 1 (heavy) sets pitch and length.
pub fn thump(rate: u32, weight: f32, seed: u32) -> Clip {
    let secs = 0.18 + 0.5 * weight;
    let mut n = Noise::new(seed);
    mono(
        (0..(secs * rate as f32) as usize)
            .map(|i| {
                let t = i as f32 / rate as f32;
                let env = (-t * (22.0 - 14.0 * weight)).exp();
                (TAU * (140.0 - 80.0 * weight) * t).sin() * env * 0.7 + n.next() * env * 0.4 * (1.0 - 0.5 * weight)
            })
            .collect(),
        rate,
    )
}

/// A short noise burst with a fast low-pass sweep, for powerplay events whose recording is not in the install; peak 0.7.
pub fn blast(rate: u32, seconds: f32, seed: u32) -> Clip {
    let mut n = Noise::new(seed);
    let mut y = 0.0;
    let mut v: Vec<f32> = (0..(seconds * rate as f32) as usize)
        .map(|i| {
            let t = i as f32 / rate as f32;
            y += (0.02 + 0.5 * (-t * 6.0).exp()) * (n.next() - y);
            y * (-t * 3.0 / seconds).exp()
        })
        .collect();
    let peak = v.iter().fold(1e-6f32, |a, x| a.max(x.abs()));
    v.iter_mut().for_each(|x| *x *= 0.7 / peak);
    mono(v, rate)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deterministic_and_bounded() {
        let a = engine_loop(8000);
        assert_eq!(a.data, engine_loop(8000).data);
        assert!(a.data.iter().all(|x| x.abs() < 1.0));
        assert_eq!(a.frames(), 8000);
    }

    #[test]
    fn engine_loop_is_seamless() {
        let c = engine_loop(44100);
        let (first, last) = (c.data[0], c.data[c.frames() - 1]);
        let step = (c.data[1] - c.data[0]).abs().max(0.05);
        assert!((first - last).abs() < step * 2.0);
    }

    #[test]
    fn blast_peaks_at_seven_tenths() {
        let p = blast(8000, 0.5, 1).data.iter().fold(0.0f32, |a, x| a.max(x.abs()));
        assert!((p - 0.7).abs() < 1e-4, "{p}");
    }

    #[test]
    fn noise_loops_have_energy() {
        let c = noise_loop(8000, 0.5, 400.0, 3);
        let rms = (c.data.iter().map(|x| x * x).sum::<f32>() / c.data.len() as f32).sqrt();
        assert!(rms > 0.02 && rms < 1.0, "{rms}");
    }
}
