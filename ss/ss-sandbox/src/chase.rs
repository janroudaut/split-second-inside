//! Follow camera: the `SpringToLocation` behavior of `ss-camera` pulled toward a point behind and above the car.
//! The behavior and its data medians (stiffness 100, damping 30, mass 5, `docs/review/cameras.md`) are from the game; the original's
//! chase camera (`cChaseCameraData`) has no data in the files, so the offsets below are **[inf]** (docs/39 section 6).
use ss_camera::behaviors::{Behavior, SpringToLocation};
use ss_camera::params_gen::SpringToLocationBehaviorData;
use ss_camera::Camera;

pub const BEHIND: f32 = 6.0;
pub const ABOVE: f32 = 2.2;
pub const LOOK_AHEAD: f32 = 6.0;
pub const LOOK_UP: f32 = 1.0;
/// Vertical field of view of the 16:9 reference (decision C4), radians. **[inf]**
pub const FOV: f32 = 55.0 * std::f32::consts::PI / 180.0;
pub const NEAR: f32 = 0.2;
pub const FAR: f32 = 1000.0;

pub struct Chase {
    spring: SpringToLocation,
    pub camera: Camera,
    pub previous: Camera,
}

impl Chase {
    pub fn new() -> Chase {
        let data = SpringToLocationBehaviorData { damping: 30.0, mass: 5.0, stiffness: 100.0, snap_to_subject_upon_activation: true, ..Default::default() };
        let camera = Camera { fov: FOV, near: NEAR, far: FAR, clip_set: true, ..Camera::default() };
        Chase { spring: SpringToLocation::new(data), previous: camera.clone(), camera }
    }

    /// One simulation tick; `forward` is the car's forward axis, of which the horizontal part is used.
    pub fn tick(&mut self, dt: f32, origin: [f32; 3], forward: [f32; 3]) {
        let n = (forward[0] * forward[0] + forward[2] * forward[2]).sqrt().max(1e-6);
        let (fx, fz) = (forward[0] / n, forward[2] / n);
        let at = |d: f32, h: f32| [origin[0] + fx * d, origin[1] + h, origin[2] + fz * d];
        self.spring.pos_target = at(-BEHIND, ABOVE);
        self.spring.look_target = at(LOOK_AHEAD, LOOK_UP);
        self.previous = self.camera.clone();
        self.spring.update(dt, &mut self.camera);
    }

    /// Render-side state between the last two ticks (decision C9).
    pub fn at(&self, alpha: f32) -> Camera {
        self.previous.lerp(&self.camera, alpha)
    }
}

impl Default for Chase {
    fn default() -> Self {
        Self::new()
    }
}

/// View matrix of a camera whose basis rows are right, up, forward: Direct3D, row-major, row vectors. The right row is negated:
/// the level data is mirrored in x against the picture of the original (docs/39 section 6a); front faces stay clockwise.
pub fn view(c: &Camera) -> [f32; 16] {
    let [r, u, f] = c.basis;
    let r = [-r[0], -r[1], -r[2]];
    let d = |a: [f32; 3]| -(a[0] * c.pos[0] + a[1] * c.pos[1] + a[2] * c.pos[2]);
    [r[0], u[0], f[0], 0.0, r[1], u[1], f[1], 0.0, r[2], u[2], f[2], 0.0, d(r), d(u), d(f), 1.0]
}

/// Scene camera of `c` for a render target of `width` x `height` (field of view rule of decision C4).
pub fn scene_camera(c: &Camera, width: u32, height: u32) -> ss_scene::Camera {
    let (w, h) = ss_engine::extents(c.fov, ss_engine::aspect(width, height), ss_engine::FovMode::Reference);
    let p = ss_engine::projection(w, h, c.near.max(NEAR), if c.far > 0.0 { c.far } else { FAR });
    ss_scene::Camera { view: view(c), proj: [p[0], p[1], p[2], p[3]].concat().try_into().unwrap(), eye: c.pos }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_point_on_the_data_side_of_plus_x_lands_on_the_left_of_the_picture() {
        let cam = Camera { basis: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]], ..Camera::default() };
        let v = view(&cam);
        let x = 1.0 * v[0] + 5.0 * v[8] + v[12];
        println!("FIG view.plus_x_in_view_x={x}");
        assert_eq!(x, -1.0);
    }
}
