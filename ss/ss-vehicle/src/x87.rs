//! The x87 transcendental instructions the executable uses, as pure integer-exact-free Rust (double-double, no libm).
//!
//! The process runs the x87 unit in 24-bit precision (Direct3D 9, no `FPU_PRESERVE`), but `fsin`, `fcos`, `fptan`, `fpatan` and
//! `f2xm1` ignore the precision field: they leave a 64-bit-mantissa value on the stack, and the next `fmul`/`fadd`
//! rounds *that* to 24 bits. Rounding the transcendental to `f32` first (what libm ports do) differs from the
//! original in about one `sin(x) * k` out of four. `X80` models a stack value; arithmetic rounds to 24 bits.

#[derive(Clone, Copy, Debug)]
struct Dd {
    hi: f64,
    lo: f64,
}

fn two_sum(a: f64, b: f64) -> Dd {
    let s = a + b;
    let bb = s - a;
    Dd { hi: s, lo: (a - (s - bb)) + (b - bb) }
}

fn quick(a: f64, b: f64) -> Dd {
    let s = a + b;
    Dd { hi: s, lo: b - (s - a) }
}

fn two_prod(a: f64, b: f64) -> Dd {
    let p = a * b;
    Dd { hi: p, lo: a.mul_add(b, -p) }
}

impl Dd {
    const ZERO: Dd = Dd { hi: 0.0, lo: 0.0 };
    fn of(x: f64) -> Dd {
        Dd { hi: x, lo: 0.0 }
    }
    fn neg(self) -> Dd {
        Dd { hi: -self.hi, lo: -self.lo }
    }
    fn add(self, o: Dd) -> Dd {
        let s = two_sum(self.hi, o.hi);
        let t = two_sum(self.lo, o.lo);
        let u = quick(s.hi, s.lo + t.hi);
        quick(u.hi, u.lo + t.lo)
    }
    fn sub(self, o: Dd) -> Dd {
        self.add(o.neg())
    }
    fn mul(self, o: Dd) -> Dd {
        let p = two_prod(self.hi, o.hi);
        quick(p.hi, p.lo + (self.hi * o.lo + self.lo * o.hi))
    }
    fn div(self, o: Dd) -> Dd {
        let q1 = self.hi / o.hi;
        let r = self.sub(o.mul(Dd::of(q1)));
        let q2 = r.hi / o.hi;
        let r = r.sub(o.mul(Dd::of(q2)));
        let q3 = r.hi / o.hi;
        quick(q1, q2).add(Dd::of(q3))
    }
    fn div_int(self, k: f64) -> Dd {
        self.div(Dd::of(k))
    }
}

const PIO2_CHUNKS: [f64; 2] = [1.5707963267341256, 6.077100506303966e-11];
const TWO_OVER_PI: f64 = 0.6366197723675814;
const PI: Dd = Dd { hi: 3.141592653589793, lo: 1.2246467991473532e-16 };
const LN2: Dd = Dd { hi: 0.6931471805599453, lo: 2.3190468138462996e-17 };
const LOG2E: Dd = Dd { hi: 1.4426950408889634, lo: 2.0355273740931033e-17 };
const REDUCE_LIMIT: f64 = 1_048_576.0;

/// `(sin r, cos r)` for `|r| <= pi/4` by Taylor series (relative error about 2^-100).
fn sincos_small(r: Dd) -> (Dd, Dd) {
    let r2 = r.mul(r);
    let (mut s, mut c) = (r, Dd::of(1.0));
    let (mut ts, mut tc) = (r, Dd::of(1.0));
    for k in 1..=17 {
        let n = (2 * k) as f64;
        tc = tc.mul(r2).div_int(-(n - 1.0) * n);
        ts = ts.mul(r2).div_int(-n * (n + 1.0));
        c = c.add(tc);
        s = s.add(ts);
    }
    (s, c)
}

fn sincos(x: f64) -> (Dd, Dd) {
    if x.abs() >= REDUCE_LIMIT {
        // ponytail: libm beyond 2^20 rad (the hardware's own 66-bit pi reduction is wrong there anyway); add if a caller reaches it.
        return (Dd::of(x.sin()), Dd::of(x.cos()));
    }
    let n = (x * TWO_OVER_PI).round();
    let mut r = Dd::of(x);
    for p in PIO2_CHUNKS {
        r = r.add(two_prod(-n, p));
    }
    let (s, c) = sincos_small(r);
    match (n as i64).rem_euclid(4) {
        0 => (s, c),
        1 => (c, s.neg()),
        2 => (s.neg(), c.neg()),
        _ => (c.neg(), s),
    }
}

/// `v` rounded to a 64-bit mantissa (nearest even).
fn round64(v: Dd) -> Dd {
    if v.hi == 0.0 || !v.hi.is_finite() {
        return v;
    }
    let v = quick(v.hi, v.lo);
    let mut e = ((v.hi.abs().to_bits() >> 52) as i32) - 1023;
    if v.hi.abs().to_bits() << 12 == 0 && v.lo != 0.0 && (v.lo < 0.0) != (v.hi < 0.0) {
        e -= 1;
    }
    let q = 2f64.powi(e - 63);
    quick(v.hi, (v.lo / q).round_ties_even() * q)
}

/// `atan2` to about 1e-15 from `+ - * / sqrt` only (the Newton step in `X80::atan2` does the rest), so no libm sits on the path.
fn atan2_seed(y: f64, x: f64) -> f64 {
    const PI: f64 = std::f64::consts::PI;
    if x == 0.0 && y == 0.0 {
        return if x.is_sign_negative() { PI.copysign(y) } else { y };
    }
    let (ay, ax) = (y.abs(), x.abs());
    let (num, den, swap) = if ay <= ax { (ay, ax, false) } else { (ax, ay, true) };
    let mut t = num / den;
    t /= 1.0 + (1.0 + t * t).sqrt();
    t /= 1.0 + (1.0 + t * t).sqrt();
    let t2 = t * t;
    let mut series = 0.0;
    for k in (0..12).rev() {
        series = series * -t2 + 1.0 / (2 * k + 1) as f64;
    }
    let mut a = 4.0 * t * series;
    if swap {
        a = PI / 2.0 - a;
    }
    if x < 0.0 {
        a = PI - a;
    }
    a.copysign(y)
}

/// A value on the x87 stack: a 64-bit mantissa held as a double-double.
#[derive(Clone, Copy, Debug)]
pub struct X80(Dd);

fn dd_to_f32(v: Dd) -> f32 {
    let f = v.hi as f32;
    let d = v.hi - f as f64;
    if !f.is_finite() || d == 0.0 || v.lo == 0.0 {
        return f;
    }
    let toward = if d > 0.0 { f.next_up() } else { f.next_down() };
    if d.abs() == (toward as f64 - f as f64).abs() * 0.5 && (v.lo > 0.0) == (d > 0.0) {
        toward
    } else {
        f
    }
}

impl X80 {
    pub fn from_f32(x: f32) -> X80 {
        X80(Dd::of(x as f64))
    }
    pub fn from_f64(x: f64) -> X80 {
        X80(Dd::of(x))
    }
    /// `fstp dword`.
    pub fn to_f32(self) -> f32 {
        dd_to_f32(self.0)
    }
    pub fn to_f64(self) -> f64 {
        self.0.hi + self.0.lo
    }
    pub fn neg(self) -> X80 {
        X80(self.0.neg())
    }
    pub fn abs(self) -> X80 {
        if self.0.hi < 0.0 { self.neg() } else { self }
    }
    fn r24(v: Dd) -> X80 {
        X80::from_f32(dd_to_f32(v))
    }
    pub fn add(self, o: X80) -> X80 {
        X80::r24(self.0.add(o.0))
    }
    pub fn sub(self, o: X80) -> X80 {
        X80::r24(self.0.sub(o.0))
    }
    pub fn mul(self, o: X80) -> X80 {
        X80::r24(self.0.mul(o.0))
    }
    pub fn div(self, o: X80) -> X80 {
        X80::r24(self.0.div(o.0))
    }
    /// `fcom`-style ordering of two stack values (`None` for NaN).
    pub fn partial_cmp(self, o: X80) -> Option<std::cmp::Ordering> {
        self.0.hi.partial_cmp(&o.0.hi).map(|c| if c.is_eq() { self.0.lo.partial_cmp(&o.0.lo).unwrap_or(c) } else { c })
    }
    pub fn gt(self, o: X80) -> bool {
        self.partial_cmp(o) == Some(std::cmp::Ordering::Greater)
    }
    pub fn lt(self, o: X80) -> bool {
        self.partial_cmp(o) == Some(std::cmp::Ordering::Less)
    }

    pub fn sin(self) -> X80 {
        if !self.0.hi.is_finite() {
            return X80(Dd::of(f64::NAN));
        }
        if self.0.hi == 0.0 {
            return self;
        }
        X80(round64(sincos(self.to_f64()).0))
    }
    pub fn cos(self) -> X80 {
        if !self.0.hi.is_finite() {
            return X80(Dd::of(f64::NAN));
        }
        X80(round64(sincos(self.to_f64()).1))
    }
    /// `fptan` (the pushed 1.0 is the caller's).
    pub fn tan(self) -> X80 {
        let (s, c) = sincos(self.to_f64());
        X80(round64(s.div(c)))
    }
    /// `fpatan` with `self` = st(1) = y and `x` = st(0).
    pub fn atan2(self, x: X80) -> X80 {
        let (y, xv) = (self.0, x.0);
        let (yf, xf) = (y.hi, xv.hi);
        let special = yf == 0.0 || xf == 0.0 || !yf.is_finite() || !xf.is_finite();
        let a0 = atan2_seed(yf, xf);
        if special {
            let r = if yf == 0.0 && xf.is_sign_negative() {
                PI.mul(Dd::of(if yf.is_sign_negative() { -1.0 } else { 1.0 }))
            } else if xf == 0.0 && yf != 0.0 {
                Dd { hi: PI.hi * 0.5, lo: PI.lo * 0.5 }.mul(Dd::of(yf.signum()))
            } else if yf == 0.0 {
                Dd::of(yf)
            } else {
                Dd::of(a0)
            };
            return X80(round64(r));
        }
        let (s, c) = sincos(a0);
        let num = y.mul(c).sub(xv.mul(s));
        let den = xv.mul(c).add(y.mul(s));
        X80(round64(Dd::of(a0).add(num.div(den))))
    }
    /// `f2xm1`: `2^x - 1` for `|x| <= 1`.
    pub fn f2xm1(self) -> X80 {
        let y = self.0.mul(LN2);
        let (mut sum, mut term) = (Dd::ZERO, Dd::of(1.0));
        for k in 1..=34 {
            term = term.mul(y).div_int(k as f64);
            sum = sum.add(term);
        }
        X80(round64(sum))
    }
    /// `fldl2e`.
    pub fn log2e() -> X80 {
        X80(round64(LOG2E))
    }
    /// `frndint` (round to nearest even).
    pub fn rndint(self) -> X80 {
        X80(Dd::of(self.to_f64().round_ties_even()))
    }
    /// `fscale` by the integer in st(1) (exact; no overflow handling).
    pub fn scale(self, n: X80) -> X80 {
        X80(Dd { hi: self.0.hi * 2f64.powi(n.to_f64() as i32), lo: self.0.lo * 2f64.powi(n.to_f64() as i32) })
    }
}

impl Dd {
    fn sqrt(self) -> Dd {
        if self.hi <= 0.0 {
            return Dd::of(self.hi.sqrt());
        }
        let s0 = self.hi.sqrt();
        let r = self.sub(two_prod(s0, s0));
        quick(s0, r.hi / (2.0 * s0))
    }
}

/// CRT `acos` (`0x757e40`) on a machine with SSE2 and the default control words: the double-precision routine `0x765200` returns a
/// binary64 on the x87 stack. Computed here as `atan2(sqrt((1 + x)(1 - x)), x)` in double-double and rounded to binary64.
pub fn acos(x: f32) -> X80 {
    let xd = x as f64;
    let sq = two_prod(1.0 + xd, 1.0 - xd).sqrt();
    let a = X80(sq).atan2(X80::from_f32(x));
    X80(Dd::of(a.0.hi + a.0.lo))
}

/// CRT `asin` (`0x758980`, SSE2 routine `0x766500`): the same shape as [`acos`] without the `fxch`, `fpatan(x, sqrt((1 + x)(1 - x)))`.
pub fn asin(x: f32) -> X80 {
    let xd = x as f64;
    let sq = two_prod(1.0 + xd, 1.0 - xd).sqrt();
    let a = X80::from_f32(x).atan2(X80(sq));
    X80(Dd::of(a.0.hi + a.0.lo))
}

/// `acos(x) * 57.295776` (`fmul` by the constant at `0xbb8da0`, rounded to 24 bits): the angle the callers keep.
pub fn acos_deg(x: f32) -> f32 {
    acos(x).mul(X80::from_f32(57.295776)).to_f32()
}

/// `cos(rad) > v` and `cos(rad) < v` as `fcos` + `fcompi` decide them: the cosine is compared before any rounding.
pub fn cos_gt(rad: f32, v: f32) -> bool {
    X80::from_f32(rad).cos().gt(X80::from_f32(v))
}

pub fn cos_lt(rad: f32, v: f32) -> bool {
    X80::from_f32(rad).cos().lt(X80::from_f32(v))
}

/// `sin(h) * k` with the sine still on the stack when `fmul` rounds it (`0x667af0`).
pub fn sin_mul(h: f32, k: f32) -> f32 {
    X80::from_f32(k).mul(X80::from_f32(h).sin()).to_f32()
}

pub fn sin(x: f32) -> f32 {
    X80::from_f32(x).sin().to_f32()
}

pub fn cos(x: f32) -> f32 {
    X80::from_f32(x).cos().to_f32()
}

/// `atan2(y, x) * 57.295776`: `fpatan` then `fmul` by `0xbb8da0`.
pub fn atan2_deg(y: f32, x: f32) -> f32 {
    X80::from_f32(y).atan2(X80::from_f32(x)).mul(X80::from_f32(57.295776)).to_f32()
}

/// `x * log2(e)` rounded to 24 bits, then `2^that`: the `exp` sequence of `0x8d3170` (`fldl2e fmul frndint f2xm1 fld1 faddp fscale`).
pub fn exp(arg: f32) -> f32 {
    let t = X80::from_f32(arg).mul(X80::log2e());
    let n = t.rndint();
    let f = t.sub(n);
    f.f2xm1().add(X80::from_f32(1.0)).scale(n).to_f32()
}

#[cfg(test)]
mod tests {
    use super::*;

    const GOLDEN: &str = include_str!("../../../specs/data/x87-golden.tsv");

    fn f(h: &str) -> f32 {
        f32::from_bits(u32::from_str_radix(h, 16).unwrap())
    }

    /// 64-bit mantissa and sign/exponent word of an extended value held as a double-double.
    fn ext_bits(v: X80) -> (u64, u16) {
        let (hi, lo) = (v.0.hi, v.0.lo);
        if hi == 0.0 {
            return (0, if hi.is_sign_negative() { 0x8000 } else { 0 });
        }
        let e = ((hi.abs().to_bits() >> 52) as i32) - 1023;
        let e = if hi.abs().to_bits() << 12 == 0 && lo != 0.0 && (lo < 0.0) != (hi < 0.0) { e - 1 } else { e };
        let q = 2f64.powi(e - 63);
        let m = ((hi.abs() / q) as i128 + (lo * hi.signum() / q) as i128) as u64;
        (m, ((e + 16383) as u16) | if hi < 0.0 { 0x8000 } else { 0 })
    }

    /// Against the hardware (Intel 12th gen) vectors: every result agrees once rounded to `f32`; the 64-bit values differ by a few
    /// units of the last place (the hardware is not correctly rounded; a larger gap appears near multiples of pi).
    #[test]
    fn transcendentals_match_hardware() {
        let mut bad = std::collections::BTreeMap::<&str, (u32, u32)>::new();
        let mut max_ulp = 0i128;
        for l in GOLDEN.lines() {
            let w: Vec<&str> = l.split_whitespace().collect();
            let op = w[0];
            let (got, want): (Option<(u64, u16)>, Option<(u64, u16)>) = match op {
                "sin" | "cos" | "tan" | "f2xm1" => {
                    let a = X80::from_f32(f(w[1]));
                    let r = match op {
                        "sin" => a.sin(),
                        "cos" => a.cos(),
                        "tan" => a.tan(),
                        _ => a.f2xm1(),
                    };
                    (Some(ext_bits(r)), Some((u64::from_str_radix(w[3], 16).unwrap(), u16::from_str_radix(w[4], 16).unwrap())))
                }
                "atan2" => {
                    let r = X80::from_f32(f(w[1])).atan2(X80::from_f32(f(w[2])));
                    (Some(ext_bits(r)), Some((u64::from_str_radix(w[4], 16).unwrap(), u16::from_str_radix(w[5], 16).unwrap())))
                }
                _ => continue,
            };
            let e = bad.entry(op).or_default();
            e.0 += 1;
            let (g, w) = (got.unwrap(), want.unwrap());
            if g != w {
                e.1 += 1;
                max_ulp = max_ulp.max(if g.1 == w.1 { (g.0 as i128 - w.0 as i128).abs() } else { 1 << 62 });
            }
            let f32_of = |(m, ex): (u64, u16)| (m as f32) * 2f32.powi((ex & 0x7fff) as i32 - 16383 - 63) * if ex & 0x8000 != 0 { -1.0 } else { 1.0 };
            assert!(f32_of(g) == f32_of(w) || (f32_of(g) == 0.0 && f32_of(w) == 0.0), "{l}: {} vs {}", f32_of(g), f32_of(w));
        }
        println!("{bad:?} max 64-bit ulp {max_ulp}");
        assert!(max_ulp <= 1 << 12, "{bad:?} {max_ulp}");
    }

    /// The x87 branch of the CRT `acos` (`0x757e98`), taken only without SSE2 or with non-default control words.
    fn x87_acos_x87_path(x: f32) -> f32 {
        let (a, b) = (1.0 + x, 1.0 - x);
        X80::from_f32((a * b).sqrt()).atan2(X80::from_f32(x)).mul(X80::from_f32(57.295776)).to_f32()
    }

    /// The SSE2 `acos` (`0x765200`) is a binary64 routine good to about an ulp: ours is the correctly rounded value.
    #[test]
    fn acos_is_the_binary64_value() {
        let mut worst = 0u64;
        for i in 0..20000 {
            let x = (i as f32 / 10000.0) - 1.0;
            let (got, want) = (acos(x).to_f64(), (x as f64).acos());
            worst = worst.max(got.to_bits().abs_diff(want.to_bits()));
        }
        assert!(worst <= 1, "{worst} ulp");
    }

    #[test]
    fn asin_is_the_binary64_value() {
        let mut worst = 0u64;
        for i in 0..20000 {
            let x = (i as f32 / 10000.0) - 1.0;
            let (got, want) = (asin(x).to_f64(), (x as f64).asin());
            worst = worst.max(got.to_bits().abs_diff(want.to_bits()));
        }
        assert!(worst <= 1, "{worst} ulp");
    }

    #[test]
    fn chains_match_hardware() {
        let (mut n, mut bad) = (0, 0);
        for l in GOLDEN.lines() {
            let w: Vec<&str> = l.split_whitespace().collect();
            let (got, want) = match w[0] {
                "acosdeg" => (x87_acos_x87_path(f(w[1])), f(w[3])),
                "exp" => (exp(f(w[1])), f(w[3])),
                _ => continue,
            };
            n += 1;
            if got.to_bits() != want.to_bits() {
                bad += 1;
            }
        }
        assert_eq!(bad, 0, "{bad} of {n}");
    }
}
