//! The curve evaluator `0x579220` and the engine speed factor of `0x4bee50` against vectors from `tools/vehicle/golden_aifactor.py`
//! (the interpreter run on the executable bytes); every output is compared bit for bit.
use ss_ai::curve::Curve;
use ss_ai::difficulty_gen::DifficultySetting;
use std::collections::HashMap;

type Row = (HashMap<String, u32>, HashMap<String, u32>);

fn rows(text: &str) -> Vec<Row> {
    let kv = |s: &str| -> HashMap<String, u32> { s.split_whitespace().map(|p| { let (k, v) = p.split_once('=').unwrap(); (k.to_string(), u32::from_str_radix(v, 16).unwrap()) }).collect() };
    text.lines().map(|l| { let (i, o) = l.strip_prefix("in ").unwrap().split_once(" => ").unwrap(); (kv(i), kv(o)) }).collect()
}

fn f(m: &HashMap<String, u32>, k: &str) -> f32 {
    f32::from_bits(m[k])
}

fn curve(i: &HashMap<String, u32>) -> Curve {
    Curve::new((0..i["isamples"]).map(|j| f(i, &format!("fs{j}"))).collect(), f(i, "fxmax"), f(i, "fscale"))
}

#[test]
fn curve_evaluator_matches_the_executable() {
    let rs = rows(include_str!("../../../specs/data/vehicle-golden-ai-curve.tsv"));
    assert!(rs.len() >= 400);
    for (i, o) in &rs {
        let got = curve(i).eval(f(i, "fx"));
        assert_eq!(got.to_bits(), o["ofactor"], "{got} vs {}", f(o, "ofactor"));
    }
}

#[test]
fn engine_speed_factor_matches_the_executable() {
    let rs = rows(include_str!("../../../specs/data/vehicle-golden-ai-speed-factor.tsv"));
    assert!(rs.len() >= 600);
    for (i, o) in &rs {
        let setting = DifficultySetting { speed_multiplier: curve(i), ..Default::default() };
        let over = (i["icomp"] == 1).then(|| f(i, "fcomp"));
        let got = setting.engine_speed_factor(f(i, "fskill"), i["ihuman"] == 1, i["iskillone"] == 1, over);
        assert_eq!(got.to_bits(), o["ofactor"], "{got} vs {}", f(o, "ofactor"));
    }
}
