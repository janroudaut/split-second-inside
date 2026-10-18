//! CPU skinning of the variant B models: per-vertex bone indices and weights (the two extra streams) against a bone palette.
use crate::pose::Affine;
use ss_assets::model::{AuxStreams, Model};

/// Bind positions, bone indices and weights of one vertex buffer of a model.
#[derive(Debug, Clone)]
pub struct SkinnedBuffer {
    /// Index of the buffer in `Model::buffers` (the key `ss-scene` uses for its vertex buffers).
    pub buffer: usize,
    pub stride: usize,
    /// Vertices of the buffer (the groups may carry one more unit).
    pub count: usize,
    pub bind: Vec<[f32; 3]>,
    pub bones: Vec<[u8; 4]>,
    pub weights: Vec<[f32; 4]>,
}

/// The skinned buffers of a model (`d` is the whole file, as for `Model::parse`); empty for a variant A model.
pub fn prepare(model: &Model, d: &[u8]) -> Vec<SkinnedBuffer> {
    let Some(prefix) = &model.prefix else { return Vec::new() };
    let Some(st) = d.get(prefix.stream_start..) else { return Vec::new() };
    let mut out = Vec::new();
    for g in &prefix.groups {
        let (Some(aux), Some(b)) = (prefix.aux(st, g), model.buffers.get(g.buffer as usize)) else { continue };
        let n = aux.rows().min(b.count as usize);
        let mut s = SkinnedBuffer { buffer: g.buffer as usize, stride: b.stride as usize, count: n, bind: Vec::with_capacity(n), bones: Vec::with_capacity(n), weights: Vec::with_capacity(n) };
        for i in 0..n {
            let p = AuxStreams::f16_row::<4>(aux.pos_normal, i);
            let idx = AuxStreams::f16_row::<4>(aux.indices, i);
            s.bind.push([p[0], p[1], p[2]]);
            s.bones.push(idx.map(|x| x.max(0.0) as u8));
            s.weights.push(AuxStreams::f16_row::<4>(aux.weights, i));
        }
        out.push(s);
    }
    out
}

/// Skinned positions: the weighted sum of the bone matrices applied to the bind position; a vertex with no weight keeps its bind position.
pub fn skin(s: &SkinnedBuffer, palette: &[Affine]) -> Vec<[f32; 3]> {
    (0..s.count)
        .map(|i| {
            let (mut acc, mut total) = ([0.0f32; 3], 0.0f32);
            for k in 0..4 {
                let w = s.weights[i][k];
                let Some(m) = palette.get(s.bones[i][k] as usize).filter(|_| w > 0.0) else { continue };
                let q = m.apply(s.bind[i]);
                for c in 0..3 {
                    acc[c] += w * q[c];
                }
                total += w;
            }
            if total > 0.0 { acc.map(|v| v / total) } else { s.bind[i] }
        })
        .collect()
}

pub fn f16_bits(f: f32) -> u16 {
    let b = f.to_bits();
    let sign = ((b >> 16) & 0x8000) as u16;
    let e = ((b >> 23) & 0xff) as i32 - 127 + 15;
    let m = b & 0x7f_ffff;
    if (b >> 23) & 0xff == 0xff {
        return sign | 0x7c00 | u16::from(m != 0) << 9;
    }
    if e >= 31 {
        return sign | 0x7c00;
    }
    if e <= 0 {
        if e < -10 {
            return sign;
        }
        let m = m | 0x80_0000;
        let shift = (14 - e) as u32;
        let h = (m >> shift) as u16;
        let rem = m & ((1 << shift) - 1);
        let half = 1 << (shift - 1);
        return sign | (h + u16::from(rem > half || (rem == half && h & 1 == 1)));
    }
    let h = ((e as u32) << 10 | m >> 13) as u16;
    let rem = m & 0x1fff;
    sign | (h + u16::from(rem > 0x1000 || (rem == 0x1000 && h & 1 == 1)))
}

/// Writes positions as float16 x4 (w = 1) at offset 0 of each vertex of `vb` (the position element of every declaration of the data).
pub fn patch(vb: &mut [u8], stride: usize, positions: &[[f32; 3]]) {
    for (i, p) in positions.iter().enumerate() {
        let Some(v) = vb.get_mut(i * stride..i * stride + 8) else { return };
        for c in 0..3 {
            v[2 * c..2 * c + 2].copy_from_slice(&f16_bits(p[c]).to_le_bytes());
        }
        v[6..8].copy_from_slice(&0x3c00u16.to_le_bytes());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn half_round_trips_small_values() {
        for x in [0.0f32, 1.0, -2.5, 0.375, 100.0] {
            let h = f16_bits(x);
            let back = {
                let (s, e, m) = (h >> 15, (h >> 10 & 0x1f) as i32, (h & 0x3ff) as f32);
                let v = if e == 0 { m / 1024.0 * 2f32.powi(-14) } else { (1.0 + m / 1024.0) * 2f32.powi(e - 15) };
                if s == 1 { -v } else { v }
            };
            assert_eq!(back, x);
        }
    }
}
