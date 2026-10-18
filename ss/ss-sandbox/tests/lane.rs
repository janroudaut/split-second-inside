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
                travelled: f(&i, "ftrav"),
                start: ss_ai::racing::StartLane { distance: f(&i, "ftweak"), mode: i["mode"] },
                human: i["human"] != 0,
                flag_169f: i["f169f"] != 0,
                ..CarState::default()
            };
            let before = fol.rebuilds;
            let tg = fol.update(lane, &route, Some(&cp), &car, &FollowParams::default(), TurnSpeeds([f(&i, "fs20"), f(&i, "fs40"), f(&i, "fs60")]), LineBand { skill0: f(&i, "fband0"), skill1: f(&i, "fband1") }, f(&i, "fdesired"), &ss_ai::obstacle::Around::default());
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
    let mut n_desired = 0;
    for (t, i, o) in locate_rows("desired") {
        let p = Position { link: i["link"] as usize, lateral: f(&i, "flat"), along: f(&i, "falong") };
        same(&format!("{t} desired {i:?}"), l[&t].desired_offset(&p), &o, "fd");
        n_desired += 1;
    }
    println!("FIG locate.golden_dist={n_dist} locate.golden_search={n_search} locate.golden_near={n_near} locate.golden_far={n_far} locate.golden_global={n_global} locate.golden_desired={n_desired}");
}

thread_local! {
    static SKILLS: std::cell::RefCell<HashMap<String, f32>> = Default::default();
    static FLAGS: std::cell::RefCell<HashMap<String, (bool, bool)>> = Default::default();
}

const PLANNER: &str = include_str!("../../../specs/data/ai-golden-planner.tsv");

fn planner_rows() -> Vec<(String, String, Kv, Kv)> {
    let kv = |s: &str| -> Kv { s.split_whitespace().map(|p| { let (k, v) = p.split_once('=').unwrap(); (k.to_string(), u32::from_str_radix(v, 16).unwrap()) }).collect() };
    PLANNER
        .lines()
        .map(|l| {
            let (head, rest) = l.split_once(" in ").unwrap();
            let (i, o) = rest.split_once(" => ").unwrap();
            let mut it = head.split_whitespace();
            let kind = it.next().unwrap().to_string();
            let name = it.next().unwrap().to_string();
            let run = it.next().unwrap();
            (kind, format!("{name} {run}"), kv(i), kv(o))
        })
        .collect()
}

fn planner_from(o: &Kv) -> (ss_ai::planner::Planner, ss_ai::planner::Rng) {
    let mut p = ss_ai::planner::Planner::new();
    p.route = (0..o["nroute"]).map(|k| o[&format!("rt{k}")] as usize).collect();
    p.pos = (o["valid"] != 0).then(|| Position { link: o["link"] as usize, lateral: f(o, "flat"), along: f(o, "falong") });
    p.hyps = (0..o["nh"]).map(|k| Position { link: o[&format!("hl{k}")] as usize, lateral: f(o, &format!("hlat{k}")), along: f(o, &format!("hal{k}")) }).collect();
    p.acc = f(o, "facc");
    p.timer = f(o, "ftimer");
    p.fork = o["fork"] != 0;
    p.changed = o["chg"] != 0;
    (p, ss_ai::planner::Rng { state: o["rng"], mult: 0x01df_5e0d })
}

fn check_planner(label: &str, p: &ss_ai::planner::Planner, rng: &ss_ai::planner::Rng, o: &Kv) {
    let route: Vec<u32> = p.route.iter().map(|&s| s as u32).collect();
    let want: Vec<u32> = (0..o["nroute"]).map(|k| o[&format!("rt{k}")]).collect();
    assert_eq!(route, want, "{label}: route");
    let pos = p.pos.as_ref();
    assert_eq!(pos.is_some(), o["valid"] != 0, "{label}: valid");
    if let Some(q) = pos {
        assert_eq!((q.link as u32, q.lateral.to_bits(), q.along.to_bits()), (o["link"], o["flat"], o["falong"]), "{label}: position {:?}", q);
    }
    assert_eq!(p.hyps.len() as u32, o["nh"], "{label}: hypotheses {:?}", p.hyps);
    for (k, h) in p.hyps.iter().enumerate() {
        assert_eq!((h.link as u32, h.lateral.to_bits(), h.along.to_bits()), (o[&format!("hl{k}")], o[&format!("hlat{k}")], o[&format!("hal{k}")]), "{label}: hypothesis {k}");
    }
    assert_eq!((p.changed as u32, p.fork as u32, p.acc.to_bits(), p.timer.to_bits(), rng.state), (o["chg"], o["fork"], o["facc"], o["ftimer"], o["rng"]), "{label}: flags");
}

#[test]
fn the_route_planner_matches_the_executable() {
    let l = lanes_or_skip!();
    let (mut steps, mut inits, mut changes, mut extended) = (0, 0, 0, 0);
    let mut cur: Option<(ss_ai::planner::Planner, ss_ai::planner::Rng)> = None;
    for (kind, key, i, o) in planner_rows() {
        let track = key.split_whitespace().next().unwrap().to_string();
        let lane = &l[&track];
        if kind == "pinit" {
            SKILLS.with(|s| s.borrow_mut().insert(key.clone(), f(&i, "fskill")));
            FLAGS.with(|s| s.borrow_mut().insert(key.clone(), (i["f169d"] != 0, i["f16a0"] != 0)));
            let mut fresh = ss_ai::planner::Planner::new();
            fresh.init(lane, [f(&i, "fpx"), f(&i, "fpy"), f(&i, "fpz")], &mut ss_ai::planner::Rng::default());
            check_planner(&format!("{key} init"), &fresh, &ss_ai::planner::Rng { state: o["rng"], mult: 0x01df_5e0d }, &o);
            cur = Some(planner_from(&o));
            inits += 1;
            continue;
        }
        let (p, rng) = cur.as_mut().unwrap();
        let car = ss_ai::planner::CarInput {
            dt: f32::from_bits(0x3c88_8889),
            pos: [f(&i, "fpx"), f(&i, "fpy"), f(&i, "fpz")],
            vel: [f(&i, "fvx"), 0.0, f(&i, "fvz")],
            heading: [f(&i, "fhx"), 0.0, 1.0],
            skill: SKILLS.with(|s| *s.borrow().get(&key).unwrap()),
            flag_169d: FLAGS.with(|s| s.borrow().get(&key).unwrap().0),
            flag_16a0: FLAGS.with(|s| s.borrow().get(&key).unwrap().1),
        };
        let before = (p.route.len(), p.pos.as_ref().map(|q| q.link));
        let dbg = std::env::var("PDBG").ok().and_then(|v| v.parse::<u32>().ok()).is_some_and(|v| v == steps);
        if dbg {
            eprintln!("before: route {:?} fork {} acc {} pos {:?} hyps {:?}", p.route, p.fork, p.acc, p.pos, p.hyps);
        }
        p.update(lane, &car, rng, ss_ai::planner::Replan { skill0: 0.0, skill1: 0.0 });
        if dbg {
            eprintln!("after: route {:?} fork {} acc {} pos {:?} hyps {:?}  want {:?}", p.route, p.fork, p.acc, p.pos, p.hyps, o);
        }
        check_planner(&format!("{key} step {steps}"), p, rng, &o);
        steps += 1;
        changes += (before.1 != p.pos.as_ref().map(|q| q.link)) as u32;
        extended += (p.route.len() > before.0) as u32;
    }
    println!("FIG planner.golden_runs={inits} planner.golden_steps={steps} planner.golden_link_changes={changes} planner.golden_extensions={extended}");
}
