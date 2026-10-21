//! A Survival event on the real sim (docs/51 section 8): the autopilot drives nem_downtown with the countdown, the lives and the score of
//! `gamelogic/gamemodes/nemesis.params` and a kinematic convoy of the eight trucks of `trucktemplate.params`; the result is placed among the seven
//! generated scores of the track overlay and handed to the career. The trucks are points on the circuit (no model, no barrels, no collision): what
//! the trial checks is the rule chain, not the trucks' look. Skipped without the game folder.
mod common;
use ss_assets::ark::ArkSource;
use ss_career::data::Season;
use ss_career::{Boards, Career, Played, Profile};
use ss_driving::car::Controls;
use ss_modes::run::{Frame, Survival};
use ss_modes::setup::file_of;
use ss_modes::survival::{rider, PlaceTables};
use ss_modes::Setup;
use ss_sandbox::ai::AiOptions;
use ss_sandbox::archives::entry;
use ss_sandbox::race::Phase;
use ss_sandbox::{Archives, Options, Sim};

fn text(a: &Archives, path: &str) -> String {
    String::from_utf8_lossy(&entry(a.resident, path).unwrap_or_else(|| panic!("{path}"))).into_owned()
}

/// `Nemesis/Demolition/<k> Initial distance from racing line` for the eight trucks (Selection0..7).
fn starts(setup: &Setup) -> Vec<f32> {
    (0..8).map(|k| setup.num("Nemesis/Demolition", &format!("{k} Initial distance from racing line")).unwrap()).collect()
}

#[test]
fn the_autopilot_runs_a_survival_event_from_the_countdown_to_the_sudden_death_wreck_and_the_career() {
    let data = data_or_skip!();
    let resident = common::resident(&data);
    let (_, main, statics, stream) = common::levels(&data).into_iter().find(|l| l.0 == "nem_downtown").unwrap();
    let a = Archives { resident: &resident as &dyn ArkSource, main: &main, statics: &statics, stream: &stream };
    let setup = Setup::parse(&text(&a, &file_of("Nemesis")));
    let template = Setup::parse(&text(&a, "gamelogic/nemesis/trucktemplate.params"));
    let overlay = Setup::parse(&text(&a, "gamelogic/tracks/nem_downtown/params/racesetupoverlay_a.params"));
    let o = Options { level: "nem_downtown".into(), subtrack: 'a', race: true, laps: 42, ai: Some(AiOptions { count: 0, drive_player: true, ..AiOptions::default() }), ..Options::default() };
    let mut sim = Sim::new(&a, &o).unwrap();
    let circuit = sim.track.as_ref().unwrap().circuit;
    let mut s = None;
    let (mut prev, mut ticks, mut racing_ticks) = (0.0f32, 0u32, 0u32);
    let (mut sd_tick, mut wreck_from) = (None, None);
    let mut log = Vec::new();
    while ticks < 60 * 420 {
        sim.tick(&Controls::default());
        ticks += 1;
        let (race, track) = (sim.race.as_ref().unwrap(), sim.track.as_ref().unwrap());
        if race.phase != Phase::Racing {
            continue;
        }
        let dist = race.distance(track);
        let run = s.get_or_insert_with(|| Survival::new(&setup, &template, circuit, dist, &starts(&setup)).expect("the Nemesis setup enables the countdown and the lives"));
        let dt = 1.0f32 / 60.0;
        let mph = if racing_ticks == 0 { 0.0 } else { (dist - prev) / dt / 0.447_04 };
        racing_ticks += 1;
        prev = dist;
        if run.lives.sudden_death && sd_tick.is_none() {
            sd_tick = Some(racing_ticks);
            wreck_from = Some(racing_ticks + 60 * 5);
        }
        let wrecked = wreck_from.is_some_and(|w| racing_ticks >= w && racing_ticks < w + 60);
        let p = run.update(&Frame { dt, distance: dist, speed_mph: mph, state: if wrecked { rider::CRASHED_RACING } else { rider::ON_TRACK }, ..Frame::default() });
        if p.overtaken + p.undertaken > 0 {
            log.push((run.clock, run.trucks_passed, run.countdown.remaining, run.points()));
        }
        if run.over() {
            break;
        }
    }
    let run = s.expect("the race started");
    assert!(run.trucks_passed >= 8, "the autopilot passes the convoy: {}", run.trucks_passed);
    assert!(run.lives.sudden_death, "the countdown ran out");
    assert!(run.over() && run.lives.out_of_lives, "the wreck of the sudden death ended the race");
    assert!(run.points() >= 5000 * 8, "{}", run.points());
    let t_sd = run.sudden_death_at.unwrap();
    assert!(t_sd > 45.0, "overtakes added time: {t_sd}");

    let tables = PlaceTables::from_overlay(&overlay).unwrap();
    let season = Season::parse(&text(&a, "ui/logic/season.xml"));
    let mut career = Career::new(season.clone(), Profile::named("x"));
    career.boards = Boards::parse(&text(&a, "ui/network/leaderboard_def.xml"));
    let (ep, ev) = (0..12).flat_map(|e| (0..6).map(move |v| (e, v))).find(|&(e, v)| season.episodes[e].events[v].game_mode == "Nemesis" && season.episodes[e].events[v].track.eq_ignore_ascii_case("nem_downtown")).unwrap();
    let mut rng = ss_ai::planner::Rng::default();
    let generated = tables.generate(ep as i32, || rng.float(1.0));
    let outcome = run.outcome(&generated);
    career.profile.episodes[ep].play_order = 0;
    let summary = career.finish_race(&Played { event: Some((ep, ev)), track: "", subtrack: 'a', mode: "" }, &outcome);
    assert!(summary.board.is_some(), "NEMESIS has a points board");
    println!(
        "FIG survival_sim.passed={} survival_sim.sudden_death_s={:.1} survival_sim.end_s={:.1} survival_sim.points={} survival_sim.place={:?} survival_sim.credits={} survival_sim.first_awards={:?}",
        run.trucks_passed,
        t_sd,
        run.finished_at.unwrap(),
        run.points(),
        summary.human_place,
        summary.reward.credits,
        log.iter().take(10).map(|l| (l.0 as u32, l.1, l.2 as u32)).collect::<Vec<_>>()
    );
}

/// The Survival HUD on the offscreen path (`Config::hud`): the countdown overlay, the running total and the overtake message, drawn over the real level. Skipped without
/// the game folder or a GPU adapter.
#[test]
fn the_survival_hud_draws_the_countdown_the_score_and_the_overtake_message() {
    let data = data_or_skip!();
    let instance = wgpu::Instance::default();
    let Ok(adapter) = pollster::block_on(instance.request_adapter(&Default::default())) else { return eprintln!("no adapter: skipped") };
    let required_features = adapter.features() & (wgpu::Features::TEXTURE_COMPRESSION_BC | wgpu::Features::FLOAT32_FILTERABLE);
    let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor { required_features, ..Default::default() })).unwrap();
    let resident = common::resident(&data);
    let (_, main, statics, stream) = common::levels(&data).into_iter().find(|l| l.0 == "nem_downtown").unwrap();
    let a = Archives { resident: &resident as &dyn ArkSource, main: &main, statics: &statics, stream: &stream };
    let o = Options {
        level: "nem_downtown".into(),
        subtrack: 'a',
        race: true,
        laps: 42,
        game_mode: Some("Nemesis".into()),
        survival: Some([0.0, 90_000.0, 80_000.0, 70_000.0, 60_000.0, 50_000.0, 40_000.0, 30_000.0]),
        ai: Some(AiOptions { count: 0, drive_player: true, ..AiOptions::default() }),
        ..Options::default()
    };
    let cfg = ss_sandbox::offscreen::Config { size: (1280, 720), frames: 60 * 36, every: 60 * 12, hud: true, ..Default::default() };
    let out = pollster::block_on(ss_sandbox::offscreen::run(&device, &queue, &a, &o, &ss_sandbox::replay::Script::first_lap(), &cfg)).unwrap();
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../out/survival-hud");
    std::fs::create_dir_all(&dir).unwrap();
    for s in &out.shots {
        std::fs::write(dir.join(format!("frame_{:04}.png", s.frame)), &s.png).unwrap();
    }
    println!("FIG survival_hud.shots={} survival_hud.frames={:?}", out.shots.len(), out.shots.iter().map(|s| s.frame).collect::<Vec<_>>());
    assert_eq!(out.shots.len(), 3);
}

/// The convoy on the offscreen path (`Visual` draws the trucks of `CarPlacement::trucks`): frames of the first seconds of the race, the trucks of `Selection0..7` ahead of the start
/// grid, then two frames taken 20 s later with the autopilot among them. Skipped without the game folder or a GPU adapter.
#[test]
fn the_convoy_trucks_are_drawn_on_the_circuit_in_the_offscreen_frames() {
    let data = data_or_skip!();
    let instance = wgpu::Instance::default();
    let Ok(adapter) = pollster::block_on(instance.request_adapter(&Default::default())) else { return eprintln!("no adapter: skipped") };
    let required_features = adapter.features() & (wgpu::Features::TEXTURE_COMPRESSION_BC | wgpu::Features::FLOAT32_FILTERABLE);
    let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor { required_features, ..Default::default() })).unwrap();
    let resident = common::resident(&data);
    let (_, main, statics, stream) = common::levels(&data).into_iter().find(|l| l.0 == "nem_downtown").unwrap();
    let a = Archives { resident: &resident as &dyn ArkSource, main: &main, statics: &statics, stream: &stream };
    let o = Options {
        level: "nem_downtown".into(),
        subtrack: 'a',
        race: true,
        laps: 42,
        game_mode: Some("Nemesis".into()),
        survival: Some([0.0, 90_000.0, 80_000.0, 70_000.0, 60_000.0, 50_000.0, 40_000.0, 30_000.0]),
        ai: Some(AiOptions { count: 0, drive_player: true, ..AiOptions::default() }),
        ..Options::default()
    };
    let cfg = ss_sandbox::offscreen::Config { size: (1280, 720), frames: 1350, every: 30, from: 1290, hud: true, ..Default::default() };
    let t = std::time::Instant::now();
    let out = pollster::block_on(ss_sandbox::offscreen::run(&device, &queue, &a, &o, &ss_sandbox::replay::Script::first_lap(), &cfg)).unwrap();
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../out/survival-convoy");
    std::fs::create_dir_all(&dir).unwrap();
    for s in &out.shots {
        std::fs::write(dir.join(format!("frame_{:04}.png", s.frame)), &s.png).unwrap();
    }
    println!("FIG survival_convoy.shots={} frames={:?} draws={} elapsed_s={:.0}", out.shots.len(), out.shots.iter().map(|s| s.frame).collect::<Vec<_>>(), out.stats.draws, t.elapsed().as_secs_f32());
    assert_eq!(out.shots.len(), 3);
}

/// The sim hands the renderer one pose per truck, on the main route, in the order of `Selection0..7`, 50 m apart at the start and each a truck length or more off the start line.
#[test]
fn the_sim_places_the_eight_trucks_on_the_route_ahead_of_the_start() {
    let data = data_or_skip!();
    let resident = common::resident(&data);
    let (_, main, statics, stream) = common::levels(&data).into_iter().find(|l| l.0 == "nem_downtown").unwrap();
    let a = Archives { resident: &resident as &dyn ArkSource, main: &main, statics: &statics, stream: &stream };
    let o = Options { level: "nem_downtown".into(), subtrack: 'a', race: true, laps: 42, game_mode: Some("Nemesis".into()), survival: Some([0.0; 8]), ai: Some(AiOptions { count: 0, drive_player: true, ..AiOptions::default() }), ..Options::default() };
    let mut sim = Sim::new(&a, &o).unwrap();
    assert!(sim.truck_poses().is_empty(), "no convoy before the race starts");
    while sim.race.as_ref().unwrap().phase != Phase::Racing {
        sim.tick(&Controls::default());
    }
    sim.tick(&Controls::default());
    let poses = sim.truck_poses();
    assert_eq!(poses.len(), 8);
    let start = sim.start.0;
    let gaps: Vec<f32> = poses.iter().map(|m| ((m[12] - start.x).powi(2) + (m[14] - start.z).powi(2)).sqrt()).collect();
    println!("FIG truck_distance_to_start_m={gaps:?}");
    assert!(gaps.windows(2).all(|w| w[1] > w[0] - 1.0), "{gaps:?}");
    assert!(gaps[0] > 20.0 && gaps[0] < 80.0, "{gaps:?}");
    assert!(poses.iter().all(|m| (m[8] * m[8] + m[10] * m[10]).sqrt() > 0.5), "the trucks drive along the ground plane");
}
