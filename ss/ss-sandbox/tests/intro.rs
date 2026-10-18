//! The start cinematic on a real level (skipped without the game folder): the camera set in force is the one chosen by content.
mod common;
use ss_assets::ark::ArkSource;
use ss_camera::subject::{SubjectPose, Subjects};
use ss_sandbox::intro::Intro;
use ss_sandbox::Archives;

#[test]
fn the_original_set_is_in_force_on_every_race_level() {
    let Some(data) = common::game_data() else { return eprintln!("game data absent: skipped") };
    let resident = common::resident(&data);
    let mut subs = Subjects::default();
    subs.set(0, SubjectPose::at([0.0, 0.5, 0.0]));
    let mut seen = 0;
    for (name, main, statics, stream) in common::levels(&data) {
        if !["airport_test_03", "docks", "downtown", "graveyard", "powerplant"].contains(&name.as_str()) {
            continue;
        }
        let a = Archives { resident: &resident as &dyn ArkSource, main: &main, statics: &statics, stream: &stream };
        let intro = Intro::new(&a).unwrap_or_else(|| panic!("{name}: no start sequence"));
        let fovs: Vec<f32> = intro.shot_fovs(&subs).into_iter().flatten().collect();
        println!("FIG intro.{name}.fov_deg={fovs:.1?}");
        assert_eq!(fovs.len(), 3, "{name}: three shots with a camera");
        assert!((fovs[0] - 10.7).abs() < 0.2 && (fovs[1] - 71.3).abs() < 0.2 && (fovs[2] - 49.3).abs() < 0.2, "{name}: {fovs:?}");
        seen += 1;
    }
    assert!(seen > 0);
}
