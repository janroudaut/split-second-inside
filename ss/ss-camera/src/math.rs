//! Vector and orientation helpers. Orientation is stored as three row vectors (right, up, forward) like the executable
//! (camera +0x14 / +0x24 / +0x34); a rotation is applied to each row as `v' = R v` (checked in `check_camera_crate.py`
//! against 0x5768a0 / 0x5025c0).

pub type V3 = [f32; 3];

pub const DEG2RAD: f32 = 0.017453292;

pub fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
pub fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
pub fn scale(a: V3, s: f32) -> V3 {
    [a[0] * s, a[1] * s, a[2] * s]
}
pub fn dot(a: V3, b: V3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
pub fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
pub fn len(a: V3) -> f32 {
    dot(a, a).sqrt()
}
pub fn lerp(a: V3, b: V3, t: f32) -> V3 {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]
}
/// Zero vector stays zero (as 0xb2cad0).
pub fn normalize(a: V3) -> V3 {
    let l = len(a);
    if l == 0.0 { [0.0; 3] } else { scale(a, 1.0 / l) }
}

/// Rodrigues rotation of `v` by `angle` radians about the unit `axis` (right-handed).
pub fn rotate(v: V3, axis: V3, angle: f32) -> V3 {
    let (s, c) = angle.sin_cos();
    add(add(scale(v, c), scale(cross(axis, v), s)), scale(axis, dot(axis, v) * (1.0 - c)))
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Quat {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub w: f32,
}

impl Quat {
    pub const IDENTITY: Quat = Quat { x: 0.0, y: 0.0, z: 0.0, w: 1.0 };

    pub fn normalized(self) -> Quat {
        let n = (self.x * self.x + self.y * self.y + self.z * self.z + self.w * self.w).sqrt();
        if n == 0.0 { Quat::IDENTITY } else { Quat { x: self.x / n, y: self.y / n, z: self.z / n, w: self.w / n } }
    }

    pub fn dot(self, o: Quat) -> f32 {
        self.x * o.x + self.y * o.y + self.z * o.z + self.w * o.w
    }

    /// Rows (right, up, forward) of the rotation matrix whose row-vector convention matches the executable (0x576770).
    pub fn to_basis(self) -> [V3; 3] {
        let Quat { x, y, z, w } = self;
        [
            [1.0 - 2.0 * (y * y + z * z), 2.0 * (x * y + w * z), 2.0 * (x * z - w * y)],
            [2.0 * (x * y - w * z), 1.0 - 2.0 * (x * x + z * z), 2.0 * (y * z + w * x)],
            [2.0 * (x * z + w * y), 2.0 * (y * z - w * x), 1.0 - 2.0 * (x * x + y * y)],
        ]
    }

    /// Inverse of `to_basis` (Shepperd's method, as 0x579a40 in structure).
    pub fn from_basis(m: &[V3; 3]) -> Quat {
        let tr = m[0][0] + m[1][1] + m[2][2];
        let q = if tr > 0.0 {
            let s = (tr + 1.0).sqrt() * 2.0;
            Quat { w: s / 4.0, x: (m[1][2] - m[2][1]) / s, y: (m[2][0] - m[0][2]) / s, z: (m[0][1] - m[1][0]) / s }
        } else if m[0][0] >= m[1][1] && m[0][0] >= m[2][2] {
            let s = (1.0 + m[0][0] - m[1][1] - m[2][2]).sqrt() * 2.0;
            Quat { x: s / 4.0, w: (m[1][2] - m[2][1]) / s, y: (m[0][1] + m[1][0]) / s, z: (m[0][2] + m[2][0]) / s }
        } else if m[1][1] >= m[2][2] {
            let s = (1.0 + m[1][1] - m[0][0] - m[2][2]).sqrt() * 2.0;
            Quat { y: s / 4.0, w: (m[2][0] - m[0][2]) / s, x: (m[0][1] + m[1][0]) / s, z: (m[1][2] + m[2][1]) / s }
        } else {
            let s = (1.0 + m[2][2] - m[0][0] - m[1][1]).sqrt() * 2.0;
            Quat { z: s / 4.0, w: (m[0][1] - m[1][0]) / s, x: (m[0][2] + m[2][0]) / s, y: (m[1][2] + m[2][1]) / s }
        };
        q.normalized()
    }

    pub fn from_axis_angle(axis: V3, angle: f32) -> Quat {
        let (s, c) = (angle * 0.5).sin_cos();
        Quat { x: axis[0] * s, y: axis[1] * s, z: axis[2] * s, w: c }.normalized()
    }

    /// Shortest-arc slerp; falls back to normalised lerp when sin(theta) < 1e-5 (0x579f70).
    pub fn slerp(self, mut b: Quat, t: f32) -> Quat {
        let mut d = self.dot(b);
        if d < 0.0 {
            b = Quat { x: -b.x, y: -b.y, z: -b.z, w: -b.w };
            d = -d;
        }
        let theta = d.clamp(-1.0, 1.0).acos();
        let st = theta.sin();
        if st < 1e-5 {
            return Quat { x: self.x + (b.x - self.x) * t, y: self.y + (b.y - self.y) * t, z: self.z + (b.z - self.z) * t, w: self.w + (b.w - self.w) * t }
                .normalized();
        }
        let (k0, k1) = (((1.0 - t) * theta).sin() / st, (t * theta).sin() / st);
        Quat { x: self.x * k0 + b.x * k1, y: self.y * k0 + b.y * k1, z: self.z * k0 + b.z * k1, w: self.w * k0 + b.w * k1 }.normalized()
    }
}

/// Look-along basis (0xb2cad0): forward = normalised direction, right = normalise(up x forward), up = forward x right.
pub fn look_basis(dir: V3, up: V3) -> [V3; 3] {
    let f = normalize(dir);
    let r = normalize(cross(up, f));
    [r, cross(f, r), f]
}
