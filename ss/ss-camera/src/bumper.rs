//! The in-race bumper camera `cBumperCamera` (vtable 0xc5b1dc: reset = slot 3 `0xa8d4c0`, update = slot 5 `0xa8d9a0`), parametrised by
//! `cBumperCameraData` ([`crate::bumper_params`]). Specification: `docs/27b-bonnet-bumper-cameras.md`.
//!
//! The camera sits on the car: position and orientation of the subject, turned by `Additional Pitch`, pushed `Distance` along the
//! camera forward and `Height` along its up, then the field of view, the speed shake and the bump springs. The state is kept in a byte
//! image of the object (`state_words`) so that a test can compare it with the original.
//!
//! Not ported (idle without the event, `docs/27b` section 5): the collision / powerplay shakes (0xaacde0, 0xaae270), the bump springs
//! (0xaac610, state 0x144..0x15c stay at zero) and the camera-collision sweep against the world (0xa8d540, a Havok query).

use crate::bumper_params::BumperParams;
use crate::cam_common::{apply, axis_angle, ease_fov, mm, speed_shake, SpeedShakeIn, State};
use crate::chase::{Subject, DEG2RAD, MPH};
use crate::Camera;

const STATE_SIZE: usize = 0x2b0;
/// 0xd5aa10, tweak variable `BumperCameras/InputThresholdForLookAround` (0.65): the stick magnitude above which the camera looks around.
const STICK_THRESHOLD: f32 = 0.65;
/// 0xd5aa18 / 0xd5aa20, tweak variables `BumperCameras/HorizontalSplitScreen/FOV Scale` (0.8) and `.../Distance Scale` (1.0).
const SPLIT_SCREEN_FOV: f32 = 0.8;
const SPLIT_SCREEN_DISTANCE: f32 = 1.0;
/// 0xd5aa28, tweak variable `BumperCameras/AOE Shake Scale` (0.5): weight of the spring offsets.
const SPRING_WEIGHT: f32 = 0.5;
/// 0xba0d20: the time step of the single update the reset runs.
const RESET_DT: f32 = 0.016666668;

pub mod at {
    pub const SPLIT_SCREEN: usize = 0x179;
    pub const STICK_X: usize = 0x17c;
    pub const STICK_Y: usize = 0x180;
    pub const LOOK_BACK: usize = 0x18c;
    pub const SPRING_POS: usize = 0x144;
    pub const SPRING_ROT: usize = 0x154;
    pub const SHAKE_PHASE: usize = 0x254;
}

pub struct BumperCamera {
    pub params: BumperParams,
    pub st: State,
}

fn neg(x: f32) -> f32 {
    -0.0 - x
}

impl BumperCamera {
    pub fn new(params: BumperParams) -> BumperCamera {
        let mut c = BumperCamera { params, st: State::new(STATE_SIZE) };
        c.init_state();
        c
    }

    /// The words the constructor (0xa8cdd0) and the reset (0xa8d0b0) store: the shake clocks, the idle channels and the springs at rest.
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
        st.set_b(0x178, false);
    }

    /// Words 0x134..0x2a0 of the object that differ from zero.
    pub fn state_words(&self) -> Vec<(usize, u32)> {
        self.st.words(0x134, 0x2a0)
    }

    /// The horizontal split-screen flag (state 0x179): the distance and the field of view are scaled by the tweak variables.
    pub fn set_split_screen(&mut self, on: bool) {
        self.st.set_b(at::SPLIT_SCREEN, on);
    }

    /// The rear-view flag (state 0x18c): right and forward are turned around.
    pub fn set_look_back(&mut self, on: bool) {
        self.st.set_b(at::LOOK_BACK, on);
    }

    /// The free-look stick (state 0x17c / 0x180).
    pub fn set_stick(&mut self, x: f32, y: f32) {
        self.st.set_f(at::STICK_X, x);
        self.st.set_f(at::STICK_Y, y);
    }

    /// 0xa8d9a0 up to the height offset, and 0xa8d0b0 after its state stores: the camera on the car.
    fn mount(&self, subj: &Subject, cam: &mut Camera) {
        let d = &self.params.basic_position;
        cam.pos = subj.pos;
        cam.basis = subj.rot;
        let pitch = axis_angle([1.0, 0.0, 0.0], (neg(d.additional_pitch)) * DEG2RAD);
        cam.basis = mm(&pitch, &cam.basis);
        let scale = if self.st.b(at::SPLIT_SCREEN) { SPLIT_SCREEN_DISTANCE } else { 1.0 };
        let k = d.distance * scale;
        for i in 0..3 {
            cam.pos[i] += cam.basis[2][i] * k;
        }
        for i in 0..3 {
            cam.pos[i] += cam.basis[1][i] * d.height;
        }
    }

    /// 0xa8d4c0: the base reset (0xa8d0b0) puts the state at rest and mounts the camera on the car, the springs are cleared, then one
    /// base update (0xa52430) of `RESET_DT` runs the camera update and stamps the time step into the camera.
    pub fn reset(&mut self, subj: &Subject, cam: &mut Camera) {
        self.init_state();
        self.mount(subj, cam);
        for o in [0x144, 0x148, 0x14c, 0x154, 0x158, 0x15c] {
            self.st.set_f(o, 0.0);
        }
        self.update(RESET_DT, subj, cam);
        cam.time_scale_set = false;
        cam.time_scale = RESET_DT;
    }

    /// 0xa8d9a0.
    pub fn update(&mut self, dt: f32, subj: &Subject, cam: &mut Camera) {
        self.mount(subj, cam);
        let (sx, sy) = (self.st.f(at::STICK_X), self.st.f(at::STICK_Y));
        let len = (sx * sx + sy * sy).sqrt();
        if self.st.b(at::LOOK_BACK) {
            cam.basis[0] = cam.basis[0].map(neg);
            cam.basis[2] = cam.basis[2].map(neg);
        }
        if len > STICK_THRESHOLD {
            let b = cam.basis;
            let (ax, ay) = (sx.abs(), sy.abs());
            if ax > ay && 0.0 > sx {
                cam.basis[0] = b[0].map(neg);
                cam.basis[2] = b[2].map(neg);
            } else if ay > ax && 0.0 > sy {
                cam.basis[2] = b[0];
                cam.basis[0] = b[2].map(neg);
            } else if ay > ax {
                cam.basis[2] = b[0].map(neg);
                cam.basis[0] = b[2];
            }
        }
        self.finish(dt, subj, cam)
    }

    fn finish(&mut self, dt: f32, subj: &Subject, cam: &mut Camera) {
        let p = &self.params;
        let v = subj.vel;
        let speed = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt() * MPH;
        // 0xaabdd0
        ease_fov(cam, dt, p.vertical_fov.speed_to_fov_curve.eval(speed), p.vertical_fov.vertical_fov_change_fraction_rate, false);
        if self.st.b(at::SPLIT_SCREEN) {
            cam.fov *= SPLIT_SCREEN_FOV;
            cam.fov_4_3 *= SPLIT_SCREEN_FOV;
        }
        // 0xaaceb0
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
        speed_shake(&mut self.st, at::SHAKE_PHASE, dt, subj, &s, 1.0, cam);
        // the bump springs: position offset along the camera axes, then three small rotations
        let st = &self.st;
        let sp = [st.f(at::SPRING_POS), st.f(at::SPRING_POS + 4), st.f(at::SPRING_POS + 8)];
        for i in 0..3 {
            let off = (cam.basis[0][i] * sp[0] + cam.basis[1][i] * sp[1]) + cam.basis[2][i] * sp[2];
            cam.pos[i] = off * SPRING_WEIGHT + cam.pos[i];
        }
        for (row, off) in [(2, 0x15c), (1, 0x158), (0, 0x154)] {
            let m = axis_angle(cam.basis[row], st.f(off) * SPRING_WEIGHT);
            cam.basis = apply(&cam.basis, &m);
        }
    }
}
