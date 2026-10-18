//! Havok 5.5 `hkaSplineSkeletalAnimation` (type 5, `HK_SPLINE_COMPRESSED_ANIMATION`): block layout, decoding and sampling.
//!
//! The `data` blob is `numBlocks` blocks at `blockOffsets[b]`; a block holds `maskAndQuantizationSize` bytes of masks (4 per
//! transform track) and then the tracks one after the other. Read from the data (docs/46 section 3), not from Havok sources.
//!
//! ```text
//!  mask (4 bytes per track)
//!   byte 0  quantization   bits 0-1 position scalar (0 = 8 bit, 1 = 16 bit)
//!                          bits 2-5 rotation (0 polar32, 1 three-comp 40, 2 three-comp 48, 3 three-comp 24, 4 straight 16, 5 float x4)
//!                          bits 6-7 scale scalar
//!   byte 1  position       bits 0-2 axis x,y,z is static   bits 4-6 axis x,y,z is a spline
//!   byte 2  rotation       low nibble non zero: static     high nibble non zero: spline
//!   byte 3  scale          as position
//!  track body = position, rotation, scale; a component with no flag is the identity
//!  vector component:  [spline: u16 n-1, u8 degree, n+degree+1 knot bytes, pad to 4]
//!                     per axis in order: static -> f32 value, spline -> f32 min, f32 max
//!                     spline control points, n x (spline axes) scalars (8 or 16 bit)
//!  rotation component: [spline: u16 n-1, u8 degree, knots] static -> one packed quaternion, spline -> n packed quaternions
//!                      (after the knots, padding to the alignment of the quantization)
//!  every component is padded to 4 bytes at its end
//! ```
use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error(pub String);

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Error {}

fn bad<T>(s: impl Into<String>) -> Result<T, Error> {
    Err(Error(s.into()))
}

/// Local transform of one bone: translation, unit quaternion (x, y, z, w), scale.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Transform {
    pub t: [f32; 3],
    pub q: [f32; 4],
    pub s: [f32; 3],
}

impl Transform {
    pub const IDENTITY: Transform = Transform { t: [0.0; 3], q: [0.0, 0.0, 0.0, 1.0], s: [1.0; 3] };
}

/// Fields of the `hkaSplineSkeletalAnimation` object that decoding needs.
#[derive(Debug, Clone, PartialEq)]
pub struct Raw {
    pub duration: f32,
    pub tracks: usize,
    pub num_frames: usize,
    pub max_frames_per_block: usize,
    pub mask_size: usize,
    pub block_duration: f32,
    pub frame_duration: f32,
    pub block_offsets: Vec<u32>,
    pub float_block_offsets: Vec<u32>,
    pub data: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq)]
enum Axis {
    Default,
    Static(f32),
    Dynamic(Vec<f32>),
}

#[derive(Debug, Clone, PartialEq)]
struct VecChan {
    degree: usize,
    knots: Vec<u8>,
    axes: [Axis; 3],
}

#[derive(Debug, Clone, PartialEq)]
enum RotChan {
    Default,
    Static([f32; 4]),
    Dynamic { degree: usize, knots: Vec<u8>, points: Vec<[f32; 4]> },
}

#[derive(Debug, Clone, PartialEq)]
struct Track {
    pos: VecChan,
    rot: RotChan,
    scale: VecChan,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Spline {
    pub duration: f32,
    pub num_frames: usize,
    block_duration: f32,
    frame_duration: f32,
    blocks: Vec<Vec<Track>>,
}

struct Cur<'a> {
    d: &'a [u8],
    at: usize,
    base: usize,
}

impl<'a> Cur<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], Error> {
        match self.at.checked_add(n).filter(|&e| e <= self.d.len()) {
            Some(e) => {
                let s = &self.d[self.at..e];
                self.at = e;
                Ok(s)
            }
            None => bad(format!("block read past the end at {:#x}", self.at)),
        }
    }

    fn align(&mut self, a: usize) {
        self.at = self.base + (self.at - self.base).next_multiple_of(a);
    }

    fn f32(&mut self) -> Result<f32, Error> {
        let b = self.take(4)?;
        Ok(f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    fn uint(&mut self, bytes: usize) -> Result<u64, Error> {
        Ok(self.take(bytes)?.iter().rev().fold(0u64, |a, &b| a << 8 | b as u64))
    }
}

fn quat_bytes(kind: u8) -> Result<(usize, usize), Error> {
    match kind {
        0 => Ok((4, 4)),
        1 => Ok((5, 1)),
        2 => Ok((6, 2)),
        3 => Ok((3, 1)),
        4 => Ok((8, 2)),
        5 => Ok((16, 4)),
        k => bad(format!("rotation quantization {k}")),
    }
}

const SQRT2: f32 = std::f32::consts::SQRT_2;

fn three_comp(bits: u32, v: u64) -> [f32; 4] {
    let mask = (1u64 << bits) - 1;
    let off = (mask >> 1) as f32;
    let comp = |i: u32| ((v >> (bits * i)) & mask) as f32 - off;
    let scale = SQRT2 / (mask - 1) as f32;
    let (x, y, z) = (comp(0) * scale, comp(1) * scale, comp(2) * scale);
    let shift = ((v >> (3 * bits)) & 3) as usize;
    let neg = (v >> (3 * bits + 2)) & 1 == 1;
    let w = (1.0 - x * x - y * y - z * z).max(0.0).sqrt();
    let w = if neg { -w } else { w };
    let mut q = [0.0; 4];
    let mut rest = [x, y, z].into_iter();
    for (i, slot) in q.iter_mut().enumerate() {
        *slot = if i == shift { w } else { rest.next().unwrap_or(0.0) };
    }
    q
}

/// 32-bit polar form: bits 0-17 the direction in the positive octant (integer square root of the index = latitude ring, remainder = longitude),
/// bits 18-27 the magnitude of `w` (`1 - (1 - r)^2`), bits 28-31 the signs of x, y, z, w.
fn polar32(v: u32) -> [f32; 4] {
    use std::f32::consts::{FRAC_PI_2, FRAC_PI_4};
    let r = (v >> 18 & 0x3ff) as f32 / 1023.0;
    let r = 1.0 - (1.0 - r) * (1.0 - r);
    let pt = v & 0x3ffff;
    let ring = (pt as f32).sqrt().floor();
    let (phi, theta) = if ring > 0.0 { (ring * FRAC_PI_2 / 511.0, FRAC_PI_4 * (pt as f32 - ring * ring) / ring) } else { (0.0, 0.0) };
    let w = (1.0 - r * r).max(0.0).sqrt();
    let dir = [phi.sin() * theta.cos(), phi.sin() * theta.sin(), phi.cos()];
    let sign = |bit: u32| if v >> bit & 1 == 1 { -1.0 } else { 1.0 };
    [dir[0] * r * sign(28), dir[1] * r * sign(29), dir[2] * r * sign(30), w * sign(31)]
}

fn read_quat(c: &mut Cur, kind: u8) -> Result<[f32; 4], Error> {
    let (n, _) = quat_bytes(kind)?;
    let b = c.take(n)?;
    let le = |b: &[u8]| b.iter().rev().fold(0u64, |a, &x| a << 8 | x as u64);
    let q = match kind {
        0 => { if std::env::var_os("PPDBG").is_some() { eprintln!("polar {:08x}", le(b)); } polar32(le(b) as u32) }
        1 => three_comp(12, le(b)),
        2 => {
            // three 16-bit words: 15 bits of component and one spare bit each; the spares carry the shift (words 0, 1) and the sign (word 2)
            let w = |i: usize| u16::from_le_bytes([b[2 * i], b[2 * i + 1]]) as u64;
            let packed = (w(0) & 0x7fff) | (w(1) & 0x7fff) << 15 | (w(2) & 0x7fff) << 30 | (w(0) >> 15) << 45 | (w(1) >> 15) << 46 | (w(2) >> 15) << 47;
            three_comp(15, packed)
        }
        3 => three_comp(7, le(b)),
        4 => {
            let s = |i: usize| (u16::from_le_bytes([b[2 * i], b[2 * i + 1]]) as f32 - 32767.0) / 32767.0;
            normalize([s(0), s(1), s(2), s(3)])
        }
        5 => std::array::from_fn(|i| f32::from_le_bytes([b[4 * i], b[4 * i + 1], b[4 * i + 2], b[4 * i + 3]])),
        k => return bad(format!("rotation quantization {k} is not decoded")),
    };
    if std::env::var_os("PPDBG").is_some() && (q.iter().map(|x| x * x).sum::<f32>() - 1.0).abs() > 1e-2 {
        eprintln!("non-unit kind {kind} bytes {b:02x?} -> {q:?}");
    }
    Ok(q)
}

fn normalize(q: [f32; 4]) -> [f32; 4] {
    let n = (q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3]).sqrt();
    if n > 0.0 { q.map(|x| x / n) } else { [0.0, 0.0, 0.0, 1.0] }
}

fn spline_header(c: &mut Cur) -> Result<(usize, usize, Vec<u8>), Error> {
    let h = c.take(3)?;
    let n = u16::from_le_bytes([h[0], h[1]]) as usize + 1;
    let degree = h[2] as usize;
    if degree == 0 || degree > 3 {
        return bad(format!("spline degree {degree}"));
    }
    let knots = c.take(n + degree + 1)?.to_vec();
    Ok((n, degree, knots))
}

fn read_vec(c: &mut Cur, flags: u8, quant: u8, default: f32) -> Result<VecChan, Error> {
    let (stat, spl) = (flags & 0x0f, flags >> 4);
    let mut out = VecChan { degree: 0, knots: Vec::new(), axes: [Axis::Default, Axis::Default, Axis::Default] };
    if stat | spl == 0 {
        out.axes = [Axis::Static(default), Axis::Static(default), Axis::Static(default)];
        return Ok(out);
    }
    let mut n = 0;
    if spl != 0 {
        let (nn, degree, knots) = spline_header(c)?;
        n = nn;
        out.degree = degree;
        out.knots = knots;
        c.align(4);
    }
    let mut ranges = [(0.0f32, 0.0f32); 3];
    for a in 0..3 {
        if spl >> a & 1 == 1 {
            ranges[a] = (c.f32()?, c.f32()?);
        } else if stat >> a & 1 == 1 {
            out.axes[a] = Axis::Static(c.f32()?);
        } else {
            out.axes[a] = Axis::Static(default);
        }
    }
    let width = 1 + quant as usize;
    let max = if quant == 0 { 255.0 } else { 65535.0 };
    let mut dynamic: [Vec<f32>; 3] = [Vec::new(), Vec::new(), Vec::new()];
    for _ in 0..n {
        for a in 0..3 {
            if spl >> a & 1 == 1 {
                let q = c.uint(width)? as f32 / max;
                dynamic[a].push(ranges[a].0 + (ranges[a].1 - ranges[a].0) * q);
            }
        }
    }
    for a in 0..3 {
        if spl >> a & 1 == 1 {
            out.axes[a] = Axis::Dynamic(std::mem::take(&mut dynamic[a]));
        }
    }
    c.align(4);
    Ok(out)
}

fn read_rot(c: &mut Cur, flags: u8, quant: u8) -> Result<RotChan, Error> {
    let (stat, spl) = (flags & 0x0f, flags >> 4);
    if stat | spl == 0 {
        return Ok(RotChan::Default);
    }
    let (_, align) = quat_bytes(quant)?;
    if spl != 0 {
        let (n, degree, knots) = spline_header(c)?;
        c.align(align);
        let points = (0..n).map(|_| read_quat(c, quant)).collect::<Result<Vec<_>, _>>()?;
        c.align(4);
        Ok(RotChan::Dynamic { degree, knots, points })
    } else {
        c.align(align);
        let q = read_quat(c, quant)?;
        c.align(4);
        Ok(RotChan::Static(q))
    }
}

impl Spline {
    pub fn parse(raw: &Raw) -> Result<Spline, Error> {
        if raw.block_offsets.len() != raw.float_block_offsets.len() || raw.block_offsets.is_empty() {
            return bad("block tables differ");
        }
        let mut blocks = Vec::new();
        for (b, &off) in raw.block_offsets.iter().enumerate() {
            let start = off as usize;
            let end = start + raw.float_block_offsets[b] as usize;
            if end > raw.data.len() || start + raw.mask_size > end {
                return bad("block outside the data");
            }
            let mut c = Cur { d: &raw.data[..end], at: start + raw.mask_size, base: start };
            let mut tracks = Vec::new();
            for t in 0..raw.tracks {
                let m = &raw.data[start + 4 * t..start + 4 * t + 4];
                let (pq, rq, sq) = (m[0] & 3, m[0] >> 2 & 15, m[0] >> 6 & 3);
                let pos = read_vec(&mut c, m[1], pq, 0.0).map_err(|e| Error(format!("block {b} track {t} position: {e}")))?;
                let rot = read_rot(&mut c, m[2], rq).map_err(|e| Error(format!("block {b} track {t} rotation: {e}")))?;
                let scale = read_vec(&mut c, m[3], sq, 1.0).map_err(|e| Error(format!("block {b} track {t} scale: {e}")))?;
                tracks.push(Track { pos, rot, scale });
            }
            if c.at != end {
                return bad(format!("block {b} ends at {:#x}, expected {:#x}", c.at, end));
            }
            blocks.push(tracks);
        }
        Ok(Spline { duration: raw.duration, num_frames: raw.num_frames, block_duration: raw.block_duration, frame_duration: raw.frame_duration, blocks })
    }

    /// Debug: (rotation kind-agnostic) largest angle in degrees between consecutive control points of dynamic rotations.
    pub fn max_cp_step(&self) -> (f32, usize, usize) {
        let mut worst = (0.0f32, 0usize, 0usize);
        for (b, blk) in self.blocks.iter().enumerate() {
            for (t, tr) in blk.iter().enumerate() {
                if let RotChan::Dynamic { points, .. } = &tr.rot {
                    for w in points.windows(2) {
                        let d: f32 = w[0].iter().zip(&w[1]).map(|(a, b)| a * b).sum::<f32>().abs().min(1.0);
                        let ang = d.acos().to_degrees() * 2.0;
                        if ang > worst.0 { worst = (ang, b, t); }
                    }
                }
            }
        }
        worst
    }

    pub fn debug_rot(&self, b: usize, t: usize) -> Vec<[f32; 4]> {
        match &self.blocks[b][t].rot { RotChan::Dynamic { points, .. } => points.clone(), RotChan::Static(q) => vec![*q], RotChan::Default => vec![] }
    }

    pub fn tracks(&self) -> usize {
        self.blocks[0].len()
    }

    /// Local transform of every track at `time` seconds (clamped to the animation).
    pub fn sample(&self, time: f32) -> Vec<Transform> {
        let t = time.clamp(0.0, self.duration);
        let b = ((t / self.block_duration) as usize).min(self.blocks.len() - 1);
        let u = (t - b as f32 * self.block_duration) / self.frame_duration;
        self.blocks[b].iter().map(|tr| Transform { t: vec3(&tr.pos, u), q: rot(&tr.rot, u), s: vec3(&tr.scale, u) }).collect()
    }
}

/// Cox-de Boor basis functions of degree `d` over `knots` (frame units) at `u`; returns the first control point and the weights.
fn basis(knots: &[u8], degree: usize, n: usize, u: f32) -> (usize, [f32; 4]) {
    let k = |i: usize| knots[i] as f32;
    let mut span = degree;
    while span + 1 < n && u >= k(span + 1) {
        span += 1;
    }
    let mut left = [0.0f32; 4];
    let mut right = [0.0f32; 4];
    let mut w = [0.0f32; 4];
    w[0] = 1.0;
    for j in 1..=degree {
        left[j] = u - k(span + 1 - j);
        right[j] = k(span + j) - u;
        let mut saved = 0.0;
        for r in 0..j {
            let den = right[r + 1] + left[j - r];
            let tmp = if den != 0.0 { w[r] / den } else { 0.0 };
            w[r] = saved + right[r + 1] * tmp;
            saved = left[j - r] * tmp;
        }
        w[j] = saved;
    }
    (span - degree, w)
}

fn vec3(c: &VecChan, u: f32) -> [f32; 3] {
    let mut out = [0.0; 3];
    let mut b: Option<(usize, [f32; 4])> = None;
    for a in 0..3 {
        out[a] = match &c.axes[a] {
            Axis::Default => 0.0,
            Axis::Static(v) => *v,
            Axis::Dynamic(p) => {
                let (first, w) = *b.get_or_insert_with(|| basis(&c.knots, c.degree, p.len(), u));
                (0..=c.degree).map(|i| w[i] * p[first + i]).sum()
            }
        };
    }
    out
}

fn rot(c: &RotChan, u: f32) -> [f32; 4] {
    match c {
        RotChan::Default => [0.0, 0.0, 0.0, 1.0],
        RotChan::Static(q) => *q,
        RotChan::Dynamic { degree, knots, points } => {
            let (first, w) = basis(knots, *degree, points.len(), u);
            let mut q = [0.0f32; 4];
            let anchor = points[first];
            for i in 0..=*degree {
                let p = points[first + i];
                let sign = if p.iter().zip(&anchor).map(|(a, b)| a * b).sum::<f32>() < 0.0 { -1.0 } else { 1.0 };
                for k in 0..4 {
                    q[k] += w[i] * sign * p[k];
                }
            }
            normalize(q)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identity_quaternion_decodes() {
        let q = three_comp(12, 0x37ff_7ff7ff);
        assert!((q[3] - 1.0).abs() < 1e-3 && q[0].abs() < 1e-2);
    }

    #[test]
    fn linear_basis_interpolates() {
        let knots = [0u8, 0, 10, 10];
        let (first, w) = basis(&knots, 1, 2, 2.5);
        assert_eq!(first, 0);
        assert!((w[0] - 0.75).abs() < 1e-6 && (w[1] - 0.25).abs() < 1e-6);
    }
}
