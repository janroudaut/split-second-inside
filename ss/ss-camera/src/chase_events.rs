//! Event-driven parts of the chase camera `cChaseCamera` (vtable 0xc5ae50): contact shakes, nemesis proximity, powerplay audio shake,
//! free-look stick, interest point, camera collision. Specification: `docs/27c-chase-camera-events.md`; the base camera is `chase.rs`.
//!
//! The executable's camera object is fed from outside through plain stores into its fields (`Inputs` lists them with their offsets)
//! and through the subject's strongest-contact fields (`Subject::near_*`).

use crate::chase::{axis_angle, mm, State, Subject};
use crate::chase_params::{BumpSpring, ChaseParams, CollisionShake};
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
            0.0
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

const L2E: f32 = 1.442695; // fldl2e rounded to binary32

/// `2^t` as `frndint; fsub; f2xm1; fld1; faddp; fscale` compute it, each step rounded to binary32.
fn ex2(t: f32) -> f32 {
    let r = (t as f64).round_ties_even();
    let f = (t as f64 - r) as f32;
    let m = ((f as f64).exp2() - 1.0) as f32;
    ((1.0 + m) as f64 * r.trunc().exp2()) as f32
}

/// 0xaaa750: closed-form step of a damped spring `x'' = -w^2 x - 2 zeta w x'` over `dt` from position `x0` and velocity `v0`
/// (critical for `zeta == 1`, under-damped below, over-damped above). Returns the new position and velocity.
fn spring_exact(x0: f32, v0: f32, dt: f32, zeta: f32, w: f32) -> (f32, f32) {
    if zeta == 1.0 {
        let e = dt * w;
        let xw = x0 * w;
        let b = xw + v0;
        let t = (-e) * L2E;
        let big_e = ex2(t);
        let x = (b * dt + x0) * big_e;
        let v = ((1.0 - e) * b - xw) * big_e;
        (x, v)
    } else if zeta < 1.0 {
        let zw = zeta * w;
        let sq = (1.0 - zeta * zeta).sqrt();
        let zwx = zw * x0;
        let wd = sq * w;
        let c2 = (zwx + v0) / wd;
        let big_e = ex2((-(zw * dt)) * L2E);
        let theta = wd * dt;
        let (cos, sin) = ((theta as f64).cos() as f32, (theta as f64).sin() as f32);
        let x = (sin * c2 + cos * x0) * big_e;
        let v = ((c2 * wd - zwx) * cos - (c2 * zw + wd * x0) * sin) * big_e;
        (x, v)
    } else {
        let sq = (zeta * zeta - 1.0).sqrt();
        let r1 = (sq - zeta) * w;
        let r2 = -0.0 - (sq + zeta) * w;
        let a = (r1 * x0 - v0) / (r1 - r2);
        let e1 = ex2((r1 * dt) * L2E);
        let be1 = (x0 - a) * e1;
        let e2 = ex2((dt * r2) * L2E);
        let ae2 = a * e2;
        (be1 + ae2, ae2 * r2 + be1 * r1)
    }
}

/// State of the bump springs (`this+0x2a8`): `+0` position, `+0x10` velocity (3 floats each, local to the car), `+0x20` time since the
/// last bump, `+0x24` kind of the last bump (5 = none).
const BUMP: usize = 0x2a8;

fn bump_group(p: &ChaseParams, kind: usize) -> &BumpSpring {
    match kind {
        0 => &p.collision_bump_car,
        1 => &p.collision_bump_environment,
        2 => &p.collision_bump_furniture,
        _ => &p.collision_bump_nemesis_truck,
    }
}

/// 0xaac610 (Collision/Bump): the strongest contact (`near_dist > 1`, at least 2 s after the previous one) sets the velocity of three
/// springs, one per car axis, from the contact's relative position scaled by VelocityMultiplier; the springs (critical or damped by
/// SpringCriticality) move the camera by their position in the car frame. `roll` receives the lateral position for a nemesis-truck bump
/// (the nemesis shake adds it to its roll).
pub(crate) fn bump(st: &mut State, dt: f32, subj: &Subject, p: &ChaseParams, pos: &mut V3, roll: &mut f32) {
    if !p.collision_bump.enabled {
        return;
    }
    let t = st.f(BUMP + 0x20) + dt;
    st.set_f(BUMP + 0x20, t);
    if t > 2.0 && subj.near_dist > 1.0 && subj.near_kind != 5 {
        let kind = subj.near_kind as usize;
        st.set_w(BUMP + 0x24, subj.near_kind as u32);
        let b = bump_group(p, kind);
        let m = &subj.rot;
        let (dx, dy, dz) = (subj.near_pos[0] - subj.vel[0], subj.near_pos[1] - subj.vel[1], subj.near_pos[2] - subj.vel[2]);
        let mut l = [
            ((m[0][1] * dy + m[0][2] * dz) + m[0][0] * dx) * b.velocity_multiplier_x,
            ((m[1][1] * dy + m[1][2] * dz) + m[1][0] * dx) * b.velocity_multiplier_y,
            ((m[2][1] * dy + m[2][2] * dz) + m[2][0] * dx) * b.velocity_multiplier_z,
        ];
        for i in 0..3 {
            let a = l[i];
            let abs_a = if 0.0 > a { -0.0 - a } else { a };
            let v = st.f(BUMP + 0x10 + 4 * i);
            let abs_v = if 0.0 > v { -0.0 - v } else { v };
            if (0.0 > a * v || abs_a > abs_v) && abs_a > 1.0 {
                if subj.near_kind == 1 && i == 1 {
                    l[1] = if subj.flag_f1 || subj.air_time > 1.0 { subj.near_pos[1] * b.velocity_multiplier_y } else { 0.0 };
                }
                st.set_f(BUMP + 0x10 + 4 * i, l[i]);
                st.set_f(BUMP + 0x20, 0.0);
            }
        }
    }
    let kind = st.w(BUMP + 0x24);
    if kind != 5 {
        let b = bump_group(p, kind as usize);
        let (k, mv) = (
            [b.spring_strength_x, b.spring_strength_y, b.spring_strength_z],
            [b.maximum_spring_velocity_x, b.maximum_spring_velocity_y, b.maximum_spring_velocity_z],
        );
        for a in 0..3 {
            let lim = -0.0 - mv[a];
            let mut v = st.f(BUMP + 0x10 + 4 * a);
            if lim > v {
                v = lim;
            } else if v > mv[a] {
                v = mv[a];
            }
            let (x, v) = spring_exact(st.f(BUMP + 4 * a), v, dt, b.spring_criticality, k[a]);
            st.set_f(BUMP + 4 * a, x);
            st.set_f(BUMP + 0x10 + 4 * a, v);
        }
    }
    if kind == 3 {
        *roll = st.f(BUMP + 8);
    }
    let (p0, p1, p2) = (st.f(BUMP), st.f(BUMP + 4), st.f(BUMP + 8));
    let m = &subj.rot;
    let add = [
        (m[1][0] * p1 + m[2][0] * p2) + m[0][0] * p0,
        (m[0][1] * p0 + m[1][1] * p1) + m[2][1] * p2,
        (m[0][2] * p0 + m[1][2] * p1) + m[2][2] * p2,
    ];
    pos[0] = pos[0] + add[0];
    pos[1] = add[1] + pos[1];
    pos[2] = add[2] + pos[2];
}

/// 0xaada70 (Nemesis Proximity shake): within ShakeMaxDistance of a nemesis truck the camera turns by three noise angles (roll about
/// its forward axis, yaw about up, pitch about right) of size `Max * ShakeMaxDistance / (distance + 0.1)`, multiplied while the time
/// since a collision (`this+0x3c4`) is inside the grow/decay window, plus `mBankInheritanceFactorFromLateralBump * roll_in` on the roll
/// (`roll_in` is the lateral bump position of a nemesis-truck bump). The clock is `this+0x3a0`.
pub(crate) fn nemesis_shake(st: &mut State, dt: f32, p: &ChaseParams, roll_in: f32, m: &mut [V3; 3]) {
    let d = &p.nemesis_proximity;
    let c = &p.nemesis_proximity_collisions;
    let dist = st.f(0x390);
    if !(d.shake_max_distance > dist) {
        st.set_f(0x3a0, 0.0);
        return;
    }
    let clock = st.f(0x3a0);
    let layer = |rate: f32, max: f32| {
        let n = crate::noise::fbm_plain(rate * clock, d.shake_noise_persistance, d.shake_noise_number_of_octaves);
        n * (((max * crate::chase::DEG2RAD) * d.shake_max_distance) / (dist + 0.1))
    };
    let roll = layer(d.shake_roll_rate, d.shake_roll_max_magnitude);
    let yaw = layer(d.shake_yaw_rate, d.shake_yaw_max_magnitude);
    let pitch = layer(d.shake_pitch_rate, d.shake_pitch_max_magnitude);
    let t = st.f(0x3c4);
    let (g, dc) = (c.time_for_collision_shake_to_grow, c.time_for_collision_shake_to_decay);
    let w = if g + dc > t {
        let f = if g > t { t / g } else { ((g + dc) - t) / dc };
        (c.collision_shake_magnitude - 1.0) * f + 1.0
    } else {
        1.0
    };
    let roll = p.nemesis_proximity_collisions_camera_roll.m_bank_inheritance_factor_from_lateral_bump * roll_in + w * roll;
    *m = mm(m, &axis_angle(m[2], roll));
    *m = mm(m, &axis_angle(m[1], w * yaw));
    *m = mm(m, &axis_angle(m[0], w * pitch));
    st.set_f(0x3a0, st.f(0x3a0) + dt);
}

/// State of the powerplay audio shake (`this+0x348`): `+0` amount, `+4` clock, `+8` clock direction, `+0xc`/`+0x10`/`+0x14` smoothed
/// pitch, yaw and roll noise, `+0x1c` the audio level (input, `this+0x364`).
const PP: usize = 0x348;

/// 0xaadef0: the powerplay audio level between the two thresholds sets a shake amount that turns the camera about the focal point
/// like the contact shakes; once the level has stayed above ShakeDecayThreshold (as a fraction of MaximumAngle) for longer than the
/// maximum decay time the shake is cut. `accum` is the executable's global at 0xd9a4a4 (seconds above the threshold).
pub(crate) fn powerplay_shake(st: &mut State, accum: &mut f32, dt: f32, p: &ChaseParams, pos: &mut V3, m: &[V3; 3], f: V3) {
    let d = &p.shake_powerplay_audio;
    let v = [pos[0] - f[0], pos[1] - f[1], pos[2] - f[2]];
    let level = st.f(PP + 0x1c);
    if level > d.min_powerplay_audio_threshold {
        let a = if level > d.max_powerplay_audio_threshold {
            d.maximum_angle
        } else {
            ((level - d.min_powerplay_audio_threshold) * d.maximum_angle) / (d.max_powerplay_audio_threshold - d.min_powerplay_audio_threshold)
        };
        let mut a = a;
        if a / d.maximum_angle > d.shake_decay_threshold {
            *accum += dt;
            if *accum > d.shake_decay_time_max_threshold {
                a = 0.0;
            }
        } else {
            *accum -= dt;
            if 0.0 > *accum {
                *accum = 0.0;
            }
        }
        if a > st.f(PP) {
            st.set_f(PP, a);
        }
    }
    let amount = st.f(PP);
    if !(amount > 0.0) {
        return;
    }
    let phase = dt * 60.0 * d.noise_rate * st.f(PP + 8) * 0.01 + st.f(PP + 4);
    st.set_f(PP + 4, phase);
    if phase > 100.0 {
        st.set_f(PP + 8, -1.0);
    } else if 0.0 > phase {
        st.set_f(PP + 8, 1.0);
    }
    let ar = amount * crate::chase::DEG2RAD;
    let n1 = crate::noise::fbm_plain(phase, d.noise_persistence, d.noise_number_of_octaves) * ar;
    let a = smooth(st.f(PP + 0xc), n1, d.smoothing);
    st.set_f(PP + 0xc, a);
    let v1 = vm_rev(v, &axis_angle(m[0], d.pitch_scale * a));
    let n2 = crate::noise::fbm_plain(phase + 20.0, d.noise_persistence, d.noise_number_of_octaves) * ar;
    let b = smooth(st.f(PP + 0x10), n2, d.smoothing);
    st.set_f(PP + 0x10, b);
    let v2 = vm_rev(v1, &axis_angle(m[1], d.yaw_scale * b));
    *pos = [v2[0] + f[0], v2[1] + f[1], v2[2] + f[2]];
    let left = st.f(PP) - d.decay_rate * dt;
    st.set_f(PP, if 0.0 > left { 0.0 } else { left });
}

/// 0xaae270: smooths the roll noise of the powerplay shake (`+0x14`); the rotation it builds is dropped by the executable.
pub(crate) fn powerplay_roll(st: &mut State, p: &ChaseParams) {
    let d = &p.shake_powerplay_audio;
    let amount = st.f(PP);
    if !(amount > 0.0) {
        return;
    }
    let ar = amount * crate::chase::DEG2RAD;
    let n = crate::noise::fbm_plain(st.f(PP + 4) + 40.0, d.noise_persistence, d.noise_number_of_octaves) * ar;
    let c = smooth(st.f(PP + 0x14), n, d.smoothing);
    st.set_f(PP + 0x14, c);
}

/// State of CarVsVarLean (`this+0x368`): `+0` lean clock, `+4` time since the last car contact, `+8` lean (signed), `+0xc` side of the
/// last contact, `+0x10` its position.
const LEAN: usize = 0x368;

/// 0xaaaa60 (Collision/CarVsVarLean, disabled in the shipped data): a car contact (`near_kind == 0`, `near_dist > 1`) on the other side
/// than the current lean starts a lean toward it that grows from MinLeanTime to MaxLeanTime and decays at LeanDecay; the camera moves by
/// LeanOffset * lean in the car frame.
pub(crate) fn car_lean(st: &mut State, dt: f32, subj: &Subject, p: &ChaseParams, pos: &mut V3) {
    let d = &p.collision_car_vs_var_lean;
    if !d.enabled {
        return;
    }
    st.set_f(LEAN + 4, st.f(LEAN + 4) + dt);
    if subj.near_kind == 0 && subj.near_dist > 1.0 {
        for i in 0..3 {
            st.set_f(LEAN + 0x10 + 4 * i, subj.near_rel[i]);
        }
        let x = subj.near_rel[0];
        let lean = st.f(LEAN + 8);
        if (x > 0.0 && lean > 0.0) || (0.0 > x && 0.0 > lean) || lean == 0.0 {
            st.set_f(LEAN + 4, 0.0);
            st.set_f(LEAN + 0xc, if x > 0.0 { 1.0 } else { -1.0 });
        }
    }
    if st.f(LEAN + 4) > d.max_time_between_collisions {
        st.set_f(LEAN, 0.0);
    } else {
        st.set_f(LEAN, st.f(LEAN) + dt);
    }
    let t = st.f(LEAN);
    if t > d.max_lean_time {
        st.set_f(LEAN + 8, st.f(LEAN + 0xc));
    } else if t > d.min_lean_time {
        st.set_f(LEAN + 8, ((t - d.min_lean_time) * st.f(LEAN + 0xc)) / (d.max_lean_time - d.min_lean_time));
    } else {
        let step = d.lean_decay * dt;
        let lean = st.f(LEAN + 8);
        let down = lean - step;
        if down > 0.0 {
            st.set_f(LEAN + 8, down);
        } else {
            let up = step + lean;
            st.set_f(LEAN + 8, if 0.0 > up { up } else { 0.0 });
        }
    }
    let lean = st.f(LEAN + 8);
    let (vx, vy, vz) = (d.lean_offset_x * lean, d.lean_offset_y * lean, d.lean_offset_z * lean);
    let m = &subj.rot;
    let add = [
        (m[1][0] * vy + m[2][0] * vz) + m[0][0] * vx,
        (m[1][1] * vy + m[0][1] * vx) + m[2][1] * vz,
        (m[1][2] * vy + m[0][2] * vx) + m[2][2] * vz,
    ];
    for k in 0..3 {
        pos[k] += add[k];
    }
}
