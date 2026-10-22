//! The screens around a race walked with the menu keys (docs/49 section 5e, G42), over the real data (skipped without the game folder): pre-race screen, race, race-end
//! strip, results, destination of Continue. `G42_OUT=<dir>` writes the frames as PNG.
mod common;
use ss_assets::ark::ArkSource;
use ss_career::data::Season;
use ss_career::screens::After;
use ss_career::{Boards, Career, Played, Profile};
use ss_driving::car::Controls;
use ss_frontend::flow::Key::{Accept, Down};
use ss_frontend::flow::Stage;
use ss_frontend::menu::Menu;
use ss_frontend::screens::Language;
use ss_sandbox::ai::AiOptions;
use ss_sandbox::archives::entry;
use ss_sandbox::menu::{menu_data, pre_race, ResidentSource};
use ss_sandbox::{mode, Archives, Options, Sim};
use ss_settings::{Env, MemoryStorage, Settings};

fn text(r: &dyn ArkSource, p: &str) -> String {
    String::from_utf8_lossy(&entry(r, p).unwrap()).into_owned()
}

fn menu_at(r: &dyn ArkSource, ep: usize) -> Menu {
    let mut career = Career::new(Season::parse(&text(r, "ui/logic/season.xml")), Profile::named("Tester"));
    career.boards = Boards::parse(&text(r, "ui/network/leaderboard_def.xml"));
    for e in 0..=ep {
        career.profile.episodes[e].play_order = e as i32;
    }
    let src = ResidentSource(r);
    let mut menu = Menu::new(&src, Language::English, menu_data(r), Settings::default(), Env::default(), Box::new(MemoryStorage::default())).expect("menu");
    menu.attach_career(&src, career, Box::new(MemoryStorage::default())).unwrap();
    menu
}

fn frame(menu: &Menu, name: &str) -> usize {
    let mut canvas = ss_hud::Canvas::new(1280, 720);
    menu.draw(&mut canvas);
    let mut px = [20u8, 24, 32, 255].repeat(1280 * 720);
    canvas.resolve_onto(&mut px);
    if let Ok(out) = std::env::var("G42_OUT") {
        std::fs::write(format!("{out}/{name}.png"), ss_hud::png::encode(1280, 720, &px)).unwrap();
    }
    px.chunks(4).filter(|p| p[0] > 70 || p[1] > 70 || p[2] > 70).count()
}

fn run(menu: &mut Menu, seconds: f64) {
    for _ in 0..(seconds * 30.0) as usize {
        menu.update(1.0 / 30.0);
    }
}

/// Keys from the main menu to the chosen race; stops on the pre-race gate.
fn walk(menu: &mut Menu, season: Option<(usize, usize)>) {
    if menu.flow.stage == Stage::Title {
        menu.key(Accept);
    }
    match season {
        Some((ep, ev)) => {
            menu.key(Accept);
            (0..ep).for_each(|_| menu.key(Down));
            menu.key(Accept);
            (0..ev).for_each(|_| menu.key(Down));
        }
        None => {
            while menu.flow.items()[menu.flow.main] != "TEXT_QUICKPLAY" {
                menu.key(Down);
            }
            menu.key(Accept);
        }
    }
    for _ in 0..4 {
        if menu.flow.stage != Stage::Race {
            menu.key(Accept);
        }
    }
    assert_eq!(menu.flow.stage, Stage::Race);
}

struct Ctx<'a> {
    data: &'a std::path::Path,
    resident: &'a common::FileArk,
}

impl Ctx<'_> {
    fn archives(&self, level: &str) -> (common::FileArk, common::FileArk, common::FileArk) {
        let l = common::levels(self.data).into_iter().find(|l| l.0.eq_ignore_ascii_case(level)).unwrap();
        (l.1, l.2, l.3)
    }
}

/// Pre-race screen up, then Continue: the options of the race.
fn pre_race_step(menu: &mut Menu, resident: &common::FileArk, base: Options, tag: &str) -> Options {
    assert!(menu.selection().is_none(), "the race waits for the pre-race screen");
    assert!(menu.pending_pre_race().is_some());
    pre_race(menu, resident, base.clone());
    let p = menu.pre_race_shown().expect("the pre-race screen");
    assert!(p.failed.is_empty(), "{:?}", p.failed);
    run(menu, 5.0);
    assert!(frame(menu, &format!("{tag}_1_prerace")) > 3000, "the pre-race movie draws");
    menu.key(ss_frontend::flow::Key::Back);
    assert!(menu.selection().is_none(), "Continue is the only button of the screen");
    menu.key(Accept);
    let sel = menu.selection().expect("Continue starts the race");
    assert!(menu.pre_race_shown().is_none());
    let request = sel.event.and_then(|e| menu.career()?.season.rig_request(e).map(|(s, r)| (s.to_ascii_lowercase(), r.to_owned())));
    let (subtrack, light_rig) = request.map_or((base.subtrack, None), |(s, r)| (s, Some(r)));
    mode::options(resident, menu.career(), sel.event, Options { level: sel.track, car: sel.car, race: true, subtrack, light_rig, ..base })
}

/// Strip, then results, through the keys: returns the stage after the last Continue.
fn after_race(menu: &mut Menu, resident: &common::FileArk, played: &Played, outcome: &ss_career::Outcome, tag: &str) -> ss_career::Summary {
    let src = ResidentSource(resident);
    let s = menu.finish_race(&src, played, outcome).expect("results").clone();
    assert!(menu.strip_shown() && menu.results().is_some());
    run(menu, 1.0);
    menu.key(Accept);
    assert!(menu.strip_shown(), "Continue is refused before TransInFinished");
    assert!(frame(menu, &format!("{tag}_2_strip_early")) > 1000);
    let mut t = 1.0;
    while !menu.race_end().unwrap().input_ready() && t < 20.0 {
        run(menu, 0.5);
        t += 0.5;
    }
    println!("FIG g42.{tag}.strip_ready_s={t}");
    assert!(menu.race_end().unwrap().input_ready(), "the movie enables the input within 20 s");
    run(menu, 4.0);
    assert!(frame(menu, &format!("{tag}_3_strip")) > 1500);
    menu.key(Accept);
    assert!(menu.strip_shown(), "the transition out runs");
    let mut out = 0.0;
    while menu.strip_shown() && out < 10.0 {
        run(menu, 0.25);
        out += 0.25;
    }
    println!("FIG g42.{tag}.strip_out_s={out}");
    assert!(!menu.strip_shown() && menu.results().is_some(), "the results follow the strip");
    run(menu, 8.0);
    assert!(frame(menu, &format!("{tag}_4_results")) > 20_000);
    s
}

fn drive_to_end(sim: &mut Sim, limit: u32) -> ss_career::Outcome {
    let mut ticks = 0;
    while sim.outcome().is_none() && ticks < limit {
        sim.tick(&Controls::default());
        ticks += 1;
    }
    sim.outcome().expect("the race ended")
}

fn autopilot() -> Options {
    Options { laps: 1, ai: Some(AiOptions { drive_player: true, ..AiOptions::default() }), ..Options::default() }
}

#[test]
fn a_season_race_walks_prerace_strip_results_and_the_event_list() {
    let data = data_or_skip!();
    let resident = common::resident(&data);
    let ctx = Ctx { data: &data, resident: &resident };
    let mut menu = menu_at(&resident, 0);
    walk(&mut menu, Some((0, 1)));
    let o = pre_race_step(&mut menu, ctx.resident, autopilot(), "season");
    let pre = menu.pre_race_shown();
    assert!(pre.is_none());
    let (m, s, st) = ctx.archives(&o.level);
    let a = Archives { resident: &resident as &dyn ArkSource, main: &m, statics: &s, stream: &st };
    let outcome = drive_to_end(&mut Sim::new(&a, &o).unwrap(), 60 * 400);
    let played = Played { event: Some((0, 1)), track: "", subtrack: o.subtrack, mode: "" };
    let summary = after_race(&mut menu, ctx.resident, &played, &outcome, "season");
    let items = menu.results().unwrap().items.clone();
    assert_eq!(items[1], "RETRY EVENT", "the season offers TEXT_REPLAY_EVENT: {items:?}");
    assert_eq!(menu.flow.stage, Stage::Event);
    menu.key(Accept);
    assert!(menu.results().is_none());
    assert_eq!(menu.flow.stage, Stage::Event, "{:?}", summary.flags);
}

#[test]
fn a_time_trial_shows_target_times_and_the_quick_race_its_personal_best() {
    let data = data_or_skip!();
    let resident = common::resident(&data);
    let ctx = Ctx { data: &data, resident: &resident };
    let mut menu = menu_at(&resident, 3);
    walk(&mut menu, Some((3, 1)));
    let o = pre_race_step(&mut menu, ctx.resident, autopilot(), "timetrial");
    assert!(o.time_trial.is_some());
    let (m, s, st) = ctx.archives(&o.level);
    let a = Archives { resident: &resident as &dyn ArkSource, main: &m, statics: &s, stream: &st };
    let outcome = drive_to_end(&mut Sim::new(&a, &o).unwrap(), 60 * 400);
    let played = Played { event: Some((3, 1)), track: "", subtrack: o.subtrack, mode: "" };
    after_race(&mut menu, ctx.resident, &played, &outcome, "timetrial");
    menu.key(Accept);
    assert_eq!(menu.flow.stage, Stage::Event);

    // quick play on downtown: twice, the second faster
    let mut menu = menu_at(&resident, 0);
    let mut last = None;
    for (n, scale) in [(1, 1.0f32), (2, 0.9)] {
        walk(&mut menu, None);
        let o = pre_race_step(&mut menu, ctx.resident, autopilot(), &format!("quick{n}"));
        let (m, s, st) = ctx.archives(&o.level);
        let a = Archives { resident: &resident as &dyn ArkSource, main: &m, statics: &s, stream: &st };
        let mut outcome = last.clone().unwrap_or_else(|| drive_to_end(&mut Sim::new(&a, &o).unwrap(), 60 * 400));
        outcome.time = outcome.time * scale;
        let played = Played { event: None, track: &o.level, subtrack: o.subtrack, mode: "QuickRace" };
        let s = after_race(&mut menu, ctx.resident, &played, &outcome, &format!("quick{n}"));
        let strip = menu.race_end().unwrap();
        let tt = strip.calls.iter().find(|c| c.name == "SetTimeText").unwrap();
        assert_eq!(format!("{:?}", tt.args[1]).contains("NEW_PERSONAL_BEST"), n == 2, "{:?}", tt.args);
        assert!(s.reward == Default::default());
        menu.key(Accept);
        assert_eq!(menu.flow.stage, Stage::MainMenu);
        last = Some(outcome);
        if n == 2 {
            let pre = menu.pre_race_quick(&ResidentSource(&resident), &played, 1, 1).unwrap();
            assert!(pre.calls.iter().any(|c| c.name == "SetObjective" && format!("{:?}", c.args[0]).contains("PERSONAL BEST: 0")));
        }
    }
}

#[test]
fn a_survival_event_shows_target_scores_and_arms_the_personal_best_message() {
    let data = data_or_skip!();
    let resident = common::resident(&data);
    let ctx = Ctx { data: &data, resident: &resident };
    let season = Season::parse(&text(&resident, "ui/logic/season.xml"));
    let (ep, ev) = (0..12).flat_map(|e| (0..6).map(move |v| (e, v))).find(|&(e, v)| season.episodes[e].events.get(v).is_some_and(|x| x.game_mode == "Nemesis")).unwrap();
    let mut menu = menu_at(&resident, ep);
    let board = menu.career().unwrap().board_for(&Played { event: Some((ep, ev)), track: "", subtrack: 'a', mode: "" });
    let boards = menu.career().unwrap().boards.clone();
    let mut c = menu.career().unwrap().clone();
    c.record_board(&boards, &board, ss_career::records::points_score(1));
    let src = ResidentSource(&resident);
    menu.attach_career(&src, c, Box::new(MemoryStorage::default())).unwrap();
    walk(&mut menu, Some((ep, ev)));
    let o = pre_race_step(&mut menu, ctx.resident, autopilot(), "survival");
    assert_eq!(o.personal_best, Some(1), "the stored value of the board reaches the HUD options");
    let (m, s, st) = ctx.archives(&o.level);
    let a = Archives { resident: &resident as &dyn ArkSource, main: &m, statics: &s, stream: &st };
    let mut sim = Sim::new(&a, &o).unwrap();
    let mut layer = ss_sandbox::hud::HudLayer::headless(&resident, ss_hud::feed::Labels::english(), o.game_mode.as_deref(), Language::English).expect("hud");
    layer.set_personal_best(o.personal_best);
    let drive = Controls { throttle: 1.0, ..Controls::default() };
    let (mut pilot, mut human, mut wrecks, mut last, mut seen, mut ticks) = (None, false, 0u32, 0, false, 0u32);
    while sim.outcome().is_none() && ticks < 60 * 420 {
        let sv = sim.survival.as_ref().unwrap();
        let sudden = sv.run.as_ref().is_some_and(|r| r.lives.sudden_death);
        let take = (sv.run.as_ref().map_or(0.0, |r| r.clock) > 20.0 && wrecks == 0) || sudden;
        if take && !human {
            pilot = sim.ai.as_mut().unwrap().player.take();
            human = true;
        } else if !take && human {
            sim.ai.as_mut().unwrap().player = pilot.take();
            human = false;
        }
        sim.tick(&drive);
        ticks += 1;
        layer.update_sim(&sim, 1.0 / 60.0);
        seen |= layer.message_texts().iter().any(|m| m.contains("PERSONAL BEST"));
        let st = sim.survival.as_ref().unwrap().state();
        if st == 3 && last != 3 {
            wrecks += 1;
        }
        last = st;
    }
    assert!(seen, "message 0x89 appeared when the points passed the stored value");
    let outcome = sim.outcome().unwrap();
    let played = Played { event: Some((ep, ev)), track: "", subtrack: o.subtrack, mode: "" };
    let s = after_race(&mut menu, ctx.resident, &played, &outcome, "survival");
    assert!(s.points_mode);
    menu.key(Accept);
    println!("FIG g42.survival.event={ep}/{ev} g42.survival.points={} g42.survival.after={:?}", outcome.score, menu.career().map(|c| c.after_continue(s.flags)));
    let _ = After::EventSelect;
}
