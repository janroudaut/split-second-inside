//! Event-driven parts of the chase camera `cChaseCamera` (vtable 0xc5ae50): contact shakes, nemesis proximity, powerplay audio shake,
//! free-look stick, interest point, camera collision. Specification: `docs/27c-chase-camera-events.md`; the base camera is `chase.rs`.
//!
//! The executable's camera object is fed from outside through plain stores into its fields (`Inputs` lists them with their offsets)
//! and through the subject's strongest-contact fields (`Subject::near_*`).

use crate::chase::{axis_angle, mm, State, Subject};
use crate::chase_params::{BumpSpring, ChaseParams, CollisionShake};
use crate::chase_world::Chassis;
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
    /// The car's body box (race table), read by the camera collision.
    pub chassis: Chassis,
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
            chassis: Chassis::default(),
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

/// 0xaaea90 (InterestPoint): turns the camera toward the interest point `target` by a yaw about the subject's up axis and a pitch about
/// the subject's right axis; each angle is the angle to the point scaled by the weight (`(cos - 1) * w + 1`) and limited to
/// MaxRotationYawChange / MaxRotationPitchChange. The orbit limits of the group are only used by a debug draw (0x7d8120, a bare `ret`).
pub(crate) fn interest_point(subj: &Subject, w: f32, target: V3, cam_pos: V3, m: &mut [V3; 3], p: &ChaseParams) {
    use crate::chase::{clamp_unit, X87, DEG2RAD};
    let ip = &p.interest_point;
    let (dx, dy, dz) = (target[0] - cam_pos[0], target[1] - cam_pos[1], target[2] - cam_pos[2]);
    let lx = (dx * m[0][0] + dz * m[0][2]) + dy * m[0][1];
    let lz = (m[2][0] * dx + m[2][2] * dz) + m[2][1] * dy;
    let ly = (m[1][0] * dx + m[1][2] * dz) + m[1][1] * dy;
    let len = ((lx * lx + lz * lz) + ly * ly).sqrt();
    let inv = if len != 0.0 { 1.0 / len } else { 0.0 };
    let (nx, nz, ny) = (inv * lx, lz * inv, ly * inv);
    let nz2 = nz * nz;
    let h = (nx * nx + nz2).sqrt();
    let hs = if h != 0.0 { 1.0 / h } else { 1.0 };
    let q = (nz2 + ny * ny).sqrt();
    let qs = if q != 0.0 { 1.0 / q } else { 1.0 };
    let angle = |c: f32, limit_deg: f32, sign: f32| {
        let mut v = (c - 1.0) * w + 1.0;
        let lim = (limit_deg * DEG2RAD).cos_x();
        if lim > v {
            v = lim;
        }
        sign * clamp_unit(v).acos_x()
    };
    let yaw = angle(nz * hs, ip.max_rotation_yaw_change, if 0.0 < hs * nx { 1.0 } else { -1.0 });
    let pitch = angle(nz * qs, ip.max_rotation_pitch_change, if ny * qs < 0.0 { 1.0 } else { -1.0 });
    let rp = axis_angle(subj.rot[0], pitch);
    let ry = axis_angle(subj.rot[1], yaw);
    for row in m.iter_mut() {
        *row = vm_rev(vm_rev(*row, &rp), &ry);
    }
}

/// End of 0xa89240: the adjustment offset (`Inputs::adjust_pos`) moves the camera along its own axes.
pub(crate) fn adjust_position(inp: &Inputs, m: &[V3; 3], pos: &mut V3) {
    for k in 0..3 {
        pos[k] += (m[0][k] * inp.adjust_pos[0] + m[1][k] * inp.adjust_pos[1]) + m[2][k] * inp.adjust_pos[2];
    }
}

type Q = [f32; 4];

/// 0x579a40: orientation quaternion (x, y, z, w) of a matrix with rows right, up, forward.
fn quat_from_matrix(m: &[V3; 3]) -> Q {
    let tr = (m[0][0] + m[1][1]) + m[2][2];
    if tr > 0.0 {
        let root = (tr + 1.0).sqrt();
        let k = 0.5 / root;
        return [(m[1][2] - m[2][1]) * k, (m[2][0] - m[0][2]) * k, (m[0][1] - m[1][0]) * k, root * 0.5];
    }
    let mut i = 0;
    if m[1][1] > m[0][0] {
        i = 1;
    }
    if m[2][2] > m[i][i] {
        i = 2;
    }
    let next = [1, 2, 0];
    let (j, k) = (next[i], next[next[i]]);
    let s = ((m[i][i] - (m[k][k] + m[j][j])) + 1.0).sqrt();
    let inv = if s != 0.0 { 0.5 / s } else { s };
    let mut q = [0.0; 4];
    q[i] = s * 0.5;
    q[3] = (m[j][k] - m[k][j]) * inv;
    q[j] = (m[j][i] + m[i][j]) * inv;
    q[k] = (m[k][i] + m[i][k]) * inv;
    q
}

/// 0x579f70: spherical interpolation from `a` to `q` (the shorter way), a plain lerp when the angle is under 1e-5.
fn quat_slerp(a: Q, mut q: Q, t: f32) -> Q {
    use crate::chase::{clamp_unit, X87};
    let mut dot = ((a[1] * q[1] + a[2] * q[2]) + a[0] * q[0]) + a[3] * q[3];
    if 0.0 > dot {
        dot = -0.0 - dot;
        q = q.map(|v| -0.0 - v);
    }
    let theta = clamp_unit(dot).acos_x();
    let sin_t = theta.sin_x();
    if 1.0e-5 <= sin_t {
        let inv = 1.0 / sin_t;
        let (k_q, k_a) = (inv * (theta * t).sin_x(), (((1.0 - t) * theta).sin_x()) * inv);
        std::array::from_fn(|i| a[i] * k_a + q[i] * k_q)
    } else {
        std::array::from_fn(|i| a[i] + (q[i] - a[i]) * t)
    }
}

/// 0xa869d0: the vector `v` rotated by the quaternion `q` (`q v q*`).
fn quat_rotate(q: Q, v: V3) -> V3 {
    let (qx, qy, qz, qw) = (q[0], q[1], q[2], q[3]);
    let t1 = qw * 0.0 - (((qx * v[0]) + (qz * v[2])) + (v[1] * qy));
    let t4 = ((v[0] * qw) + qx * 0.0) + (v[2] * qy - v[1] * qz);
    let t7 = ((v[1] * qw) + qy * 0.0) + (v[0] * qz - qx * v[2]);
    let t9 = ((v[2] * qw) + qz * 0.0) + (qx * v[1] - v[0] * qy);
    let (t0, t6, t8) = (-0.0 - qx, -0.0 - qz, -0.0 - qy);
    let t10 = t6 * t7 - t8 * t9;
    let t12 = t0 * t9 - t4 * t6;
    let t14 = t4 * t8 - t0 * t7;
    [((t0 * t1) + t4 * qw) + t10, ((t8 * t1) + t7 * qw) + t12, ((t6 * t1) + t9 * qw) + t14]
}

/// State of the free look (`this+0x27c`): `+0` active, `+4` blend time, `+8`/`+0xc` last stick, `+0x10` world-up quaternion, `+0x20` looking
/// straight back.
const FL: usize = 0x27c;

/// 0xaae330. The stick (`this+0x264`, `+0x268`) pointing away from the left/right dead zone for more than 0.67 starts the free look:
/// the camera yaw (`0x1b0`) turns toward the course angle plus the stick direction; otherwise it follows `yaw` plus the adjustment
/// (`0x22c`). Also updates the world-up quaternion. Returns the blend weight toward the free-look camera (1 while looking back).
pub(crate) fn free_look(st: &mut State, dt: f32, p: &ChaseParams, subj: &Subject, course: f32, yaw: f32) -> f32 {
    use crate::chase::{clamp_unit, min1, sign, wrap_2pi, wrap_pm_pi, EPS, PI, TWO_PI, X87};
    let d = &p.free_look;
    let (mut x, mut y) = (st.f(0x264), st.f(0x268));
    if d.use_last_input && 0.67 > x.abs() && 0.67 > y.abs() {
        x = st.f(FL + 8);
        y = st.f(FL + 0xc);
        st.set_f(0x264, x);
        st.set_f(0x268, y);
    }
    st.set_f(FL + 8, x);
    st.set_f(FL + 0xc, y);
    let len = (y * y + x * x).sqrt();
    let disabled = x > 0.0 && y.abs() < d.disable_at_less_than_left_right_input;
    let mut was_back = false;
    let mut target;
    if len > 0.67 && !disabled {
        st.set_b(FL, true);
        let xn = x / len;
        let xn = if -1.0 > xn { -1.0 } else if xn > 1.0 { 1.0 } else { xn };
        st.set_f(0x264, xn);
        let theta = clamp_unit(xn).acos_x();
        let theta = if 0.0 > st.f(0x268) { TWO_PI - theta } else { theta };
        target = (course + theta) + st.f(0x2a0);
        if target > TWO_PI {
            target -= TWO_PI;
        }
        st.set_b(FL + 0x20, theta > 2.7488937 && 3.5342917 > theta);
    } else {
        was_back = st.b(FL + 0x20);
        st.set_b(FL, false);
        target = yaw;
        st.set_b(FL + 0x20, false);
    }
    let active = st.b(FL);
    let it = d.interpolation_time;
    let mut t = st.f(FL + 4);
    if active {
        if it > t {
            t += dt;
            st.set_f(FL + 4, t);
            if t > it {
                st.set_f(FL + 4, it);
            }
        }
    } else if t > 0.0 {
        t -= dt;
        st.set_f(FL + 4, t);
        if 0.0 > t {
            st.set_f(FL + 4, 0.0);
        }
    }
    let t = st.f(FL + 4);
    let mut blend = 0.0;
    if t > 0.0 || (active && it == 0.0) {
        let w = if it > 0.0 { t / it } else { 1.0 };
        blend = 1.0 - (((w * PI) as f64).cos() as f32 + 1.0) * 0.5;
    }
    target += st.f(0x22c);
    let mut diff = target - st.f(0x1b0);
    diff = wrap_pm_pi(diff);
    let mut cur = st.f(0x1b0);
    if st.b(FL + 0x20) || was_back {
        cur = target;
    } else {
        let step = min1(d.yaw_change_fraction_rate * dt) * diff;
        let max_step = d.yaw_change_rate_maximum * dt * crate::chase::DEG2RAD;
        let step = if d.use_maximum_rate && step.abs() > max_step { sign(step) * max_step } else { step };
        cur += step;
    }
    st.set_f(0x1b0, wrap_2pi(cur));

    let in_air = subj.air_time > d.world_up_minimum_in_air_time;
    let n = if in_air { [0.0, 1.0, 0.0] } else { subj.frame[1] };
    let up_scale = if in_air { d.up_interpolation_rate_in_air_scale } else { 1.0 };
    let dd = ((n[1] + n[0]) * 0.0) + n[2];
    let w = [-(n[0] * dd), -(n[1] * dd), 1.0 - n[2] * dd];
    let l = (w[2] * w[2] + w[1] * w[1] + w[0] * w[0]).sqrt();
    let mut q: Q = [0.0, 0.0, 0.0, 1.0];
    if l > EPS {
        let il = 1.0 / l;
        let w = [w[0] * il, w[1] * il, w[2] * il];
        let r = [n[1] * w[2] - n[2] * w[1], n[2] * w[0] - n[0] * w[2], n[0] * w[1] - n[1] * w[0]];
        q = quat_from_matrix(&[r, n, w]);
        if active {
            let prev = [st.f(0x28c), st.f(0x290), st.f(0x294), st.f(0x298)];
            q = quat_slerp(prev, q, min1(d.up_interpolation_rate * dt) * up_scale);
        }
    }
    for (i, v) in q.iter().enumerate() {
        st.set_f(0x28c + 4 * i, *v);
    }
    if st.b(FL + 0x20) {
        1.0
    } else {
        blend
    }
}

/// 0xa89949: while the free look blends in (`blend > 0`) the camera position moves toward `subject + (0, PositionHeight,
/// PositionDistance)` turned by the camera heading (`-yaw`) and the world-up quaternion.
pub(crate) fn free_look_position(st: &State, p: &ChaseParams, subj: &Subject, yaw1: f32, blend: f32, pos: &mut V3) {
    use crate::chase::X87;
    let d = &p.free_look;
    let (sa, ca) = ((-yaw1).sin_x(), (-yaw1).cos_x());
    let (h, dist) = (d.position_height, d.position_distance);
    let m = [[ca, 0.0, -sa], [0.0, 1.0, 0.0], [sa, 0.0, ca]];
    let v = [
        (dist * m[2][0] + h * m[1][0]) + m[0][0] * 0.0,
        (h * m[1][1] + dist * m[2][1]) + m[0][1] * 0.0,
        (h * m[1][2] + dist * m[2][2]) + m[0][2] * 0.0,
    ];
    let q = [st.f(0x28c), st.f(0x290), st.f(0x294), st.f(0x298)];
    let v = quat_rotate(q, v);
    for k in 0..3 {
        pos[k] = ((v[k] + subj.pos[k]) - pos[k]) * blend + pos[k];
    }
}
