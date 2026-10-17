use std::rc::Rc;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ObjId(pub u32);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ClipId(pub u32);

/// A function is an `Object` whose heap cell is a function (`Vm::is_function`).
#[derive(Debug, Clone, PartialEq, Default)]
pub enum Value {
    #[default]
    Undefined,
    Null,
    Bool(bool),
    Num(f64),
    Str(Rc<str>),
    Object(ObjId),
    Clip(ClipId),
}

impl Value {
    pub fn str(s: &str) -> Value {
        Value::Str(s.into())
    }
}

/// ECMA-262 number to string with Flash's 15 significant digits.
pub fn num_to_string(n: f64) -> String {
    if n.is_nan() {
        return "NaN".into();
    }
    if n.is_infinite() {
        return if n > 0.0 { "Infinity" } else { "-Infinity" }.into();
    }
    if n == 0.0 {
        return "0".into();
    }
    let a = n.abs();
    if (1e-5..1e15).contains(&a) {
        if n.fract() == 0.0 {
            return format!("{}", n as i64);
        }
        let s = format!("{n}");
        let digits = s.bytes().filter(u8::is_ascii_digit).count();
        if digits <= 16 {
            return s;
        }
        let p = (14 - a.log10().floor() as i32).clamp(0, 20) as usize;
        let t = format!("{n:.p$}");
        return if t.contains('.') { t.trim_end_matches('0').trim_end_matches('.').to_string() } else { t };
    }
    let s = format!("{n:.14e}");
    let (m, e) = s.split_once('e').unwrap_or((&s, "0"));
    let m = if m.contains('.') { m.trim_end_matches('0').trim_end_matches('.') } else { m };
    let e: i32 = e.parse().unwrap_or(0);
    format!("{m}e{}{}", if e < 0 { '-' } else { '+' }, e.abs())
}

/// String to number as in SWF 7+: empty or non-numeric gives NaN, hex with `0x` prefix accepted.
pub fn str_to_num(s: &str) -> f64 {
    let t = s.trim_matches(|c: char| c.is_ascii_whitespace());
    if t.is_empty() {
        return f64::NAN;
    }
    let (neg, u) = match t.strip_prefix('-') {
        Some(r) => (true, r),
        None => (false, t.strip_prefix('+').unwrap_or(t)),
    };
    if let Some(h) = u.strip_prefix("0x").or_else(|| u.strip_prefix("0X")) {
        return u64::from_str_radix(h, 16).map_or(f64::NAN, |v| if neg { -(v as f64) } else { v as f64 });
    }
    if u == "Infinity" {
        return if neg { f64::NEG_INFINITY } else { f64::INFINITY };
    }
    if !u.bytes().all(|c| c.is_ascii_digit() || matches!(c, b'.' | b'e' | b'E' | b'+' | b'-')) {
        return f64::NAN;
    }
    t.parse().unwrap_or(f64::NAN)
}

pub fn to_int32(n: f64) -> i32 {
    if !n.is_finite() { 0 } else { (n.trunc() as i64) as i32 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_print_like_flash() {
        assert_eq!(num_to_string(3.0), "3");
        assert_eq!(num_to_string(-0.5), "-0.5");
        assert_eq!(num_to_string(0.1 + 0.2), "0.3");
        assert_eq!(num_to_string(1e21), "1e+21");
        assert_eq!(num_to_string(1.5e-7), "1.5e-7");
        assert_eq!(num_to_string(f64::NAN), "NaN");
        assert_eq!(num_to_string(1.0 / 3.0), "0.333333333333333");
    }

    #[test]
    fn strings_parse_like_swf7() {
        assert!(str_to_num("").is_nan());
        assert!(str_to_num("abc").is_nan());
        assert_eq!(str_to_num(" 12 "), 12.0);
        assert_eq!(str_to_num("0x1F"), 31.0);
        assert_eq!(str_to_num("-2.5e1"), -25.0);
    }
}
