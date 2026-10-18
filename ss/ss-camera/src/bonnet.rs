//! The in-race bonnet camera `cBonnetCamera` (vtable 0xc5b3dc: reset = slot 3 `0xa92490`, update = slot 5 `0xa92520`), parametrised by
//! `cBonnetCameraData` ([`crate::bonnet_params`]). Specification: `docs/27b-bonnet-bumper-cameras.md`.
//!
//! The camera follows the heading of the car on a point of the bonnet (height and distance from the car in the course frame, the
//! vertical part smoothed), looks at a focal point ahead, banks with the lateral speed and takes the pitch of the car. The state is
//! kept in a byte image of the object (`state_words`) so that a test can compare it with the original.
//!
//! Not ported (idle without the event, `docs/27b` section 5): the collision, powerplay and nemesis shakes (0xaac9c0, 0xaadef0,
//! 0xaacde0, 0xaae270, 0xaada70), the bump springs (0xaac610; state 0x144..0x15c stay at zero) and the focal-point shake of
//! 0xaadef0. Free look and the look-back setter are the state flag 0x18c only.

use crate::bonnet_params::BonnetParams;
use crate::cam_common::*;
use crate::chase::{Subject, DEG2RAD, MPH, TWO_PI};
use crate::Camera;

const STATE_SIZE: usize = 0x2a0;
/// 0xba67fc: the time step of the 30 base updates the reset runs.
const WARM_UP_DT: f32 = 0.33333334;
const WARM_UP: usize = 30;

pub mod at {
    pub const ANGLE: usize = 0x134;
    pub const LOOK_YAW: usize = 0x138;
    pub const ROLL: usize = 0x13c;
    pub const VERTICAL_FRACTION: usize = 0x140;
    pub const SPRING_POS: usize = 0x144;
    pub const SPRING_ROT: usize = 0x154;
    pub const BASE_POS: usize = 0x164;
    pub const LOOK_BACK: usize = 0x18c;
    pub const YAW: usize = 0x190;
    pub const COURSE: usize = 0x194;
    pub const SHAKE_PHASE: usize = 0x254;
    pub const NEMESIS_DISTANCE: usize = 0x25c;
    pub const PROX_HEIGHT: usize = 0x260;
    pub const PROX_DISTANCE: usize = 0x264;
    pub const PROX_FOCAL: usize = 0x268;
}

pub struct BonnetCamera {
    pub params: BonnetParams,
    pub st: State,
}

fn neg(x: f32) -> f32 {
    -0.0 - x
}

impl BonnetCamera {
    pub fn new(params: BonnetParams) -> BonnetCamera {
        let mut c = BonnetCamera { params, st: State::new(STATE_SIZE) };
        c.init_state();
        c
    }

    /// The words the constructor (0xa919a0) and the end of the base reset (0xa91c40) store.
    fn init_state(&mut self) {
        let st = &mut self.st;
        st.set_f(0x254, 0.0);
        st.set_f(0x258, 1.0);
        st.set_f(0x25c, 999.0);
        for o in [0x194, 0x198, 0x17c, 0x180, 0x184, 0x188, 0x1bc, 0x260, 0x264, 0x268, 0x26c, 0x298, 0x29c, 0x1c4, 0x1d4, 0x1c8, 0x1d8, 0x1cc, 0x1dc, 0x1d0, 0x1e0, 0x234, 0x238, 0x250] {
            st.set_f(o, 0.0);
        }
        st.set_b(0x18c, false);
        for o in [0x19c, 0x1a0, 0x1a4, 0x1ac, 0x1b0, 0x1b4] {
            st.set_f(o, 0.0);
        }
        st.set_w(0x1c0, 5);
        for o in [0x1e4, 0x1e8, 0x1ec, 0x1f0, 0x23c] {
            st.set_f(o, 1.0);
        }
    }

    /// Words 0x134..0x2a0 of the object that differ from zero.
    pub fn state_words(&self) -> Vec<(usize, u32)> {
        self.st.words(0x134, 0x2a0)
    }

    /// The look-back flag (state 0x18c): the base reset reads it to pick `Distance when looking back`, the update flips the focal point.
    pub fn set_look_back(&mut self, on: bool) {
        self.st.set_b(at::LOOK_BACK, on);
    }

    fn course(&self) -> CourseIn {
        let p = &self.params;
        CourseIn {
            look_vs_velocity: p.course_follow.look_vs_velocity_heading_interpolation,
            min_time_to_landing: p.in_air_course_follow.minimum_time_to_landing,
            interpolation_rate: p.in_air_course_follow.interpolation_rate,
            min_off_up_angle: p.in_air_course_follow.minimum_off_up_angle,
            follow_in_air: p.free_look.follow_course_in_air,
        }
    }

    /// 0xa91c40: snaps the camera behind the car: the heading of the car, the base position, the focal point and the look basis; the
    /// look-yaw, roll and springs restart from rest.
    fn base_reset(&mut self, subj: &Subject, cam: &mut Camera) {
        let p = &self.params;
        let st = &mut self.st;
        let rot2 = subj.rot[2];
        let n = (rot2[0] * rot2[0] + rot2[2] * rot2[2]).sqrt();
        let (x, z) = if n > EPS {
            let inv = 1.0 / n;
            (rot2[0] * inv, clamp_unit(rot2[2] * inv))
        } else {
            (0.0, 1.0)
        };
        let mut ang = clamp_unit(clamp_unit(z)).acos_x();
        if 0.0 > x {
            ang = TWO_PI - ang;
        }
        ang = wrap_2pi(ang);
        st.set_f(at::YAW, ang);
        st.set_f(at::ANGLE, ang);
        st.set_f(at::VERTICAL_FRACTION, vertical_fraction(subj, p.vertical_position_change_fractions.upwards_on_ground, p.vertical_position_change_fractions.upwards_in_air, p.vertical_position_change_fractions.downwards_on_ground, p.vertical_position_change_fractions.downwards_in_air));
        let b = &p.basic_position;
        let dist = if st.b(at::LOOK_BACK) { b.distance_when_looking_back } else { b.distance };
        let (s, c) = (ang.sin_x(), ang.cos_x());
        let pos = [
            subj.pos[0] + (((s * dist) + 0.0 * b.height) + c * 0.0),
            subj.pos[1] + (((0.0 * dist) + 1.0 * b.height) + 0.0),
            subj.pos[2] + (((c * dist) + 0.0 * b.height) + neg(s) * 0.0),
        ];
        st.set_f(at::BASE_POS, pos[0]);
        st.set_f(at::BASE_POS + 4, pos[1]);
        st.set_f(at::BASE_POS + 8, pos[2]);
        cam.pos = pos;
        let v = subj.vel;
        let speed = (v[2] * v[2] + (v[1] * v[1] + v[0] * v[0])).sqrt() * MPH;
        let cs = &p.focal_point_change_with_speed;
        let extra = if cs.maximum_speed > speed { cs.maximum_change / cs.maximum_speed * speed } else { cs.maximum_change };
        let fp = &p.focal_point;
        let mut view = [
            (subj.pos[0] + fp.distance * x) - pos[0],
            (subj.pos[1] + (fp.height + extra)) - pos[1],
            (subj.pos[2] + z * fp.distance) - pos[2],
        ];
        st.set_f(at::LOOK_YAW, 0.0);
        let mut vy = view[1];
        if EPS > (vy.abs() - 1.0).abs() {
            view = [0.0, 0.0, 1.0];
            vy = 0.0;
        }
        let u = normalize([neg(view[0] * vy), 1.0 - vy * vy, neg(view[2] * vy)]);
        let r = [u[1] * view[2] - u[2] * view[1], u[2] * view[0] - u[0] * view[2], u[0] * view[1] - u[1] * view[0]];
        cam.basis = [r, u, view];
        st.set_f(at::ROLL, 0.0);
        self.init_state();
    }

    /// 0xa92490: base reset, springs cleared, then 30 base updates (0xa52430) of 1/3 s that settle the smoothing; each stamps its time step
    /// into the camera.
    pub fn reset(&mut self, subj: &Subject, cam: &mut Camera) {
        self.base_reset(subj, cam);
        for o in [0x144, 0x148, 0x14c, 0x154, 0x158, 0x15c] {
            self.st.set_f(o, 0.0);
        }
        for _ in 0..WARM_UP {
            self.update(WARM_UP_DT, subj, cam);
            cam.time_scale_set = false;
            cam.time_scale = WARM_UP_DT;
        }
    }

    /// 0xa92520.
    pub fn update(&mut self, dt: f32, subj: &Subject, cam: &mut Camera) {
        let c = self.course();
        let p = &self.params;
        let st = &mut self.st;
        // course and yaw (0xaabef0, 0xaac3f0)
        let Some((dir, ang1)) = course_follow(st, at::COURSE, dt, subj, &c) else { return };
        let mut yaw = st.f(at::YAW);
        let y = &p.yaw_change_rate;
        yaw_follow(&mut yaw, dt, ang1, subj, &y.yaw_change_fraction_rate_vs_angle, &y.yaw_change_fraction_rate_vs_angle_drifting, &y.rate_maximum_vs_speed, y.use_forward_speed);
        st.set_f(at::YAW, yaw);
        let ang = wrap_2pi(st.f(at::SPRING_ROT + 4) + ang1);
        st.set_f(at::ANGLE, ang);
        // the offset of the camera from the car in the course frame (0xaae980 adds the nemesis proximity)
        let np = &p.nemesis_proximity;
        let ratio = proximity_ratio(st.f(at::NEMESIS_DISTANCE), np.min_distance, np.max_distance);
        let prox_h = (np.camera_height_offset * ratio - st.f(at::PROX_HEIGHT)) * np.camera_height_damping + st.f(at::PROX_HEIGHT);
        let prox_d = (np.camera_distance_offset * ratio - st.f(at::PROX_DISTANCE)) * np.camera_distance_damping + st.f(at::PROX_DISTANCE);
        st.set_f(at::PROX_HEIGHT, prox_h);
        st.set_f(at::PROX_DISTANCE, prox_d);
        let b = &p.basic_position;
        let h = b.height + prox_h;
        let d = b.distance + prox_d;
        let a = neg(ang);
        let (sa, ca) = (a.sin_x(), a.cos_x());
        let px = subj.pos[0] + (((ca * 0.0) + (sa * d)) + (0.0 * h));
        let py_raw = subj.pos[1] + ((0.0 + (0.0 * d)) + (1.0 * h));
        let pz = subj.pos[2] + (((neg(sa) * 0.0) + (ca * d)) + (0.0 * h));
        // vertical smoothing of the camera height (VerticalPositionChangeFractions)
        let vp = &p.vertical_position_change_fractions;
        let target = vertical_fraction(subj, vp.upwards_on_ground, vp.upwards_in_air, vp.downwards_on_ground, vp.downwards_in_air);
        let mut f = st.f(at::VERTICAL_FRACTION);
        if target > f {
            f += vp.interpolation_rate * dt;
            if f > target {
                f = target;
            }
        } else if f > target {
            f -= vp.interpolation_rate * dt;
            if target > f {
                f = target;
            }
        }
        st.set_f(at::VERTICAL_FRACTION, f);
        let k = if dt != 0.0 { min1(f * dt) } else { min1(f * 0.033333335) };
        let y_old = st.f(at::BASE_POS + 4);
        let py = y_old + (py_raw - y_old) * k;
        st.set_f(at::BASE_POS, px);
        st.set_f(at::BASE_POS + 4, py);
        st.set_f(at::BASE_POS + 8, pz);
        cam.pos = [px, py, pz];
        // focal point ahead of the car (0xaaea20 adds the nemesis proximity to its height)
        let fp = &p.focal_point;
        let fd = if st.b(at::LOOK_BACK) { neg(fp.distance) } else { fp.distance };
        let v = subj.vel;
        let speed = ((v[0] * v[0] + v[1] * v[1]) + v[2] * v[2]).sqrt() * MPH;
        let cs = &p.focal_point_change_with_speed;
        let extra = if cs.maximum_speed > speed { cs.maximum_change / cs.maximum_speed * speed } else { cs.maximum_change };
        let prox_f = (np.focal_point_height_offset * ratio - st.f(at::PROX_FOCAL)) * np.focal_point_height_damping + st.f(at::PROX_FOCAL);
        st.set_f(at::PROX_FOCAL, prox_f);
        let vx = (dir[0] * fd + subj.pos[0]) - px;
        let vy = (subj.pos[1] + ((extra + fp.height) + prox_f)) - py;
        let vz = (subj.pos[2] + dir[2] * fd) - pz;
        // look-ahead yaw into the turn (LookYaw)
        let ly = &p.look_yaw;
        let side = subj.local_vel[0] * MPH;
        let by_side = ly.look_yaw_vs_side_speed.eval(side.abs()) * DEG2RAD;
        let by_fwd = ly.look_yaw_scale_vs_forward_speed.eval(subj.local_vel[2] * MPH);
        let mut look = by_fwd * by_side;
        if side > 0.0 {
            look = neg(look);
        }
        let prev = st.f(at::LOOK_YAW);
        let ldiff = wrap_pm_pi(look - prev);
        let mut dl = max1(ly.look_yaw_change_fraction_rate * dt) * ldiff;
        let lmax = ly.look_yaw_change_rate_maximum * dt * DEG2RAD;
        if dl.abs() > lmax {
            dl = sign(dl) * lmax;
        }
        let look_yaw = wrap_2pi(prev + dl);
        st.set_f(at::LOOK_YAW, look_yaw);
        let (sl, cl) = (look_yaw.sin_x(), look_yaw.cos_x());
        let rz = (cl * vz + 0.0 * vy) + neg(sl) * vx;
        let ry = (0.0 * vz + 1.0 * vy) + 0.0 * vx;
        let rx = (sl * vz + 0.0 * vy) + vx * cl;
        let len = (rz * rz + (ry * ry + rx * rx)).sqrt();
        if len <= EPS {
            return;
        }
        let inv = 1.0 / len;
        let f3 = [rx * inv, ry * inv, rz * inv];
        // the look basis: forward f, up from the car's up, right = up x forward
        let up = subj.rot[1];
        let dot = (f3[2] * up[2] + f3[1] * up[1]) + up[0] * f3[0];
        if EPS > (dot.abs() - 1.0).abs() {
            return;
        }
        let u = normalize([up[0] - f3[0] * dot, up[1] - f3[1] * dot, up[2] - f3[2] * dot]);
        let r = [f3[2] * u[1] - f3[1] * u[2], f3[0] * u[2] - u[0] * f3[2], u[0] * f3[1] - f3[0] * u[1]];
        // roll with the lateral speed (Roll)
        let rl = &p.roll;
        let mut roll = rl.roll_scale_vs_forward_speed.eval(subj.local_vel[2] * MPH) * (rl.roll_vs_side_speed.eval(side.abs()) * DEG2RAD);
        if 0.0 > side {
            roll = neg(roll);
        }
        if rl.flip_direction {
            roll = neg(roll);
        }
        let bank = st.f(at::SPRING_ROT + 8);
        let r0 = st.f(at::ROLL);
        let mut rd = ((roll + bank) - r0) * max1(rl.change_fraction_rate * dt);
        let rmax = rl.change_rate_maximum * dt * DEG2RAD;
        if rd.abs() > rmax {
            rd = sign(rd) * rmax;
        }
        let roll_state = r0 + rd;
        st.set_f(at::ROLL, roll_state);
        let m = axis_angle(f3, roll_state + bank);
        let mut basis = apply(&[r, u, f3], &m);
        // pitch of the car (Pitch): turn about the right axis
        let copy = p.pitch.copy_pitch_from_car_factor;
        if copy != 0.0 {
            let pitch = subj.rot[2][1].atan2_x(subj.rot[1][1]);
            let m = axis_angle(basis[0], neg(pitch * copy));
            basis = apply(&basis, &m);
        }
        cam.basis = basis;
        // field of view (0xaabdd0), speed shake (0xaaceb0)
        let vf = &p.vertical_fov;
        let sp = (((v[0] * v[0]) + (v[1] * v[1])) + (v[2] * v[2])).sqrt() * MPH;
        ease_fov(cam, dt, vf.speed_to_fov_curve.eval(sp), vf.vertical_fov_change_fraction_rate, false);
        let k = &p.shake_speed_shake;
        let s = SpeedShakeIn {
            amplitude: &k.speed_to_rotational_amplitude_curve,
            high_speed_amplitude: k.high_speed_amplitude,
            low_rev_persistence: k.low_rev_persistence,
            high_rev_persistence: k.high_rev_persistence,
            number_of_octaves: k.number_of_octaves,
            frequency: k.frequency,
            origin_distance: k.shake_origin_distance,
            in_air_amplitude: k.in_air_amplitude,
            max_total_amplitude: k.max_total_amplitude,
        };
        speed_shake(st, at::SHAKE_PHASE, dt, subj, &s, 1.0, cam);
        // the bump spring offset along the camera axes
        let sp = [st.f(at::SPRING_POS), st.f(at::SPRING_POS + 4), st.f(at::SPRING_POS + 8)];
        for i in 0..3 {
            cam.pos[i] = ((sp[0] * cam.basis[0][i] + sp[1] * cam.basis[1][i]) + sp[2] * cam.basis[2][i]) + cam.pos[i];
        }
    }
}

/// 0x430d70: unit vector; the zero vector stays zero. The squares add as z + (y + x).
fn normalize(v: [f32; 3]) -> [f32; 3] {
    let n = (v[2] * v[2] + (v[1] * v[1] + v[0] * v[0])).sqrt();
    if n > 0.0 {
        let inv = 1.0 / n;
        [v[0] * inv, v[1] * inv, v[2] * inv]
    } else {
        v
    }
}

/// 0xaae980 / 0xaaea20: how close the nearest nemesis truck is, 0 at `min` to 1 at `max` (state `at::NEMESIS_DISTANCE`).
fn proximity_ratio(distance: f32, min: f32, max: f32) -> f32 {
    let t = (distance - min) / (max - min);
    if 0.0 > t {
        0.0
    } else if t > 1.0 {
        1.0
    } else {
        t
    }
}
