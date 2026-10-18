//! AI cars on a real level (skipped without the game folder): the pilot loop, the steering sign and a race of AI cars alone.
mod common;
use ss_assets::ark::ArkSource;
use ss_driving::car::Controls;
use ss_sandbox::ai::{Ai, AiOptions};
use ss_level::entities::Entities;
use ss_level::names::LevelFile;
use ss_sandbox::archives::entry;
use ss_sandbox::{Archives, Options, Sim};

fn with_archives<R>(level: &str, f: impl FnOnce(&Archives) -> R) -> Option<R> {
    let data = common::game_data()?;
    let resident = common::resident(&data);
    let (_, main, statics, stream) = common::levels(&data).into_iter().find(|l| l.0 == level)?;
    let a = Archives { resident: &resident as &dyn ArkSource, main: &main, statics: &statics, stream: &stream };
    Some(f(&a))
}

const LEVELS: [(&str, &str); 11] = [
    ("airport_test_03", "a"), ("docks", "abc"), ("downtown", "abc"), ("end_sequence", "a"), ("graveyard", "ab"), ("nem_downtown", "a"),
    ("nem_graveyard", "ab"), ("nem_storm", "a"), ("nem_training", "a"), ("nem_warehouse", "a"), ("powerplant", "ab"),
];

#[test]
fn the_pilot_line_closes_on_every_track_and_every_grid_has_eight_slots() {
    let (mut lines, mut worst, mut grids, mut slots) = (0, 0.0f32, 0, 0);
    for (level, subs) in LEVELS {
        with_archives(level, |a| {
            for sub in subs.chars() {
                let line = Ai::load_line(a, level, sub).unwrap();
                let track = ss_sandbox::race::Track::load(a, level, sub).unwrap();
                let gap = (line.length - track.circuit).abs() / track.circuit;
                assert!(gap < 0.15, "{level} {sub}: line {} circuit {}", line.length, track.circuit);
                worst = worst.max(gap);
                lines += 1;
                let g = Entities::parse(&entry(a.main, &LevelFile::Entities(sub).path(level)).unwrap()).unwrap().start_grid().len();
                grids += 1;
                slots += g;
                assert_eq!(g, 8);
            }
        });
    }
    if lines > 0 {
        println!("FIG ai.lines={lines} ai.line_vs_circuit_worst_pct={:.1} ai.grids={grids} ai.slots={slots}", worst * 100.0);
    }
}

#[test]
fn positive_ai_steering_is_a_turn_to_the_right_like_the_cars_input() {
    with_archives("downtown", |a| {
        let mut s = Sim::new(a, &Options { race: true, ..Options::default() }).unwrap();
        for t in 0..400 {
            s.tick(&Controls { throttle: 1.0, steer: if t < 300 { 0.0 } else { 0.5 }, ..Default::default() });
        }
        let yaw = s.level.world.body(s.car.body).ang_vel.y;
        assert!(yaw < -0.05, "steer +0.5 gave yaw {yaw}");
        assert_eq!(ss_sandbox::ai::STEER_SIGN, 1.0);
    });
}

#[test]
fn ai_off_adds_no_car_and_no_ai_state() {
    with_archives("downtown", |a| {
        let s = Sim::new(a, &Options { race: true, ..Options::default() }).unwrap();
        assert!(s.ai.is_none() && Options::default().ai.is_none());
        assert_eq!(s.hud().unwrap().racers, 1);
    });
}

#[test]
fn eight_cars_are_on_the_eight_slots_and_the_hud_counts_them() {
    with_archives("graveyard", |a| {
        let o = Options { level: "graveyard".into(), ai: Some(AiOptions::default()), ..Options::default() };
        let s = Sim::new(a, &o).unwrap();
        let ai = s.ai.as_ref().unwrap();
        let slots: Vec<usize> = ai.cars.iter().map(|c| c.slot).collect();
        assert_eq!(slots, [2, 3, 4, 5, 6, 7, 8]);
        let h = s.hud().unwrap();
        assert_eq!((h.racers, h.position), (8, 1 + ai.standings(s.track.as_ref().unwrap(), (None, s.race.as_ref().unwrap().distance(s.track.as_ref().unwrap()))).iter().position(|x| x.racer == 0).unwrap() as u32));
    });
}

#[test]
fn the_two_points_of_a_link_are_a_box_around_its_end_nodes() {
    let (mut links, mut inside) = (0, 0);
    for (level, subs) in LEVELS {
        with_archives(level, |a| {
            for sub in subs.chars() {
                let lip = ss_level::track::parse_lip(&entry(a.main, &LevelFile::TrackLip(sub).path(level)).unwrap()).unwrap();
                for n in &lip.nodes {
                    for &l in &n.out_links {
                        let link = &lip.links[l as usize];
                        let b = &lip.nodes[link.end_node as usize];
                        links += 1;
                        let (lo, hi) = (link.points[0], link.points[1]);
                        inside += [n.position, b.position].iter().all(|p| (0..3).all(|k| lo[k] <= p[k] + 1e-3 && p[k] <= hi[k] + 1e-3)) as usize;
                    }
                }
            }
        });
    }
    if links > 0 {
        println!("FIG ai.links={links} ai.links_in_box={inside}");
        assert_eq!(links, inside);
    }
}

struct Result {
    /// Finish time of each racer in seconds from the go (`None` = not finished); racer 0 is the car of slot 1.
    finish: Vec<Option<f32>>,
    laps: Vec<Vec<f32>>,
    respawns: Vec<u32>,
    order: Vec<usize>,
}

fn race(a: &Archives, file: usize, skill: f32, laps: u32, max_s: u32) -> Result {
    let o = Options { level: "graveyard".into(), race: true, laps, ai: Some(AiOptions { count: 7, file, skill, drive_player: true }), ..Options::default() };
    let mut s = Sim::new(a, &o).unwrap();
    let all = |s: &Sim| s.finished_at.is_some() && s.ai.as_ref().unwrap().cars.iter().all(|c| c.finished_at.is_some());
    for _ in 0..60 * max_s {
        s.tick(&Controls::default());
        if all(&s) {
            break;
        }
    }
    let ai = s.ai.as_ref().unwrap();
    let secs = |t: Option<u64>| t.map(|t| (t - ss_sandbox::race::COUNTDOWN_TICKS as u64) as f32 / 60.0);
    let lap = |r: &ss_sandbox::race::Race| r.lap_ticks.iter().map(|&t| t as f32 / 60.0).collect::<Vec<_>>();
    let track = s.track.as_ref().unwrap();
    let order = ai.standings(track, (s.finished_at, s.race.as_ref().unwrap().distance(track))).iter().map(|x| x.racer).collect();
    Result {
        finish: std::iter::once(s.finished_at).chain(ai.cars.iter().map(|c| c.finished_at)).map(secs).collect(),
        laps: std::iter::once(lap(s.race.as_ref().unwrap())).chain(ai.cars.iter().map(|c| lap(&c.race))).collect(),
        respawns: std::iter::once(ai.player.as_ref().unwrap().respawns).chain(ai.cars.iter().map(|c| c.pilot.respawns)).collect(),
        order,
    }
}

/// AI cars alone (the player's car is driven by the same pilot) on graveyard A: the five difficulty files at skill 0.8, the default file at
/// skills 0.55 / 1.0 and two laps for the default file. About ten minutes in release: `cargo test --release -p ss-sandbox --test ai -- --ignored`.
#[test]
#[ignore]
fn ai_only_races_on_graveyard() {
    let runs: Vec<(usize, f32, u32)> = vec![(0, 0.8, 2), (1, 0.8, 1), (2, 0.8, 1), (3, 0.8, 1), (4, 0.8, 1), (0, 0.55, 1), (0, 1.0, 1)];
    for (file, skill, laps) in runs {
        let Some(r) = with_archives("graveyard", |a| race(a, file, skill, laps, 420)) else { return eprintln!("game data absent: skipped") };
        let done: Vec<f32> = r.finish.iter().flatten().copied().collect();
        let all_laps: Vec<f32> = r.laps.iter().flatten().copied().collect();
        let best = all_laps.iter().cloned().fold(f32::MAX, f32::min);
        let mean = all_laps.iter().sum::<f32>() / all_laps.len().max(1) as f32;
        let key = format!("f{file}.s{}.l{laps}", (skill * 100.0) as u32);
        println!(
            "FIG ai.{key}.finishers={} ai.{key}.first_s={:.1} ai.{key}.last_s={:.1} ai.{key}.best_lap_s={best:.1} ai.{key}.mean_lap_s={mean:.1} ai.{key}.respawns={} ai.{key}.order={}",
            done.len(),
            done.iter().cloned().fold(f32::MAX, f32::min),
            done.iter().cloned().fold(0.0, f32::max),
            r.respawns.iter().sum::<u32>(),
            r.order.iter().map(|x| x.to_string()).collect::<Vec<_>>().join(",")
        );
        assert_eq!(done.len(), 8, "{key}: every racer finishes");
    }
}
