//! Bone poses: local transforms to model-space matrices, and the skinning palette (pose x inverse bind).
use crate::anim::Skeleton;
use crate::spline::Transform;

/// `p' = rot * p + t`; `rot` holds the columns (images of the axes).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Affine {
    pub rot: [[f32; 3]; 3],
    pub t: [f32; 3],
}

impl Affine {
    pub const IDENTITY: Affine = Affine { rot: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]], t: [0.0; 3] };

    pub fn from_transform(x: &Transform) -> Affine {
        let [qx, qy, qz, qw] = x.q;
        let c = [
            [1.0 - 2.0 * (qy * qy + qz * qz), 2.0 * (qx * qy + qz * qw), 2.0 * (qx * qz - qy * qw)],
            [2.0 * (qx * qy - qz * qw), 1.0 - 2.0 * (qx * qx + qz * qz), 2.0 * (qy * qz + qx * qw)],
            [2.0 * (qx * qz + qy * qw), 2.0 * (qy * qz - qx * qw), 1.0 - 2.0 * (qx * qx + qy * qy)],
        ];
        Affine { rot: [c[0].map(|v| v * x.s[0]), c[1].map(|v| v * x.s[1]), c[2].map(|v| v * x.s[2])], t: x.t }
    }

    pub fn apply(&self, p: [f32; 3]) -> [f32; 3] {
        std::array::from_fn(|i| self.rot[0][i] * p[0] + self.rot[1][i] * p[1] + self.rot[2][i] * p[2] + self.t[i])
    }

    /// `self` applied after `inner`.
    pub fn after(&self, inner: &Affine) -> Affine {
        let col = |c: usize| self.apply_dir(inner.rot[c]);
        Affine { rot: [col(0), col(1), col(2)], t: self.apply(inner.t) }
    }

    pub fn apply_dir(&self, v: [f32; 3]) -> [f32; 3] {
        std::array::from_fn(|i| self.rot[0][i] * v[0] + self.rot[1][i] * v[1] + self.rot[2][i] * v[2])
    }

    pub fn inverse(&self) -> Affine {
        let m = &self.rot;
        // columns m[0], m[1], m[2]; inverse of the 3x3 through cofactors
        let c0 = cross(m[1], m[2]);
        let det = dot(m[0], c0);
        let inv = if det.abs() < 1e-12 { 0.0 } else { 1.0 / det };
        let r0 = c0.map(|v| v * inv);
        let r1 = cross(m[2], m[0]).map(|v| v * inv);
        let r2 = cross(m[0], m[1]).map(|v| v * inv);
        // rows of the inverse are r0, r1, r2 -> columns
        let rot = [[r0[0], r1[0], r2[0]], [r0[1], r1[1], r2[1]], [r0[2], r1[2], r2[2]]];
        let i = Affine { rot, t: [0.0; 3] };
        let t = i.apply_dir(self.t);
        Affine { rot, t: [-t[0], -t[1], -t[2]] }
    }

    /// Row-major 4x4 for row vectors (the D3D convention of `ss-scene`): row i is the image of axis i, row 3 the translation.
    pub fn to_row_major_4x4(&self) -> [f32; 16] {
        let (r, t) = (&self.rot, &self.t);
        [r[0][0], r[0][1], r[0][2], 0.0, r[1][0], r[1][1], r[1][2], 0.0, r[2][0], r[2][1], r[2][2], 0.0, t[0], t[1], t[2], 1.0]
    }
}

fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// Model-space matrix of every bone: `local[b]` composed down the parent chain. Parents come before children in the skeletons of the data;
/// a parent index that is not smaller than the bone's own is treated as a root.
pub fn world(sk: &Skeleton, local: &[Transform]) -> Vec<Affine> {
    let mut out: Vec<Affine> = Vec::with_capacity(local.len());
    for (b, l) in local.iter().enumerate() {
        let a = Affine::from_transform(l);
        let m = match sk.parents.get(b).copied() {
            Some(p) if p >= 0 && (p as usize) < b => out[p as usize].after(&a),
            _ => a,
        };
        out.push(m);
    }
    out
}

/// Local transforms of the skeleton with the animated tracks laid over the reference pose: `bone_of_track[t]` is the bone of track `t`.
pub fn locals(sk: &Skeleton, tracks: &[Transform], bone_of_track: &[u16]) -> Vec<Transform> {
    let mut l = sk.reference.clone();
    for (t, x) in tracks.iter().enumerate() {
        let b = bone_of_track.get(t).map_or(t, |&b| b as usize);
        if b < l.len() {
            l[b] = *x;
        }
    }
    l
}

/// Skinning palette: the model-space matrix of every bone at the sampled pose. The vertices of the variant B models are stored in the
/// local space of their bone, so the palette needs no inverse bind pose (docs/46 section 4; measured on the assembled shape, not read in the exe).
pub fn palette(sk: &Skeleton, posed: &[Transform], bone_of_track: &[u16]) -> Vec<Affine> {
    world(sk, &locals(sk, posed, bone_of_track))
}

/// Matrices the vertex shader skins with: the vertices are stored around the entry's `ModelOffset`, so a vertex is `pose[b] * inverse(reference[b]) * (p + offset)`.
/// At the first pose of a clip that leaves every model as authored, centred on its offset (measured on 18 models of downtown and the airport: the box of the
/// skinned vertices has the size of the raw model and its centre is the offset, which the model-space reading of [`palette`] does not give).
pub fn skin(sk: &Skeleton, pose: &[Affine], offset: [f32; 3]) -> Vec<Affine> {
    let reference = world(sk, &sk.reference);
    pose.iter()
        .zip(&reference)
        .map(|(p, r)| {
            let s = p.after(&r.inverse());
            let d = s.apply_dir(offset);
            Affine { rot: s.rot, t: [s.t[0] + d[0], s.t[1] + d[1], s.t[2] + d[2]] }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inverse_round_trips() {
        let q = [0.1f32, 0.5, -0.3, 0.8];
        let n = q.iter().map(|x| x * x).sum::<f32>().sqrt();
        let a = Affine::from_transform(&Transform { t: [1.0, 2.0, 3.0], q: q.map(|x| x / n), s: [1.0, 2.0, 0.5] });
        let p = [0.3, -1.0, 2.0];
        let r = a.inverse().apply(a.apply(p));
        assert!((0..3).all(|i| (r[i] - p[i]).abs() < 1e-5), "{r:?}");
    }
}
