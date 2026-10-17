//! Reader for the golden vectors of `specs/data/vehicle-golden-*.tsv` (produced by `tools/vehicle/golden.py` from the
//! original bytes). Test-only.

use std::collections::HashMap;

pub struct Row {
    pub inp: HashMap<String, u32>,
    pub out: HashMap<String, u32>,
}

pub fn parse(text: &str) -> Vec<Row> {
    let kv = |s: &str| -> HashMap<String, u32> {
        s.split_whitespace()
            .map(|t| {
                let (k, v) = t.split_once('=').unwrap();
                (k.to_string(), u32::from_str_radix(v, 16).unwrap())
            })
            .collect()
    };
    text.lines()
        .map(|l| {
            let (i, o) = l.strip_prefix("in ").unwrap().split_once(" => ").unwrap();
            Row { inp: kv(i), out: kv(o) }
        })
        .collect()
}

impl Row {
    pub fn f(m: &HashMap<String, u32>, k: &str) -> f32 {
        f32::from_bits(*m.get(k).unwrap_or_else(|| panic!("missing {k}")))
    }
    pub fn i(m: &HashMap<String, u32>, k: &str) -> u32 {
        *m.get(k).unwrap_or_else(|| panic!("missing {k}"))
    }
    pub fn fv<const N: usize>(m: &HashMap<String, u32>, k: &str) -> [f32; N] {
        std::array::from_fn(|j| Self::f(m, &format!("{k}.{j}")))
    }
    pub fn iv<const N: usize>(m: &HashMap<String, u32>, k: &str) -> [u32; N] {
        std::array::from_fn(|j| Self::i(m, &format!("{k}.{j}")))
    }
}

/// Bit-exact comparison, or within `ulps` units in the last place for results that cross a libm call.
pub fn close(a: f32, b: f32, ulps: u32) -> bool {
    if a == b || (a.is_nan() && b.is_nan()) {
        return true;
    }
    let (x, y) = (a.to_bits() as i64, b.to_bits() as i64);
    (a.is_sign_negative() == b.is_sign_negative()) && (x - y).unsigned_abs() <= ulps as u64
}
