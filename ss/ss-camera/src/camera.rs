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
    /// +0x54: `Range` of the fixed cameras (focus range of the depth-of-field effect) [inf].
    pub range: f32,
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
            range: 0.0,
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

    /// Render-side interpolation between two simulation states (decision C9): position and scalars lerp, orientation slerp;
    /// flags and the time scale come from `next`.
    pub fn lerp(&self, next: &Camera, t: f32) -> Camera {
        let f = |a: f32, b: f32| a + (b - a) * t;
        Camera {
            pos: crate::math::lerp(self.pos, next.pos, t),
            basis: self.orientation().slerp(next.orientation(), t).to_basis(),
            fov: f(self.fov, next.fov),
            fov_4_3: f(self.fov_4_3, next.fov_4_3),
            aux: [f(self.aux[0], next.aux[0]), f(self.aux[1], next.aux[1])],
            range: f(self.range, next.range),
            near: f(self.near, next.near),
            far: f(self.far, next.far),
            spline_progress: f(self.spline_progress, next.spline_progress),
            spline_time: f(self.spline_time, next.spline_time),
            ..next.clone()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lerp_endpoints_and_midpoint() {
        let a = Camera { fov: 1.0, near: 1.0, ..Camera::default() };
        let mut b = Camera { pos: [2.0, 0.0, 0.0], fov: 2.0, near: 3.0, time_scale_set: true, ..Camera::default() };
        b.rotate_about([0.0, 1.0, 0.0], 1.0);
        assert_eq!(a.lerp(&b, 1.0).pos, b.pos);
        assert_eq!(a.lerp(&b, 0.0).pos, a.pos);
        let m = a.lerp(&b, 0.5);
        assert_eq!((m.pos, m.fov, m.near, m.time_scale_set), ([1.0, 0.0, 0.0], 1.5, 2.0, true));
        let mut half = Camera::default();
        half.rotate_about([0.0, 1.0, 0.0], 0.5);
        assert!(m.basis.iter().flatten().zip(half.basis.iter().flatten()).all(|(x, y)| (x - y).abs() < 1e-5));
    }
}
