use ss_camera::chase_params::ChaseParams;

fn real(name: &str) -> Option<String> {
    std::fs::read_to_string(format!("{}/../../out/resident/_unnamed/{name}.txt", env!("CARGO_MANIFEST_DIR"))).ok()
}

#[test]
fn real_files_parse() {
    for (hash, dist) in [("4b354296", -7.625), ("dabc883d", -6.671875)] {
        let Some(t) = real(hash) else { continue };
        let p = ChaseParams::from_text(&t).unwrap();
        assert_eq!(p.basic_position.distance, dist);
        assert_eq!(p.look_yaw.look_yaw_vs_side_speed.values.len(), 11);
        assert_eq!(p.look_yaw.look_yaw_vs_side_speed.abscissa_max, 60.0);
    }
}

mod golden {
    use super::real;
    use ss_camera::chase::{ChaseCamera, Subject};
    use ss_camera::chase_params::ChaseParams;
    use ss_camera::Camera;
    use std::collections::HashMap;

    fn data(name: &str) -> Option<String> {
        std::fs::read_to_string(format!("{}/../../specs/data/{name}", env!("CARGO_MANIFEST_DIR"))).ok()
    }

    pub fn kv(s: &str) -> HashMap<String, u32> {
        s.split_whitespace()
            .map(|t| {
                let (k, v) = t.split_once('=').unwrap();
                (k.to_string(), u32::from_str_radix(v, 16).unwrap())
            })
            .collect()
    }

    pub fn f(m: &HashMap<String, u32>, k: &str) -> f32 {
        f32::from_bits(m[k])
    }
    fn v3(m: &HashMap<String, u32>, k: &str) -> [f32; 3] {
        std::array::from_fn(|i| f(m, &format!("{k}.{i}")))
    }

    pub fn subject(m: &HashMap<String, u32>) -> Subject {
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

    /// Replays a scenario: one `reset` on the first subject, then an `update` per line; returns the frames and the worst deviation
    /// of the camera (position relative to its size, orientation and field of view absolute) and of the checked state words.
    pub fn replay(params: &str, tsv: &str) -> (usize, f32, f32) {
        let mut cam = ChaseCamera::new(ChaseParams::from_text(params).unwrap());
        let mut out = Camera::default();
        let (mut worst_out, mut worst_state) = (0.0f32, 0.0f32);
        let mut n = 0;
        for (k, line) in tsv.lines().enumerate() {
            let (i, o) = line.strip_prefix("in ").unwrap().split_once(" => ").unwrap();
            let (i, o) = (kv(i), kv(o));
            let s = subject(&i);
            if k == 0 {
                cam.reset(&s, &mut out);
            }
            cam.update(f(&i, "dt"), &s, &mut out);
            let got = [
                out.pos[0],
                out.pos[1],
                out.pos[2],
                out.basis[0][0],
                out.basis[0][1],
                out.basis[0][2],
                out.basis[1][0],
                out.basis[1][1],
                out.basis[1][2],
                out.basis[2][0],
                out.basis[2][1],
                out.basis[2][2],
                out.fov,
                out.fov_4_3,
            ];
            for (j, g) in got.iter().enumerate() {
                let want = f(&o, &format!("o{j}"));
                let e = (g - want).abs() / want.abs().max(1.0);
                worst_out = worst_out.max(if e.is_nan() { f32::INFINITY } else { e });
            }
            let words: std::collections::HashMap<usize, u32> = cam.state_words().into_iter().collect();
            for (key, want) in
                o.iter().filter_map(|(k, v)| k.strip_prefix('s').map(|h| (usize::from_str_radix(h, 16).unwrap(), f32::from_bits(*v))))
            {
                let g = f32::from_bits(words.get(&key).copied().unwrap_or(0));
                let e = (g - want).abs() / want.abs().max(1.0);
                worst_state = worst_state.max(if e.is_nan() { f32::INFINITY } else { e });
            }
            n += 1;
        }
        (n, worst_out, worst_state)
    }

    pub fn scenario(name: &str, tag: &str) -> Option<(usize, f32, f32)> {
        let tsv = data(&format!("chase-golden-{name}-{tag}.tsv"))?;
        let params = if tag == "real" { real("4b354296")? } else { data("chase-golden-params.txt")? };
        Some(replay(&params, &tsv))
    }
}

/// Golden vectors of `tools/cameras/chase_golden.py`: scenarios of a car driven through the original `cChaseCamera` (reset, then
/// one update per frame) on the interpreter. `real` uses `MuscleChaseLowEnd` from the game files (skipped without them), `pert`
/// the committed perturbation of `MuscleChase` (pivot distance 1 m).
#[test]
fn scenarios_match_the_original() {
    let mut ran = 0;
    for tag in ["real", "pert"] {
        for name in ["rest", "accel", "sweep", "slide", "hill", "jump"] {
            if let Some((n, out, state)) = golden::scenario(name, tag) {
                println!("{name}/{tag}: {n} frames, worst camera deviation {out:e}, worst state deviation {state:e}");
                assert!(out < 2e-4 && state < 1e-5, "{name}/{tag}: {n} frames, camera {out:e}, state {state:e}");
                ran += 1;
            }
        }
    }
    assert!(ran >= 6, "pert scenarios are committed");
}

/// Debug aid: `SCEN=rest-real cargo test -p ss-camera --test chase state_diff -- --ignored --nocapture` prints, for the first
/// frames that differ, the words of the camera object that disagree with `specs/data/chase-golden-<SCEN>.state.tsv`.
#[test]
#[ignore]
fn state_diff() {
    use ss_camera::chase::{ChaseCamera, Subject};
    use std::collections::HashMap;
    let scen = std::env::var("SCEN").unwrap_or("rest-real".into());
    let tag = scen.rsplit('-').next().unwrap();
    let path = format!("{}/../../specs/data/chase-golden-{scen}.state.tsv", env!("CARGO_MANIFEST_DIR"));
    let tsv = std::fs::read_to_string(path).unwrap();
    let params = if tag == "real" {
        real("4b354296").unwrap()
    } else {
        std::fs::read_to_string(format!("{}/../../specs/data/chase-golden-params.txt", env!("CARGO_MANIFEST_DIR"))).unwrap()
    };
    let mut cam = ChaseCamera::new(ChaseParams::from_text(&params).unwrap());
    let mut out = ss_camera::Camera::default();
    let mut shown = 0;
    let mut worst = 0.0f32;
    let mut reset_words: Option<HashMap<usize, u32>> = None;
    let mut reset_out: Option<[f32; 14]> = None;
    let mut lines = tsv.lines().peekable();
    if let Some(r) = lines.peek().and_then(|l| l.strip_prefix("reset ")) {
        let m = golden::kv(r);
        reset_out = Some(std::array::from_fn(|j| f32::from_bits(m[&format!("o{j}")])));
        reset_words =
            Some(m.iter().filter(|(k, _)| k.starts_with('s')).map(|(k, v)| (usize::from_str_radix(&k[1..], 16).unwrap(), *v)).collect());
        lines.next();
    }
    for (k, line) in lines.enumerate() {
        let (i, o) = line.strip_prefix("in ").unwrap().split_once(" => ").unwrap();
        let (i, o) = (golden::kv(i), golden::kv(o));
        let s: Subject = golden::subject(&i);
        if k == 0 {
            match &reset_words {
                Some(w) if std::env::var("LOAD_RESET").is_ok() => cam.load_state(w),
                _ => {
                    cam.reset(&s, &mut out);
                    if let (Some(w), Some(o)) = (&reset_words, reset_out) {
                        let got: HashMap<usize, u32> = cam.state_words().into_iter().collect();
                        let mut keys: Vec<usize> = w.keys().chain(got.keys()).copied().collect();
                        keys.sort();
                        keys.dedup();
                        for k in keys.into_iter().filter(|k| w.get(k) != got.get(k)) {
                            println!(
                                "reset {k:#x}: want {:?} got {:?}",
                                w.get(&k).map(|v| f32::from_bits(*v)),
                                got.get(&k).map(|v| f32::from_bits(*v))
                            );
                        }
                        let g = [
                            out.pos[0],
                            out.pos[1],
                            out.pos[2],
                            out.basis[0][0],
                            out.basis[0][1],
                            out.basis[0][2],
                            out.basis[1][0],
                            out.basis[1][1],
                            out.basis[1][2],
                            out.basis[2][0],
                            out.basis[2][1],
                            out.basis[2][2],
                            out.fov,
                            out.fov_4_3,
                        ];
                        for j in 0..14 {
                            if (g[j] - o[j]).abs() > 1e-5 {
                                println!("reset o{j}: want {} got {}", o[j], g[j]);
                            }
                        }
                    }
                }
            }
            if let (Some(o), true) = (reset_out, std::env::var("LOAD_RESET").is_ok()) {
                out.pos = [o[0], o[1], o[2]];
                out.basis = [[o[3], o[4], o[5]], [o[6], o[7], o[8]], [o[9], o[10], o[11]]];
                out.fov = o[12];
                out.fov_4_3 = o[13];
            }
        }
        cam.update(golden::f(&i, "dt"), &s, &mut out);
        let want: HashMap<usize, u32> =
            o.iter().filter_map(|(k, v)| k.strip_prefix('s').map(|h| (usize::from_str_radix(h, 16).unwrap(), *v))).collect();
        let got: HashMap<usize, u32> = cam.state_words().into_iter().collect();
        let mut keys: Vec<usize> = want.keys().chain(got.keys()).copied().collect();
        keys.sort();
        keys.dedup();
        let bad: Vec<String> = keys
            .iter()
            .filter(|k| want.get(k) != got.get(k))
            .map(|k| format!("{k:#x}: want {:?} got {:?}", want.get(k).map(|v| f32::from_bits(*v)), got.get(k).map(|v| f32::from_bits(*v))))
            .collect();
        for j in 0..14 {
            let w = golden::f(&o, &format!("o{j}"));
            let g = [
                out.pos[0],
                out.pos[1],
                out.pos[2],
                out.basis[0][0],
                out.basis[0][1],
                out.basis[0][2],
                out.basis[1][0],
                out.basis[1][1],
                out.basis[1][2],
                out.basis[2][0],
                out.basis[2][1],
                out.basis[2][2],
                out.fov,
                out.fov_4_3,
            ][j];
            let e = if w.abs() > 1.0 { (w - g).abs() / w.abs() } else { (w - g).abs() };
            if e > worst || e.is_nan() {
                worst = if e.is_nan() { f32::INFINITY } else { e };
            }
        }
        let outs: Vec<String> = (0..14)
            .filter_map(|j| {
                let w = golden::f(&o, &format!("o{j}"));
                let g = [
                    out.pos[0],
                    out.pos[1],
                    out.pos[2],
                    out.basis[0][0],
                    out.basis[0][1],
                    out.basis[0][2],
                    out.basis[1][0],
                    out.basis[1][1],
                    out.basis[1][2],
                    out.basis[2][0],
                    out.basis[2][1],
                    out.basis[2][2],
                    out.fov,
                    out.fov_4_3,
                ][j];
                ((w - g).abs() > 1e-4 || (w.is_nan() != g.is_nan())).then(|| format!("o{j}: want {w} got {g}"))
            })
            .collect();
        if !bad.is_empty() || !outs.is_empty() {
            println!(
                "frame {k}: {} state words, {} outputs differ\n  {}\n  {}",
                bad.len(),
                outs.len(),
                bad.iter().take(12).cloned().collect::<Vec<_>>().join("\n  "),
                outs.join("; ")
            );
            shown += 1;
            if shown == 2 {
                break;
            }
        }
    }
    println!("worst error of the outputs: {worst:e}");
}
