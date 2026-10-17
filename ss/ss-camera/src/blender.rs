//! Camera blenders (vtable slot 1 of each class: 0xa73c80, 0xb2d260, 0xb2cd00). `t` is the blend factor in [0, 1].

use crate::camera::Camera;
use crate::math::{self, Quat, V3};

fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

fn blend_orientation(a: &Camera, b: &Camera, t: f32) -> [V3; 3] {
    a.orientation().slerp(b.orientation(), t).to_basis()
}

/// 0xa73c80 `cCameraBlender`: linear position, slerp orientation, linear FoV (both), aux values.
pub fn linear(a: &Camera, b: &Camera, t: f32) -> Camera {
    Camera {
        pos: math::lerp(a.pos, b.pos, t),
        basis: blend_orientation(a, b, t),
        fov: mix(a.fov, b.fov, t),
        fov_4_3: mix(a.fov_4_3, b.fov_4_3, t),
        aux: [mix(a.aux[0], b.aux[0], t), mix(a.aux[1], b.aux[1], t)],
        ..Camera::default()
    }
}

/// 0xb2d260 `cNonLinearBlender`: `linear` with the factor eased by `(sin((t - 0.5) * pi) + 1) / 2`.
pub fn non_linear(a: &Camera, b: &Camera, t: f32) -> Camera {
    linear(a, b, ease(t))
}

pub fn ease(t: f32) -> f32 {
    (((t as f64 - 0.5) * 3.1415927f32 as f64).sin() as f32 + 1.0) * 0.5
}

/// 0xb2cd00 `cOrbitalBlender` around `pivot`: the look-at-pivot orientations are slerped, the distances to the pivot
/// are interpolated, the position is `pivot - forward * distance`; the camera orientation is the slerp of the
/// two cameras' own orientations. `aux[0]` (+0x4c) is not blended. `non_linear_time` is the tweak
/// `Tripod/Blenders/OrbitalBlend/Use Non Linear Time` (static flag 0xd645c4, default `[?]`).
/// The forward vector of the position term is `[inf]` (the decompiler lost the stack slot it reads).
pub fn orbital(a: &Camera, b: &Camera, pivot: V3, t: f32, non_linear_time: bool) -> Camera {
    let t = if non_linear_time { ease(t) } else { t };
    let (da, db) = (math::sub(pivot, a.pos), math::sub(pivot, b.pos));
    let q = |d: V3| Quat::from_basis(&math::look_basis(d, [0.0, 1.0, 0.0]));
    let fwd = q(da).slerp(q(db), t).to_basis()[2];
    let dist = mix(math::len(da), math::len(db), t);
    Camera {
        pos: math::sub(pivot, math::scale(fwd, dist)),
        basis: blend_orientation(a, b, t),
        fov: mix(a.fov, b.fov, t),
        fov_4_3: mix(a.fov_4_3, b.fov_4_3, t),
        aux: [0.0, mix(a.aux[1], b.aux[1], t)],
        ..Camera::default()
    }
}
