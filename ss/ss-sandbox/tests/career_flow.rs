//! End of a race over the real data (skipped without the game folder): an AI-only race on downtown ends, the result hook updates the career,
//! the local leaderboard and the profile, and the profile written reads back identically.
mod common;
use std::cell::RefCell;
use std::rc::Rc;

use ss_assets::ark::ArkSource;
use ss_career::data::Season;
use ss_career::{Boards, Career, Played, Profile};
use ss_driving::car::Controls;
use ss_frontend::menu::Menu;
use ss_frontend::screens::Language;
use ss_sandbox::ai::AiOptions;
use ss_sandbox::archives::entry;
use ss_sandbox::menu::{menu_data, ResidentSource};
use ss_sandbox::{Archives, Options, Sim};
use ss_settings::{Env, MemoryStorage, Settings, Storage};

#[derive(Clone, Default)]
struct Shared(Rc<RefCell<Option<String>>>);

impl Storage for Shared {
    fn load(&self) -> Option<String> {
        self.0.borrow().clone()
    }
    fn store(&mut self, text: &str) -> Result<(), String> {
        *self.0.borrow_mut() = Some(text.into());
        Ok(())
    }
}

/// The pre-race screen of the chosen race, then Continue.
fn confirm_pre_race(menu: &mut Menu, resident: &dyn ss_assets::ark::ArkSource) {
    assert_eq!(menu.selection(), None, "the pre-race screen holds the race");
    ss_sandbox::menu::pre_race(menu, resident, Options::default());
    assert!(menu.pre_race_shown().is_some_and(|p| p.failed.is_empty()));
    menu.key(ss_frontend::flow::Key::Accept);
}

/// The race-end strip: Continue once the movie allows it, then the results.
fn skip_strip(menu: &mut Menu) {
    for _ in 0..600 {
        if menu.race_end().is_some_and(|r| r.input_ready()) {
            break;
        }
        menu.update(1.0 / 30.0);
    }
    menu.key(ss_frontend::flow::Key::Accept);
    for _ in 0..300 {
        menu.update(1.0 / 30.0);
    }
    assert!(!menu.strip_shown());
}

#[test]
fn an_ai_driven_race_ends_and_updates_the_profile() {
    let data = data_or_skip!();
    let resident = common::resident(&data);
    let (_, main, statics, stream) = common::levels(&data).into_iter().find(|l| l.0 == "downtown").unwrap();
    let a = Archives { resident: &resident as &dyn ArkSource, main: &main, statics: &statics, stream: &stream };
    let o = Options { level: "downtown".into(), subtrack: 'a', race: true, laps: 1, ai: Some(AiOptions { count: 7, drive_player: true, ..AiOptions::default() }), ..Options::default() };
    let mut sim = Sim::new(&a, &o).unwrap();
    let mut ticks = 0;
    while sim.outcome().is_none() && ticks < 60 * 400 {
        sim.tick(&Controls::default());
        ticks += 1;
    }
    let outcome = sim.outcome().expect("the player finished within 400 s");
    assert_eq!(outcome.order.len(), 8);
    let mut sorted = outcome.order.clone();
    sorted.sort();
    assert_eq!(sorted, (0..8).collect::<Vec<_>>(), "a classification of the 8 cars, each once");
    println!("FIG career_flow.ticks={ticks} career_flow.order={:?} career_flow.time_s={:.2}", outcome.order, outcome.time);
    assert!(outcome.time > 30.0, "race time {}", outcome.time);

    let text = |p: &str| String::from_utf8_lossy(&entry(&resident, p).unwrap()).into_owned();
    let mut career = Career::new(Season::parse(&text("ui/logic/season.xml")), Profile::named("Tester"));
    career.boards = Boards::parse(&text("ui/network/leaderboard_def.xml"));
    let src = ResidentSource(&resident);
    let mut menu = Menu::new(&src, Language::English, menu_data(&resident), Settings::default(), Env::default(), Box::new(MemoryStorage::default())).expect("menu");
    let store = Shared::default();
    menu.attach_career(&src, career, Box::new(store.clone())).unwrap();

    use ss_frontend::flow::Key::{Accept, Back, Down};
    for k in [Accept, Accept, Accept, Down, Accept, Accept] {
        menu.key(k);
    }
    confirm_pre_race(&mut menu, &resident);
    assert_eq!(menu.selection().and_then(|s| s.event), Some((0, 1)), "the menu walk reaches the race of season event (0, 1)");
    let season_event = Played { event: Some((0, 1)), track: "", subtrack: 'a', mode: "" };
    let s = menu.finish_race(&src, &season_event, &outcome).expect("results").clone();
    assert_eq!(s.human_place, outcome.order.iter().position(|&r| r == 0));
    let strip = menu.race_end().expect("the race-end strip");
    assert!(menu.strip_shown(), "the strip comes before the results");
    assert!(strip.failed.is_empty(), "{:?}", strip.failed);
    assert!(strip.calls.iter().any(|c| c.name == "ShowPosition" && format!("{:?}", c.args) == format!("[Num({:?})]", (s.human_place.unwrap() + 1) as f64)));
    assert_eq!(s.rows.iter().map(|r| r.points).collect::<Vec<_>>(), [8, 7, 6, 5, 4, 3, 2, 1]);
    let board = s.board.clone().expect("DOWNTOWN_A_QUICKRACE has a leaderboard");
    assert_eq!((board.name.as_str(), board.previous, board.improved), ("DOWNTOWN_A_QUICKRACE", None, true));
    assert_eq!(board.score, 100_000_000 - (f64::from(outcome.time) * 100.0).floor() as u64);
    assert!(s.reward.credits > 0 && !s.championship_written, "a qualifier pays credits, never the championship table");
    assert!(menu.results().is_some_and(|r| r.failed.is_empty()), "{:?}", menu.results().map(|r| r.failed.clone()));
    skip_strip(&mut menu);

    println!("FIG career_flow.place={:?} career_flow.credits={} career_flow.board_score={}", s.human_place, s.reward.credits, board.score);
    let place = s.human_place.unwrap();
    let r = menu.results().unwrap();
    let rows: Vec<_> = r.pages[0].iter().filter(|c| c.name == "SetResultsRow").collect();
    assert_eq!(rows.len(), 8);
    assert!(rows.iter().all(|c| c.args.len() == 7), "SetResultsRow takes seven arguments");
    assert_eq!(format!("{:?}", rows[0].args[1]), "Str(\"1ST\")");
    assert_eq!(format!("{:?}", rows[place].args[4]), "Num(1.0)", "the human row is the active player");
    assert_eq!(format!("{:?}", rows[place].args[3]), format!("Str({:?})", ss_frontend::results::race_time((f64::from(outcome.time) * 100.0).floor() as u64)));
    assert_eq!((menu.flow.stage, menu.selection()), (ss_frontend::flow::Stage::Event, None), "back on the event list, no race restarts by itself");
    for _ in 0..240 {
        menu.update(1.0 / 30.0);
    }
    let mut canvas = ss_hud::Canvas::new(1280, 720);
    menu.draw(&mut canvas);
    let mut px = [0u8, 0, 0, 255].repeat(1280 * 720);
    canvas.resolve_onto(&mut px);
    let lit = px.chunks(4).filter(|p| p[0] > 24 || p[1] > 24 || p[2] > 24).count();
    assert!(lit > 20_000, "the results movie drew {lit} lit pixels");

    let saved = store.load().expect("the profile was written");
    let (back, warnings) = Profile::parse(&saved);
    assert!(warnings.is_empty(), "{warnings:?}");
    let live = menu.career().unwrap();
    assert_eq!(back.to_text(), live.profile.to_text());
    assert_eq!(back.records.best(&live.boards, "DOWNTOWN_A_QUICKRACE"), Some(board.score));
    assert_eq!(back.episodes[0].events[1].position, s.human_place.unwrap() as i32);

    menu.key(ss_frontend::flow::Key::Accept);
    assert!(menu.results().is_none(), "Continue closes the results of a non-championship race");
    for k in [Back, Back, Down, Accept, Accept, Accept, Accept] {
        menu.key(k);
    }
    confirm_pre_race(&mut menu, &resident);
    assert_eq!(menu.selection().map(|s| s.event), Some(None), "the quick play walk reaches a race without a season event");
    let mut faster = outcome.clone();
    faster.time *= 0.9;
    let quick = Played { event: None, track: "downtown", subtrack: 'a', mode: "QuickRace" };
    let q = menu.finish_race(&src, &quick, &faster).expect("results").clone();
    skip_strip(&mut menu);
    let b = q.board.unwrap();
    assert!(b.improved && b.previous == Some(board.score) && q.reward == Default::default());
    let strip = menu.race_end().expect("the strip of the quick race");
    let time_text = strip.calls.iter().find(|c| c.name == "SetTimeText").expect("a quick race shows the time block");
    assert_eq!(format!("{:?}", time_text.args), format!("[Str({:?}), Str(\"TEXT_NEW_PERSONAL_BEST\")]", ss_frontend::results::race_time(ss_career::Career::centiseconds(faster.time))), "the faster lap is a new personal best");
    assert!(strip.calls.iter().all(|c| c.name != "SetEventCredits"));
    let pre = menu.pre_race_quick(&src, &quick, 1, 1).expect("the pre-race screen");
    assert!(pre.failed.is_empty(), "{:?}", pre.failed);
    let best = format!("PERSONAL BEST: {}", ss_frontend::results::race_time(ss_career::records::TIME_BASE - b.score));
    assert!(pre.calls.iter().any(|c| c.name == "SetObjective" && format!("{:?}", c.args[0]) == format!("Str({best:?})")), "{best}");
    assert_eq!(menu.flow.stage, ss_frontend::flow::Stage::MainMenu, "a quick race returns to the main menu");
    menu.key(ss_frontend::flow::Key::Down);
    menu.key(ss_frontend::flow::Key::Accept);
    assert_eq!(menu.flow.stage, ss_frontend::flow::Stage::Race, "Restart asks for the same race again");
    assert_eq!(Profile::parse(&store.load().unwrap()).0.records.best(&menu.career().unwrap().boards, "DOWNTOWN_A_QUICKRACE"), Some(b.score));
}
