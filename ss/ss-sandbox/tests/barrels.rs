//! The barrels of a Survival event on the real sim (docs/51 section 6.20): the trucks throw them, they fall on the road, an explosion near the car wrecks or shoves it, the run
//! goes on. Skipped without the game folder.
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
        ai: Some(AiOptions { count: 0, drive_player: true, ..AiOptions::default() }),
        ..Options::default()
    }
}

#[derive(Debug, Default, PartialEq)]
struct Tally {
    thrown: u32,
    touched: u32,
    exploded: u32,
    wrecks: u32,
    passed: i32,
    points: i32,
    ticks: u32,
    crashed_ticks: u32,
    max_alive: usize,
    first_throw: Option<u32>,
}

fn run(level: &str, seconds: u32, barrels: bool) -> Option<Tally> {
    let data = common::game_data()?;
    let resident = common::resident(&data);
    let (_, main, statics, stream) = common::levels(&data).into_iter().find(|l| l.0 == level)?;
    let a = Archives { resident: &resident as &dyn ArkSource, main: &main, statics: &statics, stream: &stream };
    let mut sim = Sim::new(&a, &options(level)).unwrap();
    sim.survival.as_mut().unwrap().barrels_enabled = barrels;
    let mut t = Tally::default();
    while t.ticks < 60 * seconds && sim.outcome().is_none() {
        sim.tick(&Controls::default());
        t.ticks += 1;
        let sv = sim.survival.as_ref().unwrap();
        if let Some(b) = &sv.barrels {
            t.max_alive = t.max_alive.max(b.alive());
            if t.first_throw.is_none() && b.thrown > 0 {
                t.first_throw = Some(t.ticks);
            }
        }
        t.crashed_ticks += u32::from(sv.state() != 0);
    }
    let sv = sim.survival.as_ref().unwrap();
    if let Some(b) = sv.barrels.as_ref() {
        (t.thrown, t.touched, t.exploded, t.wrecks) = (b.thrown, b.touched, b.exploded, b.wrecks);
    }
    let r = sv.run.as_ref().unwrap();
    (t.passed, t.points) = (r.trucks_passed, r.points());
    Some(t)
}

#[test]
fn the_convoy_throws_barrels_they_explode_and_the_run_is_deterministic() {
    let Some(a) = run("nem_downtown", 90, true) else { return eprintln!("game data absent: skipped") };
    let b = run("nem_downtown", 90, true).unwrap();
    println!("FIG d41.barrels.nem_downtown={a:?}");
    assert!(a.thrown > 10 && a.exploded > 5, "{a:?}");
    assert!(a.max_alive <= a.thrown as usize);
    assert_eq!(a, b, "two runs of the same event give the same barrels and score");
}

/// Whole events, without and with the barrels (the autopilot drives; the run ends on the sudden-death wreck): the figures docs/51 section 6.20 quotes.
#[test]
fn whole_events_with_and_without_the_barrels() {
    for level in ["nem_storm", "nem_downtown"] {
        let Some(without) = run(level, 420, false) else { return eprintln!("game data absent: skipped") };
        let with = run(level, 420, true).unwrap();
        println!("FIG d41.whole.{level}.without={without:?}");
        println!("FIG d41.whole.{level}.with={with:?}");
        assert_eq!(without.thrown, 0);
        assert!(with.thrown > 100, "{with:?}");
    }
}
