//! The lane geometry of `ss_ai::lane` against `tools/ai/golden_lane.py` (the executable's own functions run in the interpreter on the
//! object graph of real `.lip` files): every output is compared bit for bit. Skipped without the game folder.
mod common;
use ss_ai::lane::{rotate, Lane, Position};
use ss_assets::ark::{find, ArkSource};
use ss_level::names::{hash, LevelFile};
use std::collections::HashMap;

const DATA: &str = include_str!("../../../specs/data/ai-golden-lane.tsv");

type Kv = HashMap<String, u32>;

fn rows(name: &str) -> Vec<(String, Kv, Kv)> {
    let kv = |s: &str| -> Kv { s.split_whitespace().map(|p| { let (k, v) = p.split_once('=').unwrap(); (k.to_string(), u32::from_str_radix(v, 16).unwrap()) }).collect() };
    DATA.lines()
        .filter_map(|l| l.strip_prefix(name).and_then(|l| l.strip_prefix(' ')))
        .map(|l| {
            let (track, rest) = match l.split_once(" in ") { Some((t, r)) if !t.is_empty() => (t.to_string(), r), _ => (String::new(), l.strip_prefix("in ").unwrap_or(l)) };
            let (i, o) = rest.split_once(" => ").unwrap();
            (track, kv(i), kv(o))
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

#[test]
fn the_rotation_of_a_node_quaternion_matches_the_executable_bit_for_bit() {
    let rs = rows("rot");
    assert!(rs.len() >= 100);
    for (_, i, o) in &rs {
        let got = rotate([f(i, "fq0"), f(i, "fq1"), f(i, "fq2"), f(i, "fq3")], [f(i, "fv0"), f(i, "fv1"), f(i, "fv2")]);
        for k in 0..3 {
            assert_eq!(got[k].to_bits(), o[&format!("fr{k}")], "{got:?} vs {:?}", [f(o, "fr0"), f(o, "fr1"), f(o, "fr2")]);
        }
    }
}

macro_rules! lanes_or_skip {
    () => {
        match lanes() {
            Some(l) => l,
            None => return eprintln!("game data absent: skipped"),
        }
    };
}

fn same(label: &str, got: f32, want: &Kv, key: &str) {
    assert_eq!(got.to_bits(), want[key], "{label}: {got} vs {}", f(want, key));
}

#[test]
fn lane_accessors_match_the_executable() {
    let l = lanes_or_skip!();
    let (mut n_world, mut n_plane, mut n_len, mut n_node, mut n_off) = (0, 0, 0, 0, 0);
    for (t, i, o) in rows("world") {
        let lane = &l[&t];
        let p = Position { link: i["link"] as usize, lateral: f(&i, "flat"), along: f(&i, "falong") };
        let w = lane.world(&p);
        for (k, key) in ["fx", "fy", "fz"].iter().enumerate() {
            same(&format!("{t} world {i:?}"), w[k], &o, key);
        }
        n_world += 1;
    }
    for (t, i, o) in rows("plane") {
        let lane = &l[&t];
        let pt = [f(&i, "fpx"), f(&i, "fpy"), f(&i, "fpz")];
        same(&format!("{t} along"), lane.along(i["link"] as usize, pt), &o, "falong");
        same(&format!("{t} lateral"), lane.lateral(i["link"] as usize, pt), &o, "flat");
        n_plane += 1;
    }
    for (t, i, o) in rows("len") {
        let lane = &l[&t];
        same(&format!("{t} len"), lane.length_at(i["link"] as usize, f(&i, "flat")), &o, "flen");
        same(&format!("{t} rest"), lane.rest_of_section(i["link"] as usize, f(&i, "flat")), &o, "frest");
        n_len += 1;
    }
    for (t, i, o) in rows("node") {
        let node = &l[&t].nodes[i["node"] as usize];
        for (k, p) in [node.edge(-0.5), node.edge(0.5), node.racing_point()].iter().enumerate() {
            for j in 0..3 {
                same(&format!("{t} node {i:?} out{k}{j}"), p[j], &o, &format!("fo{k}{j}"));
            }
        }
        same(&format!("{t} frac"), node.racing_fraction(), &o, "ffrac");
        n_node += 1;
    }
    for (t, i, o) in rows("offset") {
        let lane = &l[&t];
        let mut p = Position { link: i["link"] as usize, lateral: f(&i, "flat"), along: f(&i, "falong") };
        same(&format!("{t} offset_m"), lane.offset_m(&p), &o, "fom");
        lane.set_offset(&mut p, f(&i, "fblend"), f(&i, "foff"));
        same(&format!("{t} set_offset"), p.lateral, &o, "fnewlat");
        n_off += 1;
    }
    println!("FIG lane.golden_world={n_world} lane.golden_plane={n_plane} lane.golden_len={n_len} lane.golden_node={n_node} lane.golden_offset={n_off}");
}

#[test]
fn advancing_along_a_route_matches_the_executable() {
    let l = lanes_or_skip!();
    let (mut n, mut crossed) = (0, 0);
    for (t, i, o) in rows("adv") {
        let lane = &l[&t];
        let route: Vec<usize> = (0..i["nroute"]).map(|k| i[&format!("rt{k}")] as usize).collect();
        let mut p = Position { link: i["link"] as usize, lateral: f(&i, "flat"), along: f(&i, "falong") };
        let sec0 = lane.links[p.link].section;
        lane.advance(&mut p, f(&i, "fd"), &route);
        crossed += (lane.links[p.link].section != sec0) as u32;
        assert_eq!(p.link as u32, o["olink"], "{t} {i:?}");
        same(&format!("{t} adv lat {i:?}"), p.lateral, &o, "flat");
        same(&format!("{t} adv along {i:?}"), p.along, &o, "falong");
        n += 1;
    }
    println!("FIG lane.golden_advance={n} lane.golden_advance_crossed={crossed}");
}

const FOLLOW: &str = include_str!("../../../specs/data/ai-golden-follow.tsv");

fn follow_rows() -> Vec<(String, Kv, Kv)> {
    let kv = |s: &str| -> Kv { s.split_whitespace().map(|p| { let (k, v) = p.split_once('=').unwrap(); (k.to_string(), u32::from_str_radix(v, 16).unwrap()) }).collect() };
    FOLLOW
        .lines()
        .filter_map(|l| l.strip_prefix("follow "))
        .map(|l| {
            let (track, rest) = l.split_once(" in ").unwrap();
            let (i, o) = rest.split_once(" => ").unwrap();
            (track.to_string(), kv(i), kv(o))
        })
        .collect()
}

#[test]
fn the_follower_update_matches_the_executable() {
    use ss_ai::racing::{CarState, FollowParams, Follower, LineBand, TurnSpeeds};
    let l = lanes_or_skip!();
    let (mut n, mut bad, mut updates, mut rebuilds) = (0, 0, 0, 0);
    for (t, i, o) in follow_rows() {
        let lane = &l[&t];
        let route: Vec<usize> = (0..i["nroute"]).map(|k| i[&format!("rt{k}")] as usize).collect();
        let mut fol = Follower::default();
        let mut miss = Vec::new();
        for step in 0..4 {
            let cp = Position { link: i[&format!("link{step}")] as usize, lateral: f(&i, &format!("flat{step}")), along: f(&i, &format!("falong{step}")) };
            let car = CarState {
                pos: [f(&i, &format!("fpx{step}")), f(&i, &format!("fpy{step}")), f(&i, &format!("fpz{step}"))],
                heading: [f(&i, &format!("fhx{step}")), 0.0, f(&i, &format!("fhz{step}"))],
                speed: f(&i, &format!("fspeedin{step}")),
                skill: f(&i, "fskill"),
                speed_limit: f(&i, "flimit"),
                human: i["human"] != 0,
                flag_169f: i["f169f"] != 0,
            };
            let before = fol.rebuilds;
            let tg = fol.update(lane, &route, Some(&cp), &car, &FollowParams::default(), TurnSpeeds([f(&i, "fs20"), f(&i, "fs40"), f(&i, "fs60")]), LineBand { skill0: f(&i, "fband0"), skill1: f(&i, "fband1") }, f(&i, "fdesired"));
            rebuilds += (fol.rebuilds != before) as u32;
            updates += 1;
            let mut chk = |name: String, got: f32, key: String| {
                if got.to_bits() != o[&key] {
                    miss.push(format!("step {step} {name}: {got} vs {}", f(&o, &key)));
                }
            };
            chk("aim x".into(), tg.aim[0], format!("s{step}fax"));
            chk("aim y".into(), tg.aim[1], format!("s{step}fay"));
            chk("aim z".into(), tg.aim[2], format!("s{step}faz"));
            chk("speed".into(), tg.speed, format!("s{step}fspeed"));
            chk("la".into(), tg.lookahead, format!("s{step}fla"));
            for k in 0..25 {
                let e = fol.path[k];
                for c in 0..3 {
                    chk(format!("e{k} pos{c}"), e.pos[c], format!("s{step}e{k}p{c}"));
                    chk(format!("e{k} delta{c}"), e.delta[c], format!("s{step}e{k}d{c}"));
                }
                chk(format!("e{k} speed"), e.speed, format!("s{step}e{k}s"));
                chk(format!("e{k} time"), e.time, format!("s{step}e{k}t"));
            }
        }
        n += 1;
        if !miss.is_empty() {
            bad += 1;
            if bad <= 3 {
                eprintln!("{t} row {n}: {} mismatches, first: {:?}", miss.len(), &miss[..miss.len().min(12)]);
            }
        }
    }
    println!("FIG lane.golden_follow={n} lane.golden_follow_updates={updates} lane.golden_follow_rebuilds={rebuilds} lane.golden_follow_bad={bad}");
    assert_eq!(bad, 0);
}

const LOCATE: &str = include_str!("../../../specs/data/ai-golden-locate.tsv");

fn locate_rows(name: &str) -> Vec<(String, Kv, Kv)> {
    let kv = |s: &str| -> Kv { s.split_whitespace().map(|p| { let (k, v) = p.split_once('=').unwrap(); (k.to_string(), u32::from_str_radix(v, 16).unwrap()) }).collect() };
    LOCATE
        .lines()
        .filter_map(|l| l.strip_prefix(name).and_then(|l| l.strip_prefix(' ')))
        .map(|l| {
            let (t, rest) = l.split_once(" in ").unwrap();
            let (i, o) = rest.split_once(" => ").unwrap();
            (t.to_string(), kv(i), kv(o))
        })
        .collect()
}

fn idx(v: Option<usize>) -> u32 {
    v.map_or(u32::MAX, |x| x as u32)
}

#[test]
fn the_car_locator_matches_the_executable() {
    let l = lanes_or_skip!();
    let pt = |i: &Kv| [f(i, "fpx"), f(i, "fpy"), f(i, "fpz")];
    let (mut n_dist, mut n_search, mut n_near, mut n_far, mut n_global) = (0, 0, 0, 0, 0);
    for (t, i, o) in locate_rows("dist") {
        same(&format!("{t} dist {i:?}"), l[&t].dist2(i["link"] as usize, pt(&i)), &o, "fd");
        n_dist += 1;
    }
    for (t, i, o) in locate_rows("search") {
        let (near, far) = l[&t].search(pt(&i), f(&i, "fr"), f(&i, "fvgap"), i["flag"] != 0);
        assert_eq!((idx(near), idx(far)), (o["near"], o["far"]), "{t} search {i:?}");
        n_search += 1;
        n_near += near.is_some() as u32;
        n_far += far.is_some() as u32;
    }
    for (t, i, o) in locate_rows("global") {
        let (link, d) = l[&t].nearest(pt(&i));
        assert_eq!(idx(link), o["link"], "{t} global {i:?}");
        same(&format!("{t} global d"), d, &o, "fd");
        n_global += 1;
    }
    println!("FIG locate.golden_dist={n_dist} locate.golden_search={n_search} locate.golden_near={n_near} locate.golden_far={n_far} locate.golden_global={n_global}");
}
