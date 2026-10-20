//! Tests on the shipped parameter files (`out/resident`, extracted from the game); they skip when it is absent.

use ss_ai::dcb::{Mode, RaceSetupDcb};
use ss_ai::difficulty;
use ss_ai::difficulty_gen::DifficultySetting;
use ss_ai::drivers;
use ss_ai::params;
use ss_ai::percar::PerCarTable;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../out")
}

fn read(rel: &str) -> Option<String> {
    let b = std::fs::read(root().join("resident").join(rel)).ok()?;
    Some(b.iter().map(|&c| c as char).collect())
}

macro_rules! data {
    ($rel:expr) => {
        match read($rel) {
            Some(t) => t,
            None => {
                eprintln!("skipped: out/resident/{} absent", $rel);
                return;
            }
        }
    };
}

fn load(stem: &str) -> Option<difficulty::Loaded> {
    Some(difficulty::load(&read(&format!("gamelogic/difficultymodifiers/{stem}.params"))?))
}

/// Variables of the two "hardest" files that the executable does not register (older schema): the loader skips them.
const HARDEST_UNKNOWN: [&str; 13] = [
    "Extra compensation when Skill == 0",
    "Look Ahead Multiplier when Skill == 0",
    "Speed Multiplier when Skill == 0",
    "Powerplay chances on AI for skill 0",
    "Powerplay chances on AI for skill 1",
    "Powerplay chances on player for skill 0",
    "Powerplay chances on player for skill 1",
    "Route Changer chances near player for skill 0",
    "Route Changer chances near player for skill 1",
    "Route Changer chances when player is not near for skill 0",
    "Route Changer chances when player is not near for skill 1",
    "Shortcut chances for skill 0",
    "Shortcut chances for skill 1",
];

#[test]
fn every_variable_of_the_current_schema_binds_and_the_hardest_files_carry_13_unregistered_names() {
    let _ = data!("gamelogic/difficultymodifiers/001default.params");
    for stem in ["001default", "champ", "elimination"] {
        let l = load(stem).unwrap();
        assert!(l.unknown.is_empty(), "{stem}: {:?}", l.unknown);
        assert_eq!(l.applied, 82, "{stem}");
    }
    for stem in ["002hardestppsc", "003hardest"] {
        let l = load(stem).unwrap();
        let mut got = l.unknown.clone();
        got.sort();
        let mut want: Vec<String> = HARDEST_UNKNOWN.iter().map(|s| s.to_string()).collect();
        want.sort();
        assert_eq!(got, want, "{stem}");
        assert_eq!(l.applied, 63, "{stem}");
    }
}

#[test]
fn default_file_values() {
    let _ = data!("gamelogic/difficultymodifiers/001default.params");
    let d = load("001default").unwrap().setting;
    assert_eq!(d.speed_multiplier.values.len(), 10);
    assert!((d.speed_multiplier_at(0.0) - 0.6).abs() < 1e-6 && (d.speed_multiplier_at(1.0) - 1.0).abs() < 1e-6);
    assert_eq!(d.gap_to_player(1), Some((-250.0, -700.0)));
    assert_eq!(d.gap_to_player(7), Some((50.0, 0.0)));
    assert_eq!(d.initial_distance, [0.0, -250.0, -175.0, -100.0, -50.0, 0.0, 100.0, 50.0]);
    assert_eq!(d.final_distance, [0.0, -700.0, -500.0, -300.0, -200.0, -100.0, 50.0, 0.0]);
    assert_eq!((d.just_ahead_start, d.just_ahead_min, d.just_behind_start), (100.0, 250.0, 300.0));
    assert_eq!((d.any_ahead_start, d.any_ahead_min, d.any_behind_start), (200.0, 500.0, 600.0));
    assert!(d.fail_safe);
    assert_eq!(d.time_to_set_skill1, 0.0);
    assert!((d.powerplay_on_player_chance_per_lap - 0.18).abs() < 1e-6);
    assert_eq!(d.powerplay_multiplier(4), Some(0.8999999));
    assert_eq!(d.powerplay_multiplier(8), Some(0.0));
}

#[test]
fn registrar_binds_two_names_to_one_field_and_leaves_any_behind_max_at_the_constructor_value() {
    let _ = data!("gamelogic/difficultymodifiers/001default.params");
    let d = load("001default").unwrap().setting;
    assert_eq!(d.just_behind_max, 900.0);
    assert_eq!(d.any_behind_max, DifficultySetting::default().any_behind_max);
    assert_eq!(d.any_behind_max, 700.0);
}

#[test]
fn variants_differ_from_the_default_as_measured() {
    let _ = data!("gamelogic/difficultymodifiers/001default.params");
    let d = load("001default").unwrap().setting;
    let e = load("elimination").unwrap().setting;
    assert_eq!(e.any_ahead_min, 550.0);
    assert_eq!(DifficultySetting { any_ahead_min: 500.0, ..e.clone() }, d);
    let c = load("champ").unwrap().setting;
    assert_eq!(c.powerplay_multiplier(1), Some(1.2));
    assert_eq!(c.powerplay_multiplier(2), Some(1.1));
    let h = load("003hardest").unwrap().setting;
    assert_eq!(h.speed_multiplier.values, vec![1.0; 10]);
    assert!(h.initial_distance.iter().chain(&h.final_distance).all(|&x| x == 10000.0));
    // one file is loaded: what it lacks keeps the constructor value (multipliers, neighbour distances, fail safe)
    let k = DifficultySetting::default();
    assert_eq!(h.place_multiplier, k.place_multiplier);
    assert_eq!((h.just_ahead_start, h.any_behind_max, h.fail_safe), (k.just_ahead_start, k.any_behind_max, k.fail_safe));
    assert_eq!(h.time_to_set_skill1, 6.0);
}

#[test]
fn per_car_table_has_62_cars_and_monotone_cornering_speeds() {
    let t = PerCarTable::parse(&data!("ssai/percarinfo.params"));
    assert_eq!(t.cars.len(), 62);
    let m = t.get("Musclecar_01").unwrap();
    assert_eq!((m.drift_curvature_ahead_factor, m.drift_distance_ahead_at_180mph, m.drift_sideways_factor), (1.0, 80.0, 0.2));
    assert_eq!((m.max_speed_radius_20m, m.max_speed_radius_40m, m.max_speed_radius_60m), (55.0, 100.0, 155.0));
    assert!(t.cars.iter().all(|(_, c)| c.max_speed_radius_20m <= c.max_speed_radius_40m && c.max_speed_radius_40m <= c.max_speed_radius_60m));
    assert!(t.cars.iter().all(|(_, c)| c.drift_sideways_factor >= 0.0 && c.drift_sideways_factor <= 2.0));
}

fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        // out/preview and out/viewer hold copies of extracted files
        if p.is_dir() && p.parent().is_some_and(|q| q.ends_with("out")) && matches!(p.file_name().and_then(|n| n.to_str()), Some("preview" | "viewer")) {
            continue;
        }
        if p.is_dir() {
            walk(&p, out);
        } else if e.metadata().map(|m| m.len() < 200_000).unwrap_or(false)
            && let Ok(b) = std::fs::read(&p)
                && b.starts_with(b"!directory: /SSAI/PerCarInfo/") {
                    out.push(p);
                }
    }
}

#[test]
fn forty_seven_car_and_track_overrides_merge_into_the_table() {
    let mut t = PerCarTable::parse(&data!("ssai/percarinfo.params"));
    let mut files = Vec::new();
    walk(&root(), &mut files);
    assert_eq!(files.len(), 47);
    let mut cars = BTreeSet::new();
    for f in &files {
        let text: String = std::fs::read(f).unwrap().iter().map(|&c| c as char).collect();
        let before = t.cars.len();
        assert_eq!(t.apply(&text), 0, "{f:?}");
        assert_eq!(t.cars.len(), before, "{f:?}: every override names a car of the table");
        cars.insert(params::parse(&text).roots[0].clone());
    }
    assert_eq!(cars.len(), 20);
}

#[test]
fn drivers_database_has_120_drivers() {
    let d = drivers::parse(&data!("gamelogic/aidriversdatabase/aidriversdatabase.params"));
    assert_eq!(d.len(), 120);
    assert_eq!(d.iter().filter(|x| x.set == "ChampionshipDrivers").count(), 28);
    assert_eq!(d.iter().filter(|x| x.set == "GenericDrivers").count(), 92);
    assert!(d.iter().all(|x| [0.2, 0.4, 0.6, 0.8].iter().any(|s| (x.skill - s).abs() < 1e-6)));
    assert!(d.iter().all(|x| x.achievement_levels.len() == 19 && x.achievement_levels.iter().all(|&l| l == 0)));
    assert_eq!(d.iter().map(|x| x.vehicle.as_str()).collect::<BTreeSet<_>>().len(), 39);
    let names: BTreeSet<_> = d.iter().filter(|x| x.set == "ChampionshipDrivers").map(|x| x.name.as_str()).collect();
    assert_eq!(names, BTreeSet::from(["BRAWN", "LIVE WIRE", "RAPTOR", "RIGG", "THE HAMMER", "TORPEDO", "VIXEN"]));
    let rigg = d.iter().find(|x| x.id == "AI_Driver_No_01").unwrap();
    assert_eq!((rigg.name.as_str(), rigg.skill, rigg.vehicle.as_str(), rigg.number), ("RIGG", 0.8, "Unique_07", -7));
}

#[test]
fn dcb_chain_reads_the_race_setup() {
    let d = RaceSetupDcb::parse(&data!("gamelogic/racesetupstatic.params"));
    assert_eq!((d.easy, d.medium, d.hard), (0.55, 0.8, 1.1));
    assert_eq!(d.demo, 0.7); // absent from the file: exe fallback
    assert_eq!(d.max_player_dcb, 0.55);
    let race: Vec<f32> = (1..=8).map(|p| (d.increment(Mode::Race, p).unwrap() * 1000.0).round() / 1000.0).collect();
    assert_eq!(race, [0.03, 0.015, 0.0, -0.015, -0.03, -0.045, -0.06, -0.075]);
    let heli: Vec<f32> = (1..=8).map(|p| (d.increment(Mode::Helicopter, p).unwrap() * 1000.0).round() / 1000.0).collect();
    assert_eq!(heli, [0.06, 0.03, 0.0, -0.03, -0.06, -0.09, -0.12, -0.15]);
    let tt = d.increment(Mode::TimeTrial, 2).unwrap();
    assert_eq!(tt, 0.0);
}

#[test]
fn skill_update_buffer_distance_is_200_in_the_data() {
    let t = data!("gamelogic/gameplayparameters.params");
    let p = params::parse(&t);
    assert_eq!(p.group("/GameplayParameters/AI Skills").unwrap().float("Skill update buffer distance"), Some(200.0));
}
