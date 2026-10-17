//! Camera state shared by every behavior; field offsets are those of the executable's camera object.

use crate::math::{Quat, V3};

#[derive(Debug, Clone, PartialEq)]
pub struct Camera {
    /// +0x04
    pub pos: V3,
    /// +0x14 / +0x24 / +0x34: right, up, forward.
    pub basis: [V3; 3],
    /// +0x44, vertical field of view in radians (decision C4).
    pub fov: f32,
    /// +0x48, 4:3 value: stored and blended, never read by a consumer.
    pub fov_4_3: f32,
    /// +0x4c / +0x50: blended like the FoV, meaning unknown.
    pub aux: [f32; 2],
    /// +0x58 / +0x5c: written by the time-warp behavior, consumed by the caller as a camera-time delta factor.
    pub time_scale_set: bool,
    pub time_scale: f32,
    /// +0x60 / +0x64 / +0x68
    pub clip_set: bool,
    pub near: f32,
    pub far: f32,
    /// +0x6c / +0x70: spline progress and traversal time written by the rail behavior.
    pub spline_progress: f32,
    pub spline_time: f32,
}

impl Default for Camera {
    fn default() -> Camera {
        Camera {
            pos: [0.0; 3],
            basis: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
            fov: 0.0,
            fov_4_3: 0.0,
            aux: [0.0; 2],
            time_scale_set: false,
            time_scale: 0.0,
            clip_set: false,
            near: 0.0,
            far: 0.0,
            spline_progress: 0.0,
            spline_time: 0.0,
        }
    }
}

impl Camera {
    pub fn forward(&self) -> V3 {
        self.basis[2]
    }
    pub fn orientation(&self) -> Quat {
        Quat::from_basis(&self.basis)
    }
    pub fn set_orientation(&mut self, q: Quat) {
        self.basis = q.normalized().to_basis();
    }
    /// Rotates the three rows by `angle` radians about `axis` (the exe builds the matrix with 0x5768a0 and applies it with 0x5025c0).
    pub fn rotate_about(&mut self, axis: V3, angle: f32) {
        for r in self.basis.iter_mut() {
            *r = crate::math::rotate(*r, axis, angle);
        }
    }
}
