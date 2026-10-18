//! Camera collision of the chase camera (0xa87b90) and the world queries it needs. The executable casts a box (the near-plane volume of
//! the camera) through the Havok world (0x6305f0); here the cast is the [`CameraWorld`] trait. Specification: `docs/27c-chase-camera-events.md`
//! section 5.

use crate::chase::{State, Subject, EPS, MPH, X87};
use crate::math::V3;
use crate::Camera;

/// Result of a box sweep: the fraction of the way from `from` to `to` where it first touches something, and the contact normal.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CastHit {
    pub fraction: f32,
    pub normal: V3,
}

/// The collision world as the camera sees it. `cast_box` sweeps an oriented box of the given half extents (the camera near-plane
/// volume, `orientation` = camera right / up / forward rows) from `from` to `to`; None when nothing is hit. The sandbox maps it to a swept
/// shape query of the physics layer against the static geometry and the other cars (collision layer 0x16 of the executable).
pub trait CameraWorld {
    /// Broad-phase region (min, max) the following casts stay inside; ignored by worlds that do not need it.
    fn set_region(&mut self, _min: V3, _max: V3) {}
    fn cast_box(&mut self, from: V3, to: V3, half_extents: V3, orientation: &[V3; 3]) -> Option<CastHit>;
}

/// A world with nothing in it.
pub struct NoWorld;

impl CameraWorld for NoWorld {
    fn cast_box(&mut self, _: V3, _: V3, _: V3, _: &[V3; 3]) -> Option<CastHit> {
        None
    }
}

/// The car's body box as the executable reads it from its race table: `pos` (+0xe5c), `rot` rows (+0xe6c, +0xe7c, +0xe8c) and the corners
/// of the body in the car frame (+0xf2c, +0xf3c).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Chassis {
    pub pos: V3,
    pub rot: [V3; 3],
    pub local_min: V3,
    pub local_max: V3,
}

/// 0xa88a30: the oriented box of the car body in the world, kept at `this+0x404` (origin), `+0x414` (axes, rows 0x10 apart) and `+0x444`
/// (half extents).
pub(crate) fn chassis_box(st: &mut State, c: &Chassis) {
    let mid = [(c.local_max[2] + c.local_min[2]) * 0.5, (c.local_max[1] + c.local_min[1]) * 0.5, (c.local_max[0] + c.local_min[0]) * 0.5];
    let (t0, t1, t2) = (mid[0], mid[1], mid[2]);
    let r = &c.rot;
    st.set_f(0x404, (((r[2][0] * t0) + (r[1][0] * t1)) + (t2 * r[0][0])) + c.pos[0]);
    st.set_f(0x408, (((r[2][1] * t0) + (r[1][1] * t1)) + (r[0][1] * t2)) + c.pos[1]);
    st.set_f(0x40c, (((r[2][2] * t0) + (r[1][2] * t1)) + (r[0][2] * t2)) + c.pos[2]);
    for (row, base) in [(0, 0x414), (1, 0x424), (2, 0x434)] {
        for k in 0..3 {
            st.set_f(base + 4 * k, r[row][k]);
        }
    }
    for k in 0..3 {
        st.set_f(0x444 + 4 * k, (c.local_max[k] - c.local_min[k]) * 0.5);
    }
}

/// 0xaaafd0: sizes of the camera box from the near distance and the field of view; kept at `this+0x3dc` (half extents), `+0x3fc` (radius).
fn shape(st: &mut State, near: f32, fov: f32, sa: f32, sb: f32) -> V3 {
    let a = (fov * 0.5).tan_x() * near;
    let b = a * 1.7777778;
    let c = 0.025;
    let (a2, b2) = (a * sb, b * sa);
    st.set_f(0x3ec, b);
    st.set_f(0x3f0, a);
    st.set_f(0x3f4, c);
    st.set_f(0x3fc, ((a2 * a2) + (b2 * b2) + 0.000625).sqrt());
    st.set_f(0x3dc, b2);
    st.set_f(0x3e0, a2);
    st.set_f(0x3e4, c);
    [b2, a2, c]
}

/// 0xaab140 with the executable's fixed arguments: sweeps the box from `b + fwd * sb` to `a + fwd * sa` and returns the displacement from
/// the end point to the first contact, each component limited to +-10.
fn cast(world: &mut dyn CameraWorld, st: &State, cam: &Camera, a: V3, sa: f32, b: V3, sb: f32) -> Option<V3> {
    let f = cam.basis[2];
    let p0 = [a[0] + f[0] * sa, a[1] + f[1] * sa, a[2] + f[2] * sa];
    let p1 = [b[0] + f[0] * sb, b[1] + f[1] * sb, b[2] + f[2] * sb];
    let half = [st.f(0x3dc), st.f(0x3e0), st.f(0x3e4)];
    let hit = world.cast_box(p1, p0, half, &cam.basis)?;
    if !(hit.fraction >= 0.0) {
        return None;
    }
    let clamp = |v: f32| if -10.0 > v { -10.0 } else if v > 10.0 { 10.0 } else { v };
    Some(std::array::from_fn(|k| clamp((hit.fraction * (p0[k] - p1[k]) + p1[k]) - p0[k])))
}

/// 0xa87b90, called last in the update with the camera position of the start of the update (`prev`, moved with the camera when it is
/// pushed). Up to three casts: from a point on the car's up axis toward the camera's projection on it, then from the camera toward that
/// point; a hit pushes the camera to the contact. If neither pushed it and the free-look blend is zero, a last cast from the camera to its
/// position moved against the car's up axis.
pub(crate) fn camera_collision(st: &mut State, subj: &Subject, cam: &mut Camera, prev: &mut V3, world: &mut dyn CameraWorld) {
    let r = st.f(0x3fc);
    st.set_b(0x454, false);
    let c = cam.pos;
    let (mut lo, mut hi) = ([0.0; 3], [0.0; 3]);
    for k in 0..3 {
        lo[k] = (c[k] - r).min(prev[k] - r).min(subj.pos[k]);
        hi[k] = (c[k] + r).max(prev[k] + r).max(subj.pos[k]);
    }
    world.set_region(lo, hi);
    let v = subj.vel;
    let v2 = (v[0] * v[0] + v[1] * v[1]) + v[2] * v[2];
    let speed = if v2.abs() > EPS { v2.sqrt() * MPH } else { v2 };
    let t = speed * 0.05;
    let fscale = 1.0 - ((if t > 1.0 { 1.0 } else { t }) * 0.79999995 + 0.1);
    let fl = st.b(0x27c);
    let near = cam.near;
    let proceed = if subj.air_time > 0.1 { fl } else { 2.0 <= st.f(0x1a4) || fl };
    if proceed {
        shape(st, near, cam.fov, fscale, if fl { 1.0 } else { 0.7 });
        let rf = [st.f(0x404), st.f(0x408), st.f(0x40c)];
        let d = [st.f(0x424), st.f(0x428), st.f(0x42c)];
        let len = st.f(0x3e0);
        let off = [c[0] - rf[0], c[1] - rf[1], c[2] - rf[2]];
        let proj = (d[1] * off[1] + d[2] * off[2]) + d[0] * off[0];
        let q0 = [rf[0] + d[0] * len, rf[1] + d[1] * len, rf[2] + d[2] * len];
        let q1 = [rf[0] + proj * d[0], rf[1] + d[1] * proj, rf[2] + d[2] * proj];
        let hit1 = cast(world, st, cam, q1, 0.0, q0, 0.0).is_some();
        st.set_b(0x454, false);
        let target = if hit1 { q0 } else { q1 };
        if let Some(push) = cast(world, st, cam, c, near, target, 0.0) {
            for k in 0..3 {
                cam.pos[k] += push[k];
                prev[k] += push[k];
            }
            st.set_b(0x454, true);
        }
    }
    if st.b(0x454) || 1.0e-6 < st.f(0x280).abs() {
        return;
    }
    shape(st, near, cam.fov, fscale, 1.0);
    let up = cam.basis[1];
    let d = [cam.pos[0] - prev[0], cam.pos[1] - prev[1], cam.pos[2] - prev[2]];
    let s = (up[1] * d[1] + up[2] * d[2]) + up[0] * d[0];
    let proj = [up[0] * s, up[1] * s, up[2] * s];
    let abs = |x: f32| if 0.0 > x { -0.0 - x } else { x };
    let m = if abs(d[1]) > abs(proj[1]) { abs(d[1]) } else { abs(proj[1]) };
    let v = (if 0.0 > d[1] { -1.0 } else { 1.0 }) * m;
    let mut y = cam.pos[1] - v;
    if st.f(0x408) > y {
        y = st.f(0x408);
    }
    let b = [cam.pos[0] - proj[0], y, cam.pos[2] - proj[2]];
    if let Some(push) = cast(world, st, cam, cam.pos, near, b, near) {
        for k in 0..3 {
            cam.pos[k] += push[k];
        }
        st.set_b(0x454, true);
    }
}
