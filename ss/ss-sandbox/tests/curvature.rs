//! The curvature of the lane ahead of a respot point (`ss_ai::curvature`) against `tools/ai/golden_curvature.py`: the executable's `0xa1c650`, `0xa1c780`, `0x439210`
//! (through `0x49ca80`) and `0xa1d460` run in the interpreter over the object graph of real `.lip` files. Skipped without the game folder.
mod common;
use ss_ai::curvature::{projection, Curvature};
use ss_ai::lane::Lane;
use ss_assets::ark::{find, ArkSource};
use ss_level::names::{hash, LevelFile};
use std::collections::HashMap;

const DATA: &str = include_str!("../../../specs/data/ai-golden-curvature.tsv");
const NONE: u32 = 0xFFFF_FFFF;

type Kv = HashMap<String, u32>;

fn rows(kind: &str) -> Vec<(String, Kv, Kv)> {
    let kv = |s: &str| -> Kv { s.split_whitespace().map(|p| { let (k, v) = p.split_once('=').unwrap(); (k.to_string(), u32::from_str_radix(v, 16).unwrap()) }).collect() };
    DATA.lines()
        .filter_map(|l| l.strip_prefix(kind).and_then(|l| l.strip_prefix(' ')))
        .map(|l| {
            let (track, rest) = l.split_once(" in ").unwrap();
            let (i, o) = rest.split_once(" => ").unwrap();
            (track.to_string(), kv(i), kv(o))
        })
        .collect()
}

fn f(m: &Kv, k: &str) -> f32 {
    f32::from_bits(m[k])
}

fn lanes() -> Option<HashMap<String, Lane>> {
    let data = common::game_data()?;
    let mut out = HashMap::new();
    for (name, main, _s, _t) in common::levels(&data) {
        for sub in "abcd".chars() {
            let Some(e) = find(main.entries(), hash(&LevelFile::TrackLip(sub).path(&name))) else { continue };
            let lip = ss_level::track::parse_lip(&main.read(e).unwrap()).unwrap();
            out.insert(format!("{name}_{sub}"), ss_sandbox::lane::lane_from_lip(&lip));
        }
    }
    Some(out)
}

macro_rules! lanes_or_skip {
    () => {
        match lanes() {
            Some(l) => l,
            None => return eprintln!("game data absent: skipped"),
        }
    };
}

#[test]
fn the_centre_line_tangent_matches_the_executable() {
    let lanes = lanes_or_skip!();
    let rs = rows("tan");
    assert!(rs.len() >= 400);
    for (n, (track, i, o)) in rs.iter().enumerate() {
        let t = lanes[track].tangent(i["ilink"] as usize, f(i, "ft"));
        assert_eq!([t[0].to_bits(), t[1].to_bits()], [o["fx"], o["fz"]], "row {n} {track}: {t:?}");
    }
}

#[test]
fn the_walk_along_the_lane_matches_the_executable() {
    let lanes = lanes_or_skip!();
    let rs = rows("walk");
    assert!(rs.len() >= 400);
    let (mut forks, mut crossed) = (0, 0);
    for (n, (track, i, o)) in rs.iter().enumerate() {
        let lane = &lanes[track];
        let got = lane.walk_on(i["ilink"] as usize, f(i, "ft"), f(i, "fd"));
        let (l, t) = got.map_or((NONE, 0.0), |(l, t)| (l as u32, t));
        assert_eq!((l, t.to_bits()), (o["olink"], o["ft2"]), "row {n} {track}");
        crossed += (l != i["ilink"]) as usize;
        forks += lane.links[i["ilink"] as usize].next.len().min(2) / 2;
    }
    assert!(crossed > 100 && forks > 2, "{crossed} {forks}");
}

#[test]
fn the_curvature_matches_the_executable() {
    let lanes = lanes_or_skip!();
    let rs = rows("curv");
    assert!(rs.len() >= 400);
    let mut bent = 0;
    for (n, (track, i, o)) in rs.iter().enumerate() {
        let c = Curvature { dist: [f(i, "fd0"), f(i, "fd1"), f(i, "fd2")], weight: [f(i, "fw0"), f(i, "fw1"), f(i, "fw2")] };
        let got = lanes[track].curvature(i["ilink"] as usize, f(i, "ft"), &c).unwrap();
        bent += (got > 0.05) as usize;
        assert_eq!(got.to_bits(), o["fc"], "row {n} {track}: {got} vs {}", f(o, "fc"));
    }
    assert!(bent > 100, "{bent}");
}

#[test]
fn the_projection_matches_the_executable() {
    for (n, (_t, i, o)) in rows("proj").iter().enumerate() {
        let v = |k: &str| [f(i, &format!("{k}0")), f(i, &format!("{k}1")), f(i, &format!("{k}2"))];
        assert_eq!(projection(v("fa"), v("fb"), v("fp")).to_bits(), o["ft"], "row {n}");
    }
}

#[test]
fn the_respot_speed_of_an_ai_car_matches_the_executable() {
    let lanes = lanes_or_skip!();
    let rs = rows("aisp");
    assert!(rs.len() >= 400);
    let (mut node_word, mut over, mut curved, mut straight) = (0, 0, 0, 0);
    for (n, (track, i, o)) in rs.iter().enumerate() {
        let lane = &lanes[track];
        let link = i["ilink"] as usize;
        let curve = ss_ai::Curve::new((0..10).map(|k| f(i, &format!("fs{k}"))).collect(), 1.0, 1.0);
        let curvature = Curvature { dist: [f(i, "fd0"), f(i, "fd1"), f(i, "fd2")], weight: [f(i, "fw0"), f(i, "fw1"), f(i, "fw2")] };
        let rule = ss_ai::curvature::AiSpeed { curvature, curve: &curve, top_mph: f(i, "ftop") };
        let got = rule.speed(lane, link, [f(i, "fp0"), f(i, "fp1"), f(i, "fp2")]);
        let node = &lane.nodes[lane.links[link].start];
        node_word += (node.respot_speed <= 1.0 && lane.links[link].start != 0 && node.ai_respot_mph > 0.0) as usize;
        over += (node.respot_speed > 1.0) as usize;
        let top = f(i, "ftop") * 0.447_04;
        curved += (got < top * 0.9) as usize;
        straight += (got > top * 0.99) as usize;
        assert_eq!(got.to_bits(), o["fspeed"], "row {n} {track}: {got} vs {}", f(o, "fspeed"));
    }
    assert!(node_word > 20 && over > 0 && curved > 100 && straight > 5, "{node_word} {over} {curved} {straight}");
}
