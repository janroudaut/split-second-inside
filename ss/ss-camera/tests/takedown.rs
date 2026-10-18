use ss_camera::rig::Library;
use ss_camera::takedown::{crc32, lookup_names, time_budget, SequenceTable, TakedownPlayer};
use ss_camera::subject::{SubjectPose, Subjects};
use std::rc::Rc;

#[test]
fn crc_is_the_unfinished_standard_crc32_and_names_follow_the_count() {
    assert_eq!(crc32("123456789"), !0xCBF4_3926);
    assert_eq!(lookup_names("pa01_x_p", 1), ["pa01_x_p"]);
    assert_eq!(lookup_names("pa01_x_p", 3), ["pa01_x_p3", "pa01_x_p"]);
}

#[test]
fn replay_budget_is_capped_at_three_seconds_and_shrinks_with_the_marker_age() {
    let dt = 1.0 / 60.0;
    assert_eq!(time_budget(0, dt), 3.0);
    assert!((time_budget(250, dt) - 100.0 * dt).abs() < 1e-6);
    assert!(time_budget(350, dt) == 0.0 && time_budget(360, dt) < 0.0);
}

fn level(name: &str) -> Option<Library> {
    let root = format!("{}/../../out", env!("CARGO_MANIFEST_DIR"));
    let mut lib = Library::default();
    let mut any = false;
    for dir in [format!("{root}/levels/{name}/_unnamed"), format!("{root}/resident/_unnamed"), format!("{root}/resident/cameras/commoncameras")] {
        let Ok(rd) = std::fs::read_dir(dir) else { continue };
        for e in rd.flatten() {
            let t = String::from_utf8_lossy(&std::fs::read(e.path()).unwrap_or_default()).into_owned();
            if t.starts_with("<Root") && t.contains("<Camera ") {
                lib.add_cameras_xml(&t);
                any = true;
            } else if t.contains("<Spline ID") {
                lib.add_splines(&t);
            } else if t.starts_with("!directory:") {
                lib.add_params(&t);
            }
        }
    }
    any.then_some(lib)
}

#[test]
fn takedown_sequences_of_a_level_are_found_by_crc_and_play_by_name() {
    let Some(lib) = level("airport_test_03") else { return };
    let lib = Rc::new(lib);
    let table = SequenceTable::new(&lib);
    let scenarios = lib.takedown_scenarios();
    let named: Vec<_> = scenarios.iter().filter(|s| s.name.starts_with("pa") || s.name.starts_with("rca")).collect();
    assert!(named.len() >= 10, "{}", named.len());
    for s in &named {
        let i = table.find(&s.name, 1).expect("every sequence is found by its CRC");
        assert_eq!(scenarios[i].name.to_ascii_lowercase(), s.name.to_ascii_lowercase());
    }
    let mut subs = Subjects::default();
    subs.set(0, SubjectPose::at([0.0, 0.5, 0.0]));
    let (mut playable, mut frames) = (0, 0);
    for s in &scenarios {
        let mut p = TakedownPlayer::new(lib.clone(), s.clone());
        let mut n = 0;
        while n < 400 {
            match p.update(1.0 / 60.0, &subs) {
                Some(f) => {
                    assert!(f.camera.pos.iter().all(|v| v.is_finite()) && f.camera.fov > 0.0);
                    n += 1;
                }
                None => break,
            }
        }
        playable += usize::from(n > 0);
        frames += n;
    }
    println!("FIG takedown.airport.scenarios={} playable_by_name={playable} frames={frames}", scenarios.len());
    assert!(playable > 0);
}
