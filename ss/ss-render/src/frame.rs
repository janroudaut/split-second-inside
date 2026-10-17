//! Per-frame interface of the renderer (decision C9) and the projection feed.
//!
//! The simulation runs at a fixed 1/60 s; the caller (ss-game) keeps the last two states and passes `alpha =
//! accumulator / step` in `FrameInput`. The renderer never advances or stores simulation state: it lerps the
//! values it is handed (`Camera::lerp`) and nothing else.
use ss_engine::{FovMode, extents, projection};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FrameInput {
    /// Interpolation factor in [0, 1] between the previous and the current simulation state.
    pub alpha: f32,
    pub width: u32,
    pub height: u32,
    pub fov_mode: FovMode,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Camera {
    /// Radians; the data angle (vertical at 16:9 in `FovMode::Reference`).
    pub fov: f32,
    pub near: f32,
    pub far: f32,
}

pub fn lerp(a: f32, b: f32, alpha: f32) -> f32 {
    a + (b - a) * alpha.clamp(0.0, 1.0)
}

impl Camera {
    pub fn lerp(self, next: Camera, alpha: f32) -> Camera {
        Camera { fov: lerp(self.fov, next.fov, alpha), near: lerp(self.near, next.near, alpha), far: lerp(self.far, next.far, alpha) }
    }

    /// Direct3D left-handed matrix, row-major, row-vector convention (`v * M`). Upload the 16 floats as they are
    /// and multiply `m * v` in WGSL (its columns are these rows).
    pub fn projection(&self, f: &FrameInput) -> [[f32; 4]; 4] {
        let (w, h) = extents(self.fov, ss_engine::aspect(f.width, f.height), f.fov_mode);
        projection(w, h, self.near, self.far)
    }
}

pub fn project(m: &[[f32; 4]; 4], v: [f32; 4]) -> [f32; 4] {
    std::array::from_fn(|j| (0..4).map(|i| v[i] * m[i][j]).sum())
}

pub fn matrix_bytes(m: &[[f32; 4]; 4]) -> [u8; 64] {
    let mut b = [0u8; 64];
    for (i, x) in m.iter().flatten().enumerate() {
        b[i * 4..i * 4 + 4].copy_from_slice(&x.to_le_bytes());
    }
    b
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fi(w: u32, h: u32, fov_mode: FovMode) -> FrameInput {
        FrameInput { alpha: 0.0, width: w, height: h, fov_mode }
    }

    #[test]
    fn lerp_clamps_alpha() {
        let (a, b) = (Camera { fov: 1.0, near: 1.0, far: 100.0 }, Camera { fov: 2.0, near: 3.0, far: 200.0 });
        assert_eq!(a.lerp(b, 0.0), a);
        assert_eq!(a.lerp(b, 1.0), b);
        assert_eq!(a.lerp(b, 7.0), b);
        assert_eq!(a.lerp(b, 0.5).fov, 1.5);
    }

    #[test]
    fn projection_maps_the_fov_edge_to_ndc_one() {
        let c = Camera { fov: 50f32.to_radians(), near: 1.0, far: 10000.0 };
        for (w, h) in [(1920, 1080), (1600, 1200), (2560, 1097)] {
            let m = c.projection(&fi(w, h, FovMode::Reference));
            // vertical edge at 16:9 is tan(25 deg) at distance 1; width is fixed, height follows the ratio.
            let edge = (25f32.to_radians()).tan() * (16.0 / 9.0) / (w as f32 / h as f32);
            let p = project(&m, [0.0, edge, 1.0, 1.0]);
            assert!((p[1] / p[3] - 1.0).abs() < 1e-5, "{w}x{h}");
            let px = project(&m, [(25f32.to_radians()).tan() * 16.0 / 9.0, 0.0, 1.0, 1.0]);
            assert!((px[0] / px[3] - 1.0).abs() < 1e-5, "{w}x{h}");
        }
    }

    #[test]
    fn depth_runs_from_0_to_1_and_w_is_view_z() {
        let m = Camera { fov: 1.0, near: 1.0, far: 100.0 }.projection(&fi(1920, 1080, FovMode::Reference));
        let (n, f) = (project(&m, [0.0, 0.0, 1.0, 1.0]), project(&m, [0.0, 0.0, 100.0, 1.0]));
        assert!((n[2] / n[3]).abs() < 1e-6 && n[3] == 1.0);
        assert!((f[2] / f[3] - 1.0).abs() < 1e-5 && (f[3] - 100.0).abs() < 1e-4);
    }

    #[test]
    fn matrix_bytes_are_row_major() {
        let m = [[1.0, 2.0, 3.0, 4.0], [5.0, 6.0, 7.0, 8.0], [9.0, 10.0, 11.0, 12.0], [13.0, 14.0, 15.0, 16.0]];
        let b = matrix_bytes(&m);
        assert_eq!(f32::from_le_bytes(b[4..8].try_into().unwrap()), 2.0);
        assert_eq!(f32::from_le_bytes(b[16..20].try_into().unwrap()), 5.0);
    }
}
