//! The link search of the respot (`ss_ai::respot`) against `tools/ai/golden_respot.py`: the executable's functions `0x4496a0`, `0x44aa60`, `0x44b400`, `0x44b5a0`,
//! `0x449a10` and `0x44ac20` run in the interpreter over the object graph of real `.lip` files, every output compared bit for bit. Skipped without the game folder.
mod common;
use ss_ai::lane::Lane;
use ss_ai::respot::{choose, slot, Probe};
use ss_assets::ark::{find, ArkSource};
use ss_level::names::{hash, LevelFile};
use std::collections::HashMap;

const DATA: &str = include_str!("../../../specs/data/ai-golden-respot.tsv");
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

/// The lanes keyed `<level>_<sub>`; the tracks of the golden file only.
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

fn mix(a: u32, b: u32) -> u32 {
    let mut x = a.wrapping_mul(0x9E37_79B1).wrapping_add(b.wrapping_mul(0x85EB_CA6B)).wrapping_add(0x27D4_EB2F);
    x ^= x >> 15;
    x = x.wrapping_mul(0x2C1B_3C6D);
    x ^= x >> 12;
    x
}

/// The section extras the golden generator writes for `(seed, pct)`.
fn pattern(lane: &mut Lane, seed: u32, pct: u32) {
    for (s, sec) in lane.sections.iter_mut().enumerate() {
        let v = mix(seed, s as u32);
        let f0 = if v % 100 >= pct { 1.0f32 } else { [0.0, 0.005, 0.0005, 0.0][(v >> 8 & 3) as usize] };
        sec.extra[0] = f0.to_bits();
        sec.extra[3] = (sec.extra[3] & !0xff00) | (u32::from((v >> 16) % 3 == 0) << 8);
    }
}

fn link_or_none(l: Option<usize>) -> u32 {
    l.map_or(NONE, |l| l as u32)
}

#[test]
fn the_walks_to_an_open_link_that_allows_a_respot_match_the_executable() {
    let lanes = lanes_or_skip!();
    let rs = rows("opn");
    assert!(rs.len() > 300, "{}", rs.len());
    for (track, i, o) in &rs {
        let mut lane = lanes[track].clone();
        pattern(&mut lane, i["iseed"], i["ipct"]);
        let l = i["ilink"] as usize;
        assert_eq!(u32::from(lane.link_ok(l)), o["ook"], "{track} {l} link_ok");
        assert_eq!(link_or_none(lane.find_open(l, false, false)), o["ofo0"], "{track} {i:?} find_open(0,0)");
        assert_eq!(link_or_none(lane.find_open(l, true, false)), o["ofo1"], "{track} {i:?} find_open(1,0)");
        assert_eq!(link_or_none(lane.find_open(l, true, true)), o["ofo2"], "{track} {i:?} find_open(1,1)");
        assert_eq!(link_or_none(lane.walk(l)), o["owalk"], "{track} {i:?} walk");
        assert_eq!(link_or_none(lane.open_link(l)), o["oopn"], "{track} {i:?} open_link");
    }
}

fn cars_of(i: &Kv) -> Vec<[f32; 3]> {
    (0..i["icars"] as usize).map(|c| [f(i, &format!("fq{c}0")), f(i, &format!("fq{c}1")), f(i, &format!("fq{c}2"))]).collect()
}

#[test]
fn the_lateral_slot_on_a_link_matches_the_executable() {
    let lanes = lanes_or_skip!();
    let rs = rows("slot");
    assert!(rs.len() > 300, "{}", rs.len());
    let (mut taken, mut moved) = (0, 0);
    for (track, i, o) in &rs {
        let lane = &lanes[track];
        let crash = [f(i, "fc0"), f(i, "fc1"), f(i, "fc2")];
        let cars = cars_of(i);
        let got = slot(lane, i["iown"] as usize, i["ilink"] as usize, f(i, "fa"), crash, &cars);
        assert_eq!(u32::from(got.is_some()), o["ook"], "{track} {i:?}");
        if let Some(p) = got {
            for k in 0..3 {
                assert_eq!(p[k].to_bits(), o[&format!("fo{k}")], "{track} {i:?} axis {k}: {p:?}");
            }
            if !cars.is_empty() {
                moved += 1;
            }
        } else {
            taken += 1;
        }
    }
    println!("FIG respot.slot_rows={} slot_none={taken} slot_with_cars={moved}", rs.len());
}

struct Hooked;

fn ground_of(p: [f32; 3]) -> Option<(f32, [f32; 3])> {
    let h = mix(mix(p[0].to_bits(), p[1].to_bits()), p[2].to_bits());
    if h % 5 == 0 {
        return None;
    }
    let y = (f64::from(p[1]) - 0.5 + f64::from(h >> 8 & 0xFF) / 255.0) as f32;
    let n = [((h >> 4 & 0xFF) as f32 - 128.0) / 1024.0, (0.9 + f64::from(h >> 20 & 0xF) / 160.0) as f32, ((h >> 12 & 0xFF) as f32 - 128.0) / 1024.0];
    Some((y, n))
}

impl Probe for Hooked {
    fn ground(&self, p: [f32; 3]) -> Option<(f32, [f32; 3])> {
        ground_of(p)
    }
    fn clear(&self, link: usize, p: [f32; 3], _dir: [f32; 3]) -> bool {
        mix(link as u32, mix(p[0].to_bits(), p[2].to_bits())) % 3 == 0
    }
}

#[test]
fn the_candidate_loop_of_the_link_search_matches_the_executable() {
    let lanes = lanes_or_skip!();
    let rs = rows("choose");
    assert!(rs.len() > 300, "{}", rs.len());
    let (mut none, mut far) = (0, 0);
    for (track, i, o) in &rs {
        let mut lane = lanes[track].clone();
        pattern(&mut lane, i["iseed"], i["ipct"]);
        let crash = [f(i, "fc0"), f(i, "fc1"), f(i, "fc2")];
        let got = choose(&lane, &Hooked, i["iown"] as usize, i["ilink"] as usize, crash, &cars_of(i));
        assert_eq!(link_or_none(got.map(|g| g.link)), o["olink"], "{track} {i:?}");
        if let Some(g) = got {
            for k in 0..3 {
                assert_eq!(g.pos[k].to_bits(), o[&format!("fo{k}")], "{track} {i:?} axis {k}: {:?}", g.pos);
            }
            assert_eq!(g.moved.to_bits(), o["fmoved"], "{track} {i:?} moved");
            if g.moved > 0.0 {
                far += 1;
            }
        } else {
            none += 1;
        }
    }
    println!("FIG respot.choose_rows={} none={none} walked_on={far}", rs.len());
}
