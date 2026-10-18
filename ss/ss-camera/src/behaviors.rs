//! Tripod behaviors whose update function was read from the executable. Each behavior is additive over the camera
//! left by the previous ones: the stack starts with a camera that rewrites position and orientation every frame
//! (fixed / spline), and the modifiers below offset it. Every `update` cites the address of its vtable slot 2.
//!
//! Not read yet (documented TODO, see `docs/27-camera-crate.md`): subject-relative cameras and behaviors (they need the
//! `cGameCameraSubjectManager`), chase/bonnet/bumper, look-at family, orbit, damping, spring-to-ideal-position,
//! the oscillator of `cShakeV2Behavior`, the spline geometry (0xa53440), blur/bloom/DOF/fade effects.

use crate::camera::Camera;
use crate::curve::Curve;
use crate::math::{self, DEG2RAD, Quat, V3};
use crate::noise;
use crate::params_gen::*;
use crate::subject::Subjects;

pub trait Behavior {
    fn update(&mut self, dt: f32, cam: &mut Camera);
    /// Behaviors that read subjects (`OffsetToSubject`, the look-at family, `Damping`) override this; the stack calls it.
    fn update_with(&mut self, dt: f32, cam: &mut Camera, _subjects: &Subjects) {
        self.update(dt, cam);
    }
}

/// Ordered behavior stack with the camera it modifies. The order of a real stack is unread `[?]`.
#[derive(Default)]
pub struct Tripod {
    pub camera: Camera,
    pub behaviors: Vec<Box<dyn Behavior>>,
    pub subjects: Subjects,
}

impl Tripod {
    pub fn update(&mut self, dt: f32) {
        for b in &mut self.behaviors {
            b.update_with(dt, &mut self.camera, &self.subjects);
        }
    }
}

/// Ratio used by the zoom-corrected noises: tan(fov / 2) / tan(0.575) (0xa61670, 0xa619d0).
fn zoom_ratio(fov: f32) -> f32 {
    ((fov as f64 * 0.5).tan() / (0.575f32 as f64).tan()) as f32
}

/// Sequential rotation about the camera's own right, up, forward axes (0xa750f0 and the Shake tail of 0xa57410).
fn rotate_local(cam: &mut Camera, angles: [f32; 3]) {
    for (i, a) in angles.into_iter().enumerate() {
        let axis = cam.basis[i];
        cam.rotate_about(axis, a);
    }
}

/// `cFixedToWorldCamera` base update (0xa62e10). **[obs]** the data position is used when neither `InitFromPreviousCam` (`+0x78`) nor
/// `UseSetPosition` (`+0x79`) is set, the quaternion (`+0x5c`, order x y z w) when neither it nor `UseSetOrientation` (`+0x7a`) is,
/// otherwise the values the game set at run time (`+0x160`, `+0x130`); the 16:9 field of view comes from the data unless
/// `InitFromPreviousCam` (then `+0x170`); the 4:3 value and `Range` (camera `+0x54`) are always copied.
pub struct FixedToWorld {
    pub data: FixedToWorldCameraData,
    pub set_pos: V3,
    pub set_basis: [V3; 3],
    pub set_fov: f32,
}

impl FixedToWorld {
    pub fn new(data: FixedToWorldCameraData) -> FixedToWorld {
        FixedToWorld { data, set_pos: [0.0; 3], set_basis: crate::spline::IDENTITY, set_fov: 0.0 }
    }
}

impl Behavior for FixedToWorld {
    fn update(&mut self, _dt: f32, cam: &mut Camera) {
        let d = &self.data;
        cam.pos = if !d.use_set_position && !d.init_from_previous_cam { [d.position_x, d.position_y, d.position_z] } else { self.set_pos };
        cam.basis = if !d.use_set_orientation && !d.init_from_previous_cam {
            Quat { x: d.orientation_qx, y: d.orientation_qy, z: d.orientation_qz, w: d.orientation_qs }.to_basis()
        } else {
            self.set_basis
        };
        cam.fov = if d.init_from_previous_cam { self.set_fov } else { d.field_of_view16_to9 * DEG2RAD };
        cam.fov_4_3 = d.field_of_view4_to3 * DEG2RAD;
        cam.range = d.range;
    }
}

/// 0xa5f470: rotation of `RollAngle` degrees about the forward axis.
pub struct Roll(pub RollBehaviorData);
impl Behavior for Roll {
    fn update(&mut self, _dt: f32, cam: &mut Camera) {
        let axis = cam.forward();
        cam.rotate_about(axis, self.0.roll_angle * DEG2RAD);
    }
}

/// 0xa5c200 (`cZoomBehavior`): a dolly, the position moves along the forward axis; the FoV is untouched.
pub struct Dolly(pub ZoomBehaviorData);
impl Behavior for Dolly {
    fn update(&mut self, _dt: f32, cam: &mut Camera) {
        cam.pos = math::add(cam.pos, math::scale(cam.forward(), self.0.zoom_amount));
    }
}

/// 0xa5c360: FoV ramp in degrees between `StartTime` and `EndTime` (clamped); the 4:3 value is 0.75 times the 16:9 one.
pub struct ZoomLinear {
    pub data: ZoomLinearBehaviorData,
    pub elapsed: f32,
}
impl Behavior for ZoomLinear {
    fn update(&mut self, dt: f32, cam: &mut Camera) {
        let d = &self.data;
        self.elapsed += dt;
        let mut u = (self.elapsed - d.start_time) / (d.end_time - d.start_time);
        if u < 0.0 {
            u = 0.0;
        } else if u > 1.0 {
            u = 1.0;
        }
        let deg = (d.fo_v_end - d.fo_v_start) * u + d.fo_v_start;
        cam.fov = deg * DEG2RAD;
        cam.fov_4_3 = deg * DEG2RAD * 0.75;
    }
}

/// 0xa607c0: `Near` is raised to at least 0.2 (comiss/jbe at 0xa607fa), `Far` is copied.
pub struct ClipPlane(pub ClipPlaneBehaviorData);
impl Behavior for ClipPlane {
    fn update(&mut self, _dt: f32, cam: &mut Camera) {
        cam.clip_set = true;
        cam.near = if 0.2 > self.0.near { 0.2 } else { self.0.near };
        cam.far = self.0.far;
    }
}

/// 0xa57410 (`cShakeBehavior`): the phase ping-pongs in [0, 100] at `60 * Frequency * 0.01` per second, three unseeded
/// noise samples (phase, +20, +40) scaled by `Amplitude` (radians) rotate the camera about right, up, forward.
/// Initial phase 0 and direction +1 are `[?]` (constructor not read).
pub struct Shake {
    pub data: ShakeBehaviorData,
    pub phase: f32,
    pub dir: f32,
}
impl Shake {
    pub fn new(data: ShakeBehaviorData) -> Shake {
        Shake { data, phase: 0.0, dir: 1.0 }
    }
}
impl Behavior for Shake {
    fn update(&mut self, dt: f32, cam: &mut Camera) {
        let d = &self.data;
        self.phase += dt * 60.0 * d.frequency * self.dir * 0.01;
        if self.phase > 100.0 {
            self.dir = -1.0;
        } else if self.phase < 0.0 {
            self.dir = 1.0;
        }
        let a = [0.0, 20.0, 40.0].map(|o| noise::fbm_plain(self.phase + o, d.persistence, d.number_of_octaves) * d.amplitude);
        rotate_local(cam, a);
    }
}

/// 0xa5b770 (`cRandomZoomBehavior`): same phase law as `Shake`, one noise sample added to both FoV values (units `[?]`).
/// Not distinguishable from `Shake` by parameters alone (check_camera_classes.py); selection by class is the caller's.
pub struct RandomZoom {
    pub data: RandomZoomBehaviorData,
    pub phase: f32,
    pub dir: f32,
}
impl RandomZoom {
    pub fn new(data: RandomZoomBehaviorData) -> RandomZoom {
        RandomZoom { data, phase: 0.0, dir: 1.0 }
    }
}
impl Behavior for RandomZoom {
    fn update(&mut self, dt: f32, cam: &mut Camera) {
        let d = &self.data;
        self.phase += dt * 60.0 * d.frequency * self.dir * 0.01;
        if self.phase > 100.0 {
            self.dir = -1.0;
        } else if self.phase < 0.0 {
            self.dir = 1.0;
        }
        let z = d.amplitude * noise::fbm_plain(self.phase, d.persistence, d.number_of_octaves);
        cam.fov += z;
        cam.fov_4_3 += z;
    }
}

/// 0xa61820: world-space position offset, time advances at `Frequency` times real time.
pub struct NoisePosition {
    pub data: NoisePositionBehaviorData,
    pub time: f32,
}
impl Behavior for NoisePosition {
    fn update(&mut self, dt: f32, cam: &mut Camera) {
        let d = &self.data;
        self.time = d.frequency * dt + self.time;
        let n = noise::fbm3(self.time, d.roughness, d.octaves, d.lacunarity, d.seed);
        cam.pos = math::add(cam.pos, [d.amplitude_x * n[0], d.amplitude_y * n[1], d.amplitude_z * n[2]]);
    }
}

/// 0xa61670: rotation noise, amplitudes in degrees, optional FoV compensation.
pub struct NoiseRotation {
    pub data: NoiseRotationBehaviorData,
    pub time: f32,
}
impl Behavior for NoiseRotation {
    fn update(&mut self, dt: f32, cam: &mut Camera) {
        let d = &self.data;
        self.time = d.frequency * dt + self.time;
        let k = if d.zoom_corrected { zoom_ratio(cam.fov) } else { 1.0 };
        noise_rotate(cam, self.time, [d.amplitude_x * k, d.amplitude_y * k, d.amplitude_z * k], d.roughness, d.octaves, d.lacunarity, d.seed);
    }
}

/// 0xa750f0.
fn noise_rotate(cam: &mut Camera, t: f32, amp_deg: [f32; 3], rough: f32, oct: i32, lac: f32, seed: i32) {
    let n = noise::fbm3(t, rough, oct, lac, seed);
    rotate_local(cam, [0, 1, 2].map(|i| amp_deg[i] * DEG2RAD * n[i]));
}

/// Scale ramp shared by the two time-based noises (0xa61bf0, 0xa619d0): 0 until `StartTime`, then linear from
/// `StartScale` to `EndScale` at `EndTime`, held afterwards.
fn time_scale(t: f32, start: f32, end: f32, s0: f32, s1: f32) -> f32 {
    let mut u = (t - start) / (end - start);
    if u < 0.0 {
        u = 0.0;
    } else if u > 1.0 {
        u = 1.0;
    }
    if start < t { (s1 - s0) * u + s0 } else { 0.0 }
}

/// 0xa61bf0.
pub struct NoisePositionTimeBased {
    pub data: NoisePositionTimeBasedBehaviorData,
    pub time: f32,
}
impl Behavior for NoisePositionTimeBased {
    fn update(&mut self, dt: f32, cam: &mut Camera) {
        let d = &self.data;
        self.time += dt;
        let s = time_scale(self.time, d.start_time, d.end_time, d.start_scale, d.end_scale);
        let fscale = if d.scale_frequency { s } else { 1.0 };
        let n = noise::fbm3(d.frequency * self.time * fscale, d.roughness, d.octaves, d.lacunarity, d.seed);
        let [r, u, f] = cam.basis;
        let w = [0, 1, 2].map(|k| r[k] * n[0] + u[k] * n[1] + f[k] * n[2]);
        cam.pos = math::add(cam.pos, [d.amplitude_x * w[0] * s, d.amplitude_y * w[1] * s, d.amplitude_z * w[2] * s]);
    }
}

/// 0xa619d0.
pub struct NoiseRotationTimeBased {
    pub data: NoiseRotationTimeBasedBehaviorData,
    pub time: f32,
}
impl Behavior for NoiseRotationTimeBased {
    fn update(&mut self, dt: f32, cam: &mut Camera) {
        let d = &self.data;
        self.time += dt;
        let mut s = time_scale(self.time, d.start_time, d.end_time, d.start_scale, d.end_scale);
        let fscale = if d.scale_frequency { s } else { 1.0 };
        if d.zoom_corrected {
            s *= zoom_ratio(cam.fov);
        }
        noise_rotate(cam, d.frequency * fscale * self.time, [d.amplitude_x * s, d.amplitude_y * s, d.amplitude_z * s], d.roughness, d.octaves, d.lacunarity, d.seed);
    }
}

/// 0xa5a080 (`cLinearMovementBehavior`, the "drift"): distance `Speed * t` capped at `MaxDistance` (0 = no cap) along
/// `Direction`, in camera axes when `Relative`.
pub struct Drift {
    pub data: LinearMovementBehaviorData,
    pub time: f32,
}
impl Behavior for Drift {
    fn update(&mut self, dt: f32, cam: &mut Camera) {
        let d = &self.data;
        self.time += dt;
        let mut dist = d.speed * self.time;
        if d.max_distance != 0.0 && d.max_distance < dist {
            dist = d.max_distance;
        }
        let o = math::scale([d.direction_x, d.direction_y, d.direction_z], dist);
        let w = if d.relative {
            let [r, u, f] = cam.basis;
            [0, 1, 2].map(|k| f[k] * o[2] + u[k] * o[1] + r[k] * o[0])
        } else {
            o
        };
        cam.pos = math::add(cam.pos, w);
    }
}

/// 0xa5aa30 (`cRotationMovementBehavior`): rotation by `Speed * t` radians about right / up / forward when the
/// matching flag is set. Which flag sits at +0x50 / +0x51 / +0x52 is `[inf]` (pitch, yaw, roll by axis).
pub struct Spin {
    pub data: RotationMovementBehaviorData,
    pub time: f32,
}
impl Behavior for Spin {
    fn update(&mut self, dt: f32, cam: &mut Camera) {
        self.time += dt;
        let a = self.data.speed * self.time;
        for (i, on) in [self.data.pitch, self.data.yaw, self.data.roll].into_iter().enumerate() {
            if on {
                let axis = cam.basis[i];
                cam.rotate_about(axis, a);
            }
        }
    }
}

/// 0xa60500 (`cDeltaTimeBehavior`, time warp): publishes `CameraTimeMultiplier * (curve(t') - curve(t))` as the camera-time
/// delta, `t` being game time over `GameTimeDuration`. After the duration the delta is the frame `dt` if
/// `ContinueAfterGameDuration`, else 0.
pub struct TimeWarp {
    pub data: DeltaTimeBehaviorData,
    pub curve: Curve,
    pub elapsed: f32,
    first: bool,
}
impl TimeWarp {
    pub fn new(data: DeltaTimeBehaviorData) -> TimeWarp {
        let curve = Curve::new(data.game_vs_camera_time.clone(), data.game_vs_camera_time_abscissa_max, data.game_vs_camera_time_ordinate_scale);
        TimeWarp { data, curve, elapsed: 0.0, first: true }
    }
}
impl Behavior for TimeWarp {
    fn update(&mut self, dt: f32, cam: &mut Camera) {
        let d = &self.data;
        let mut delta = dt;
        if self.elapsed <= d.game_time_duration {
            let x = (self.elapsed / d.game_time_duration).clamp(0.0, 1.0);
            let prev = if std::mem::take(&mut self.first) { 0.0 } else { self.curve.eval(x) };
            self.elapsed += dt;
            delta = self.curve.eval(self.elapsed / d.game_time_duration) - prev;
        } else if !d.continue_after_game_duration {
            delta = 0.0;
        }
        cam.time_scale = d.camera_time_multiplier * delta;
        cam.time_scale_set = true;
    }
}

/// Path geometry. The executable builds it from 0x48-byte nodes (0xa53440, 0xa53760: Catmull-Rom basis, 29 samples per
/// segment, arc-length reparametrisation); that construction is not read yet `[?]`, so the geometry is injected.
pub trait Spline {
    fn length(&self) -> f32;
    /// Position at `distance` along the path, clamped by the implementation.
    fn position(&self, distance: f32) -> V3;
    /// Position and, when the spline carries orientation, the rotation rows at a fraction of the length (0xa53760).
    fn at_fraction(&self, fraction: f32) -> (V3, Option<[V3; 3]>) {
        (self.position(self.length() * fraction), None)
    }
}

impl Spline for crate::spline::Spline {
    fn length(&self) -> f32 {
        self.length
    }
    fn position(&self, distance: f32) -> V3 {
        self.sample_fraction(distance / self.length).pos
    }
    fn at_fraction(&self, fraction: f32) -> (V3, Option<[V3; 3]>) {
        let s = self.sample_fraction(fraction);
        (s.pos, Some(s.rows))
    }
}

/// 0xa609b0 (`cFollowSplineBehavior`, rail): the transform (position and rotation) along a spline driven by the clock or by
/// `PosOnSpline`, mapped through the `PositionAlongSpline` curve; replayed bit for bit in `tests/seq_golden.rs`.
pub struct FollowSpline {
    pub data: FollowSplineBehaviorData,
    pub curve: Curve,
    pub spline: Box<dyn Spline>,
    pub time: f32,
}
impl FollowSpline {
    pub fn new(data: FollowSplineBehaviorData, spline: Box<dyn Spline>) -> FollowSpline {
        let curve = Curve::new(data.position_along_spline.clone(), data.position_along_spline_abscissa_max, data.position_along_spline_ordinate_scale);
        FollowSpline { data, curve, spline, time: 0.0 }
    }
}
impl Behavior for FollowSpline {
    fn update(&mut self, dt: f32, cam: &mut Camera) {
        let d = &self.data;
        let len = self.spline.length();
        if !(len > 0.0 && d.time_to_traverse > 0.0) {
            return;
        }
        cam.spline_time = d.time_to_traverse;
        let (frac, progress) = if d.use_pos_on_spline {
            (self.curve.eval(d.pos_on_spline), d.pos_on_spline)
        } else if d.animate {
            self.time += dt;
            if self.time < 0.0 {
                (0.0, -0.1)
            } else if self.time >= d.time_to_traverse {
                (1.0, 1.0)
            } else {
                let u = self.time / d.time_to_traverse;
                (self.curve.eval(u), u)
            }
        } else {
            return;
        };
        let (pos, rows) = self.spline.at_fraction(frac);
        cam.pos = pos;
        if let Some(rows) = rows {
            cam.basis = rows;
        }
        cam.spline_progress = progress;
    }
}

/// 0xa5d5f0 (`cSpringToLocationBehavior`): a damped spring pulls the camera position and a look-at point toward two
/// subject positions (semi-implicit Euler), the orientation looks from the position to the point with world up (0,1,0) `[inf]`.
pub struct SpringToLocation {
    pub data: SpringToLocationBehaviorData,
    pub pos_target: V3,
    pub look_target: V3,
    state: Option<SpringState>,
}
#[derive(Clone, Copy)]
struct SpringState {
    pos: V3,
    vel: V3,
    look: V3,
    look_vel: V3,
}
impl SpringToLocation {
    pub fn new(data: SpringToLocationBehaviorData) -> SpringToLocation {
        SpringToLocation { data, pos_target: [0.0; 3], look_target: [0.0; 3], state: None }
    }
}
fn spring(p: &mut V3, v: &mut V3, target: V3, k: f32, c: f32, m: f32, dt: f32) {
    for i in 0..3 {
        v[i] += ((-k) * (p[i] - target[i]) - v[i] * c) * (1.0 / m) * dt;
        p[i] += v[i] * dt;
    }
}
impl Behavior for SpringToLocation {
    fn update(&mut self, dt: f32, cam: &mut Camera) {
        let d = &self.data;
        let mut s = match self.state {
            Some(s) => s,
            None => {
                let (pos, look) = if d.snap_to_subject_upon_activation {
                    (self.pos_target, self.look_target)
                } else {
                    (cam.pos, math::add(cam.pos, math::scale(cam.forward(), 2.0)))
                };
                SpringState { pos, vel: [0.0; 3], look, look_vel: [0.0; 3] }
            }
        };
        spring(&mut s.pos, &mut s.vel, self.pos_target, d.stiffness, d.damping, d.mass, dt);
        spring(&mut s.look, &mut s.look_vel, self.look_target, d.stiffness, d.damping, d.mass, dt);
        cam.pos = s.pos;
        cam.basis = math::look_basis(math::sub(s.look, s.pos), [0.0, 1.0, 0.0]);
        self.state = Some(s);
    }
}

/// Envelopes of `cShakeV2Behavior` (0xa577b0). The two scale factors apply to every amplitude; the oscillator itself
/// (random re-seeded sine pulses per axis) is a TODO.
pub mod shake_v2 {
    /// `TimeBasedShake`: 0 outside `(start, end)`, then 1 (no falloff) or `(1 - u)^2` with `u` the clamped progress.
    pub fn time_envelope(t: f32, start: f32, end: f32, falloff: bool) -> f32 {
        if !(start < t && t < end) {
            return 0.0;
        }
        if !falloff {
            return 1.0;
        }
        let end = if end - start == 0.0 { end + 0.01 } else { end };
        let u = ((t - start) / (end - start)).min(1.0);
        (1.0 - u) * (1.0 - u)
    }

    /// `ProximityShake`: 0 from `start_distance` outward, `(1 - u)^2` with `u = (d - max_shake) / (start - max_shake)`
    /// (upper clamp only: below `max_shake` the factor exceeds 1, as in the executable).
    pub fn proximity_envelope(d: f32, start_distance: f32, max_shake: f32) -> f32 {
        if start_distance <= d {
            return 0.0;
        }
        let u = ((d - max_shake) / (start_distance - max_shake)).min(1.0);
        (1.0 - u) * (1.0 - u)
    }
}
