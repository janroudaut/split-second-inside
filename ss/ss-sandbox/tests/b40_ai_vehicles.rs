//! B40: each AI car runs the vehicle `AssignAIVehicles` (`0x517e90`) gives its driver, with that vehicle's AI physics file (docs/44 section 5h). Skipped without the game folder.
mod common;
use ss_ai::drivers;
use ss_assets::ark::ArkSource;
use ss_sandbox::ai::AiOptions;
use ss_sandbox::ai_vehicles::{ai_spec, parse_database, roster};
use ss_sandbox::archives::entry;
use ss_sandbox::{Archives, Options, Sim};
use ss_vehicle::Params;

fn resident() -> Option<common::FileArk> {
    Some(common::resident(&common::game_data()?))
}

fn level(db: &[ss_sandbox::ai_vehicles::Vehicle], id: &str) -> f32 {
    db.iter().find(|v| v.id.eq_ignore_ascii_case(id)).map_or(0.0, |v| v.skill_level)
}

#[test]
fn every_vehicle_of_the_driver_database_has_an_ai_physics_file() {
    let Some(r) = resident() else { return };
    let text = entry(&r, "gamelogic/aidriversdatabase/aidriversdatabase.params").unwrap();
    let all = drivers::parse(&String::from_utf8_lossy(&text));
    let mut names: Vec<&str> = all.iter().map(|d| d.vehicle.as_str()).collect();
    names.sort();
    names.dedup();
    assert_eq!(names.len(), 39);
    for v in names {
        assert!(ai_spec(&r, v).is_some(), "{v}: no AI physics file");
    }
}

#[test]
fn an_ai_file_crashes_and_understeers_differently_from_the_human_one() {
    let Some(r) = resident() else { return };
    let (ai, file) = ai_spec(&r, "Musclecar_01").unwrap();
    assert_eq!(file, "aimusclecar_01");
    let human = ss_driving::params_text::TextParams::parse(&String::from_utf8_lossy(&entry(&r, "vehicles/handling/configs/musclecar_01.params").unwrap())).unwrap();
    let c = &ai.settings.collision;
    assert_eq!(human.float("Collision/CrashCriterion", "Speed Change On Collision For Crash - Forward - Environment"), Some(40.0));
    assert_eq!(c.speed_change_on_collision_for_crash_forward_environment, 30.0);
    assert_eq!((c.understeer_on_car_collisions, c.area_of_affect_increases_crash_vulnerability_by), (1.0, 5.0));
    assert_eq!(human.float("Collision", "UndersteerOnCarCollisions"), Some(0.2));
}

#[test]
fn rosters_come_from_the_skill_windows_and_are_deterministic() {
    let Some(r) = resident() else { return };
    let db = parse_database(&String::from_utf8_lossy(&entry(&r, "vehicles/vehicledatabase.xml").unwrap()));
    let human = level(&db, "Musclecar_12");
    for floor in [0.2, 0.4, 0.6, 0.8] {
        let target = human.max(floor);
        let g = roster(&r, false, "Musclecar_12", floor, 0.55, 7, drivers::GENERIC_SEED);
        assert_eq!(g.len(), 7, "floor {floor}");
        assert!(g.iter().all(|v| (level(&db, v) - target).abs() < 0.15), "floor {floor}: {g:?}");
        assert_eq!(g, roster(&r, false, "Musclecar_12", floor, 0.55, 7, drivers::GENERIC_SEED));
        let c = roster(&r, true, "Musclecar_12", floor, 0.55, 7, drivers::GENERIC_SEED);
        assert!(!c.is_empty() && c.iter().all(|v| v.starts_with("Unique_") && (-0.19..0.01).contains(&(level(&db, v) - target))), "floor {floor}: {c:?}");
    }
    assert_ne!(roster(&r, false, "Musclecar_12", 0.6, 0.55, 7, 1), roster(&r, false, "Musclecar_12", 0.6, 0.55, 7, 2));
}

#[test]
fn the_cars_of_a_race_run_their_own_physics() {
    let Some(data) = common::game_data() else { return };
    let resident = common::resident(&data);
    let (_, main, statics, stream) = common::levels(&data).into_iter().find(|l| l.0 == "downtown").unwrap();
    let a = Archives { resident: &resident as &dyn ArkSource, main: &main, statics: &statics, stream: &stream };
    let cars = roster(&resident, false, "Musclecar_12", 0.8, 0.55, 7, drivers::GENERIC_SEED);
    let o = Options { level: "downtown".into(), subtrack: 'a', race: true, ai: Some(AiOptions { cars: cars.clone(), ..AiOptions::default() }), ..Options::default() };
    let mut sim = Sim::new(&a, &o).unwrap();
    let ai = sim.ai.as_ref().unwrap();
    assert_eq!(ai.cars.len(), 7);
    for (c, id) in ai.cars.iter().zip(&cars) {
        let (spec, _) = ai_spec(&resident, id).unwrap();
        assert_eq!(c.car.spec.settings, spec.settings, "{id}");
    }
    assert!(ai.cars.iter().any(|c| c.car.spec.settings != sim.car.spec.settings), "the AI cars are not clones of the player's");
    for _ in 0..600 {
        sim.tick(&ss_driving::car::Controls::default());
    }
}
