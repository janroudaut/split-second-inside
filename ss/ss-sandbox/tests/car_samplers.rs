//! The engine-fed pixel samplers of a car body (skipped without the game folder): the livery map and the reflection map sit on a different unit in
//! each shader, and a unit shared with the shader's own `colour` texture, so the car scene binds them by name and never by unit.
mod common;
use ss_assets::ark::ArkSource;
use ss_assets::model::Model;
use ss_materials::materials::{model_materials, Source};
use ss_materials::Library;
use std::collections::{BTreeMap, BTreeSet};

#[test]
fn livery_and_reflection_samplers_are_found_by_name_not_by_unit() {
    let Some(data) = common::game_data() else { return eprintln!("game data absent: skipped") };
    let resident = common::resident(&data);
    let d = ss_sandbox::archives::entry(&resident as &dyn ArkSource, "vehicles/bodies/truck_03/truck_03_high.model").unwrap();
    let m = Model::parse(&d).unwrap();
    let lib = Library::from_ark(&resident as &dyn ArkSource);
    let mm = model_materials(&m, &[&lib], 1);
    let mut engine: BTreeMap<String, BTreeSet<u32>> = BTreeMap::new();
    let mut own_on_unit10 = 0;
    for e in &mm.entries {
        let Ok(mat) = &e.material else { continue };
        for b in mat.bindings().unwrap() {
            if b.kind != ss_materials::cxf::SAMPLER || b.stage != ss_shader::Stage::Pixel {
                continue;
            }
            match b.source {
                Source::Engine => {
                    engine.entry(b.name.to_owned()).or_default().insert(b.code_register());
                }
                Source::Sampler(_) if b.code_register() == 10 => own_on_unit10 += 1,
                _ => {}
            }
        }
    }
    println!("FIG engine samplers {engine:?} own samplers on unit 10: {own_on_unit10}");
    assert_eq!(engine["vehicle_diffuseMap"], BTreeSet::from([10]));
    assert_eq!(engine["ParaboloidEnvMap_paraboloidEnvMapFront"], BTreeSet::from([10, 11, 12]));
    assert!(own_on_unit10 > 0, "materials with their own texture on unit 10 would receive the livery under a by-unit binding");
}
