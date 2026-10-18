//! Sequence cameras: the subject-relative behaviors and the spline base camera the race cinematics are made of
//! (`startline_p`, `intro_p`, `finishline_p`, `outro_p`), read from the executable and replayed against it
//! (`tools/cameras/seq_golden.py`, `ss-camera/tests/seq_golden.rs`).
//!
//! | class | update | maths |
//! |---|---|---|
//! | `OffsetToSubject` | `0xa60d20` | position = subject position + camera position expressed in the subject's rotation rows; camera rows times that rotation |
//! | `LookAt` | `0xa59280` | clock += dt; look basis towards the subject; kept orientation until `Delay`, then slerp over `Transition`; moves `Offset` along forward |
//! | `LookAtThirds` | `0xa59950` | look basis towards the subject, then turned by a sixth of the field of view to put it on a third intersection |
//! | `Damping` | `0xa5bdf0` | critically damped position (`0xa58360`, omega 1/PosTau), per-frame slerp factor `OrientationTau`, FoV blend |
//! | `FixedToSpline` | `0xa630e0` | position and rotation from the spline sample at `length * clock / TimeToTraverse` |

use crate::behaviors::Behavior;
use crate::camera::Camera;
use crate::math::{self, DEG2RAD, Quat, V3};
use crate::params_gen::*;
use crate::spline::{IDENTITY, Spline};
use crate::subject::Subjects;

fn mat_mul(a: &[V3; 3], b: &[V3; 3]) -> [V3; 3] {
    let mut o = [[0.0; 3]; 3];
    for i in 0..3 {
        for j in 0..3 {
            o[i][j] = a[i][0] * b[0][j] + a[i][1] * b[1][j] + a[i][2] * b[2][j];
        }
    }
    o
}

/// Row vector times the matrix whose rows are `m` (0x5025c0 on each camera row).
fn row_times(v: V3, m: &[V3; 3]) -> V3 {
    [
        v[0] * m[0][0] + v[1] * m[1][0] + v[2] * m[2][0],
        v[0] * m[0][1] + v[1] * m[1][1] + v[2] * m[2][1],
        v[0] * m[0][2] + v[1] * m[1][2] + v[2] * m[2][2],
    ]
}

/// 0xa60d20.
pub struct OffsetToSubject(pub OffsetToSubjectBehaviorData);
impl Behavior for OffsetToSubject {
    fn update(&mut self, _dt: f32, _cam: &mut Camera) {}
    fn update_with(&mut self, _dt: f32, cam: &mut Camera, subjects: &Subjects) {
        let Some(s) = subjects.resolve(self.0.subject_id) else { return };
        let rot = if self.0.ignore_orientation { IDENTITY } else { s.rot };
        let w = row_times(cam.pos, &rot);
        cam.pos = [s.pos[0] + w[0], s.pos[1] + w[1], s.pos[2] + w[2]];
        for r in cam.basis.iter_mut() {
            *r = row_times(*r, &rot);
        }
    }
}

const UP: V3 = [0.0, 1.0, 0.0];

/// 0xa59280. The `EnableLimits` path is not ported (every shipped race-sequence camera has it off).
pub struct LookAt {
    pub data: LookAtBehaviorData,
    pub timer: f32,
}
impl LookAt {
    pub fn new(data: LookAtBehaviorData) -> LookAt {
        LookAt { data, timer: 0.0 }
    }
}
impl Behavior for LookAt {
    fn update(&mut self, _dt: f32, _cam: &mut Camera) {}
    fn update_with(&mut self, dt: f32, cam: &mut Camera, subjects: &Subjects) {
        self.timer += dt;
        let Some(s) = subjects.resolve(self.data.subject_id) else { return };
        let q_old = Quat::from_basis(&cam.basis);
        cam.basis = math::look_basis(math::sub(s.pos, cam.pos), UP);
        let (delay, transition) = (self.data.delay, self.data.transition);
        let q = if self.timer < delay {
            q_old
        } else {
            let q_new = Quat::from_basis(&cam.basis);
            self.timer = self.timer.clamp(0.0, delay + transition);
            if transition > 0.0 { q_old.slerp(q_new, (self.timer - delay) / transition) } else { q_new }
        };
        cam.basis = q.to_basis();
        cam.pos = math::add(cam.pos, math::scale(cam.basis[2], self.data.offset));
    }
}

/// 0xa59950: ThirdIntersectNum 1..4 selects the signs of the yaw and pitch offsets through the jump table at `0xa59b00`
/// (1: yaw negated, 2: neither, 3: both negated, 4: pitch negated; any other value as 2).
pub struct LookAtThirds(pub LookAtThirdsBehaviorData);
impl Behavior for LookAtThirds {
    fn update(&mut self, _dt: f32, _cam: &mut Camera) {}
    fn update_with(&mut self, _dt: f32, cam: &mut Camera, subjects: &Subjects) {
        let Some(s) = subjects.resolve(self.0.subject_id) else { return };
        cam.basis = math::look_basis(math::sub(s.pos, cam.pos), UP);
        let vfov = cam.fov;
        let hfov = 2.0 * (((vfov as f64 * 0.5).tan() * 1.7777778f64 as f32 as f64).atan()) as f32;
        let (mut yaw, mut pitch) = (hfov * (1.0 / 6.0), vfov * (1.0 / 6.0));
        match self.0.third_intersect_num - 1 {
            0 => yaw = -yaw,
            2 => {
                yaw = -yaw;
                pitch = -pitch;
            }
            3 => pitch = -pitch,
            _ => {}
        }
        let (sa, ca) = pitch.sin_cos();
        let (sb, cb) = yaw.sin_cos();
        let rx = [[1.0, 0.0, 0.0], [0.0, ca, sa], [0.0, -sa, ca]];
        let ry = [[cb, 0.0, -sb], [0.0, 1.0, 0.0], [sb, 0.0, cb]];
        cam.basis = mat_mul(&mat_mul(&rx, &ry), &cam.basis);
    }
}

/// Critically damped spring step (0xa58360, zeta = 1): the new offset and velocity.
pub fn spring(x: V3, v: V3, dt: f32, omega: f32) -> (V3, V3) {
    let a = dt * omega;
    let e = (-(a as f64)).exp() as f32;
    let (mut nx, mut nv) = ([0.0; 3], [0.0; 3]);
    for k in 0..3 {
        let t = v[k] + x[k] * omega;
        nx[k] = (x[k] + t * dt) * e;
        nv[k] = (t * (1.0 - a) - x[k] * omega) * e;
    }
    (nx, nv)
}

/// 0xa5bdf0. The field of view blend uses `OrientationTau` as its factor, as the executable does.
pub struct Damping {
    pub data: DampingBehaviorData,
    first: bool,
    pos: V3,
    vel: V3,
    quat: Quat,
    fov: f32,
}
impl Damping {
    pub fn new(data: DampingBehaviorData) -> Damping {
        Damping { data, first: true, pos: [0.0; 3], vel: [0.0; 3], quat: Quat::IDENTITY, fov: 0.0 }
    }
}
impl Behavior for Damping {
    fn update(&mut self, _dt: f32, _cam: &mut Camera) {}
    fn update_with(&mut self, dt: f32, cam: &mut Camera, subjects: &Subjects) {
        if subjects.resolve(self.data.subject_id).is_none() {
            return;
        }
        if self.first {
            self.first = false;
            self.pos = cam.pos;
            self.vel = [0.0; 3];
            self.fov = cam.fov;
            self.quat = Quat::from_basis(&cam.basis);
        } else {
            if self.data.pos {
                let (x, v) = spring(math::sub(self.pos, cam.pos), self.vel, dt, 1.0 / self.data.pos_tau);
                self.pos = math::add(cam.pos, x);
                self.vel = v;
            } else {
                self.pos = cam.pos;
            }
            let q_in = Quat::from_basis(&cam.basis);
            self.quat = if self.data.orientation { self.quat.normalized().slerp(q_in, self.data.orientation_tau) } else { q_in };
            let k = self.data.orientation_tau;
            self.fov = if self.data.fov { (1.0 - k) * self.fov + k * cam.fov } else { cam.fov };
        }
        cam.pos = self.pos;
        cam.basis = self.quat.to_basis();
        cam.fov = self.fov;
    }
}

/// `cFixedToSplineCamera` base update (0xa630e0) for the animated, subject-free form the race sequences use
/// (`UsePosOnSpline`, `Animate`, no `UseSubject`).
pub struct FixedToSpline {
    pub data: FixedToSplineCameraData,
    pub spline: Spline,
    pub timer: f32,
}
impl FixedToSpline {
    pub fn new(data: FixedToSplineCameraData, spline: Spline) -> FixedToSpline {
        FixedToSpline { data, spline, timer: 0.0 }
    }
}
impl Behavior for FixedToSpline {
    fn update(&mut self, dt: f32, cam: &mut Camera) {
        let d = &self.data;
        cam.fov = d.field_of_view16_to9 * DEG2RAD;
        cam.fov_4_3 = d.field_of_view4_to3 * DEG2RAD;
        cam.range = d.range;
        cam.spline_time = d.time_to_traverse;
        let len = self.spline.length();
        let mut s = self.spline.sample(0.0);
        if d.use_pos_on_spline && (self.timer == 0.0 || !d.animate) {
            s = self.spline.sample(len * d.pos_on_spline);
            cam.spline_progress = d.pos_on_spline;
            self.timer = d.time_to_traverse * d.pos_on_spline;
        }
        if d.animate {
            self.timer += dt;
            if d.time_to_traverse > self.timer {
                let dist = len / d.time_to_traverse * self.timer;
                s = self.spline.sample(dist);
                cam.spline_progress = dist / len;
            } else {
                s = if d.loop_ { self.spline.sample(0.0) } else { self.spline.sample(len) };
                if d.loop_ {
                    self.timer = 0.0;
                }
                cam.spline_progress = 1.0;
            }
        }
        cam.pos = s.pos;
        cam.basis = s.rows;
    }
}

fn rot_y(a: f32) -> [V3; 3] {
    let (s, c) = a.sin_cos();
    [[c, 0.0, -s], [0.0, 1.0, 0.0], [s, 0.0, c]]
}

/// `acos` of a value clamped to [-1, 1] (0x4494c0).
fn acos_clamped(x: f32) -> f32 {
    (x.clamp(-1.0, 1.0) as f64).acos() as f32
}

/// Heading of the horizontal direction `(x, z)`: the sign of x times `acos(z)` (0xa63a40, `LockUpDirection` and the velocity form).
fn heading(x: f32, z: f32) -> f32 {
    (if x < 0.0 { -1.0 } else { 1.0 }) * acos_clamped(z)
}

/// `cFixedToSubjectCamera` base update (0xa63a40): the camera sits at `Offset * OffsetScale` expressed in a rotation derived from the
/// subject, with the data quaternion as its own orientation. The rotation is the subject's (default), the identity
/// (`IgnoreSubjectOrientation`), its heading about the vertical (`LockUpDirection`), the heading of its velocity
/// (`UseSubjectVelocityForOrientation`) or a look basis along its horizontal forward (`JustUseSubjectOrientationAroundYAxis`).
/// `FixToWorldOnInit` freezes the first frame's result in world space. Camera `+0x4c` receives the distance along the view axis
/// to the horizontal plane through the subject (a 1000 m ray, `0x448920`; unchanged times 1000 when the ray misses).
pub struct FixedToSubject {
    pub data: FixedToSubjectCameraData,
    pub set_pos: V3,
    pub set_basis: [V3; 3],
    pub set_fov: f32,
    pub set_fov_4_3: f32,
    first: bool,
}

impl FixedToSubject {
    pub fn new(data: FixedToSubjectCameraData) -> FixedToSubject {
        FixedToSubject { data, set_pos: [0.0; 3], set_basis: IDENTITY, set_fov: 0.0, set_fov_4_3: 0.0, first: true }
    }
}

impl Behavior for FixedToSubject {
    fn update(&mut self, _dt: f32, _cam: &mut Camera) {}
    fn update_with(&mut self, _dt: f32, cam: &mut Camera, subjects: &Subjects) {
        let d = &self.data;
        let Some(s) = subjects.resolve(d.subject_id) else {
            cam.pos = [d.offset_x, d.offset_y, d.offset_z];
            cam.basis = IDENTITY;
            return;
        };
        let mut m_q = Quat { x: d.orientation_qx, y: d.orientation_qy, z: d.orientation_qz, w: d.orientation_qs }.to_basis();
        let mut offset = [d.offset_x, d.offset_y, d.offset_z];
        let mut scale = d.offset_scale;
        let fwd = s.rot[2];
        let mut r = s.rot;
        if d.ignore_subject_orientation {
            r = IDENTITY;
        } else if d.lock_up_direction {
            let dir = math::normalize([fwd[0], 0.0, fwd[2]]);
            r = rot_y(heading(dir[0], dir[2]));
        } else if d.use_subject_velocity_for_orientation {
            let l = (s.vel[0] * s.vel[0] + s.vel[2] * s.vel[2]).sqrt();
            if l > 0.0 {
                let (x, z) = (s.vel[0] / l, s.vel[2] / l);
                r = rot_y(heading(x, z));
            }
        } else if d.just_use_subject_orientation_around_y_axis {
            let mut dir = math::normalize([fwd[0], 0.0, fwd[2]]);
            if math::len(dir) == 1.0e-6 {
                dir = [0.0, 0.0, 1.0];
            }
            r = math::look_basis(dir, UP);
        }
        if d.init_from_previous_cam {
            scale = 1.0;
            offset = self.set_pos;
            m_q = self.set_basis;
        }
        let world = |o: V3| {
            let w = row_times(math::scale(o, scale), &r);
            math::add(w, s.pos)
        };
        if d.fix_to_world_on_init && self.first {
            self.set_pos = world(offset);
            self.set_basis = m_q.map(|row| row_times(row, &r));
            self.first = false;
        }
        if d.fix_to_world_on_init {
            cam.pos = self.set_pos;
            cam.basis = self.set_basis;
        } else {
            cam.pos = world(offset);
            cam.basis = m_q.map(|row| row_times(row, &r));
        }
        let up = s.rot[1];
        let plane_d = -0.0 - math::dot(up, s.pos);
        let p2 = math::add(cam.pos, math::scale(cam.basis[2], 1000.0));
        let (d1, d2) = (math::dot(up, cam.pos) + plane_d, math::dot(up, p2) + plane_d);
        let hit = if d1 == 0.0 {
            Some(0.0)
        } else if d2 == 0.0 {
            Some(1.0)
        } else if (d1 < 0.0) != (d2 < 0.0) {
            Some(d1 / (d1 - d2))
        } else {
            None
        };
        if let Some(t) = hit {
            cam.aux[0] = t;
        }
        cam.aux[0] *= 1000.0;
        cam.fov = if d.init_from_previous_cam { self.set_fov } else { d.field_of_view16_to9 * DEG2RAD };
        cam.fov_4_3 = if d.init_from_previous_cam { self.set_fov_4_3 } else { d.field_of_view4_to3 * DEG2RAD };
        cam.range = d.range;
    }
}
