//! f32 vector, quaternion and 3x3 matrix. Only `+ - * / sqrt` are used on the step path (IEEE-exact, identical on
//! native and wasm); Havok 5.5 in the exe runs on the x87 FPU (`fld/fmul/fsqrt` in the dynamics code), whose 80-bit
//! intermediates can round differently from these f32 operations.
use core::ops::{Add, AddAssign, Div, Mul, Neg, Sub, SubAssign};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct V3 {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

pub const fn v3(x: f32, y: f32, z: f32) -> V3 {
    V3 { x, y, z }
}

impl V3 {
    pub const ZERO: V3 = v3(0.0, 0.0, 0.0);
    pub const X: V3 = v3(1.0, 0.0, 0.0);
    pub const Y: V3 = v3(0.0, 1.0, 0.0);
    pub const Z: V3 = v3(0.0, 0.0, 1.0);
    pub fn splat(a: f32) -> V3 {
        v3(a, a, a)
    }
    pub fn dot(self, o: V3) -> f32 {
        self.x * o.x + self.y * o.y + self.z * o.z
    }
    pub fn cross(self, o: V3) -> V3 {
        v3(self.y * o.z - self.z * o.y, self.z * o.x - self.x * o.z, self.x * o.y - self.y * o.x)
    }
    pub fn len2(self) -> f32 {
        self.dot(self)
    }
    pub fn len(self) -> f32 {
        self.len2().sqrt()
    }
    /// Unit vector, or `fallback` when the length is below 1e-12.
    pub fn norm_or(self, fallback: V3) -> V3 {
        let l2 = self.len2();
        if l2 > 1e-24 { self * (1.0 / l2.sqrt()) } else { fallback }
    }
    pub fn normalized(self) -> V3 {
        self.norm_or(V3::X)
    }
    pub fn mul_elem(self, o: V3) -> V3 {
        v3(self.x * o.x, self.y * o.y, self.z * o.z)
    }
    pub fn min(self, o: V3) -> V3 {
        v3(self.x.min(o.x), self.y.min(o.y), self.z.min(o.z))
    }
    pub fn max(self, o: V3) -> V3 {
        v3(self.x.max(o.x), self.y.max(o.y), self.z.max(o.z))
    }
    pub fn abs(self) -> V3 {
        v3(self.x.abs(), self.y.abs(), self.z.abs())
    }
    pub fn get(self, i: usize) -> f32 {
        [self.x, self.y, self.z][i]
    }
    pub fn set(&mut self, i: usize, v: f32) {
        match i {
            0 => self.x = v,
            1 => self.y = v,
            _ => self.z = v,
        }
    }
    /// A unit vector orthogonal to `self` (assumed unit).
    pub fn any_perp(self) -> V3 {
        if self.x.abs() < 0.57735 { self.cross(V3::X).normalized() } else { self.cross(V3::Y).normalized() }
    }
}

impl Add for V3 {
    type Output = V3;
    fn add(self, o: V3) -> V3 {
        v3(self.x + o.x, self.y + o.y, self.z + o.z)
    }
}
impl Sub for V3 {
    type Output = V3;
    fn sub(self, o: V3) -> V3 {
        v3(self.x - o.x, self.y - o.y, self.z - o.z)
    }
}
impl Mul<f32> for V3 {
    type Output = V3;
    fn mul(self, s: f32) -> V3 {
        v3(self.x * s, self.y * s, self.z * s)
    }
}
impl Mul<V3> for f32 {
    type Output = V3;
    fn mul(self, v: V3) -> V3 {
        v * self
    }
}
impl Div<f32> for V3 {
    type Output = V3;
    fn div(self, s: f32) -> V3 {
        v3(self.x / s, self.y / s, self.z / s)
    }
}
impl Neg for V3 {
    type Output = V3;
    fn neg(self) -> V3 {
        v3(-self.x, -self.y, -self.z)
    }
}
impl AddAssign for V3 {
    fn add_assign(&mut self, o: V3) {
        *self = *self + o;
    }
}
impl SubAssign for V3 {
    fn sub_assign(&mut self, o: V3) {
        *self = *self - o;
    }
}

/// Rotation matrix, row-major: `m[r]` is row `r`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct M3 {
    pub m: [V3; 3],
}

impl M3 {
    pub const IDENTITY: M3 = M3 { m: [V3::X, V3::Y, V3::Z] };
    pub fn from_cols(a: V3, b: V3, c: V3) -> M3 {
        M3 { m: [v3(a.x, b.x, c.x), v3(a.y, b.y, c.y), v3(a.z, b.z, c.z)] }
    }
    pub fn col(&self, i: usize) -> V3 {
        v3(self.m[0].get(i), self.m[1].get(i), self.m[2].get(i))
    }
    pub fn mul_v(&self, v: V3) -> V3 {
        v3(self.m[0].dot(v), self.m[1].dot(v), self.m[2].dot(v))
    }
    pub fn tmul_v(&self, v: V3) -> V3 {
        self.col(0) * v.x + self.col(1) * v.y + self.col(2) * v.z
    }
    pub fn transpose(&self) -> M3 {
        M3::from_cols(self.m[0], self.m[1], self.m[2])
    }
    pub fn mul_m(&self, o: &M3) -> M3 {
        M3::from_cols(self.mul_v(o.col(0)), self.mul_v(o.col(1)), self.mul_v(o.col(2)))
    }
    pub fn abs(&self) -> M3 {
        M3 { m: [self.m[0].abs(), self.m[1].abs(), self.m[2].abs()] }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Quat {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub w: f32,
}

impl Quat {
    pub const IDENTITY: Quat = Quat { x: 0.0, y: 0.0, z: 0.0, w: 1.0 };
    /// Rotation of `angle` radians about the unit `axis`. Uses `sin`/`cos`: setup only, never on the step path.
    pub fn from_axis_angle(axis: V3, angle: f32) -> Quat {
        let (s, c) = (angle * 0.5).sin_cos();
        let a = axis.normalized() * s;
        Quat { x: a.x, y: a.y, z: a.z, w: c }
    }
    pub fn mul(self, o: Quat) -> Quat {
        Quat {
            w: self.w * o.w - self.x * o.x - self.y * o.y - self.z * o.z,
            x: self.w * o.x + self.x * o.w + self.y * o.z - self.z * o.y,
            y: self.w * o.y - self.x * o.z + self.y * o.w + self.z * o.x,
            z: self.w * o.z + self.x * o.y - self.y * o.x + self.z * o.w,
        }
    }
    pub fn conj(self) -> Quat {
        Quat { x: -self.x, y: -self.y, z: -self.z, w: self.w }
    }
    pub fn normalized(self) -> Quat {
        let l2 = self.x * self.x + self.y * self.y + self.z * self.z + self.w * self.w;
        let k = 1.0 / l2.sqrt();
        Quat { x: self.x * k, y: self.y * k, z: self.z * k, w: self.w * k }
    }
    pub fn to_m3(self) -> M3 {
        let Quat { x, y, z, w } = self;
        let (xx, yy, zz) = (x * x, y * y, z * z);
        let (xy, xz, yz, wx, wy, wz) = (x * y, x * z, y * z, w * x, w * y, w * z);
        M3 {
            m: [
                v3(1.0 - 2.0 * (yy + zz), 2.0 * (xy - wz), 2.0 * (xz + wy)),
                v3(2.0 * (xy + wz), 1.0 - 2.0 * (xx + zz), 2.0 * (yz - wx)),
                v3(2.0 * (xz - wy), 2.0 * (yz + wx), 1.0 - 2.0 * (xx + yy)),
            ],
        }
    }
    pub fn rotate(self, v: V3) -> V3 {
        self.to_m3().mul_v(v)
    }
    /// Advance by the world angular velocity `w` over `dt` (first-order, renormalised).
    pub fn integrate(self, w: V3, dt: f32) -> Quat {
        let dq = Quat { x: w.x, y: w.y, z: w.z, w: 0.0 }.mul(self);
        Quat { x: self.x + 0.5 * dt * dq.x, y: self.y + 0.5 * dt * dq.y, z: self.z + 0.5 * dt * dq.z, w: self.w + 0.5 * dt * dq.w }.normalized()
    }
}

/// Rigid transform: `p' = rot * p + pos`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tf {
    pub pos: V3,
    pub rot: Quat,
}

impl Tf {
    pub const IDENTITY: Tf = Tf { pos: V3::ZERO, rot: Quat::IDENTITY };
    pub fn at(pos: V3) -> Tf {
        Tf { pos, rot: Quat::IDENTITY }
    }
    pub fn apply(&self, p: V3) -> V3 {
        self.rot.rotate(p) + self.pos
    }
    pub fn apply_inv(&self, p: V3) -> V3 {
        self.rot.conj().rotate(p - self.pos)
    }
    pub fn mul(&self, o: &Tf) -> Tf {
        Tf { pos: self.apply(o.pos), rot: self.rot.mul(o.rot).normalized() }
    }
    pub fn inverse(&self) -> Tf {
        let r = self.rot.conj();
        Tf { pos: -r.rotate(self.pos), rot: r }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Aabb {
    pub min: V3,
    pub max: V3,
}

impl Aabb {
    pub fn new(min: V3, max: V3) -> Aabb {
        Aabb { min, max }
    }
    pub fn overlaps(&self, o: &Aabb) -> bool {
        self.min.x <= o.max.x && o.min.x <= self.max.x && self.min.y <= o.max.y && o.min.y <= self.max.y && self.min.z <= o.max.z && o.min.z <= self.max.z
    }
    pub fn expanded(&self, m: f32) -> Aabb {
        Aabb { min: self.min - V3::splat(m), max: self.max + V3::splat(m) }
    }
    pub fn union(&self, o: &Aabb) -> Aabb {
        Aabb { min: self.min.min(o.min), max: self.max.max(o.max) }
    }
    pub fn center(&self) -> V3 {
        (self.min + self.max) * 0.5
    }
    pub fn extent(&self) -> V3 {
        (self.max - self.min) * 0.5
    }
    /// Box `[min,max]` of the transformed local box.
    pub fn transformed(&self, t: &Tf) -> Aabb {
        let c = t.apply(self.center());
        let e = t.rot.to_m3().abs().mul_v(self.extent());
        Aabb { min: c - e, max: c + e }
    }
    /// Slab test of the segment `from + t*dir`, `t` in `[0, tmax]`; returns the entry `t`.
    pub fn ray(&self, from: V3, dir: V3, tmax: f32) -> Option<f32> {
        let (mut t0, mut t1) = (0.0f32, tmax);
        for i in 0..3 {
            let (o, d) = (from.get(i), dir.get(i));
            if d.abs() < 1e-20 {
                if o < self.min.get(i) || o > self.max.get(i) {
                    return None;
                }
            } else {
                let inv = 1.0 / d;
                let (mut a, mut b) = ((self.min.get(i) - o) * inv, (self.max.get(i) - o) * inv);
                if a > b {
                    core::mem::swap(&mut a, &mut b);
                }
                t0 = t0.max(a);
                t1 = t1.min(b);
                if t0 > t1 {
                    return None;
                }
            }
        }
        Some(t0)
    }
}
