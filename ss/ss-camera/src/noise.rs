//! The two 1-D noise generators of the executable, bit-exact on the integer hash and float-exact up to x87 rounding.
//!
//! - seeded: tap hash 0xa74df0, cubic blend 0xa74f10, octave sum 0xa74ff0 (noise behaviors, `Seed` parameter);
//! - unseeded: tap hash 0x57a140, cosine blend 0x57a290, octave sum 0x57a330 (`cShake` / `cRandomZoom`).
//!
//! Both sum `octaves - 1` layers: layer i samples at `trunc(lacunarity^i) * x` and weighs `persistence^i`.

const K: f64 = 9.313225746154785e-10; // 2^-30

fn tap_seeded(i: i32, seed: i32) -> f64 {
    let n = (i.wrapping_mul(0x653).wrapping_add(seed.wrapping_mul(0x3f5))) & 0x7fff_ffff;
    let n = n ^ (n >> 13);
    let v = n.wrapping_mul(n).wrapping_mul(0xec4d).wrapping_add(0x131071f).wrapping_mul(n).wrapping_sub(0x2df722f3) & 0x7fff_ffff;
    1.0 - v as f64 * K
}

/// 0x57a140: the unseeded smoothed tap, every x87 operation rounded to binary32 (precision control 24).
fn tap_plain(x: f32) -> f32 {
    let h = |v: i32| {
        let n = v ^ v.wrapping_shl(13);
        n.wrapping_mul(n).wrapping_mul(0x3d73).wrapping_add(0xc0ae5).wrapping_mul(n).wrapping_sub(0x2df722f3) & 0x7fff_ffff
    };
    let k = 9.313225746154785e-10f32 as f64; // 0xbd3384
    let prod = |v: i32| (v as f64 * k) as f32;
    let (hi, lo, c) = (prod(h((x + 1.0) as i32)), prod(h((x - 1.0) as i32)), prod(h(x as i32)));
    ((1.0 - hi) + (1.0 - lo)) * 0.25 + (1.0 - c) * 0.5
}

fn smooth(x: f32, tap: impl Fn(i32) -> f64) -> f64 {
    let c = tap(x as i32);
    let lo = tap((x - 1.0) as i32);
    let hi = tap((x + 1.0) as i32);
    c * 0.5 + (lo + hi) * 0.25
}

/// 0xa74f10: cubic blend of four smoothed taps, direction follows the sign of `x`. For `x < 0` the blend keeps the
/// positive-direction polynomial with `t < 0` (as the executable), so it is discontinuous at integers; the camera
/// clocks never go negative.
pub fn seeded(x: f32, seed: i32) -> f32 {
    let s = if x <= 0.0 { -1.0f32 } else { 1.0 };
    let f = (x as i32) as f32;
    let h = |p: f32| smooth(p, |i| tap_seeded(i, seed));
    let (p0, p1, p2, p3) = (h(f - s), h(f), h(f + s), h(s * 2.0 + f));
    let a = p0 - p1;
    let b = (p3 - p2) - a;
    let t = (x - f) as f64;
    (t * ((p2 - p0) + ((a - b) + b * t) * t) + p1) as f32
}

/// 0x57a290: cosine blend between the unseeded smoothed taps at `trunc(x)` and its neighbour in the direction of `x`
/// (binary32 rounding after every operation).
pub fn plain(x: f32) -> f32 {
    let f = (x as i32) as f32;
    let s = if x > 0.0 { 1.0f32 } else { -1.0 };
    let mu = (1.0 - (((x - f) * 3.1415927f32) as f64).cos() as f32) * 0.5;
    (1.0 - mu) * tap_plain(f) + tap_plain(f + s) * mu
}

fn octaves(x: f32, persistence: f32, octaves: i32, lacunarity: f32, mut layer: impl FnMut(f32, i32) -> f32) -> f32 {
    let mut sum = 0.0f32;
    for i in 0..octaves - 1 {
        let freq = lacunarity.powi(i) as i32 as f32;
        sum += layer(freq * x, i) * persistence.powi(i);
    }
    sum
}

/// 0xa74ff0.
pub fn fbm_seeded(x: f32, roughness: f32, n_octaves: i32, lacunarity: f32, seed: i32) -> f32 {
    octaves(x, roughness, n_octaves, lacunarity, |p, i| seeded(p, seed.wrapping_add(i)))
}

/// 0x57a330 (lacunarity fixed to 2).
pub fn fbm_plain(x: f32, persistence: f32, n_octaves: i32) -> f32 {
    octaves(x, persistence, n_octaves, 2.0, |p, _| plain(p))
}

/// 0xa75660: the three position/rotation channels sample at `t`, `t + 20`, `t + 40`.
pub fn fbm3(t: f32, roughness: f32, n_octaves: i32, lacunarity: f32, seed: i32) -> [f32; 3] {
    [0.0, 20.0, 40.0].map(|o| fbm_seeded(t + o, roughness, n_octaves, lacunarity, seed))
}
