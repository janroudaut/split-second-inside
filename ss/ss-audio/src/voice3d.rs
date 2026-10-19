//! Distance law of the game's 3D voices (`cVoice3D::Calculate`, `0x8ba3b0`; the properties are registered by `0x8b9a80`, docs/42 section 9.3).
//! Only the voice's own volume terms are here: the listener-side focus cone and distance filters, the Doppler block and the six-speaker
//! panning are not ported.

use ss_audio_formats::Event;

/// Property names of the FEV events are those of the voice's registered properties (`InnerRadius`, `OuterRadius`, ...); the defaults are
/// the ones `0x8b9a80` registers.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VoiceLaw {
    pub inner: f32,
    pub outer: f32,
    /// `VolumeFalloffResponse`: 0 linear, 1 exponential, 2 inverse exponential (the description string of `0x8b9a80`).
    pub response: u32,
    pub at_inner: f32,
    pub at_outer: f32,
    pub omni_inner: f32,
    pub omni_outer: f32,
    /// Semitones; the Doppler block runs only above 0.01 (`0xbc07ac`).
    pub doppler_range: f32,
}

impl Default for VoiceLaw {
    fn default() -> Self {
        VoiceLaw { inner: 150.0, outer: 300.0, response: 0, at_inner: 1.0, at_outer: 0.0, omni_inner: 0.0, omni_outer: 0.0, doppler_range: 0.0 }
    }
}

/// `0xae2630(kind, x)`: the response curves; any other kind leaves `x` unchanged.
pub fn response_curve(kind: u32, x: f32) -> f32 {
    match kind {
        1 => x * x,
        2 => (x + x) - x * x,
        _ => x,
    }
}

impl VoiceLaw {
    pub fn from_event(e: &Event) -> Self {
        let mut l = VoiceLaw::default();
        for p in &e.properties {
            match p.name.as_str() {
                "InnerRadius" => l.inner = p.value,
                "OuterRadius" => l.outer = p.value,
                "VolumeFalloffResponse" => l.response = p.value as u32,
                "VolumeAtInnerRadius" => l.at_inner = p.value,
                "VolumeAtOuterRadius" => l.at_outer = p.value,
                "OmniAtInnerRadius" => l.omni_inner = p.value,
                "OmniAtOuterRadius" => l.omni_outer = p.value,
                "DopplerShiftRange" => l.doppler_range = p.value,
                _ => {}
            }
        }
        l
    }

    /// The curve value at distance `d` (`[esp+0x28]` of the routine): 1 inside the inner radius, 0 from the outer one, between them the response
    /// curve of `1 - t` with `t` the position between the radii.
    pub fn falloff(&self, d: f32) -> f32 {
        if self.inner >= d {
            1.0
        } else if d >= self.outer {
            0.0
        } else {
            let t = ((d - self.inner) / (self.outer - self.inner)).clamp(0.0, 1.0);
            response_curve(self.response, 1.0 - t)
        }
    }

    /// The voice's volume factor: the curve value interpolated from the volume at the outer radius to the one at the inner radius.
    pub fn gain(&self, d: f32) -> f32 {
        (self.at_inner - self.at_outer) * self.falloff(d) + self.at_outer
    }

    /// The omni mix (0 point source, 1 all speakers alike) interpolated the same way.
    pub fn omni(&self, d: f32) -> f32 {
        (self.omni_inner - self.omni_outer) * self.falloff(d) + self.omni_outer
    }

    /// The Doppler block of the routine is entered only above this range.
    pub fn doppler_on(&self) -> bool {
        self.doppler_range > 0.01
    }
}

/// The listener-side focus system (`0x8bb1bc..0x8bb49c`; the parameters are the `Audio/Voice/Focus/*` tweaks copied by `0x8a60e0`): a voice outside
/// both the focus sphere and the focus cone of the listener is attenuated, by 3 dB at most.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FocusLaw {
    pub sphere_inner: f32,
    pub sphere_outer: f32,
    pub cone_inner_deg: f32,
    pub cone_outer_deg: f32,
    /// Volume at full focus and with none, in dB (`Volume - Inner / Outer (db)`; the inner one is a zero-initialised variable).
    pub volume_inner_db: f32,
    pub volume_outer_db: f32,
}

impl Default for FocusLaw {
    fn default() -> Self {
        FocusLaw { sphere_inner: 10.0, sphere_outer: 30.0, cone_inner_deg: 50.0, cone_outer_deg: 70.0, volume_inner_db: 0.0, volume_outer_db: -3.0 }
    }
}

/// `0xa08100`: decibels to a linear gain, the argument clamped to -60..60 first.
pub fn db_to_gain(db: f32) -> f32 {
    10f32.powf(db.clamp(-60.0, 60.0) / 20.0)
}

fn ramp_down(inner: f32, outer: f32, x: f32) -> f32 {
    if inner > outer {
        0.0
    } else if inner >= x {
        1.0
    } else if x >= outer {
        0.0
    } else {
        1.0 - (x - inner) / (outer - inner)
    }
}

impl FocusLaw {
    /// `cos_angle` is the dot product of the listener's forward vector and the unit direction to the voice; `d` the distance.
    pub fn gain(&self, d: f32, cos_angle: f32) -> f32 {
        let angle = cos_angle.clamp(-1.0, 1.0).acos() * 57.295_776;
        let focus = ramp_down(self.cone_inner_deg, self.cone_outer_deg, angle).max(ramp_down(self.sphere_inner, self.sphere_outer, d));
        let (inner, outer) = (db_to_gain(self.volume_inner_db), db_to_gain(self.volume_outer_db));
        outer + (inner - outer) * focus
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn curves_and_radii() {
        assert_eq!((response_curve(0, 0.3), response_curve(1, 0.5), response_curve(2, 0.5), response_curve(3, 0.3)), (0.3, 0.25, 0.75, 0.3));
        let cpu = VoiceLaw { inner: 5.0, outer: 50.0, response: 1, at_inner: 1.0, at_outer: 0.0, omni_inner: 0.5, omni_outer: 0.0, doppler_range: 0.0 };
        assert_eq!((cpu.gain(0.0), cpu.gain(5.0), cpu.gain(50.0), cpu.gain(80.0)), (1.0, 1.0, 0.0, 0.0));
        assert!((cpu.gain(27.5) - 0.25).abs() < 1e-6, "halfway: (1 - 0.5)^2");
        assert!((cpu.omni(27.5) - 0.125).abs() < 1e-6 && !cpu.doppler_on());
    }

    #[test]
    fn focus_is_full_inside_the_sphere_or_the_cone_and_minus_3_db_outside() {
        let f = FocusLaw::default();
        assert_eq!((f.gain(5.0, -1.0), f.gain(60.0, 1.0)), (1.0, 1.0));
        assert!((f.gain(60.0, 0.0) - db_to_gain(-3.0)).abs() < 1e-6, "behind the cone and beyond 30 m");
        let mid = f.gain(20.0, 0.0);
        assert!(mid > db_to_gain(-3.0) && mid < 1.0 && (mid - (db_to_gain(-3.0) + (1.0 - db_to_gain(-3.0)) * 0.5)).abs() < 1e-6, "halfway between the sphere radii");
    }

    const GOLDEN: &str = include_str!("../../../specs/data/audio-voice3d-golden.tsv");

    fn f(h: &str) -> f32 {
        f32::from_bits(u32::from_str_radix(h, 16).unwrap())
    }

    #[test]
    fn replays_the_executables_curves_and_voice_routine() {
        let (mut curves, mut voices, mut worst) = (0, 0, 0.0f32);
        for line in GOLDEN.lines() {
            let w: Vec<&str> = line.split_whitespace().collect();
            match w[0] {
                "curve" => {
                    let (kind, x, y) = (w[1].parse().unwrap(), f(w[2]), f(w[3]));
                    assert_eq!(response_curve(kind, x).to_bits(), y.to_bits(), "{line}");
                    curves += 1;
                }
                "voice" => {
                    let law = VoiceLaw { inner: f(w[2]), outer: f(w[3]), response: w[1].parse().unwrap(), at_inner: f(w[4]), at_outer: f(w[5]), omni_inner: f(w[6]), omni_outer: f(w[7]), doppler_range: 0.0 };
                    let (x, z, want) = (f(w[9]), f(w[10]), f(w[12]));
                    let d = (x * x + z * z).sqrt();
                    let cos = if d * d > 1e-6 { z * (1.0 / d) } else { 1.0 };
                    let got = law.gain(d) * FocusLaw::default().gain(d, cos);
                    worst = worst.max((got - want).abs());
                    assert!((got - want).abs() < 2e-5, "{line}: {got} vs {want}");
                    voices += 1;
                }
                _ => panic!("{line}"),
            }
        }
        println!("FIG voice3d.golden curves={curves} voices={voices} worst_abs_error={worst:e}");
        assert_eq!((curves, voices), (40, 480));
        assert!(worst < 2e-5, "{worst}");
    }
}
