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
