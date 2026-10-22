//! The seven drones of a Survival event on the real sim (docs/51 section 6.21). Skipped without the game folder.
mod common;
use ss_assets::ark::ArkSource;
use ss_driving::car::Controls;
use ss_sandbox::ai::AiOptions;
use ss_sandbox::{Archives, Options, Sim};

fn options(level: &str) -> Options {
    Options {
        level: level.into(),
        subtrack: 'a',
        race: true,
        laps: 42,
        game_mode: Some("Nemesis".into()),
        survival: Some([0.0, 90_000.0, 80_000.0, 70_000.0, 60_000.0, 50_000.0, 40_000.0, 30_000.0]),
        ai: Some(AiOptions { count: 7, cars: vec!["Musclecar_Drone".into(); 7], rubber_band: false, drive_player: true, ..AiOptions::default() }),
        ..Options::default()
    }
}

#[test]
fn seven_drones_drive_the_lane_ahead_of_the_human_and_are_put_back_near_the_trucks() {
    let Some(data) = common::game_data() else { return eprintln!("game data absent: skipped") };
    let resident = common::resident(&data);
    for level in ["nem_downtown", "nem_storm"] {
        let (_, main, statics, stream) = common::levels(&data).into_iter().find(|l| l.0 == level).unwrap();
        let a = Archives { resident: &resident as &dyn ArkSource, main: &main, statics: &statics, stream: &stream };
        let mut sim = Sim::new(&a, &options(level)).unwrap();
        let spec = ss_sandbox::ai_vehicles::ai_spec(&resident, "Musclecar_Drone").expect("the drone's AI physics file").1;
        let mut rows = Vec::new();
        for t in 1..=60 * 90u32 {
            sim.tick(&Controls::default());
            if t % (60 * 15) == 0 {
                let (race, track, ai) = (sim.race.as_ref().unwrap(), sim.track.as_ref().unwrap(), sim.ai.as_ref().unwrap());
                let h = race.distance(track);
                let gaps: Vec<i32> = ai.cars.iter().map(|c| ss_modes::convoy::wrap(track.circuit, c.race.distance(track) - h) as i32).collect();
                let speeds: Vec<i32> = ai.cars.iter().map(|c| sim.level.world.body(c.car.body).lin_vel.len() as i32).collect();
                rows.push((t / 60, gaps, speeds));
            }
        }
        let sv = sim.survival.as_ref().unwrap();
        println!("FIG d41.drones.{level}.spec={spec} respots={} rows={rows:?}", sv.drone_respots());
        assert_eq!(sim.ai.as_ref().unwrap().cars.len(), 7);
        let last = &rows.last().unwrap().1;
        assert!(last.iter().all(|g| g.abs() < 700), "{rows:?}");
    }
}

#[test]
fn the_drone_modes_follow_the_distances_of_the_original() {
    use ss_sandbox::survival::{drone_mode, drone_speed};
    assert_eq!(drone_mode(60.0, 200.0, -100.0), 1);
    assert_eq!(drone_mode(40.0, 200.0, -100.0), 0);
    assert_eq!(drone_mode(90.0, 200.0, -100.0), 2);
    assert_eq!(drone_mode(60.0, 80.0, -100.0), 0);
    assert_eq!(drone_mode(60.0, 80.0, -10.0), 2);
    assert_eq!(drone_speed(0, 100.0, 50.0), 110.0);
    assert!((drone_speed(1, 100.0, 50.0) - 57.5).abs() < 1e-4 && (drone_speed(2, 100.0, 50.0) - 42.5).abs() < 1e-4);
}

/// Whole events with the barrels and the drones (the autopilot drives; the run ends on the sudden-death wreck): the figures docs/51 section 6.21 quotes.
#[test]
fn whole_events_with_the_barrels_and_the_drones() {
    let Some(data) = common::game_data() else { return eprintln!("game data absent: skipped") };
    let resident = common::resident(&data);
    for level in ["nem_storm", "nem_downtown"] {
        let (_, main, statics, stream) = common::levels(&data).into_iter().find(|l| l.0 == level).unwrap();
        let a = Archives { resident: &resident as &dyn ArkSource, main: &main, statics: &statics, stream: &stream };
        let mut sim = Sim::new(&a, &options(level)).unwrap();
        let mut ticks = 0u32;
        while ticks < 60 * 420 && sim.outcome().is_none() {
            sim.tick(&Controls::default());
            ticks += 1;
        }
        let sv = sim.survival.as_ref().unwrap();
        let (r, b) = (sv.run.as_ref().unwrap(), sv.barrels.as_ref().unwrap());
        println!(
            "FIG d41.whole_all.{level} ticks={ticks} passed={} points={} sudden_death_s={:?} thrown={} exploded={} barrel_wrecks={} drone_respots={} over={}",
            r.trucks_passed,
            r.points(),
            r.sudden_death_at,
            b.thrown,
            b.exploded,
            b.wrecks,
            sv.drone_respots(),
            r.over()
        );
        assert!(r.over(), "the event ends on a wreck of the sudden death within 7 minutes");
    }
}
