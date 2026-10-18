//! Event-driven chase camera paths replayed against the original update (`tools/cameras/chase_events_golden.py`,
//! `specs/data/chase-ev-*.tsv`, docs/27c).

use ss_camera::chase::{ChaseCamera, Subject};
use ss_camera::chase_events::Inputs;
use ss_camera::chase_params::ChaseParams;
use ss_camera::Camera;
use std::collections::HashMap;

const DATA: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../specs/data");

fn real() -> Option<String> {
    std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../out/resident/_unnamed/4b354296.txt")).ok()
}

fn kv(s: &str) -> HashMap<String, u32> {
    s.split_whitespace()
        .map(|t| {
            let (k, v) = t.split_once('=').unwrap();
            (k.to_string(), u32::from_str_radix(v, 16).unwrap())
        })
        .collect()
}

fn f(m: &HashMap<String, u32>, k: &str) -> f32 {
    f32::from_bits(m[k])
}

fn v3(m: &HashMap<String, u32>, k: &str) -> [f32; 3] {
    std::array::from_fn(|i| f(m, &format!("{k}.{i}")))
}

fn subject(m: &HashMap<String, u32>) -> Subject {
    Subject {
        pos: v3(m, "pos"),
        rot: [v3(m, "rot0"), v3(m, "rot1"), v3(m, "rot2")],
        vel: v3(m, "vel"),
        ang_vel: v3(m, "angvel"),
        frame: [v3(m, "frame0"), v3(m, "frame1"), v3(m, "frame2")],
        local_vel: v3(m, "local_vel"),
        wheel_pt: v3(m, "wheel_pt"),
        angle: f(m, "angle.0"),
        angle_deg: f(m, "angle_deg.0"),
        air_time: f(m, "air_time.0"),
        time_to_land: f(m, "time_to_land.0"),
        near_rel: v3(m, "near_rel"),
        near_kind: m["near_kind.0"] as i32,
        near_dist: f(m, "near_dist.0"),
        near_pos: v3(m, "near_pos"),
        f_ec: f(m, "f_ec.0"),
        drifting: m["drifting.0"] != 0,
        flag_f1: m["flag_f1.0"] != 0,
        drift_time: f(m, "drift_time.0"),
        f_f8: f(m, "f_f8.0"),
        f_fc: f(m, "f_fc.0"),
    }
}

fn inputs(m: &HashMap<String, u32>) -> Inputs {
    let fv = |off: usize| f32::from_bits(m[&format!("ev.{off:x}")]);
    let b = |off: usize| m[&format!("ev.{off:x}")] != 0;
    let v = |off: usize| [fv(off), fv(off + 4), fv(off + 8)];
    Inputs {
        adjust_pos: v(0x218),
        adjust_rot: v(0x228),
        interest_point: v(0x238),
        interest_weight: fv(0x248),
        stick: [fv(0x264), fv(0x268), fv(0x26c), fv(0x270)],
        look_back: b(0x274),
        flag_260: b(0x260),
        split: [b(0x261), b(0x262)],
        powerplay_audio: fv(0x364),
        nemesis_distance: fv(0x390),
        nemesis_a: v(0x3a4),
        nemesis_b: v(0x3b4),
        nemesis_c: [fv(0x3c4), fv(0x3c8)],
    }
}

/// The `.params` text with `group|leaf=value` overrides (the scenario's coverage edits).
fn edited(text: &str, edits: &[(String, String, String)]) -> String {
    let mut group = String::new();
    let mut out = Vec::new();
    for ln in text.lines() {
        let mut ln = ln.to_string();
        if let Some(g) = ln.strip_prefix("/ChaseCameras/").and_then(|r| r.split_once(".params/")).map(|(_, g)| g.trim_end_matches(':')) {
            group = g.to_string();
        } else if let Some((head, tail)) = ln.split_once("' = ").filter(|_| ln.starts_with('\t')) {
            let leaf = head.split_once(';').map(|x| x.1).unwrap_or("");
            if let Some((_, _, v)) = edits.iter().find(|e| e.0 == group && e.1 == leaf) {
                let range = tail.find(" (").map(|i| tail[i..].to_string()).unwrap_or(";".into());
                let range = range.trim_end_matches(';');
                ln = format!("{head}' = {v}{range};");
            }
        }
        out.push(ln);
    }
    out.join("\n") + "\n"
}

struct Report {
    frames: usize,
    camera: f32,
    state: f32,
    exact: usize,
    words: usize,
}

fn rel(g: f32, w: f32) -> f32 {
    let e = (g - w).abs() / w.abs().max(1.0);
    if e.is_nan() {
        f32::INFINITY
    } else {
        e
    }
}

fn replay(scen: &str, tag: &str, verbose: bool) -> Option<Report> {
    let tsv = std::fs::read_to_string(format!("{DATA}/chase-ev-{scen}-{tag}.tsv")).ok()?;
    let mut edits = Vec::new();
    let mut lines = tsv.lines().peekable();
    while let Some(e) = lines.peek().and_then(|l| l.strip_prefix("edit ")) {
        let (k, v) = e.split_once('=').unwrap();
        let (g, l) = k.split_once('|').unwrap();
        edits.push((g.to_string(), l.to_string(), v.to_string()));
        lines.next();
    }
    let (lo, hi) = lines.next().and_then(|l| l.strip_prefix("keys ")).and_then(|r| r.split_once('-')).unwrap();
    let range = usize::from_str_radix(lo, 16).unwrap()..usize::from_str_radix(hi, 16).unwrap();
    let base = if tag == "real" { real()? } else { std::fs::read_to_string(format!("{DATA}/chase-golden-params.txt")).ok()? };
    let mut cam = ChaseCamera::new(ChaseParams::from_text(&edited(&base, &edits)).unwrap());
    let mut out = Camera::default();
    lines.next();
    let mut rep = Report { frames: 0, camera: 0.0, state: 0.0, exact: 0, words: 0 };
    for (k, line) in lines.enumerate() {
        let (i, o) = line.strip_prefix("in ").unwrap().split_once(" => ").unwrap();
        let (i, o) = (kv(i), kv(o));
        let (s, inp) = (subject(&i), inputs(&i));
        if k == 0 {
            cam.reset(&s, &mut out);
        }
        cam.update_with(f(&i, "dt"), &s, &inp, &mut out);
        let got = [
            out.pos[0], out.pos[1], out.pos[2], out.basis[0][0], out.basis[0][1], out.basis[0][2], out.basis[1][0], out.basis[1][1],
            out.basis[1][2], out.basis[2][0], out.basis[2][1], out.basis[2][2], out.fov, out.fov_4_3,
        ];
        for (j, g) in got.iter().enumerate() {
            let e = rel(*g, f(&o, &format!("o{j}")));
            if verbose && e > 1e-3 {
                println!("frame {k} o{j}: want {} got {g}", f(&o, &format!("o{j}")));
            }
            rep.camera = rep.camera.max(e);
        }
        let words: HashMap<usize, u32> = cam.state_words().into_iter().collect();
        for key in range.clone().step_by(4) {
            let want = o.get(&format!("s{key:x}")).copied().unwrap_or(0);
            let have = words.get(&key).copied().unwrap_or(0);
            rep.words += 1;
            if want == have {
                rep.exact += 1;
            } else if verbose {
                println!("frame {k} {key:#x}: want {} got {}", f32::from_bits(want), f32::from_bits(have));
            }
            rep.state = rep.state.max(rel(f32::from_bits(have), f32::from_bits(want)));
        }
        rep.frames += 1;
    }
    Some(rep)
}

const SCENARIOS: &[&str] = &["coll_car", "coll_env", "coll_col", "coll_mix", "coll_car_roll", "coll_env_roll", "coll_col_roll", "coll_mix_roll", "coll_drift", "bump_car", "bump_env", "bump_env_flag", "bump_env_air", "bump_mix", "bump_mix_over", "nem_shake", "nem_collision", "nem_collision_grow", "nem_bump", "pp_ramp", "pp_roll", "lean", "interest", "interest_wide", "adjust", "fl_stick", "fl_last", "fl_rate", "fl_back", "fl_back_stick", "fl_instant", "fl_air", "split", "vertical"];

#[test]
fn event_scenarios_match_the_original() {
    let mut ran = 0;
    for tag in ["real", "pert"] {
        for scen in SCENARIOS {
            if let Some(r) = replay(scen, tag, false) {
                println!(
                    "{scen}/{tag}: {} frames, camera {:e}, state {:e}, {}/{} words bit-exact",
                    r.frames, r.camera, r.state, r.exact, r.words
                );
                assert!(r.camera < 2e-4 && r.state < 1e-5, "{scen}/{tag}: camera {:e} state {:e}", r.camera, r.state);
                ran += 1;
            }
        }
    }
    assert!(ran > 0, "event goldens are committed");
}

/// Debug aid: `SCEN=coll_car-real cargo test -p ss-camera --test chase_events ev_diff -- --ignored --nocapture`.
#[test]
#[ignore]
fn ev_diff() {
    let scen = std::env::var("SCEN").unwrap_or("coll_car-real".into());
    let (name, tag) = scen.rsplit_once('-').unwrap();
    let r = replay(name, tag, true).unwrap();
    println!("{} frames, camera {:e}, state {:e}, {}/{} exact", r.frames, r.camera, r.state, r.exact, r.words);
}
