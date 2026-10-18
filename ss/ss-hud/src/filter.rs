//! Flash filters on a premultiplied RGBA buffer: glow, drop shadow, blur (filter kinds 2, 0, 1).
use ss_gfx_formats::Filter;

fn fixed(d: &[u8], o: usize) -> f32 {
    i32::from_le_bytes([d[o], d[o + 1], d[o + 2], d[o + 3]]) as f32 / 65536.0
}

fn box_blur(a: &mut [f32], w: usize, h: usize, bx: f32, by: f32, passes: usize) {
    let run = |a: &mut [f32], len: usize, stride: usize, count: usize, step: usize, width: f32| {
        let k = width.round().max(1.0) as usize;
        if k <= 1 {
            return;
        }
        let (lo, hi) = (k / 2, k - k / 2 - 1);
        let mut line = vec![0.0f32; len];
        for c in 0..count {
            let base = c * step;
            let mut sum = 0.0;
            for i in 0..=hi.min(len - 1) {
                sum += a[base + i * stride];
            }
            for i in 0..len {
                line[i] = sum / k as f32;
                let add = i + hi + 1;
                if add < len {
                    sum += a[base + add * stride];
                }
                if i >= lo {
                    sum -= a[base + (i - lo) * stride];
                }
            }
            for i in 0..len {
                a[base + i * stride] = line[i];
            }
        }
    };
    for _ in 0..passes.max(1) {
        run(a, w, 1, h, w, bx);
        run(a, h, w, w, 1, by);
    }
}

/// Applies `filters` in order to `buf` (`w * h` premultiplied RGBA); `sc` converts movie pixels to buffer pixels.
pub fn apply(buf: &mut [[f32; 4]], w: usize, h: usize, filters: &[Filter], sc: f32) {
    for f in filters {
        let d = &f.data;
        match (f.kind, d.len()) {
            (2, 15) | (0, 23) => {
                let shadow = f.kind == 0;
                let col = [
                    d[0] as f32 / 255.0,
                    d[1] as f32 / 255.0,
                    d[2] as f32 / 255.0,
                    d[3] as f32 / 255.0,
                ];
                let (bx, by) = (fixed(d, 4) * sc, fixed(d, 8) * sc);
                let (off, strength_at, flags_at) = if shadow {
                    ((fixed(d, 12), fixed(d, 16)), 20, 22)
                } else {
                    ((0.0, 0.0), 12, 14)
                };
                let strength =
                    u16::from_le_bytes([d[strength_at], d[strength_at + 1]]) as f32 / 256.0;
                let flags = d[flags_at];
                let (inner, knockout, composite, passes) = (
                    flags & 0x80 != 0,
                    flags & 0x40 != 0,
                    flags & 0x20 != 0,
                    (flags & 31) as usize,
                );
                if inner {
                    continue;
                }
                let (dx, dy) = if shadow {
                    (
                        (off.0.cos() * off.1 * sc).round() as i64,
                        (off.0.sin() * off.1 * sc).round() as i64,
                    )
                } else {
                    (0, 0)
                };
                let mut a: Vec<f32> = vec![0.0; w * h];
                for y in 0..h {
                    for x in 0..w {
                        let (sx, sy) = (x as i64 - dx, y as i64 - dy);
                        if sx >= 0 && sy >= 0 && (sx as usize) < w && (sy as usize) < h {
                            a[y * w + x] = buf[sy as usize * w + sx as usize][3];
                        }
                    }
                }
                box_blur(&mut a, w, h, bx, by, passes);
                for i in 0..w * h {
                    let ga = (a[i] * strength).min(1.0) * col[3];
                    let s = buf[i];
                    let g = [col[0] * ga, col[1] * ga, col[2] * ga, ga];
                    buf[i] = if knockout {
                        let k = 1.0 - s[3];
                        [g[0] * k, g[1] * k, g[2] * k, g[3] * k]
                    } else if composite {
                        [0, 1, 2, 3].map(|c| s[c] + g[c] * (1.0 - s[3]))
                    } else {
                        g
                    };
                }
            }
            (1, 9) => {
                let (bx, by, passes) = (fixed(d, 0) * sc, fixed(d, 4) * sc, (d[8] >> 3) as usize);
                for c in 0..4 {
                    let mut ch: Vec<f32> = buf.iter().map(|p| p[c]).collect();
                    box_blur(&mut ch, w, h, bx, by, passes);
                    for (p, v) in buf.iter_mut().zip(ch) {
                        p[c] = v;
                    }
                }
            }
            _ => {}
        }
    }
}

/// Largest reach in movie pixels of the filters (blur width times passes, shadow offset).
pub fn margin(filters: &[Filter]) -> f32 {
    filters
        .iter()
        .filter(|f| matches!((f.kind, f.data.len()), (2, 15) | (0, 23) | (1, 9)))
        .map(|f| {
            let d = &f.data;
            let (bx, by) = if f.kind == 1 {
                (fixed(d, 0), fixed(d, 4))
            } else {
                (fixed(d, 4), fixed(d, 8))
            };
            let dist = if f.kind == 0 { fixed(d, 16).abs() } else { 0.0 };
            bx.max(by) * 1.5 + dist + 2.0
        })
        .fold(0.0, f32::max)
}
