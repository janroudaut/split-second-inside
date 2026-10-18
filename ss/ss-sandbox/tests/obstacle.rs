//! The obstacle code of the follower against `tools/ai/golden_obstacle.py` on real tracks (the executable's own functions run in the interpreter):
//! the link under a point `0xa1a860`, and four updates of the follower `0x522510` with the neighbour filter `0x4bd680`, the boxes `0x529530`, the grid
//! `0x529000`, the free lanes, the side to pass, the samples moved by `0x520a30` and the yield `0x521c50` all running. Every output is compared bit for
//! bit. Skipped without the game folder.
mod common;
use ss_ai::lane::{Lane, Position};
use ss_ai::obstacle::{within_range, Around, Body, Rival, COLS, ROWS};
use ss_ai::racing::{CarState, FollowParams, Follower, LineBand, StartLane, TurnSpeeds};
use ss_assets::ark::{find, ArkSource};
use ss_level::names::{hash, LevelFile};
use std::collections::HashMap;

const DATA: &str = include_str!("../../../specs/data/ai-golden-obstacle.tsv");

type Kv = HashMap<String, u32>;

fn rows(name: &str) -> Vec<(String, Kv, Kv)> {
    let kv = |s: &str| -> Kv { s.split_whitespace().map(|p| { let (k, v) = p.split_once('=').unwrap(); (k.to_string(), u32::from_str_radix(v, 16).unwrap()) }).collect() };
    DATA.lines()
        .filter_map(|l| l.strip_prefix(name).and_then(|l| l.strip_prefix(' ')))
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

#[test]
fn the_link_under_a_point_matches_the_executable() {
    let Some(l) = lanes() else { return eprintln!("game data absent: skipped") };
    let (mut n, mut found) = (0, 0);
    for (t, i, o) in rows("locate") {
        let got = l[&t].locate_point([f(&i, "fpx"), f(&i, "fpy"), f(&i, "fpz")]);
        assert_eq!(got.map_or(u32::MAX, |x| x as u32), o["link"], "{t} {i:?}");
        n += 1;
        found += got.is_some() as u32;
    }
    println!("FIG obstacle.golden_locate={n} obstacle.golden_locate_found={found}");
    assert!(found > 20);
}

#[test]
fn the_follower_with_its_surroundings_matches_the_executable() {
    let Some(l) = lanes() else { return eprintln!("game data absent: skipped") };
    let (mut n, mut bad, mut updates, mut avoided, mut yielded, mut cleared, mut full) = (0, 0, 0, 0, 0, 0, 0);
    for (t, i, o) in rows("obst") {
        let lane = &l[&t];
        let route: Vec<usize> = (0..i["nroute"]).map(|k| i[&format!("rt{k}")] as usize).collect();
        let mut fol = Follower::default();
        let mut miss = Vec::new();
        let mut travelled = f(&i, "ftrav");
        let index = i["index"] as usize;
        for step in 0..4 {
            if step > 0 {
                travelled += f(&i, &format!("fd{step}"));
            }
            let bodies: Vec<Body> = (0..i[&format!("nb{step}")] as usize)
                .map(|k| Body {
                    id: k as u32,
                    pos: std::array::from_fn(|j| f(&i, &format!("fbp{step}_{k}{j}"))),
                    axes: std::array::from_fn(|a| std::array::from_fn(|j| f(&i, &format!("fbc{step}_{k}{a}{j}")))),
                    min: std::array::from_fn(|j| f(&i, &format!("fbl{step}_{k}{j}"))),
                    max: std::array::from_fn(|j| f(&i, &format!("fbh{step}_{k}{j}"))),
                })
                .collect();
            let rivals: Vec<Option<Rival>> = (0..8)
                .map(|k| {
                    (i[&format!("rv{k}")] != 0).then(|| {
                        let key = |p: &str| if step == 0 { format!("{p}{k}") } else { format!("{p}{k}_{step}") };
                        Rival { progress: f(&i, &key("frvp")), desired: f(&i, &key("frvd")) }
                    })
                })
                .collect();
            let cp = Position { link: i[&format!("link{step}")] as usize, lateral: f(&i, &format!("flat{step}")), along: f(&i, &format!("falong{step}")) };
            let car = CarState {
                pos: [f(&i, &format!("fpx{step}")), f(&i, &format!("fpy{step}")), f(&i, &format!("fpz{step}"))],
                heading: [f(&i, &format!("fhx{step}")), 0.0, f(&i, &format!("fhz{step}"))],
                speed: f(&i, &format!("fspeedin{step}")),
                skill: f(&i, "fskill"),
                speed_limit: f(&i, "flimit"),
                travelled,
                start: StartLane { distance: f(&i, "ftweak"), mode: i["mode"] },
                human: i["human"] != 0,
                flag_169f: i["f169f"] != 0,
                box_x: [f(&i, "fbox0"), f(&i, "fbox3")],
                box_z: [f(&i, "fbox2"), f(&i, "fbox5")],
            };
            let around = Around { bodies: &bodies, rivals: &rivals, index };
            let tg = fol.update(lane, &route, Some(&cp), &car, &FollowParams::default(), TurnSpeeds([f(&i, "fs20"), f(&i, "fs40"), f(&i, "fs60")]), LineBand { skill0: f(&i, "fband0"), skill1: f(&i, "fband1") }, f(&i, "fdesired"), &around);
            updates += 1;
            let mut chk = |name: String, got: u32, key: String| {
                if got != o[&key] {
                    miss.push(format!("step {step} {name}: {got:#x} vs {:#x}", o[&key]));
                }
            };
            let near: Vec<usize> = (0..bodies.len()).filter(|&k| within_range(car.pos, bodies[k].pos)).collect();
            chk("near".into(), near.len() as u32, format!("s{step}nn"));
            for (j, k) in near.iter().enumerate() {
                chk(format!("near {j}"), *k as u32, format!("s{step}n{j}"));
            }
            let bits = |v: f32| v.to_bits();
            chk("aim x".into(), bits(tg.aim[0]), format!("s{step}fax"));
            chk("aim y".into(), bits(tg.aim[1]), format!("s{step}fay"));
            chk("aim z".into(), bits(tg.aim[2]), format!("s{step}faz"));
            chk("speed".into(), bits(tg.speed), format!("s{step}fspeed"));
            chk("la".into(), bits(tg.lookahead), format!("s{step}fla"));
            chk("obstacle offset".into(), bits(fol.obstacle_offset()), format!("s{step}fob"));
            chk("grid full".into(), fol.grid.is_full() as u32, format!("s{step}flag"));
            for c in 0..ROWS * COLS {
                chk(format!("cell {c}"), fol.grid.cell_at(c / COLS, c % COLS).map_or(0, |x| x + 1), format!("s{step}c{c}"));
            }
            chk("listed".into(), fol.listed.len() as u32, format!("s{step}nl"));
            for (j, e) in fol.listed.iter().enumerate() {
                chk(format!("listed {j} id"), e.id, format!("s{step}l{j}id"));
                chk(format!("listed {j} side"), e.high as u32, format!("s{step}l{j}hi"));
                for k in 0..3 {
                    chk(format!("listed {j} centre {k}"), bits(e.obb.center[k]), format!("s{step}l{j}c{k}"));
                    chk(format!("listed {j} half {k}"), bits(e.obb.half[k]), format!("s{step}l{j}h{k}"));
                    for a in 0..3 {
                        chk(format!("listed {j} axis {a}{k}"), bits(e.obb.axes[a][k]), format!("s{step}l{j}a{a}{k}"));
                    }
                }
            }
            for k in 0..25 {
                let e = fol.path[k];
                for c in 0..3 {
                    chk(format!("e{k} pos{c}"), bits(e.pos[c]), format!("s{step}e{k}p{c}"));
                    chk(format!("e{k} delta{c}"), bits(e.delta[c]), format!("s{step}e{k}d{c}"));
                }
                chk(format!("e{k} speed"), bits(e.speed), format!("s{step}e{k}s"));
                chk(format!("e{k} time"), bits(e.time), format!("s{step}e{k}t"));
            }
            avoided += (fol.obstacle_offset() != -1000.0) as u32;
            cleared += (!fol.grid.is_full() && near.is_empty()) as u32;
            full += fol.grid.is_full() as u32;
            yielded += (o[&format!("s{step}nr")] > 0) as u32;
        }
        n += 1;
        if !miss.is_empty() {
            bad += 1;
            if bad <= 3 {
                eprintln!("{t} row {n}: {} mismatches, first: {:?}", miss.len(), &miss[..miss.len().min(12)]);
            }
        }
    }
    println!("FIG obstacle.golden_follow={n} obstacle.golden_follow_updates={updates} obstacle.golden_follow_offsets={avoided} obstacle.golden_follow_yields={yielded} obstacle.golden_follow_full={full} obstacle.golden_follow_cleared={cleared} obstacle.golden_follow_bad={bad}");
    assert_eq!(bad, 0);
}
