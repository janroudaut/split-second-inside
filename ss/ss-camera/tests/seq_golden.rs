//! Golden vectors produced by running the executable's own functions (`tools/cameras/seq_golden.py`, `specs/data/seq-golden-*.tsv`).

use ss_camera::spline::{ControlPoint, Spline};

fn floats(words: &[&str]) -> Vec<f32> {
    words.iter().map(|w| f32::from_bits(u32::from_str_radix(w, 16).unwrap())).collect()
}

fn data(name: &str) -> String {
    std::fs::read_to_string(format!("{}/../../specs/data/seq-golden-{name}.tsv", env!("CARGO_MANIFEST_DIR"))).unwrap()
}

fn v3(f: &[f32]) -> [f32; 3] {
    [f[0], f[1], f[2]]
}

#[test]
fn spline_evaluation_matches_the_executable() {
    let (mut worst_pos, mut worst_rot, mut n) = (0.0f32, 0.0f32, 0);
    let mut sp = Spline { id: 0, length: 0.0, points: vec![], transform: (ss_camera::spline::IDENTITY, [0.0; 3]) };
    for line in data("spline").lines() {
        let w: Vec<&str> = line.split_whitespace().collect();
        match w[0] {
            "spline" => {
                let x = floats(&w[3..15]);
                sp = Spline { id: 0, length: floats(&w[2..3])[0], points: vec![], transform: ([v3(&x), v3(&x[3..]), v3(&x[6..])], v3(&x[9..])) }
            }
            "cp" => {
                let f = floats(&w[1..]);
                sp.points.push(ControlPoint { pos: v3(&f), rows: [v3(&f[3..]), v3(&f[6..]), v3(&f[9..])], segment: f[12] });
            }
            kind => {
                let d = floats(&w[1..2])[0];
                let f = floats(&w[3..]);
                let s = if kind == "evalf" { sp.sample_fraction(d) } else { sp.sample(d) };
                for a in 0..3 {
                    worst_pos = worst_pos.max((s.pos[a] - f[a]).abs());
                    for r in 0..3 {
                        worst_rot = worst_rot.max((s.rows[r][a] - f[3 + 3 * r + a]).abs());
                    }
                }
                n += 1;
            }
        }
    }
    println!("FIG spline.samples={n} worst_pos={worst_pos:e} worst_rot={worst_rot:e}");
    assert!(worst_pos < 2e-4, "position {worst_pos}");
    assert!(worst_rot < 2e-4, "rotation {worst_rot}");
}

use ss_camera::behaviors::Behavior;
use ss_camera::params_gen::*;
use ss_camera::seq::{Damping, LookAt, LookAtThirds, OffsetToSubject};
use ss_camera::subject::{SubjectPose, Subjects};
use ss_camera::Camera;

fn camera(f: &[f32]) -> Camera {
    Camera { pos: v3(f), basis: [v3(&f[3..]), v3(&f[6..]), v3(&f[9..])], ..Camera::default() }
}

fn pose(f: &[f32]) -> SubjectPose {
    SubjectPose { pos: v3(f), rot: [v3(&f[3..]), v3(&f[6..]), v3(&f[9..])], vel: [0.0; 3] }
}

fn err12(c: &Camera, f: &[f32]) -> f32 {
    let mut w = 0.0f32;
    for a in 0..3 {
        w = w.max((c.pos[a] - f[a]).abs());
        for r in 0..3 {
            w = w.max((c.basis[r][a] - f[3 + 3 * r + a]).abs());
        }
    }
    w
}

fn split(line: &str) -> (Vec<&str>, Vec<f32>, Vec<f32>) {
    let (head, rest) = line.split_once('|').map_or((line, ""), |(h, r)| (h, r));
    let (ins, outs) = rest.split_once("=>").map_or((rest, ""), |(i, o)| (i, o));
    (head.split_whitespace().collect(), floats(&ins.split_whitespace().collect::<Vec<_>>()), floats(&outs.split_whitespace().collect::<Vec<_>>()))
}

#[test]
fn offset_to_subject_matches_the_executable() {
    let (mut worst, mut n) = (0.0f32, 0);
    for line in data("offset").lines() {
        let (h, i, o) = split(line);
        let (id, ignore, has_k): (i32, bool, bool) = (h[1].parse().unwrap(), h[2] == "1", h[3] == "1");
        let mut cam = camera(&i[0..12]);
        let mut subs = Subjects::default();
        subs.set(0, pose(&i[12..24]));
        if has_k {
            subs.set(id as usize, pose(&i[24..36]));
        }
        OffsetToSubject(OffsetToSubjectBehaviorData { ignore_orientation: ignore, subject_id: id }).update_with(0.0, &mut cam, &subs);
        worst = worst.max(err12(&cam, &o));
        n += 1;
    }
    println!("FIG offset.cases={n} worst={worst:e}");
    assert!(worst < 1e-4, "{worst}");
}

#[test]
fn look_at_thirds_matches_the_executable() {
    let (mut worst, mut n) = (0.0f32, 0);
    for line in data("thirds").lines() {
        let (h, i, o) = split(line);
        let (third, fov) = (h[1].parse::<i32>().unwrap(), floats(&h[2..3])[0]);
        let mut cam = camera(&i[0..12]);
        cam.fov = fov;
        let mut subs = Subjects::default();
        subs.set(0, SubjectPose::at(v3(&i[12..15])));
        LookAtThirds(LookAtThirdsBehaviorData { enable_limits: false, subject_id: 0, third_intersect_num: third }).update_with(0.0, &mut cam, &subs);
        let e = err12(&cam, &o);
        if e > 1e-3 {
            println!("third {third} fov {fov} err {e}");
        }
        worst = worst.max(e);
        n += 1;
    }
    println!("FIG thirds.cases={n} worst={worst:e}");
    assert!(worst < 2e-4, "{worst}");
}

#[test]
fn look_at_matches_the_executable() {
    let (mut worst, mut worst_t, mut n) = (0.0f32, 0.0f32, 0);
    let mut look = LookAt::new(LookAtBehaviorData::default());
    let mut base = Camera::default();
    for line in data("lookat").lines() {
        let w: Vec<&str> = line.split_whitespace().collect();
        if w[0] == "lookat" {
            let (_, i, _) = split(line);
            let d = floats(&w[1..3]);
            look = LookAt::new(LookAtBehaviorData { delay: d[0], transition: d[1], subject_id: 0, ..Default::default() });
            base = camera(&i);
            continue;
        }
        let f = floats(&w[1..].iter().filter(|x| **x != "=>").copied().collect::<Vec<_>>());
        let mut cam = base.clone();
        let mut subs = Subjects::default();
        subs.set(0, SubjectPose::at(v3(&f[1..4])));
        look.data.offset = f[4];
        look.update_with(f[0], &mut cam, &subs);
        worst = worst.max(err12(&cam, &f[5..17]));
        worst_t = worst_t.max((look.timer - f[17]).abs());
        n += 1;
    }
    println!("FIG lookat.frames={n} worst={worst:e} worst_timer={worst_t:e}");
    assert!(worst < 2e-4, "{worst}");
    assert!(worst_t < 1e-6, "{worst_t}");
}

#[test]
fn damping_matches_the_executable() {
    let (mut worst, mut worst_fov, mut n) = (0.0f32, 0.0f32, 0);
    let mut d = Damping::new(DampingBehaviorData::default());
    let mut subs = Subjects::default();
    subs.set(0, SubjectPose::at([0.0; 3]));
    for line in data("damping").lines() {
        let w: Vec<&str> = line.split_whitespace().collect();
        if w[0] == "damping" {
            d = Damping::new(DampingBehaviorData {
                pos_tau: floats(&w[1..2])[0],
                pos: w[2] == "1",
                orientation_tau: floats(&w[3..4])[0],
                orientation: w[4] == "1",
                fov_tau: floats(&w[5..6])[0],
                fov: w[6] == "1",
                ..Default::default()
            });
            continue;
        }
        let f = floats(&w[1..].iter().filter(|x| **x != "=>").copied().collect::<Vec<_>>());
        let mut cam = camera(&f[1..13]);
        cam.fov = f[13];
        d.update_with(f[0], &mut cam, &subs);
        worst = worst.max(err12(&cam, &f[14..26]));
        worst_fov = worst_fov.max((cam.fov - f[26]).abs());
        n += 1;
    }
    println!("FIG damping.frames={n} worst={worst:e} worst_fov={worst_fov:e}");
    assert!(worst < 1e-3, "{worst}");
    assert!(worst_fov < 1e-5, "{worst_fov}");
}

use ss_camera::behaviors::FixedToWorld;
use ss_camera::seq::FixedToSpline;

#[test]
fn fixed_to_world_matches_the_executable() {
    let (mut worst, mut n) = (0.0f32, 0);
    for line in data("world").lines() {
        let (h, i, o) = split(line);
        let (init, use_pos, use_ori) = (h[1] == "1", h[2] == "1", h[3] == "1");
        let d = FixedToWorldCameraData {
            position_x: i[0],
            position_y: i[1],
            position_z: i[2],
            orientation_qx: i[3],
            orientation_qy: i[4],
            orientation_qz: i[5],
            orientation_qs: i[6],
            field_of_view16_to9: i[7] / ss_camera::math::DEG2RAD,
            field_of_view4_to3: i[8] / ss_camera::math::DEG2RAD,
            range: i[9],
            init_from_previous_cam: init,
            use_set_position: use_pos,
            use_set_orientation: use_ori,
        };
        let _ = d;
        let d = FixedToWorldCameraData { field_of_view16_to9: i[7], field_of_view4_to3: i[8], ..d };
        let mut b = FixedToWorld::new(d);
        b.set_pos = v3(&i[10..13]);
        b.set_basis = [v3(&i[13..16]), v3(&i[16..19]), v3(&i[19..22])];
        b.set_fov = i[22];
        let mut cam = Camera::default();
        b.update(0.0, &mut cam);
        let e = err12(&cam, &o[0..12]).max((cam.fov - o[12]).abs()).max((cam.fov_4_3 - o[13]).abs()).max((cam.range - o[14]).abs());
        worst = worst.max(e);
        n += 1;
    }
    println!("FIG world.cases={n} worst={worst:e}");
    assert!(worst < 2e-6, "{worst}");
}

#[test]
fn fixed_to_spline_matches_the_executable() {
    let (mut worst, mut worst_prog, mut n) = (0.0f32, 0.0f32, 0);
    let mut cam = Camera::default();
    let mut cam_fixed = FixedToSpline::new(FixedToSplineCameraData::default(), Spline { id: 0, length: 0.0, points: vec![], transform: (ss_camera::spline::IDENTITY, [0.0; 3]) });
    for line in data("fspline").lines() {
        let w: Vec<&str> = line.split_whitespace().collect();
        if w[0] == "fspline" {
            let f = floats(&w[2..6]);
            let mut sp = Spline { id: 7, length: f[3], points: vec![], transform: (ss_camera::spline::IDENTITY, [0.0; 3]) };
            for t in w[7..].chunks(1) {
                let v: Vec<&str> = t[0].split('_').collect();
                let c = floats(&v[1..]);
                sp.points.push(ControlPoint { pos: v3(&c), rows: [v3(&c[3..]), v3(&c[6..]), v3(&c[9..])], segment: c[12] });
            }
            let data = FixedToSplineCameraData {
                animate: true,
                use_pos_on_spline: true,
                loop_: w[1] == "1",
                pos_on_spline: f[0],
                time_to_traverse: f[1],
                field_of_view16_to9: f[2],
                field_of_view4_to3: 37.5,
                range: 5.0,
                ..Default::default()
            };
            cam_fixed = FixedToSpline::new(data, sp);
            cam = Camera::default();
            continue;
        }
        let f = floats(&w[1..].iter().filter(|x| **x != "=>").copied().collect::<Vec<_>>());
        cam_fixed.update(f[0], &mut cam);
        worst = worst.max(err12(&cam, &f[1..13]).max((cam.fov - f[13]).abs() * 1e-1).max((cam.range - f[14]).abs()));
        worst_prog = worst_prog.max((cam.spline_progress - f[15]).abs());
        n += 1;
    }
    println!("FIG fspline.frames={n} worst={worst:e} worst_progress={worst_prog:e}");
    assert!(worst < 3e-4, "{worst}");
    assert!(worst_prog < 1e-5, "{worst_prog}");
}

use ss_camera::behaviors::FollowSpline;

#[test]
fn follow_spline_matches_the_executable() {
    let (mut worst, mut worst_prog, mut n) = (0.0f32, 0.0f32, 0);
    let mut cam = Camera::default();
    let mut follow: Option<FollowSpline> = None;
    for line in data("follow").lines() {
        let w: Vec<&str> = line.split_whitespace().collect();
        if w[0] == "follow" {
            let f = floats(&w[2..5]);
            let bar: Vec<usize> = w.iter().enumerate().filter(|(_, x)| **x == "|").map(|(i, _)| i).collect();
            let curve = floats(&w[bar[0] + 1..bar[1]]);
            let mut sp = Spline { id: 7, length: f[2], points: vec![], transform: (ss_camera::spline::IDENTITY, [0.0; 3]) };
            for t in &w[bar[1] + 1..] {
                let v: Vec<&str> = t.split('_').collect();
                let c = floats(&v[1..]);
                sp.points.push(ControlPoint { pos: v3(&c), rows: [v3(&c[3..]), v3(&c[6..]), v3(&c[9..])], segment: c[12] });
            }
            let data = FollowSplineBehaviorData {
                animate: true,
                use_pos_on_spline: w[1] == "1",
                pos_on_spline: f[0],
                time_to_traverse: f[1],
                position_along_spline: curve,
                position_along_spline_abscissa_max: 1.0,
                position_along_spline_ordinate_scale: 1.0,
                ..Default::default()
            };
            follow = Some(FollowSpline::new(data, Box::new(sp)));
            cam = Camera::default();
            continue;
        }
        let f = floats(&w[1..].iter().filter(|x| **x != "=>").copied().collect::<Vec<_>>());
        follow.as_mut().unwrap().update(f[0], &mut cam);
        worst = worst.max(err12(&cam, &f[1..13]));
        worst_prog = worst_prog.max((cam.spline_progress - f[13]).abs());
        n += 1;
    }
    println!("FIG follow.frames={n} worst={worst:e} worst_progress={worst_prog:e}");
    assert!(worst < 3e-4, "{worst}");
    assert!(worst_prog < 1e-5, "{worst_prog}");
}

use ss_camera::seq::FixedToSubject;

#[test]
fn fixed_to_subject_matches_the_executable() {
    let (mut worst, mut worst_aux, mut n) = (0.0f32, 0.0f32, 0);
    let mut cam_b = FixedToSubject::new(FixedToSubjectCameraData::default());
    let mut cam = Camera::default();
    let mut id = 0usize;
    for line in data("fsubject").lines() {
        let w: Vec<&str> = line.split_whitespace().collect();
        if w[0] == "fsubject" {
            let bar = w.iter().position(|x| *x == "|").unwrap();
            let f = floats(&w[bar + 1..]);
            id = w[4].parse().unwrap();
            let d = FixedToSubjectCameraData {
                offset_x: f[0],
                offset_y: f[1],
                offset_z: f[2],
                offset_scale: f[3],
                field_of_view16_to9: f[4],
                field_of_view4_to3: f[5],
                range: f[6],
                subject_id: id as i32,
                orientation_qx: f[7],
                orientation_qy: f[8],
                orientation_qz: f[9],
                orientation_qs: f[10],
                init_from_previous_cam: w[2] == "1",
                fix_to_world_on_init: w[3] == "1",
                ignore_subject_orientation: w[1] == "ignore",
                lock_up_direction: w[1] == "lock_up",
                use_subject_velocity_for_orientation: w[1] == "use_vel",
                just_use_subject_orientation_around_y_axis: w[1] == "just_y",
            };
            cam_b = FixedToSubject::new(d);
            cam_b.set_pos = v3(&f[11..14]);
            cam_b.set_basis = [v3(&f[14..17]), v3(&f[17..20]), v3(&f[20..23])];
            cam_b.set_fov = f[23];
            cam_b.set_fov_4_3 = f[24];
            cam = Camera::default();
            continue;
        }
        let f = floats(&w[1..].iter().filter(|x| **x != "=>").copied().collect::<Vec<_>>());
        let mut subs = Subjects::default();
        let vel = v3(&f[25..28]);
        let mut p0 = pose(&f[1..13]);
        p0.vel = vel;
        subs.set(0, p0);
        if id != 0 {
            let mut pk = pose(&f[13..25]);
            pk.vel = vel;
            subs.set(id, pk);
        }
        cam.basis = ss_camera::spline::IDENTITY;
        cam.pos = [0.0; 3];
        cam_b.update_with(f[0], &mut cam, &subs);
        let o = &f[28..];
        let e = err12(&cam, &o[0..12]).max((cam.fov - o[12]).abs()).max((cam.fov_4_3 - o[13]).abs()).max((cam.range - o[14]).abs());
        worst = worst.max(e);
        worst_aux = worst_aux.max((cam.aux[0] - o[15]).abs() / o[15].abs().max(1.0));
        n += 1;
    }
    println!("FIG fsubject.frames={n} worst={worst:e} worst_aux_rel={worst_aux:e}");
    assert!(worst < 3e-4, "{worst}");
    assert!(worst_aux < 1e-3, "{worst_aux}");
}
