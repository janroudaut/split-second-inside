//! Golden vectors of `tools/cameras/bb_golden.py`: scenarios of a car driven through the original `cBonnetCamera` / `cBumperCamera`
//! (reset, then one update per frame) on the interpreter. `real` uses the file of the sandbox car's class from the game files (skipped
//! without them), `pert` the committed +-25 % perturbation of it.

use ss_camera::bonnet::BonnetCamera;
use ss_camera::bonnet_params::BonnetParams;
use ss_camera::bumper::BumperCamera;
use ss_camera::bumper_params::BumperParams;
use ss_camera::chase::Subject;
use ss_camera::Camera;
use std::collections::HashMap;

trait Cam {
    fn reset(&mut self, s: &Subject, c: &mut Camera);
    fn update(&mut self, dt: f32, s: &Subject, c: &mut Camera);
    fn words(&self) -> Vec<(usize, u32)>;
    /// A setter of the director: a byte (`b`) or a float word (`f`) of the camera object.
    fn poke(&mut self, off: usize, byte: bool, w: u32);
}

impl Cam for BonnetCamera {
    fn reset(&mut self, s: &Subject, c: &mut Camera) {
        BonnetCamera::reset(self, s, c)
    }
    fn update(&mut self, dt: f32, s: &Subject, c: &mut Camera) {
        BonnetCamera::update(self, dt, s, c)
    }
    fn words(&self) -> Vec<(usize, u32)> {
        self.state_words()
    }
    fn poke(&mut self, off: usize, byte: bool, w: u32) {
        if byte {
            self.st.set_b(off, w != 0)
        } else {
            self.st.set_w(off, w)
        }
    }
}

impl Cam for BumperCamera {
    fn reset(&mut self, s: &Subject, c: &mut Camera) {
        BumperCamera::reset(self, s, c)
    }
    fn update(&mut self, dt: f32, s: &Subject, c: &mut Camera) {
        BumperCamera::update(self, dt, s, c)
    }
    fn words(&self) -> Vec<(usize, u32)> {
        self.state_words()
    }
    fn poke(&mut self, off: usize, byte: bool, w: u32) {
        if byte {
            self.st.set_b(off, w != 0)
        } else {
            self.st.set_w(off, w)
        }
    }
}

fn root(p: &str) -> String {
    format!("{}/../../{p}", env!("CARGO_MANIFEST_DIR"))
}

fn kv(s: &str) -> HashMap<String, u32> {
    s.split_whitespace()
        .map(|t| {
            let (k, v) = t.split_once('=').unwrap();
            (k.to_string(), u32::from_str_radix(v, 16).unwrap())
        })
        .collect()
}

fn subject(m: &HashMap<String, u32>) -> Subject {
    let d = Subject::default();
    let f = |k: &str, d: f32| m.get(k).map_or(d, |v| f32::from_bits(*v));
    let v3 = |k: &str, d: [f32; 3]| -> [f32; 3] { std::array::from_fn(|i| f(&format!("{k}.{i}"), d[i])) };
    Subject {
        pos: v3("pos", d.pos),
        rot: [v3("rot0", d.rot[0]), v3("rot1", d.rot[1]), v3("rot2", d.rot[2])],
        vel: v3("vel", d.vel),
        ang_vel: v3("angvel", d.ang_vel),
        frame: [v3("frame0", d.frame[0]), v3("frame1", d.frame[1]), v3("frame2", d.frame[2])],
        local_vel: v3("local_vel", d.local_vel),
        wheel_pt: v3("wheel_pt", d.wheel_pt),
        angle: f("angle.0", d.angle),
        angle_deg: f("angle_deg.0", d.angle_deg),
        air_time: f("air_time.0", d.air_time),
        time_to_land: f("time_to_land.0", d.time_to_land),
        near_rel: v3("near_rel", d.near_rel),
        near_kind: m.get("near_kind.0").map_or(d.near_kind, |v| *v as i32),
        near_dist: f("near_dist.0", d.near_dist),
        near_pos: v3("near_pos", d.near_pos),
        f_ec: f("f_ec.0", d.f_ec),
        drifting: m.get("drifting.0").map_or(d.drifting, |v| *v != 0),
        flag_f1: m.get("flag_f1.0").map_or(d.flag_f1, |v| *v != 0),
        drift_time: f("drift_time.0", d.drift_time),
        f_f8: f("f_f8.0", d.f_f8),
        f_fc: f("f_fc.0", d.f_fc),
    }
}

fn pose(c: &Camera) -> [f32; 14] {
    [
        c.pos[0],
        c.pos[1],
        c.pos[2],
        c.basis[0][0],
        c.basis[0][1],
        c.basis[0][2],
        c.basis[1][0],
        c.basis[1][1],
        c.basis[1][2],
        c.basis[2][0],
        c.basis[2][1],
        c.basis[2][2],
        c.fov,
        c.fov_4_3,
    ]
}

#[derive(Default, Debug)]
struct Worst {
    frames: usize,
    out: f32,
    state: f32,
    state_words: usize,
    state_exact: usize,
    first: Option<String>,
    out_at: String,
}

fn err(g: f32, w: f32) -> f32 {
    let e = (g - w).abs() / w.abs().max(1.0);
    if e.is_nan() {
        f32::INFINITY
    } else {
        e
    }
}

fn compare(w: &mut Worst, tag: &str, got: &[f32; 14], words: &[(usize, u32)], want: &HashMap<String, u32>) {
    for (j, g) in got.iter().enumerate() {
        let e = err(*g, f32::from_bits(want[&format!("o{j}")]));
        if e > w.out {
            w.out = e;
            w.out_at = format!("{tag} o{j}");
            if e > 1e-4 && w.first.is_none() {
                w.first = Some(format!("{tag}: o{j} got {g} want {}", f32::from_bits(want[&format!("o{j}")])));
            }
        }
    }
    let have: HashMap<usize, u32> = words.iter().copied().collect();
    let mut keys: Vec<usize> = have.keys().copied().collect();
    keys.extend(want.keys().filter_map(|k| k.strip_prefix('s').map(|h| usize::from_str_radix(h, 16).unwrap())));
    keys.sort();
    keys.dedup();
    for k in keys {
        let (g, v) = (have.get(&k).copied().unwrap_or(0), want.get(&format!("s{k:x}")).copied().unwrap_or(0));
        w.state_words += 1;
        if g == v {
            w.state_exact += 1;
        }
        let e = err(f32::from_bits(g), f32::from_bits(v));
        if e > w.state {
            w.state = e;
            if e > 1e-5 && w.first.is_none() {
                w.first = Some(format!("{tag}: state {k:#x} got {} want {}", f32::from_bits(g), f32::from_bits(v)));
            }
        }
    }
}

fn replay(cam: &mut dyn Cam, tsv: &str) -> Worst {
    let mut w = Worst::default();
    let mut out = Camera::default();
    for (k, line) in tsv.lines().enumerate() {
        if line.starts_with("reset ") {
            continue;
        }
        let (i, o) = line.strip_prefix("in ").unwrap().split_once(" => ").unwrap();
        let (i, o) = (kv(i), kv(o));
        let s = subject(&i);
        if k == 1 || (k == 0 && !tsv.starts_with("reset ")) {
            if let Some(r) = tsv.lines().next().and_then(|l| l.strip_prefix("reset ")) {
                for (key, v) in kv(r) {
                    if let Some(off) = key.strip_prefix("qb") {
                        cam.poke(usize::from_str_radix(off, 16).unwrap(), true, v);
                    }
                }
            }
            cam.reset(&s, &mut out);
            if let Some(r) = tsv.lines().next().and_then(|l| l.strip_prefix("reset ")) {
                compare(&mut w, "reset", &pose(&out), &cam.words(), &kv(r));
            }
        }
        for (key, v) in &i {
            if let Some(rest) = key.strip_prefix("pb").or_else(|| key.strip_prefix("pf")) {
                cam.poke(usize::from_str_radix(rest, 16).unwrap(), key.starts_with("pb"), *v);
            }
        }
        cam.update(f32::from_bits(i["dt"]), &s, &mut out);
        compare(&mut w, &format!("frame {}", k), &pose(&out), &cam.words(), &o);
        w.frames += 1;
    }
    w
}

fn data(name: &str) -> Option<String> {
    std::fs::read_to_string(root(&format!("specs/data/{name}"))).ok()
}

fn run(kind: &str, scen: &str, tag: &str) -> Option<Worst> {
    let tsv = data(&format!("bb-golden-{kind}-{scen}-{tag}.tsv"))?;
    let params = if scen == "air" {
        data(&format!("bb-golden-{kind}-air-params.txt"))?
    } else if tag == "real" {
        let h = match kind {
            "bonnet" => "5935e29d",
            _ => "f219ddbb",
        };
        std::fs::read_to_string(root(&format!("out/resident/_unnamed/{h}.txt"))).ok()?
    } else {
        data(&format!("bb-golden-{kind}-params.txt"))?
    };
    let mut cam: Box<dyn Cam> = match kind {
        "bonnet" => Box::new(BonnetCamera::new(BonnetParams::from_text(&params).unwrap())),
        _ => Box::new(BumperCamera::new(BumperParams::from_text(&params).unwrap())),
    };
    Some(replay(cam.as_mut(), &tsv))
}

fn scenarios(kind: &str) {
    let mut ran = 0;
    for tag in ["real", "pert"] {
        for scen in ["rest", "accel", "hill", "jump", "slide", "sweep", "look", "air"] {
            if let Some(w) = run(kind, scen, tag) {
                println!(
                    "{kind}/{scen}/{tag}: {} frames, camera {:e} ({}), state {:e} ({} of {} words bit exact){}",
                    w.frames,
                    w.out,
                    w.out_at,
                    w.state,
                    w.state_exact,
                    w.state_words,
                    w.first.as_ref().map(|f| format!(" first: {f}")).unwrap_or_default()
                );
                assert!(w.out < 2e-4 && w.state < 1e-5, "{kind}/{scen}/{tag}: camera {:e}, state {:e}, first {:?}", w.out, w.state, w.first);
                ran += 1;
            }
        }
    }
    assert!(ran >= 5, "the pert scenarios are committed");
}

#[test]
fn bumper_scenarios_match_the_original() {
    scenarios("bumper");
}

#[test]
fn bonnet_scenarios_match_the_original() {
    scenarios("bonnet");
}
