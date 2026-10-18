//! The obstacle leaves against `tools/ai/golden_obstacle.py` (the executable's own functions run in the interpreter): the swept box `0x578450`, the
//! grid cell `0x528cb0`, the side to pass `0x528d10`, the free lanes `0x5292e0`, the candidate list `0x520cb0` and the players ahead `0x520b50`;
//! every output is compared bit for bit.
use ss_ai::obstacle::{insert_candidate, pick_rivals, sweep, Grid, Obb, Rival, COLS, ROWS};
use std::collections::HashMap;

const DATA: &str = include_str!("../../../specs/data/ai-golden-obstacle.tsv");

type Kv = HashMap<String, u32>;

fn rows(name: &str) -> Vec<(Kv, Kv)> {
    let kv = |s: &str| -> Kv { s.split_whitespace().map(|p| { let (k, v) = p.split_once('=').unwrap(); (k.to_string(), u32::from_str_radix(v, 16).unwrap()) }).collect() };
    DATA.lines()
        .filter_map(|l| l.strip_prefix(name).and_then(|l| l.strip_prefix(" in ")))
        .map(|l| { let (i, o) = l.split_once(" => ").unwrap(); (kv(i), kv(o)) })
        .collect()
}

fn f(m: &Kv, k: &str) -> f32 {
    f32::from_bits(m[k])
}

fn grid(i: &Kv) -> Grid {
    Grid::with_cells((0..ROWS * COLS).map(|k| Some(i[&format!("c{k}")]).filter(|&v| v != 0)).collect(), i["full"] != 0)
}

#[test]
fn the_swept_box_matches_the_executable() {
    let rs = rows("sweep");
    assert!(rs.len() >= 400);
    let (mut inside, mut miss, mut hit) = (0, 0, 0);
    for (i, o) in &rs {
        let b = Obb {
            center: [f(i, "fc0"), f(i, "fc1"), f(i, "fc2")],
            axes: std::array::from_fn(|k| std::array::from_fn(|j| f(i, &format!("fa{k}{j}")))),
            half: [f(i, "fh0"), f(i, "fh1"), f(i, "fh2")],
        };
        let got = sweep(&b, [f(i, "fp0"), f(i, "fp1"), f(i, "fp2")], [f(i, "fd0"), f(i, "fd1"), f(i, "fd2")]);
        assert_eq!(got.to_bits(), o["ft"], "{got} vs {}", f(o, "ft"));
        match got {
            t if t == ss_ai::obstacle::MISS => miss += 1,
            t if t == 0.0 => inside += 1,
            _ => hit += 1,
        }
    }
    println!("FIG obstacle.golden_sweep={} obstacle.golden_sweep_inside={inside} obstacle.golden_sweep_hit={hit} obstacle.golden_sweep_miss={miss}", rs.len());
    assert!(inside > 5 && hit > 20 && miss > 20);
}

#[test]
fn the_grid_leaves_match_the_executable() {
    let (cells, passes, lanes) = (rows("cell"), rows("pass"), rows("lanes"));
    assert!(cells.len() >= 100 && passes.len() == cells.len() && lanes.len() == cells.len());
    for (i, o) in &cells {
        let got = grid(i).cell(f(i, "falong"), f(i, "flat")).unwrap_or(0);
        assert_eq!(got, o["id"], "cell {} {}", f(i, "falong"), f(i, "flat"));
    }
    for (i, o) in &passes {
        let got = grid(i).pass(i["target"], i["mode"]);
        assert_eq!(got.to_bits(), o["fres"], "pass {got} vs {}", f(o, "fres"));
    }
    let mut counts = [0usize; 16];
    for (i, o) in &lanes {
        let got = grid(i).free_lanes();
        assert_eq!(got.len() as u32, o["n"]);
        for (j, v) in got.iter().enumerate() {
            assert_eq!(v.to_bits(), o[&format!("fl{j}")], "lane {j}");
        }
        counts[got.len()] += 1;
    }
    println!("FIG obstacle.golden_grid={} obstacle.golden_free_lanes_none={} obstacle.golden_free_lanes_all={}", cells.len(), counts[0], counts[15]);
}

#[test]
fn the_candidate_list_matches_the_executable() {
    let rs = rows("cand");
    assert!(rs.len() >= 60);
    for (i, o) in &rs {
        let desired = f(i, "fdesired");
        let mut list = Vec::new();
        for j in 0..i["n"] {
            insert_candidate(&mut list, f(i, &format!("fv{j}")), desired);
        }
        insert_candidate(&mut list, f(i, "fx"), desired);
        assert_eq!(list.len() as u32, o["n2"]);
        for (j, v) in list.iter().enumerate() {
            assert_eq!(v.to_bits(), o[&format!("fo{j}")], "candidate {j}");
        }
    }
}

#[test]
fn the_players_ahead_match_the_executable() {
    let rs = rows("pick");
    assert!(rs.len() >= 100);
    let mut sizes = [0usize; 4];
    for (i, o) in &rs {
        let players: Vec<Option<Rival>> = (0..8).map(|k| (i[&format!("np{k}")] != 0).then(|| Rival { progress: f(i, &format!("fp{k}")), desired: 0.0 })).collect();
        let got = pick_rivals(&players, i["own"] as usize, f(i, "ftrav"));
        assert_eq!(got.len() as u32, o["n"], "{i:?}");
        for (j, v) in got.iter().enumerate() {
            assert_eq!(*v as u32, o[&format!("o{j}")]);
        }
        sizes[got.len()] += 1;
    }
    println!("FIG obstacle.golden_pick={} obstacle.golden_pick_0={} obstacle.golden_pick_3={}", rs.len(), sizes[0], sizes[3]);
    assert!(sizes[1] + sizes[2] + sizes[3] > 10);
}
