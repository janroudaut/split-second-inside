//! The game mode of a season event chosen in the menu reaches the sim and the result screen (docs/51 section 4, docs/49 section 5d), over the real data (skipped
//! without the game folder): Elimination and Time Trial, from the menu walk to the results movie.
mod common;
use ss_assets::ark::ArkSource;
use ss_career::data::Season;
use ss_career::{Boards, Career, Played, Profile};
use ss_driving::car::Controls;
use ss_frontend::flow::Key::{Accept, Down};
use ss_frontend::menu::Menu;
use ss_frontend::screens::Language;
use ss_sandbox::ai::AiOptions;
use ss_sandbox::archives::entry;
use ss_sandbox::menu::{menu_data, ResidentSource};
use ss_sandbox::mode;
use ss_sandbox::{Archives, Options, Sim};
use ss_settings::{Env, MemoryStorage, Settings};

fn text(resident: &dyn ArkSource, p: &str) -> String {
    String::from_utf8_lossy(&entry(resident, p).unwrap_or_else(|| panic!("{p}"))).into_owned()
}

/// A menu with a career whose episode `ep` is open and whose events are all playable.
fn menu_at(resident: &dyn ArkSource, ep: usize) -> Menu {
    let mut career = Career::new(Season::parse(&text(resident, "ui/logic/season.xml")), Profile::named("Tester"));
    career.boards = Boards::parse(&text(resident, "ui/network/leaderboard_def.xml"));
    for e in 0..=ep {
        career.profile.episodes[e].play_order = e as i32;
    }
    let src = ResidentSource(resident);
    let mut menu = Menu::new(&src, Language::English, menu_data(resident), Settings::default(), Env::default(), Box::new(MemoryStorage::default())).expect("menu");
    menu.attach_career(&src, career, Box::new(MemoryStorage::default())).unwrap();
    menu
}

/// The season walk to event `(ep, ev)` and the options the native loop builds for the selection.
fn pick(menu: &mut Menu, resident: &dyn ArkSource, ep: usize, ev: usize, base: Options) -> (ss_frontend::flow::Selection, Options) {
    menu.key(Accept);
    menu.key(Accept);
    for _ in 0..ep {
        menu.key(Down);
    }
    menu.key(Accept);
    for _ in 0..ev {
        menu.key(Down);
    }
    for _ in 0..3 {
        if menu.selection().is_none() {
            menu.key(Accept);
        }
    }
    let sel = menu.selection().expect("the walk ends on a race");
    assert_eq!(sel.event, Some((ep, ev)), "the walk reaches the event");
    let (sub, rig) = menu.career().unwrap().season.rig_request((ep, ev)).map(|(s, r)| (s.to_ascii_lowercase(), r.to_owned())).unwrap();
    let base = Options { level: sel.track.clone(), car: sel.car.clone(), race: true, subtrack: sub, light_rig: Some(rig), ..base };
    let options = mode::options(resident, menu.career(), sel.event, base);
    (sel, options)
}

/// Lit pixels of the results movie after it has run for 8 s.
fn results_lit(menu: &mut Menu) -> usize {
    for _ in 0..600 {
        if menu.race_end().is_none_or(|r| r.input_ready()) {
            break;
        }
        menu.update(1.0 / 30.0);
    }
    menu.key(Accept);
    assert!(menu.strip_shown() || menu.race_end().is_none(), "the transition out runs");
    for _ in 0..240 {
        menu.update(1.0 / 30.0);
    }
    let mut canvas = ss_hud::Canvas::new(1280, 720);
    menu.draw(&mut canvas);
    let mut px = [0u8, 0, 0, 255].repeat(1280 * 720);
    canvas.resolve_onto(&mut px);
    px.chunks(4).filter(|p| p[0] > 24 || p[1] > 24 || p[2] > 24).count()
}

fn archives<'a>(data: &'a (String, common::FileArk, common::FileArk, common::FileArk), resident: &'a common::FileArk) -> Archives<'a> {
    Archives { resident: resident as &dyn ArkSource, main: &data.1, statics: &data.2, stream: &data.3 }
}

#[test]
fn a_plain_season_race_has_seven_opponents() {
    let data = data_or_skip!();
    let resident = common::resident(&data);
    let mut menu = menu_at(&resident, 0);
    let (_, o) = pick(&mut menu, &resident, 0, 1, Options::default());
    assert_eq!(menu.career().unwrap().season.episodes[0].events[1].game_mode, "QuickRace");
    assert_eq!((o.game_mode.as_deref(), o.ai.as_ref().map(|a| a.count), o.race), (None, Some(7), true));
    assert_eq!(o.ai.as_ref().unwrap().cars.len(), 7, "the opponents are the drivers of AssignAIVehicles, not clones of the player's car");
}

#[test]
fn an_elimination_event_from_the_menu_runs_the_mode_and_ends_on_the_results_screen() {
    let data = data_or_skip!();
    let resident = common::resident(&data);
    let (ep, ev) = (0, 3);
    let mut menu = menu_at(&resident, ep);
    let autopilot = Options { ai: Some(AiOptions { drive_player: true, ..AiOptions::default() }), ..Options::default() };
    let (sel, o) = pick(&mut menu, &resident, ep, ev, autopilot);
    assert_eq!(menu.career().unwrap().season.episodes[ep].events[ev].game_mode, "Elimination");
    assert_eq!((o.game_mode.as_deref(), o.ai.as_ref().map(|a| a.count), o.race), (Some("Elimination"), Some(7), true), "the mode of the event, eight racers");
    assert_eq!(o.ai.as_ref().map(|a| a.file), ss_ai::difficulty::FILES.iter().position(|f| *f == "elimination"));
    assert!(o.ai.as_ref().unwrap().drive_player, "the caller's pilot is kept");
    let level = common::levels(&data).into_iter().find(|l| l.0 == o.level).unwrap();
    let a = archives(&level, &resident);
    let mut sim = Sim::new(&a, &o).unwrap();
    assert!(sim.elimination.is_some());
    let (mut ticks, mut first_out, mut sounds) = (0u32, None, Vec::new());
    while sim.outcome().is_none() && ticks < 60 * 260 {
        sim.tick(&Controls::default());
        ticks += 1;
        sounds.extend(sim.take_sounds());
        let out = &sim.elimination.as_ref().unwrap().out;
        if first_out.is_none() && !out.is_empty() {
            first_out = Some((out[0], ticks));
        }
        if let Some((victim, at)) = first_out.filter(|&(_, at)| ticks == at + 600) {
            let car = &sim.ai.as_ref().unwrap().cars[victim - 1];
            assert!(car.halted, "an eliminated AI car brakes where it stands");
            let p0 = car.car.origin(&sim.level.world);
            sim.tick(&Controls::default());
            let p1 = sim.ai.as_ref().unwrap().cars[victim - 1].car.origin(&sim.level.world);
            let speed = ((p1.x - p0.x).powi(2) + (p1.z - p0.z).powi(2)).sqrt() * 60.0;
            assert!(speed < 3.0, "the eliminated car {victim} stopped within 10 s ({speed} m/s) after tick {at}");
        }
    }
    let outcome = sim.outcome().expect("the human's race ended");
    assert_eq!(outcome.order.len(), 8);
    assert!(sounds.contains(&"Menu/Elimination/counter") || sounds.contains(&"Menu/Elimination/eliminated"), "{sounds:?}");

    let src = ResidentSource(&resident);
    let played = Played { event: sel.event, track: &sel.track, subtrack: o.subtrack, mode: "QuickRace" };
    let s = menu.finish_race(&src, &played, &outcome).expect("results").clone();
    assert_eq!(s.human_place, outcome.order.iter().position(|&r| r == 0));
    assert!(s.board.is_none(), "ELIMINATION has no leaderboard definition");
    assert!(menu.results().is_some_and(|r| r.failed.is_empty()), "{:?}", menu.results().map(|r| r.failed.clone()));
    assert!(results_lit(&mut menu) > 20_000, "the results movie draws");
    println!("FIG modes_flow.elimination.ticks={ticks} modes_flow.elimination.first_out={first_out:?} modes_flow.elimination.place={:?} modes_flow.elimination.sounds={}", s.human_place, sounds.len());
}

#[test]
fn an_undriven_human_is_eliminated_first_after_the_warning_sounds() {
    let data = data_or_skip!();
    let resident = common::resident(&data);
    let mut menu = menu_at(&resident, 0);
    let (sel, o) = pick(&mut menu, &resident, 0, 3, Options::default());
    assert!(!o.ai.as_ref().unwrap().drive_player, "a human drives the player's car");
    let level = common::levels(&data).into_iter().find(|l| l.0 == o.level).unwrap();
    let a = archives(&level, &resident);
    let mut sim = Sim::new(&a, &o).unwrap();
    let (mut ticks, mut sounds) = (0u32, Vec::new());
    while sim.outcome().is_none() && ticks < 60 * 100 {
        sim.tick(&Controls::default());
        ticks += 1;
        sounds.extend(sim.take_sounds().into_iter().map(|s| (ticks, s)));
    }
    let outcome = sim.outcome().expect("the first window ends the human's race");
    assert_eq!(outcome.order.last(), Some(&0), "last in distance, out first");
    let names: Vec<&str> = sounds.iter().map(|s| s.1).collect();
    for e in ["danger", "warning_beep1", "warning_beep2", "warning_beep3"] {
        assert!(names.contains(&format!("Menu/Elimination/{e}").as_str()), "{e} in {names:?}");
    }
    let danger = sounds[1].0;
    let expected: Vec<String> = ["eliminated", "danger", "warning_beep1", "warning_beep1", "warning_beep1", "warning_beep1", "warning_beep2", "warning_beep2", "warning_beep2", "warning_beep3", "warning_beep3", "eliminated"].iter().map(|e| format!("Menu/Elimination/{e}")).collect();
    assert_eq!(names, expected.iter().map(String::as_str).collect::<Vec<_>>(), "a cue when each window opens and ends, one per second of the last ten in between, the band by the seconds left");
    assert!(sounds[1..sounds.len() - 1].windows(2).all(|w| (59..=61).contains(&(w[1].0 - w[0].0))), "one second apart: {sounds:?}");
    let src = ResidentSource(&resident);
    let s = menu.finish_race(&src, &Played { event: sel.event, track: &sel.track, subtrack: o.subtrack, mode: "QuickRace" }, &outcome).expect("results").clone();
    assert_eq!(s.human_place, Some(7), "last place");
    assert!(results_lit(&mut menu) > 20_000, "the results movie draws");
    println!("FIG modes_flow.eliminated.ticks={ticks} modes_flow.eliminated.danger_tick={danger} modes_flow.eliminated.cues={}", names.len());
}

#[test]
fn a_time_trial_event_from_the_menu_is_a_lap_alone_placed_among_generated_times() {
    let data = data_or_skip!();
    let resident = common::resident(&data);
    let (ep, ev) = (3, 1);
    let mut menu = menu_at(&resident, ep);
    let autopilot = Options { ai: Some(AiOptions { drive_player: true, ..AiOptions::default() }), ..Options::default() };
    let (sel, o) = pick(&mut menu, &resident, ep, ev, autopilot);
    let event = menu.career().unwrap().season.episodes[ep].events[ev].clone();
    assert_eq!((event.game_mode.as_str(), o.laps, o.ai.as_ref().map(|a| a.count)), ("TimeTrial", 1, Some(0)), "one lap, the player alone");
    assert_eq!(Some(o.car.as_str()), event.fixed_car.as_deref().map(str::to_ascii_lowercase).as_deref(), "the event fixes the car");
    let times = o.time_trial.expect("the seven generated times");
    let overlay = ss_modes::Setup::parse(&text(&resident, &ss_modes::timetrial::overlay_path(&event.track, &event.sub_track, event.variation)));
    assert_eq!((times[0], Some(times[1])), (-1.0, ss_modes::timetrial::time_to_beat(&overlay)), "the time to beat of the overlay (docs/51 section 5)");
    assert!(times[2..].windows(2).all(|w| w[0] < w[1]));
    let level = common::levels(&data).into_iter().find(|l| l.0.eq_ignore_ascii_case(&event.track)).unwrap();
    let a = archives(&level, &resident);
    let mut sim = Sim::new(&a, &o).unwrap();
    assert_eq!(sim.hud().unwrap().racers, 8, "seven generated results and the human");
    let mut ticks = 0;
    while sim.outcome().is_none() && ticks < 60 * 400 {
        sim.tick(&Controls::default());
        ticks += 1;
    }
    let lap = sim.outcome().expect("one lap");
    let place = ss_modes::timetrial::place(lap.time, &times);
    assert_eq!(lap.order.iter().position(|&r| r == 0), Some(place), "the outcome is placed among the generated times");
    let src = ResidentSource(&resident);
    use ss_career::screens::{format_value, Kind, PreRow};
    let rows: Vec<PreRow> = (1..8).map(|i| PreRow::new(&format!("RACER {}", i + 1), false, Kind::Time, (times[i] * 100.0) as u64)).chain([PreRow::new("TESTER", true, Kind::None, 0)]).collect();
    let pre = menu.pre_race_season(&src, (ep, ev), rows, 1).expect("the pre-race screen");
    assert!(pre.failed.is_empty(), "{:?}", pre.failed);
    let first = pre.calls.iter().find(|c| c.name == "SetPlayerRowDetails").unwrap();
    assert_eq!(format!("{:?}", first.args[3]), format!("Str({:?})", format_value(Kind::Time, (times[1] * 100.0) as u64)), "the time to beat leads the target times");
    assert!(pre.calls.iter().any(|c| c.name == "SetLeaderboardTitle" && format!("{:?}", c.args) == "[Str(\"TARGET TIMES\")]"));
    let s = menu.finish_race(&src, &Played { event: sel.event, track: &sel.track, subtrack: o.subtrack, mode: "QuickRace" }, &lap).expect("results").clone();
    assert_eq!(s.human_place, Some(place));
    let name = format!("{}_{}_TIMETRIAL", event.track.to_ascii_uppercase(), event.sub_track.to_ascii_uppercase());
    assert_eq!(s.board.as_ref().map(|b| b.name.as_str()), Some(name.as_str()), "the board of the mode, not QuickRace");
    assert!(menu.results().is_some_and(|r| r.failed.is_empty()));
    assert!(results_lit(&mut menu) > 20_000, "the results movie draws");
    println!("FIG modes_flow.time_trial.lap_s={:.2} modes_flow.time_trial.place={place} modes_flow.time_trial.board={name}", lap.time);
}

#[test]
fn a_survival_event_from_the_menu_runs_the_convoy_ends_on_the_sudden_death_wreck_and_shows_points() {
    let data = data_or_skip!();
    let resident = common::resident(&data);
    let season = Season::parse(&text(&resident, "ui/logic/season.xml"));
    let (ep, ev) = (0..12).flat_map(|e| (0..6).map(move |v| (e, v))).find(|&(e, v)| season.episodes[e].events.get(v).is_some_and(|x| x.game_mode == "Nemesis")).expect("a Survival event");
    let mut menu = menu_at(&resident, ep);
    let autopilot = Options { ai: Some(AiOptions { drive_player: true, ..AiOptions::default() }), ..Options::default() };
    let (sel, o) = pick(&mut menu, &resident, ep, ev, autopilot);
    let event = menu.career().unwrap().season.episodes[ep].events[ev].clone();
    assert_eq!((o.game_mode.as_deref(), o.race, o.ai.as_ref().map(|a| a.count)), (Some("Nemesis"), true, Some(7)), "the mode of the event, the human and the seven drones");
    let scores = o.survival.expect("the seven generated scores");
    assert!(scores[1..].iter().all(|&s| s >= 10_000.0 && s % 100.0 == 0.0), "{scores:?}");
    let level = common::levels(&data).into_iter().find(|l| l.0 == o.level).unwrap();
    let a = archives(&level, &resident);
    let mut sim = Sim::new(&a, &o).unwrap();
    assert!(sim.survival.is_some() && sim.elimination.is_none());
    let drive = Controls { throttle: 1.0, ..Controls::default() };
    // The autopilot drives; the test takes the wheel for a straight run at the wall twice: once early (a wreck costs no life), once in sudden death (it ends the race).
    let mut pilot = sim.ai.as_mut().and_then(|a| a.player.take());
    assert!(pilot.is_some(), "the caller's autopilot is kept");
    sim.ai.as_mut().unwrap().player = pilot.take();
    let (mut ticks, mut sudden, mut wrecks, mut early_wreck_state) = (0u32, None, 0u32, None);
    let mut last_state = 0;
    let mut human = false;
    while sim.outcome().is_none() && ticks < 60 * 420 {
        let sv = sim.survival.as_ref().unwrap();
        let racing_s = sv.run.as_ref().map_or(0.0, |r| r.clock);
        let take = (racing_s > 20.0 && wrecks == 0) || sudden.is_some();
        if take && !human {
            pilot = sim.ai.as_mut().unwrap().player.take();
            human = true;
        } else if !take && human {
            sim.ai.as_mut().unwrap().player = pilot.take();
            human = false;
        }
        sim.tick(&drive);
        ticks += 1;
        let sv = sim.survival.as_ref().unwrap();
        if sv.state() == 3 && last_state != 3 {
            wrecks += 1;
            early_wreck_state.get_or_insert((sv.run.as_ref().unwrap().lives.lives, sv.run.as_ref().unwrap().lives.sudden_death));
        }
        last_state = sv.state();
        if sudden.is_none() && sv.run.as_ref().is_some_and(|r| r.lives.sudden_death) {
            sudden = Some(ticks);
        }
    }
    let outcome = sim.outcome().expect("the sudden-death wreck ended the race");
    let run = sim.survival.as_ref().unwrap().run.as_ref().unwrap();
    assert!(run.lives.out_of_lives && sudden.is_some(), "sudden death began at tick {sudden:?}");
    assert_eq!(early_wreck_state, Some((1, false)), "the first wreck came before sudden death and cost no life");
    assert!(wrecks >= 1, "the car was put back behind the next truck after the first wreck: {wrecks}");
    assert_eq!((outcome.scores.len(), outcome.score), (8, run.points()));
    assert_eq!(outcome.order.iter().position(|&r| r == 0), Some(scores[1..].iter().filter(|&&g| g > run.points() as f32).count()), "placed among the generated scores");

    let src = ResidentSource(&resident);
    let played = Played { event: sel.event, track: &sel.track, subtrack: o.subtrack, mode: "QuickRace" };
    let s = menu.finish_race(&src, &played, &outcome).expect("results").clone();
    let name = format!("{}_{}_NEMESIS", event.track.to_ascii_uppercase(), event.sub_track.to_ascii_uppercase());
    let board = s.board.as_ref().expect("NEMESIS has a points board");
    assert_eq!((board.name.as_str(), s.points_mode), (name.as_str(), true));
    assert_eq!(board.score, run.points() as u64, "the points, not 100,000,000 minus the time");
    let r = menu.results().unwrap();
    assert!(r.failed.is_empty(), "{:?}", r.failed);
    let heading = r.pages[0].iter().find(|c| c.name == "SetResultsData").unwrap();
    assert!(format!("{:?}", heading.args).contains("TEXT_LOBBY_POINTS"), "{:?}", heading.args);
    let human = outcome.order.iter().position(|&x| x == 0).unwrap();
    let row = r.pages[0].iter().filter(|c| c.name == "SetResultsRow").nth(human).unwrap();
    assert!(format!("{:?}", row.args).contains(&ss_modes::results::points_text(run.points())), "{:?}", row.args);
    assert!(results_lit(&mut menu) > 20_000, "the results movie draws");
    println!(
        "FIG modes_flow.survival.event={ep}/{ev}/{:?} modes_flow.survival.ticks={ticks} modes_flow.survival.sudden_tick={} modes_flow.survival.wrecks={wrecks} modes_flow.survival.passed={} modes_flow.survival.points={} modes_flow.survival.place={:?} modes_flow.survival.board={name}",
        event.fixed_car,
        sudden.unwrap_or(0),
        run.trucks_passed,
        run.points(),
        s.human_place
    );
}
