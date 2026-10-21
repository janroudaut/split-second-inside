//! The visibility queries of the AI respot gate against the original bytes (`tools/modes/golden_a38.py`, `specs/data/modes-golden-{arrival,nearplayer}.tsv`).
use ss_modes::wreck::*;
use std::collections::HashMap;

type Map = HashMap<String, u32>;

fn rows(text: &str) -> Vec<(Map, Map)> {
    let kv = |s: &str| -> Map { s.split_whitespace().map(|t| t.split_once('=').map(|(k, v)| (k.to_string(), u32::from_str_radix(v, 16).unwrap())).unwrap()).collect() };
    text.lines().map(|l| l.strip_prefix("in ").unwrap().split_once(" => ").map(|(i, o)| (kv(i), kv(o))).unwrap()).collect()
}

fn f(m: &Map, k: &str) -> f32 {
    f32::from_bits(m[k])
}

fn v3(m: &Map, k: &str) -> [f32; 3] {
    std::array::from_fn(|a| f(m, &format!("{k}{a}")))
}

fn close(a: f32, b: f32) -> bool {
    (a - b).abs() <= 1e-5 * b.abs().max(1.0)
}

#[test]
fn arrival_matches_the_original() {
    let (mut flagged, mut seen, mut idle) = (0, 0, 0);
    for (n, (i, o)) in rows(include_str!("../../../specs/data/modes-golden-arrival.tsv")).iter().enumerate() {
        let viewers: Vec<Viewer> = (0..i["icount"]).filter(|k| i[&format!("ihuman{k}")] != 0).map(|k| Viewer { pos: v3(i, &format!("fpos{k}")), vel: v3(i, &format!("fvel{k}")), dir: v3(i, &format!("fdir{k}")) }).collect();
        let a = arrival(&viewers, v3(i, "fp"));
        flagged += a.approaching as usize;
        seen += (a.view < 1.0) as usize;
        idle += (a.view == 10.0) as usize;
        assert_eq!(a.approaching as u32, o["iflag"], "row {n}");
        assert!(close(a.view, f(o, "fview")) && close(a.seconds, f(o, "fsec")), "row {n}: {a:?} vs {} {}", f(o, "fview"), f(o, "fsec"));
    }
    assert!(flagged > 100 && seen > 30 && idle > 5, "{flagged} {seen} {idle}");
}

#[test]
fn near_player_matches_the_original() {
    let mut near = 0;
    for (n, (i, o)) in rows(include_str!("../../../specs/data/modes-golden-nearplayer.tsv")).iter().enumerate() {
        let movers: Vec<Mover> = (0..i["icount"]).map(|k| Mover { pos: v3(i, &format!("fpos{k}")), vel: v3(i, &format!("fvel{k}")), state: i[&format!("istate{k}")] }).collect();
        let got = near_player(&movers, i["iown"] as usize, v3(i, "fp"), v3(i, "fh"), f(i, "fspeed"), f(i, "fmin"), f(i, "farc"));
        near += got as usize;
        assert_eq!(got as u32, o["inear"], "row {n}");
    }
    assert!(near > 20, "{near}");
}

#[test]
fn an_idle_human_never_holds_an_ai_car_back() {
    let idle = [Viewer { pos: [0.0; 3], vel: [0.0; 3], dir: [0.0, 0.0, 1.0] }];
    let a = arrival(&idle, [0.0, 0.0, 30.0]);
    assert_eq!((a.view, a.approaching, a.seconds), (10.0, false, 10.0));
}
