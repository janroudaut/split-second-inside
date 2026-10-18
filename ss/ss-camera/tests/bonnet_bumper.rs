use ss_camera::bonnet_params::BonnetParams;
use ss_camera::bumper_params::BumperParams;

fn real(name: &str) -> Option<String> {
    std::fs::read_to_string(format!("{}/../../out/resident/_unnamed/{name}.txt", env!("CARGO_MANIFEST_DIR"))).ok()
}

/// (hash of the file path, settings that received a value): the registrars read 167 bonnet and 119 bumper settings; the other entries of a
/// file (different group path, stale generation of the tool) are dead data and the setting keeps its constructor default.
const BONNET: [(&str, usize); 3] = [("5935e29d", 82), ("cf07854f", 99), ("23cb8fd1", 94)];
const BUMPER: [(&str, usize); 6] =
    [("4d5b883d", 119), ("f219ddbb", 119), ("8c913269", 119), ("b26cdc03", 119), ("088c4cbd", 119), ("f03b272f", 119)];

#[test]
fn shipped_files_parse() {
    for (h, want) in BONNET {
        let Some(t) = real(h) else { continue };
        let (_, n) = BonnetParams::from_text_counted(&t).unwrap();
        assert_eq!(n, want, "bonnet {h}");
    }
    for (h, want) in BUMPER {
        let Some(t) = real(h) else { continue };
        let (p, n) = BumperParams::from_text_counted(&t).unwrap();
        assert_eq!(n, want, "bumper {h}");
        assert_eq!(p.vertical_fov.speed_to_fov_curve.values.len(), 10, "bumper {h}");
    }
}

#[test]
fn bonnet_dead_groups_keep_the_constructor_defaults() {
    let Some(t) = real("5935e29d") else { return };
    let p = BonnetParams::from_text(&t).unwrap();
    let d = BonnetParams::default();
    assert_eq!(p.basic_position.distance, -0.5359375);
    assert_eq!(p.shake_collisions_car, d.shake_collisions_car, "DefaultBonnet carries Collisions_Car at the top level, the registrar reads Shake/Collisions_Car");
    assert_eq!(p.vertical_fov, d.vertical_fov, "DefaultBonnet carries the stale FovAtLowSpeed layout");
}
