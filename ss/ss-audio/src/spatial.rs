//! 3D positioning computed by the game, not by FMOD (no `set3DAttributes` import, review ch. 9 section 2.5).
//! The radius law is [inf]: the original's `cVoice3D` has inner/outer radii whose curve was not decoded.

pub type V3 = [f32; 3];

pub const SPEED_OF_SOUND: f32 = 343.0;

fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn dot(a: V3, b: V3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

pub fn distance(a: V3, b: V3) -> f32 {
    let d = sub(a, b);
    dot(d, d).sqrt()
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Listener {
    pub pos: V3,
    /// Unit vector towards the listener's right ear.
    pub right: V3,
    pub vel: V3,
}

#[derive(Clone, Copy, Debug)]
pub struct Emitter {
    pub pos: V3,
    pub vel: V3,
    /// Full volume inside, silent outside.
    pub inner_radius: f32,
    pub outer_radius: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spatial {
    pub gain: f32,
    pub pan: f32,
    pub doppler: f32,
}

/// `doppler_scale` 0 disables the pitch shift.
pub fn spatialize(l: &Listener, e: &Emitter, doppler_scale: f32) -> Spatial {
    let d = sub(e.pos, l.pos);
    let dist = dot(d, d).sqrt();
    let span = (e.outer_radius - e.inner_radius).max(1e-6);
    let gain = (1.0 - (dist - e.inner_radius) / span).clamp(0.0, 1.0);
    if dist < 1e-6 {
        return Spatial { gain, pan: 0.0, doppler: 1.0 };
    }
    let u = [d[0] / dist, d[1] / dist, d[2] / dist];
    let pan = dot(u, l.right).clamp(-1.0, 1.0);
    let (vr, vs) = (dot(l.vel, u), dot(e.vel, u));
    let shift = ((SPEED_OF_SOUND + vr) / (SPEED_OF_SOUND + vs).max(1.0)).clamp(0.5, 2.0);
    Spatial { gain, pan, doppler: 1.0 + (shift - 1.0) * doppler_scale }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn l() -> Listener {
        Listener { pos: [0.0; 3], right: [1.0, 0.0, 0.0], vel: [0.0; 3] }
    }

    #[test]
    fn radii_and_pan() {
        let e = Emitter { pos: [30.0, 0.0, 0.0], vel: [0.0; 3], inner_radius: 10.0, outer_radius: 50.0 };
        let s = spatialize(&l(), &e, 1.0);
        assert!((s.gain - 0.5).abs() < 1e-6 && (s.pan - 1.0).abs() < 1e-6 && s.doppler == 1.0);
        let far = Emitter { pos: [0.0, 60.0, 0.0], ..e };
        assert_eq!(spatialize(&l(), &far, 1.0).gain, 0.0);
    }

    #[test]
    fn approaching_source_raises_pitch() {
        let e = Emitter { pos: [100.0, 0.0, 0.0], vel: [-34.3, 0.0, 0.0], inner_radius: 1.0, outer_radius: 500.0 };
        let s = spatialize(&l(), &e, 1.0);
        assert!((s.doppler - 343.0 / (343.0 - 34.3)).abs() < 1e-5);
        assert_eq!(spatialize(&l(), &e, 0.0).doppler, 1.0);
    }
}
