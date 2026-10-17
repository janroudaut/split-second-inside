pub const REF_ASPECT: f32 = 16.0 / 9.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FovMode {
    /// Original: width fixed for 16:9, the data angle is the vertical angle at 16:9 (0x4513e0).
    #[default]
    Reference,
    /// Option: the data angle stays vertical at every ratio.
    HorPlus,
}

/// View extents (width, height) at distance 1 for a data angle in radians.
pub fn extents(fov: f32, aspect: f32, mode: FovMode) -> (f32, f32) {
    let t = 2.0 * (fov * 0.5).tan();
    match mode {
        FovMode::Reference => (t * REF_ASPECT, t * REF_ASPECT / aspect),
        FovMode::HorPlus => (t * aspect, t),
    }
}

/// Direct3D left-handed perspective, depth 0..1 (0x50aaf0), row-major.
pub fn projection(w: f32, h: f32, near: f32, far: f32) -> [[f32; 4]; 4] {
    let q = far / (far - near);
    [[2.0 / w, 0.0, 0.0, 0.0], [0.0, 2.0 / h, 0.0, 0.0], [0.0, 0.0, q, 1.0], [0.0, 0.0, -near * q, 0.0]]
}

/// Full angle in radians subtended by an extent at distance 1.
pub fn angle(extent: f32) -> f32 {
    2.0 * (extent * 0.5).atan()
}

pub fn aspect(width: u32, height: u32) -> f32 {
    width.max(1) as f32 / height.max(1) as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    fn deg(w: u32, h: u32, mode: FovMode) -> (f32, f32) {
        let (ew, eh) = extents(50f32.to_radians(), aspect(w, h), mode);
        (angle(eh).to_degrees(), angle(ew).to_degrees())
    }

    #[test]
    fn reference_rows_of_chapter_4_vertical_angles() {
        for (w, h, v) in [(1600, 1200, 63.7), (1920, 1080, 50.0), (2560, 1097, 39.1)] {
            let (vert, hor) = deg(w, h, FovMode::Reference);
            assert!((vert - v).abs() < 0.1, "{w}x{h}: {vert}");
            assert!((hor - 79.3).abs() < 0.1, "{w}x{h}: {hor}");
        }
    }

    #[test]
    fn hor_plus_keeps_vertical() {
        for (w, h) in [(1600, 1200), (1920, 1080), (3440, 1440), (100, 900)] {
            assert!((deg(w, h, FovMode::HorPlus).0 - 50.0).abs() < 1e-3);
        }
        let (w, _) = extents(50f32.to_radians(), REF_ASPECT, FovMode::Reference);
        let (w2, _) = extents(50f32.to_radians(), REF_ASPECT, FovMode::HorPlus);
        assert!((w - w2).abs() < 1e-5);
    }

    #[test]
    fn matrix_maps_depth_0_to_1() {
        let m = projection(2.0, 2.0, 1.0, 100.0);
        let z = |d: f32| (m[2][2] * d + m[3][2]) / (m[2][3] * d);
        assert!(z(1.0).abs() < 1e-6 && (z(100.0) - 1.0).abs() < 1e-6);
        assert_eq!((m[0][0], m[1][1]), (1.0, 1.0));
    }

    #[test]
    fn degenerate_sizes_do_not_divide_by_zero() {
        assert_eq!(aspect(0, 0), 1.0);
    }
}
