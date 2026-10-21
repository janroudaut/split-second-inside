//! Anti-aliased scanline coverage by signed-area accumulation, and the layered canvas the HUD draws on.

pub type P = (f32, f32);

/// Affine matrix `[a, b, c, d, tx, ty]`: `x' = a x + c y + tx`, `y' = b x + d y + ty`.
pub type Mat = [f32; 6];

pub const IDENT: Mat = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];

pub fn mul(p: &Mat, l: &Mat) -> Mat {
    [
        p[0] * l[0] + p[2] * l[1],
        p[1] * l[0] + p[3] * l[1],
        p[0] * l[2] + p[2] * l[3],
        p[1] * l[2] + p[3] * l[3],
        p[0] * l[4] + p[2] * l[5] + p[4],
        p[1] * l[4] + p[3] * l[5] + p[5],
    ]
}

pub fn apply(m: &Mat, p: P) -> P {
    (
        m[0] * p.0 + m[2] * p.1 + m[4],
        m[1] * p.0 + m[3] * p.1 + m[5],
    )
}

pub fn invert(m: &Mat) -> Option<Mat> {
    let det = m[0] * m[3] - m[1] * m[2];
    if det.abs() < 1e-12 {
        return None;
    }
    let (a, b, c, d) = (m[3] / det, -m[1] / det, -m[2] / det, m[0] / det);
    Some([a, b, c, d, -(a * m[4] + c * m[5]), -(b * m[4] + d * m[5])])
}

/// Signed-area accumulation buffer over a pixel box.
pub struct Acc {
    pub x0: i32,
    pub y0: i32,
    pub w: usize,
    pub h: usize,
    a: Vec<f32>,
}

impl Acc {
    pub fn new(x0: i32, y0: i32, w: usize, h: usize) -> Acc {
        Acc {
            x0,
            y0,
            w,
            h,
            a: vec![0.0; (w + 2) * h],
        }
    }

    pub fn line(&mut self, p0: P, p1: P) {
        let (p0, p1) = (
            (p0.0 - self.x0 as f32, p0.1 - self.y0 as f32),
            (p1.0 - self.x0 as f32, p1.1 - self.y0 as f32),
        );
        if p0.1 == p1.1
            || !(p0.0.is_finite() && p0.1.is_finite() && p1.0.is_finite() && p1.1.is_finite())
        {
            return;
        }
        let (dir, p0, p1) = if p0.1 < p1.1 {
            (1.0, p0, p1)
        } else {
            (-1.0, p1, p0)
        };
        if p1.1 <= 0.0 || p0.1 >= self.h as f32 {
            return;
        }
        let dxdy = (p1.0 - p0.0) / (p1.1 - p0.1);
        let mut x = p0.0;
        if p0.1 < 0.0 {
            x -= p0.1 * dxdy;
        }
        let wmax = self.w as f32;
        let stride = self.w + 2;
        let ys = p0.1.max(0.0) as usize;
        let ye = (p1.1.ceil() as usize).min(self.h);
        for y in ys..ye {
            let dy = ((y + 1) as f32).min(p1.1) - (y as f32).max(p0.1);
            let xn = x + dxdy * dy;
            let d = dy * dir;
            let (xa, xb) = if x < xn { (x, xn) } else { (xn, x) };
            let (xa, xb) = (xa.clamp(0.0, wmax), xb.clamp(0.0, wmax));
            let row = &mut self.a[y * stride..(y + 1) * stride];
            let x0f = xa.floor();
            let x0i = x0f as usize;
            let x1c = xb.ceil();
            let x1i = x1c as usize;
            if x1i <= x0i + 1 {
                let xmf = 0.5 * (xa + xb) - x0f;
                row[x0i] += d - d * xmf;
                row[x0i + 1] += d * xmf;
            } else {
                let s = 1.0 / (xb - xa);
                let x0r = xa - x0f;
                let a0 = 0.5 * s * (1.0 - x0r) * (1.0 - x0r);
                let x1r = xb - x1c + 1.0;
                let am = 0.5 * s * x1r * x1r;
                row[x0i] += d * a0;
                if x1i == x0i + 2 {
                    row[x0i + 1] += d * (1.0 - a0 - am);
                } else {
                    let a1 = s * (1.5 - x0r);
                    row[x0i + 1] += d * (a1 - a0);
                    for v in &mut row[x0i + 2..x1i - 1] {
                        *v += d * s;
                    }
                    let a2 = a1 + (x1i - x0i - 3) as f32 * s;
                    row[x1i - 1] += d * (1.0 - a2 - am);
                }
                row[x1i] += d * am;
            }
            x = xn;
        }
    }

    /// Coverage 0..1 per pixel (nonzero winding approximated by `min(|sum|, 1)`), row by row.
    pub fn coverage(&self) -> Vec<f32> {
        let stride = self.w + 2;
        let mut out = vec![0.0; self.w * self.h];
        for y in 0..self.h {
            let mut acc = 0.0;
            for x in 0..self.w {
                acc += self.a[y * stride + x];
                out[y * self.w + x] = acc.abs().min(1.0);
            }
        }
        out
    }
}

/// Flattens a quadratic curve to `n` segments.
pub fn quad(p0: P, c: P, p1: P, n: usize, out: &mut Vec<P>) {
    for i in 1..=n {
        let t = i as f32 / n as f32;
        let u = 1.0 - t;
        out.push((
            u * u * p0.0 + 2.0 * u * t * c.0 + t * t * p1.0,
            u * u * p0.1 + 2.0 * u * t * c.1 + t * t * p1.1,
        ));
    }
}

/// Drawing surface: a normal layer (premultiplied), an additive layer (signed) and a multiplicative layer. The blend
/// rows of docs/35 section 9 map as: Multiply to `mul`, Add and Subtract to `add`, every other mode to `over`.
pub struct Canvas {
    pub w: usize,
    pub h: usize,
    pub over: Vec<[f32; 4]>,
    pub add: Vec<[f32; 3]>,
    pub mul: Vec<[f32; 3]>,
    /// Rows `lo..hi` that [`Canvas::put`] has written; the rest is untouched.
    dirty: (usize, usize),
}

impl Canvas {
    pub fn new(w: usize, h: usize) -> Canvas {
        Canvas {
            w,
            h,
            dirty: (h, 0),
            over: vec![[0.0; 4]; w * h],
            add: vec![[0.0; 3]; w * h],
            mul: vec![[1.0; 3]; w * h],
        }
    }

    /// Back to the state of [`Canvas::new`], touching only the rows drawn since.
    pub fn clear(&mut self) {
        let (lo, hi) = (self.dirty.0 * self.w, (self.dirty.1 * self.w).min(self.w * self.h));
        if lo < hi {
            self.over[lo..hi].fill([0.0; 4]);
            self.add[lo..hi].fill([0.0; 3]);
            self.mul[lo..hi].fill([1.0; 3]);
        }
        self.dirty = (self.h, 0);
    }

    /// Draws `rgb` (straight, 0..1) with alpha `a` at pixel `i` under blend mode `mode`.
    pub fn put(&mut self, i: usize, rgb: [f32; 3], a: f32, mode: u8) {
        if a <= 0.0 {
            return;
        }
        let y = i / self.w;
        self.dirty = (self.dirty.0.min(y), self.dirty.1.max(y + 1));
        match mode {
            3 => {
                for k in 0..3 {
                    self.mul[i][k] *= 1.0 - a + a * rgb[k];
                }
            }
            8 | 9 => {
                let s = if mode == 8 { 1.0 } else { -1.0 };
                for k in 0..3 {
                    self.add[i][k] += s * rgb[k] * a;
                }
            }
            _ => {
                let d = &mut self.over[i];
                for k in 0..3 {
                    d[k] = rgb[k] * a + d[k] * (1.0 - a);
                }
                d[3] = a + d[3] * (1.0 - a);
            }
        }
    }

    /// Resolves the layers over an opaque RGBA8 backdrop in place: multiply, then normal, then add.
    pub fn resolve_onto(&self, rgba: &mut [u8]) {
        for i in 0..self.w * self.h {
            let px = &mut rgba[i * 4..i * 4 + 4];
            for k in 0..3 {
                let bg = px[k] as f32 / 255.0 * self.mul[i][k];
                let v = self.over[i][k] + bg * (1.0 - self.over[i][3]) + self.add[i][k];
                px[k] = (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
            }
            px[3] = 255;
        }
    }
}

impl Canvas {
    /// The two layers of the overlay pass as RGBA8: normal (premultiplied) and additive (positive part).
    pub fn to_overlay(&self) -> (Vec<u8>, Vec<u8>) {
        let q = |v: f32| (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
        let (mut over, mut add) = (vec![0u8; self.w * self.h * 4], vec![0u8; self.w * self.h * 4]);
        let rows = self.dirty.0 * self.w..(self.dirty.1 * self.w).min(self.w * self.h);
        if rows.start < rows.end {
            let px = rows.clone().zip(over[rows.start * 4..rows.end * 4].chunks_exact_mut(4).zip(add[rows.start * 4..rows.end * 4].chunks_exact_mut(4)));
            for (i, (d, a)) in px {
                let (o, p) = (self.over[i], self.add[i]);
                d.copy_from_slice(&[q(o[0]), q(o[1]), q(o[2]), q(o[3])]);
                a.copy_from_slice(&[q(p[0]), q(p[1]), q(p[2]), 0]);
            }
        }
        (over, add)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn square(acc: &mut Acc, x0: f32, y0: f32, x1: f32, y1: f32) {
        for (a, b) in [
            ((x0, y0), (x1, y0)),
            ((x1, y0), (x1, y1)),
            ((x1, y1), (x0, y1)),
            ((x0, y1), (x0, y0)),
        ] {
            acc.line(a, b);
        }
    }

    #[test]
    fn overlay_of_dirty_rows_matches_the_full_conversion_and_clear_resets() {
        let (w, h) = (7, 9);
        let full = |c: &Canvas| {
            let q = |v: f32| (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
            let o: Vec<u8> = c.over.iter().flat_map(|p| [q(p[0]), q(p[1]), q(p[2]), q(p[3])]).collect();
            let a: Vec<u8> = c.add.iter().flat_map(|p| [q(p[0]), q(p[1]), q(p[2]), 0]).collect();
            (o, a)
        };
        let mut c = Canvas::new(w, h);
        assert_eq!(c.to_overlay(), full(&c));
        for (i, mode) in [(3 * w + 2, 0), (5 * w + 6, 8), (6 * w, 3), (4 * w + 1, 9)] {
            c.put(i, [0.9, 0.5, 0.2], 0.7, mode);
        }
        assert_eq!(c.to_overlay(), full(&c));
        c.clear();
        assert_eq!(c.to_overlay(), full(&Canvas::new(w, h)));
        assert!(c.mul.iter().all(|m| *m == [1.0; 3]));
    }

    #[test]
    fn coverage_is_exact_for_axis_aligned_boxes() {
        let mut a = Acc::new(0, 0, 4, 4);
        square(&mut a, 1.0, 1.0, 2.5, 3.0);
        let c = a.coverage();
        assert!(
            (c[1 * 4 + 1] - 1.0).abs() < 1e-5
                && (c[2 * 4 + 2] - 0.5).abs() < 1e-5
                && c[3 * 4 + 1].abs() < 1e-5
                && c[1 * 4].abs() < 1e-5
        );
    }

    #[test]
    fn edges_outside_the_box_clip_to_full_rows() {
        let mut a = Acc::new(0, 0, 3, 3);
        square(&mut a, -5.0, -5.0, 10.0, 10.0);
        assert!(a.coverage().iter().all(|v| (*v - 1.0).abs() < 1e-5));
    }

    #[test]
    fn blend_rows() {
        let mut c = Canvas::new(1, 1);
        c.put(0, [1.0, 0.0, 0.0], 0.5, 1);
        assert_eq!(c.over[0], [0.5, 0.0, 0.0, 0.5]);
        c.put(0, [0.0, 1.0, 0.0], 0.5, 8);
        assert_eq!(c.add[0], [0.0, 0.5, 0.0]);
        c.put(0, [0.5, 0.5, 0.5], 1.0, 3);
        assert_eq!(c.mul[0], [0.5; 3]);
        let mut px = [200u8, 200, 200, 255];
        c.resolve_onto(&mut px);
        assert_eq!(px[3], 255);
    }

    #[test]
    fn invert_round_trips() {
        let m: Mat = [2.0, 0.5, -0.25, 1.5, 10.0, -4.0];
        let i = invert(&m).expect("invertible");
        let p = apply(&i, apply(&m, (3.0, 7.0)));
        assert!((p.0 - 3.0).abs() < 1e-4 && (p.1 - 7.0).abs() < 1e-4);
    }
}
