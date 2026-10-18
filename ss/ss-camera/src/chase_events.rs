//! Event-driven parts of the chase camera `cChaseCamera` (vtable 0xc5ae50): contact shakes, nemesis proximity, powerplay audio shake,
//! free-look stick, interest point, camera collision. Specification: `docs/27c-chase-camera-events.md`; the base camera is `chase.rs`.
//!
//! The executable's camera object is fed from outside through plain stores into its fields (`Inputs` lists them with their offsets)
//! and through the subject's strongest-contact fields (`Subject::near_*`).

use crate::chase::{axis_angle, mm, State, Subject};
use crate::chase_params::{CollisionShake, ChaseParams};
use crate::math::V3;

/// The values the game writes into the camera object before each update (director 0xa983d0 and the setters 0xa86a60, 0xa86aa0,
/// 0xa86ad0); the defaults are the idle values.
#[derive(Clone, Debug, PartialEq)]
pub struct Inputs {
    /// +0x218: offset applied along the camera axes at the end of the update (0xa86a60)
    pub adjust_pos: V3,
    /// +0x228: x unused, +0x22c yaw added to the free-look yaw, +0x230 roll added to the roll (0xa86a60)
    pub adjust_rot: V3,
    /// +0x238 interest point (world) and +0x248 its weight (0xa86aa0)
    pub interest_point: V3,
    pub interest_weight: f32,
    /// +0x264, +0x268 stick, +0x26c, +0x270 two values clamped to [0, 1] (0xa86ad0)
    pub stick: [f32; 4],
    /// +0x274 look-back button
    pub look_back: bool,
    /// +0x260 flag: no speed spring / pitch spring and no landing spring while set
    pub flag_260: bool,
    /// +0x261, +0x262: split-screen flags
    pub split: [bool; 2],
    /// +0x364 powerplay audio level (director, esi+0x58)
    pub powerplay_audio: f32,
    /// +0x390 distance to the nearest nemesis truck (director, esi+0x23c)
    pub nemesis_distance: f32,
    /// +0x3a4 and +0x3b4: two vectors from the director (esi+0x240, esi+0x250); +0x3c4, +0x3c8 two floats (esi+0x260, esi+0x264)
    pub nemesis_a: V3,
    pub nemesis_b: V3,
    pub nemesis_c: [f32; 2],
}

impl Default for Inputs {
    fn default() -> Inputs {
        Inputs {
            adjust_pos: [0.0; 3],
            adjust_rot: [0.0; 3],
            interest_point: [0.0; 3],
            interest_weight: 0.0,
            stick: [0.0; 4],
            look_back: false,
            flag_260: false,
            split: [false; 2],
            powerplay_audio: 0.0,
            nemesis_distance: 999.0,
            nemesis_a: [0.0; 3],
            nemesis_b: [0.0; 3],
            nemesis_c: [0.0; 2],
        }
    }
}

impl Inputs {
    /// Stick as 0xa86ad0 stores it: the third and fourth values are clamped to [0, 1].
    pub fn set_stick(&mut self, x: f32, y: f32, a: f32, b: f32, look_back: bool) {
        let c = |v: f32| if 0.0 > v { 0.0 } else if v > 1.0 { 1.0 } else { v };
        self.stick = [x, y, c(a), c(b)];
        self.look_back = look_back;
    }

    pub(crate) fn apply(&self, st: &mut State) {
        for i in 0..3 {
            st.set_f(0x218 + 4 * i, self.adjust_pos[i]);
            st.set_f(0x228 + 4 * i, self.adjust_rot[i]);
            st.set_f(0x238 + 4 * i, self.interest_point[i]);
            st.set_f(0x3a4 + 4 * i, self.nemesis_a[i]);
            st.set_f(0x3b4 + 4 * i, self.nemesis_b[i]);
        }
        st.set_f(0x248, self.interest_weight);
        for i in 0..4 {
            st.set_f(0x264 + 4 * i, self.stick[i]);
        }
        st.set_b(0x274, self.look_back);
        st.set_b(0x260, self.flag_260);
        st.set_b(0x261, self.split[0]);
        st.set_b(0x262, self.split[1]);
        st.set_f(0x364, self.powerplay_audio);
        st.set_f(0x390, self.nemesis_distance);
        st.set_f(0x3c4, self.nemesis_c[0]);
        st.set_f(0x3c8, self.nemesis_c[1]);
    }
}

/// Base of the contact-shake state (`this+0x2d8`): per kind k in 0..3, `+4k` amount, `+0x10+4k` noise clock, `+0x20+4k` clock
/// direction, and 16 bytes at `+0x30+16k` holding the smoothed pitch, yaw and roll noise.
const SHAKE: usize = 0x2d8;

/// `(a*b) + (c*d)` summed the way the executable's rotations are: `((z*m2 + y*m1) + x*m0)`.
fn vm_rev(v: V3, m: &[V3; 3]) -> V3 {
    std::array::from_fn(|j| (v[2] * m[2][j] + v[1] * m[1][j]) + v[0] * m[0][j])
}

fn smooth(old: f32, new: f32, sm: f32) -> f32 {
    (1.0 - sm) * old + sm * new
}

pub(crate) fn shake_params(p: &ChaseParams, kind: usize) -> &CollisionShake {
    match kind {
        0 => &p.shake_collisions_car,
        1 => &p.shake_collisions_environment,
        _ => &p.shake_collisions_collidable,
    }
}

/// 0xaac9c0: a contact of `kind` (`Subject::near_kind`) with `near_dist > 1` sets the shake amount from `|near_pos - velocity|`
/// (between MinimumImpulse and MaximumImpulse it scales to MaximumAngle); while the amount is positive the camera position turns
/// about the focal point `f` by a pitch about the camera right axis and a yaw about its up axis (both from the smoothed noise), and
/// the amount decays. `m` is the camera orientation (rows right, up, forward) of the previous frame.
pub(crate) fn shake_position(st: &mut State, dt: f32, subj: &Subject, kind: usize, d: &CollisionShake, pos: &mut V3, m: &[V3; 3], f: V3) {
    let v = [pos[0] - f[0], pos[1] - f[1], pos[2] - f[2]];
    let k4 = 4 * kind;
    if kind as i32 == subj.near_kind && subj.near_dist > 1.0 {
        let (dx, dy, dz) = (subj.near_pos[0] - subj.vel[0], subj.near_pos[1] - subj.vel[1], subj.near_pos[2] - subj.vel[2]);
        let len = (dx * dx + (dy * dy + dz * dz)).sqrt();
        let val = if len > d.maximum_impulse {
            d.maximum_angle
        } else if len > d.minimum_impulse {
            (len - d.minimum_impulse) * d.maximum_angle / (d.maximum_impulse - d.minimum_impulse)
        } else {
            f32::from_bits(kind as u32)
        };
        if val > st.f(SHAKE + k4) {
            st.set_f(SHAKE + k4, val);
        }
    }
    let amount = st.f(SHAKE + k4);
    if !(amount > 0.0) {
        return;
    }
    let phase = dt * 60.0 * d.noise_rate * st.f(SHAKE + 0x20 + k4) * 0.01 + st.f(SHAKE + 0x10 + k4);
    st.set_f(SHAKE + 0x10 + k4, phase);
    if phase > 100.0 {
        st.set_f(SHAKE + 0x20 + k4, -1.0);
    } else if 0.0 > phase {
        st.set_f(SHAKE + 0x20 + k4, 1.0);
    }
    let phase = st.f(SHAKE + 0x10 + k4);
    let ar = amount * crate::chase::DEG2RAD;
    let (a_off, b_off) = (SHAKE + 0x30 + 16 * kind, SHAKE + 0x34 + 16 * kind);
    let n1 = crate::noise::fbm_plain(phase, d.noise_persistence, d.noise_number_of_octaves) * ar;
    let a = smooth(st.f(a_off), n1, d.smoothing);
    st.set_f(a_off, a);
    let r1 = axis_angle(m[0], d.pitch_scale * a);
    let v1 = vm_rev(v, &r1);
    let n2 = crate::noise::fbm_plain(phase + 20.0, d.noise_persistence, d.noise_number_of_octaves) * ar;
    let b = smooth(st.f(b_off), n2, d.smoothing);
    st.set_f(b_off, b);
    let r2 = axis_angle(m[1], d.yaw_scale * b);
    let v2 = vm_rev(v1, &r2);
    *pos = [v2[0] + f[0], v2[1] + f[1], v2[2] + f[2]];
    let left = st.f(SHAKE + k4) - d.decay_rate * dt;
    st.set_f(SHAKE + k4, if 0.0 > left { 0.0 } else { left });
}

/// 0xaacde0: the roll of the same shake, applied to the camera orientation `m` in place (about its forward axis).
pub(crate) fn shake_roll(st: &mut State, kind: usize, d: &CollisionShake, m: &mut [V3; 3]) {
    let k4 = 4 * kind;
    let amount = st.f(SHAKE + k4);
    if !(amount > 0.0) {
        return;
    }
    let ar = amount * crate::chase::DEG2RAD;
    let n = crate::noise::fbm_plain(st.f(SHAKE + 0x10 + k4) + 40.0, d.noise_persistence, d.noise_number_of_octaves) * ar;
    let off = SHAKE + 0x38 + 16 * kind;
    let c = smooth(st.f(off), n, d.smoothing);
    st.set_f(off, c);
    let r = axis_angle(m[2], d.roll_scale * c);
    *m = mm(m, &r);
}
