//! The race sequences of the extracted levels (`out/levels/<level>/_unnamed/*.txt`); skipped when the extraction is absent.

use ss_camera::rig::{Library, SequencePlayer};
use std::rc::Rc;
use ss_camera::subject::{SubjectPose, Subjects};

fn level(name: &str) -> Option<Library> {
    let dir = format!("{}/../../out/levels/{name}/_unnamed", env!("CARGO_MANIFEST_DIR"));
    let mut lib = Library::default();
    let mut any = false;
    for e in std::fs::read_dir(dir).ok()? {
        let p = e.ok()?.path();
        if p.extension().is_none_or(|x| x != "txt") {
            continue;
        }
        let t = String::from_utf8_lossy(&std::fs::read(&p).ok()?).into_owned();
        if t.starts_with("<Root") && t.contains("<Camera ") {
            lib.add_cameras_xml(&t);
            any = true;
        } else if t.contains("<Spline ID") {
            lib.add_splines(&t);
        } else if t.starts_with("!directory:") {
            lib.add_params(&t);
        }
    }
    any.then_some(lib)
}

#[test]
fn startline_sequence_of_every_race_level() {
    let mut subs = Subjects::default();
    subs.set(0, SubjectPose::at([0.0, 0.0, 0.0]));
    let mut seen = 0;
    for name in ["airport_test_03", "docks", "downtown", "graveyard", "powerplant"] {
        let Some(lib) = level(name) else { continue };
        let def = lib.sequence("startline_p").unwrap_or_else(|| panic!("{name}: no startline_p"));
        assert_eq!(def.shots.len(), 4, "{name}");
        assert_eq!(def.length, 5.0);
        let lib = Rc::new(lib);
        let mut p = SequencePlayer::new(lib.clone(), def.clone());
        let mut last = None;
        let mut frames = 0;
        while let Some(c) = p.update(1.0 / 60.0, &subs, &ss_camera::Camera::default()) {
            assert!(c.pos.iter().all(|v| v.is_finite()) && c.fov.is_finite() && c.fov > 0.0, "{name} frame {frames}: {c:?}");
            last = Some(c.clone());
            frames += 1;
        }
        println!("FIG startline.{name}.frames={frames} cameras={:?} last_fov_deg={:.1}", def.shots.iter().map(|s| s.camera.as_deref().unwrap_or("")).collect::<Vec<_>>(), last.unwrap().fov.to_degrees());
        for s in &def.shots {
            let cam = s.camera.as_deref().unwrap();
            let rig = lib.build(cam).unwrap_or_else(|| panic!("{name}: {cam} does not build"));
            assert!(rig.skipped.is_empty(), "{name} {cam}: skipped {:?}", rig.skipped);
        }
        assert!((299..=301).contains(&frames), "{frames}");
        seen += 1;
    }
    println!("FIG startline.levels={seen}");
}


fn load_dir(lib: &mut Library, dir: &str) -> bool {
    let Ok(rd) = std::fs::read_dir(dir) else { return false };
    for e in rd.flatten() {
        let p = e.path();
        if p.extension().is_none_or(|x| x != "txt" && x != "xml") {
            continue;
        }
        let t = String::from_utf8_lossy(&std::fs::read(&p).unwrap_or_default()).into_owned();
        if t.starts_with("<Root") && t.contains("<Camera ") {
            lib.add_cameras_xml(&t);
        } else if t.contains("<Spline ID") {
            lib.add_splines(&t);
        } else if t.starts_with("!directory:") {
            lib.add_params(&t);
        }
    }
    true
}

#[test]
fn resident_start_variants_build() {
    let root = format!("{}/../../out", env!("CARGO_MANIFEST_DIR"));
    let mut lib = Library::default();
    if !load_dir(&mut lib, &format!("{root}/resident/_unnamed")) {
        return;
    }
    load_dir(&mut lib, &format!("{root}/resident/cameras/commoncameras"));
    let variants = lib.sequence_variants("startline_p");
    let shot_names = |v: &ss_camera::rig::SequenceDef| v.shots.iter().map(|s| s.camera.clone().unwrap_or_default()).collect::<Vec<_>>();
    let mut distinct: Vec<Vec<String>> = Vec::new();
    for v in &variants {
        let n = shot_names(v);
        if !distinct.contains(&n) {
            distinct.push(n);
        }
    }
    println!("FIG resident.startline_p.files={} distinct={}", variants.len(), distinct.len());
    let pick = variants.iter().find(|v| shot_names(v) == ["FarLookat1", "BumperShot1", "RearShot1", ""]).expect("the variant seen on the original");
    let mut missing = Vec::new();
    for s in &pick.shots {
        let Some(c) = s.camera.as_deref() else { continue };
        match lib.build(c) {
            Some(r) => println!("FIG resident.{c}.skipped={:?} effects={}", r.skipped, r.effects.len()),
            None => missing.push(c.to_string()),
        }
    }
    assert!(missing.is_empty(), "{missing:?}");
    assert_eq!((pick.length, pick.shots.last().map(|s| (s.start, s.transition, s.non_linear))), (5.0, Some((3.0, 1.5, true))));
}

#[test]
fn debug_shots() {
    let root = format!("{}/../../out", env!("CARGO_MANIFEST_DIR"));
    let mut lib = Library::default();
    if !load_dir(&mut lib, &format!("{root}/resident/_unnamed")) {
        return;
    }
    load_dir(&mut lib, &format!("{root}/resident/cameras/commoncameras"));
    let mut subs = Subjects::default();
    subs.set(0, SubjectPose::at([0.0, 0.5, 0.0]));
    for name in ["FarLookat1", "BumperShot1", "RearShot1"] {
        let mut rig = lib.build(name).unwrap();
        for k in 0..60 {
            let c = rig.update(1.0 / 60.0, &subs).clone();
            if k % 20 == 0 || k == 59 {
                println!("{name} t={:.2} pos={:.2?} fwd={:.2?} fov={:.1}", (k + 1) as f32 / 60.0, c.pos, c.basis[2], c.fov.to_degrees());
            }
        }
    }
}
