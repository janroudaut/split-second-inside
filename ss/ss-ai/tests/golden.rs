//! The control chain against vectors produced by `tools/ai/golden_control.py` (the interpreter run on the executable bytes):
//! `0x5243e0` steering demand, `0x524710` pedals, `0x524870` PI steering; every output is compared bit for bit.
use ss_ai::control::{DriveInput, DriveTarget, Driver};
use std::collections::HashMap;

const DATA: &str = include_str!("../../../specs/data/ai-golden-control.tsv");

type Row = (HashMap<String, u32>, HashMap<String, u32>);

fn rows(name: &str) -> Vec<Row> {
    let kv = |s: &str| -> HashMap<String, u32> { s.split_whitespace().map(|p| { let (k, v) = p.split_once('=').unwrap(); (k.to_string(), u32::from_str_radix(v, 16).unwrap()) }).collect() };
    DATA.lines()
        .filter_map(|l| l.strip_prefix(name).and_then(|l| l.strip_prefix(" in ")))
        .map(|l| { let (i, o) = l.split_once(" => ").unwrap(); (kv(i), kv(o)) })
        .collect()
}

fn f(m: &HashMap<String, u32>, k: &str) -> f32 {
    f32::from_bits(m[k])
}

#[test]
fn steering_demand_matches_the_executable() {
    let rs = rows("demand");
    assert!(rs.len() >= 60);
    for (i, o) in &rs {
        let input = DriveInput { pos: [f(i, "fposx"), f(i, "fposz")], heading: [f(i, "fhx"), f(i, "fhz")], ..Default::default() };
        let target = DriveTarget { pos: [f(i, "ftx"), f(i, "ftz")], ..Default::default() };
        let got = Driver::default().steering_demand(&input, &target);
        assert_eq!(got.to_bits(), o["fdemand"], "{got} vs {}", f(o, "fdemand"));
    }
}

#[test]
fn pedals_match_the_executable() {
    let rs = rows("pedals");
    assert!(rs.len() >= 60);
    for (i, o) in &rs {
        let input = DriveInput { speed: f(i, "fspeed"), forward: f(i, "ffwd"), speed_limit: f(i, "flimit"), ..Default::default() };
        let target = DriveTarget { dest_speed: f(i, "fdest"), controls_override: (i["over"] == 1).then(|| (f(i, "fot"), f(i, "fob"))), ..Default::default() };
        let (t, b) = Driver::default().pedals(&input, &target);
        assert_eq!((t.to_bits(), b.to_bits()), (o["fthrottle"], o["fbrake"]), "{t} {b} vs {} {}", f(o, "fthrottle"), f(o, "fbrake"));
    }
}

#[test]
fn pi_steering_matches_the_executable_over_three_calls() {
    let rs = rows("pi");
    assert!(rs.len() >= 60);
    for (i, o) in &rs {
        let mut h = [0.0; 10];
        for (k, x) in h.iter_mut().enumerate() {
            *x = f(i, &format!("fh{k}"));
        }
        let mut d = Driver::with_history(h);
        d.tweaks.ki = f(i, "fki");
        for s in 0..3 {
            let input = DriveInput { dt: f(i, &format!("fdt{s}")), pos: [f(i, &format!("fpx{s}")), f(i, &format!("fpz{s}"))], heading: [f(i, &format!("fhx{s}")), f(i, &format!("fhz{s}"))], yaw_rate: f(i, &format!("fyaw{s}")), ..Default::default() };
            let target = DriveTarget { pos: [f(i, &format!("ftx{s}")), f(i, &format!("ftz{s}"))], ..Default::default() };
            let got = d.pi_steer(&input, &target, f(i, &format!("fdem{s}")));
            assert_eq!(got.to_bits(), o[&format!("fout{s}")], "call {s}: {got} vs {}", f(o, &format!("fout{s}")));
        }
    }
}
