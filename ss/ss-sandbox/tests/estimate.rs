//! The powerplay target estimator `ss_powerplay::estimate` against `tools/ai/golden_estimate.py` (the executable's `0x448fe0` and its callees run in the
//! interpreter over the AI track of real `.lip` files): every output is compared bit for bit. Skipped without the game folder.
mod common;
use ss_ai::lane::Lane;
use ss_assets::ark::{find, ArkSource};
use ss_level::names::{hash, LevelFile};
use ss_powerplay::estimate::{self, Car, Obb, Zone};
use std::collections::HashMap;

const DATA: &str = include_str!("../../../specs/data/powerplay-golden-estimate.tsv");
const UNSET: u32 = 0xDEAD_BEEF;

type Kv = HashMap<String, u32>;

fn rows(name: &str) -> Vec<(String, Kv, Kv)> {
    let kv = |s: &str| -> Kv { s.split_whitespace().map(|p| { let (k, v) = p.split_once('=').unwrap(); (k.to_string(), u32::from_str_radix(v, 16).unwrap()) }).collect() };
    DATA.lines()
        .filter_map(|l| l.strip_prefix(name).and_then(|l| l.strip_prefix(' ')))
        .map(|l| {
            let (head, rest) = l.split_once(" in ").unwrap();
            let (i, o) = rest.split_once(" => ").unwrap();
            (head.to_string(), kv(i), kv(o))
        })
        .collect()
}

fn f(m: &Kv, k: &str) -> f32 {
    f32::from_bits(m[k])
}

fn v3(m: &Kv, p: &str) -> [f32; 3] {
    [f(m, &format!("{p}0")), f(m, &format!("{p}1")), f(m, &format!("{p}2"))]
}

fn same(label: &str, got: f32, want: &Kv, key: &str) {
    assert_eq!(got.to_bits(), want[key], "{label}: {got} vs {}", f(want, key));
}

/// The sections the row closes (weight word 0 of the section extra = 0.0).
fn close<'a>(lane: &'a mut Lane, i: &Kv) -> &'a Lane {
    for k in 0..i["ncl"] as usize {
        lane.sections[i[&format!("cl{k}")] as usize].extra[0] = 0.0f32.to_bits();
    }
    lane
}

fn reopen(lane: &mut Lane, i: &Kv) {
    for k in 0..i["ncl"] as usize {
        lane.sections[i[&format!("cl{k}")] as usize].extra[0] = 1.0f32.to_bits();
    }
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

#[test]
fn the_leaves_match_the_executable_bit_for_bit() {
    let (mut n_norm, mut n_cp, mut n_sph, mut n_box, mut hit_sph, mut hit_box) = (0, 0, 0, 0, 0, 0);
    for (_, i, o) in rows("norm") {
        let got = estimate::normalize(v3(&i, "fv"));
        for k in 0..3 {
            same("norm", got[k], &o, &format!("fo{k}"));
        }
        n_norm += 1;
    }
    for (_, i, o) in rows("cp") {
        let (t, p) = estimate::closest(v3(&i, "fa"), v3(&i, "fb"), v3(&i, "fc"));
        same("cp t", t, &o, "ft");
        for k in 0..3 {
            same("cp", p[k], &o, &format!("fo{k}"));
        }
        n_cp += 1;
    }
    for (_, i, o) in rows("sph") {
        let r = estimate::sweep_sphere(v3(&i, "fs"), v3(&i, "fd"), v3(&i, "fc"), f(&i, "frad"));
        assert_eq!(r.is_some() as u32, o["ret"], "sph {i:?}");
        if let Some((a, b)) = r {
            same("sph enter", a, &o, "o0");
            same("sph leave", b, &o, "o1");
            hit_sph += 1;
        }
        n_sph += 1;
    }
    for (_, i, o) in rows("box") {
        let rot = [0, 1, 2].map(|a| [0, 1, 2].map(|b| f(&i, &format!("fr{a}{b}"))));
        let b = Obb { centre: v3(&i, "fc"), rows: rot, ext: v3(&i, "fe") };
        let r = estimate::sweep_box(v3(&i, "fs"), v3(&i, "fd"), &b);
        assert_eq!(r.is_some() as u32, o["ret"], "box {i:?}");
        if let Some((a, l)) = r {
            same("box enter", a, &o, "o0");
            match l {
                Some(l) => same("box leave", l, &o, "o1"),
                None => assert_eq!(o["o1"], UNSET),
            }
            hit_box += 1;
        }
        n_box += 1;
    }
    println!("FIG estimate.norm={n_norm} estimate.closest={n_cp} estimate.sphere={n_sph} estimate.sphere_hits={hit_sph} estimate.box={n_box} estimate.box_hits={hit_box}");
}

#[test]
fn the_route_advance_matches_the_executable() {
    let Some(mut l) = lanes() else { return eprintln!("game data absent: skipped") };
    let (mut n, mut moved) = (0, 0);
    for (t, i, o) in rows("adv") {
        let lane = close(l.get_mut(&t).unwrap(), &i);
        let link = i["link"] as usize;
        let c = [f(&i, "fc0"), f(&i, "fc1"), f(&i, "fc2"), f(&i, "fc3")];
        let (p, out) = estimate::advance(lane, v3(&i, "fp"), link, f(&i, "flat"), f(&i, "ft"), f(&i, "fv"), f(&i, "fvt"), c);
        for k in 0..3 {
            same(&format!("{t} adv {i:?}"), p[k], &o, &format!("fo{k}"));
        }
        assert_eq!(out as u32, o["olink"], "{t} {i:?}");
        moved += (out != link) as u32;
        n += 1;
        reopen(l.get_mut(&t).unwrap(), &i);
    }
    println!("FIG estimate.advance={n} estimate.advance_links_crossed={moved}");
}

#[test]
fn the_estimator_matches_the_executable() {
    let Some(mut l) = lanes() else { return eprintln!("game data absent: skipped") };
    let (mut n, mut hits) = (0, 0);
    for (t, i, o) in rows("est") {
        let lane = close(l.get_mut(&t).unwrap(), &i);
        let car = Car { pos: v3(&i, "fp"), link: i["link"] as usize, speed: f(&i, "fspeed"), target_speed: f(&i, "fa4"), margin: f(&i, "fa5") };
        let zones: Vec<Zone> = (0..i["count"] as usize)
            .map(|z| Zone {
                start: f(&i, &format!("fts{z}")),
                end: f(&i, &format!("fte{z}")),
                centre: v3(&i, &format!("fc{z}_")),
                rot: [0, 1, 2].map(|a| [0, 1, 2].map(|b| f(&i, &format!("fr{z}_{a}{b}")))),
                ext: v3(&i, &format!("fe{z}_")),
                is_box: i[&format!("box{z}")] != 0,
                radius: f(&i, &format!("frad{z}")),
            })
            .collect();
        let r = estimate::estimate(lane, &car, &zones);
        match r {
            None => {
                assert_eq!(o["ret"], 0xFFFF_FFFF, "{t} {i:?}");
                assert_eq!((o["o8"], o["o9"]), (UNSET, UNSET));
            }
            Some(h) => {
                assert_eq!(h.index as u32, o["ret"], "{t} {i:?}");
                if i["n8"] == 0 {
                    same("out", h.out, &o, "o8");
                }
                if i["n9"] == 0 {
                    same("weight", h.weight, &o, "o9");
                }
                hits += 1;
            }
        }
        n += 1;
        reopen(l.get_mut(&t).unwrap(), &i);
    }
    println!("FIG estimate.estimator={n} estimate.estimator_hits={hits}");
}
