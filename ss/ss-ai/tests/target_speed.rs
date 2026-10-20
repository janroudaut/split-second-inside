//! The path from the follower's destination speed to the pedals against vectors from `tools/ai/golden_target.py` (the interpreter run on the
//! executable bytes): `0x5204c0` then the whole control step `0x524ac0`, and the action arbitration `0xabdd50`; every output is compared bit for bit.
use ss_ai::actions::{drift_priority, hold_formation_priority, select, FOLLOW_PRIORITY};
use ss_ai::control::{DriveInput, DriveTarget, Driver};
use ss_ai::racing::{CarState, Follower, FollowParams};
use std::collections::HashMap;

const DATA: &str = include_str!("../../../specs/data/ai-golden-target.tsv");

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
fn destination_speed_reaches_the_pedals_unscaled() {
    let rs = rows("chain");
    assert!(rs.len() >= 120);
    for (i, o) in &rs {
        let mut follower = Follower::default();
        follower.path[4].speed = f(i, "fpspeed");
        let params = FollowParams::default();
        let dest = follower.dest_speed(&CarState { skill: f(i, "fskill"), ..Default::default() }, &params);
        assert_eq!(dest.to_bits(), o["fdest"], "dest {dest} vs {}", f(o, "fdest"));
        let mut hist = [0.0; 10];
        for (k, h) in hist.iter_mut().enumerate() {
            *h = f(i, &format!("fh{k}"));
        }
        let input = DriveInput {
            dt: f(i, "fdt"),
            pos: [f(i, "fposx"), f(i, "fposz")],
            heading: [f(i, "fhx"), f(i, "fhz")],
            yaw_rate: f(i, "fyaw"),
            speed: f(i, "fspeed"),
            forward: f(i, "ffwd"),
            speed_limit: f(i, "flimit"),
            is_human: i["ihuman"] == 1,
            flag_169c: i["ic169c"] == 1,
        };
        let target = DriveTarget { pos: [f(i, "ftx"), f(i, "ftz")], dest_speed: dest, controls_override: (i["iover"] == 1).then(|| (f(i, "fot"), f(i, "fob"))) };
        let c = Driver::with_history(hist).drive(&input, &target, f(i, "fprev"));
        let got = (c.brake.to_bits(), c.throttle.to_bits(), c.steer.to_bits(), c.flag_cd as u32);
        assert_eq!(got, (o["fbrake"], o["fthrottle"], o["fsteer"], o["ocd"]), "{c:?} vs {:?}", (f(o, "fbrake"), f(o, "fthrottle"), f(o, "fsteer"), o["ocd"]));
    }
}

#[test]
fn action_arbitration_matches_the_executable() {
    let rs = rows("select");
    assert!(rs.len() >= 120);
    for (i, o) in &rs {
        let prios: Vec<f32> = (0..i["icount"])
            .map(|k| match i[&format!("ik{k}")] {
                0 => FOLLOW_PRIORITY,
                1 => hold_formation_priority(i["idbg"] == 1, i["ihold"] == 1),
                _ => drift_priority(i["idrift"] == 1, i["iblocked"] == 1).expect("rows keep the drift line out"),
            })
            .collect();
        let got = select(&prios).map_or(u32::MAX, |k| k as u32);
        assert_eq!(got, o["ipick"], "{prios:?}");
    }
}
