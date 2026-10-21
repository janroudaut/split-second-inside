//! Air Strike and Air Revenge events chosen in the menu run the helicopter and end on the results screen (docs/51 section 6.16), over the real data (skipped without
//! the game folder).
mod common;
use ss_assets::ark::ArkSource;
use ss_career::data::Season;
use ss_career::{Boards, Career, Played, Profile};
use ss_driving::car::Controls;
use ss_frontend::flow::Key::{Accept, Down};
use ss_frontend::menu::Menu;
use ss_frontend::screens::Language;
use ss_modes::heli::State;
use ss_sandbox::ai::AiOptions;
use ss_sandbox::archives::entry;
use ss_sandbox::menu::{menu_data, ResidentSource};
use ss_sandbox::mode;
use ss_sandbox::{Archives, Options, Sim};
use ss_settings::{Env, MemoryStorage, Settings};

fn text(resident: &dyn ArkSource, p: &str) -> String {
    String::from_utf8_lossy(&entry(resident, p).unwrap_or_else(|| panic!("{p}"))).into_owned()
}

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

fn results_lit(menu: &mut Menu) -> usize {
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

fn first_event(resident: &dyn ArkSource, mode: &str) -> (usize, usize) {
    let season = Season::parse(&text(resident, "ui/logic/season.xml"));
    (0..12).flat_map(|e| (0..6).map(move |v| (e, v))).find(|&(e, v)| season.episodes[e].events.get(v).is_some_and(|x| x.game_mode == mode)).expect("an event of the mode")
}

#[test]
fn the_nine_season_events_get_their_generated_results() {
    let data = data_or_skip!();
    let resident = common::resident(&data);
    let menu = menu_at(&resident, 11);
    let career = menu.career().unwrap();
    let (mut strike, mut revenge) = (0, 0);
    for (e, ep) in career.season.episodes.iter().enumerate() {
        for (v, ev) in ep.events.iter().enumerate() {
            if !ev.game_mode.starts_with("Helicopter") {
                continue;
            }
            let o = mode::options(&resident, Some(career), Some((e, v)), Options::default());
            let r = o.heli.unwrap_or_else(|| panic!("no results for {e}/{v} {}", ev.game_mode));
            assert_eq!(o.game_mode.as_deref(), Some(ev.game_mode.as_str()));
            assert!(r[1..].iter().all(|&x| x > 0.0), "{r:?}");
            if ev.game_mode == "HelicopterSurvival" {
                strike += 1;
                assert!(r[1..].iter().all(|&x| x % 10.0 == 0.0), "tens: {r:?}");
            } else {
                revenge += 1;
                assert!(r[1..].iter().all(|&x| (20.0..400.0).contains(&x)), "seconds: {r:?}");
            }
        }
    }
    assert_eq!((strike, revenge), (4, 5));
}

#[test]
fn an_air_strike_event_from_the_menu_ends_on_the_third_missile_wreck_and_shows_points() {
    let data = data_or_skip!();
    let resident = common::resident(&data);
    let (ep, ev) = first_event(&resident, "HelicopterSurvival");
    let mut menu = menu_at(&resident, ep);
    let autopilot = Options { ai: Some(AiOptions { drive_player: true, ..AiOptions::default() }), ..Options::default() };
    let (sel, o) = pick(&mut menu, &resident, ep, ev, autopilot);
    let event = menu.career().unwrap().season.episodes[ep].events[ev].clone();
    assert_eq!((o.game_mode.as_deref(), o.race, o.ai.as_ref().map(|a| a.count)), (Some("HelicopterSurvival"), true, Some(0)));
    let generated = o.heli.expect("the seven generated scores");
    let level = common::levels(&data).into_iter().find(|l| l.0 == o.level).unwrap();
    let a = archives(&level, &resident);
    let mut sim = Sim::new(&a, &o).unwrap();
    assert!(sim.heli.is_some() && sim.survival.is_none());
    let (mut ticks, mut bombing_at, mut first_wave, mut first_hit) = (0u32, None, None, None);
    while sim.outcome().is_none() && ticks < 60 * 400 {
        sim.tick(&Controls::default());
        ticks += 1;
        let h = sim.heli.as_ref().unwrap();
        if bombing_at.is_none() && h.state() == State::BombingRaceLeader {
            bombing_at = Some(ticks);
        }
        if first_wave.is_none() && h.missiles_in_flight() > 0 {
            first_wave = Some(ticks);
        }
        if first_hit.is_none() && h.crashes > 0 {
            first_hit = Some(ticks);
        }
    }
    let outcome = sim.outcome().expect("three wrecks ended the race");
    let h = sim.heli.as_ref().unwrap();
    assert!(h.session.lives.out_of_lives && h.crashes >= 3, "{} crashes", h.crashes);
    assert!(bombing_at.is_some() && first_wave > bombing_at && first_hit > first_wave, "{bombing_at:?} {first_wave:?} {first_hit:?}");
    assert_eq!((outcome.scores.len(), outcome.score), (8, h.points()));
    assert_eq!(outcome.order.iter().position(|&r| r == 0), Some(generated[1..].iter().filter(|&&g| g > h.points() as f32).count()));

    let src = ResidentSource(&resident);
    let played = Played { event: sel.event, track: &sel.track, subtrack: o.subtrack, mode: "QuickRace" };
    let s = menu.finish_race(&src, &played, &outcome).expect("results").clone();
    let name = format!("{}_{}_HELICOPTERSURVIVAL", event.track.to_ascii_uppercase(), event.sub_track.to_ascii_uppercase());
    let board = s.board.as_ref().expect("HELICOPTERSURVIVAL has a points board");
    assert_eq!((board.name.as_str(), s.points_mode), (name.as_str(), true));
    assert_eq!(board.score, h.points() as u64);
    let r = menu.results().unwrap();
    assert!(r.failed.is_empty(), "{:?}", r.failed);
    assert!(results_lit(&mut menu) > 20_000, "the results movie draws");
    println!(
        "FIG modes_air.strike.event={ep}/{ev}/{} modes_air.strike.ticks={ticks} modes_air.strike.bombing_tick={} modes_air.strike.first_missile_tick={} modes_air.strike.first_wreck_tick={} modes_air.strike.fired={} modes_air.strike.dodged={} modes_air.strike.waves={} modes_air.strike.points={} modes_air.strike.generated={:?} modes_air.strike.place={:?}",
        event.track,
        bombing_at.unwrap_or(0),
        first_wave.unwrap_or(0),
        first_hit.unwrap_or(0),
        h.missiles_fired,
        h.missiles_dodged,
        h.waves_passed,
        h.points(),
        &generated[1..],
        s.human_place
    );
}

#[test]
fn an_air_revenge_event_from_the_menu_ends_on_the_fourth_level_two_hit_and_shows_a_time() {
    let data = data_or_skip!();
    let resident = common::resident(&data);
    let (ep, ev) = first_event(&resident, "HelicopterRevenge");
    let mut menu = menu_at(&resident, ep);
    let autopilot = Options { ai: Some(AiOptions { drive_player: true, ..AiOptions::default() }), ..Options::default() };
    let (sel, o) = pick(&mut menu, &resident, ep, ev, autopilot);
    let event = menu.career().unwrap().season.episodes[ep].events[ev].clone();
    let times = o.heli.expect("the seven generated times");
    let level = common::levels(&data).into_iter().find(|l| l.0 == o.level).unwrap();
    let a = archives(&level, &resident);
    let mut sim = Sim::new(&a, &o).unwrap();
    let (mut ticks, mut stages) = (0u32, Vec::new());
    while sim.outcome().is_none() && ticks < 60 * 600 {
        sim.tick(&Controls::default());
        ticks += 1;
        let h = sim.heli.as_mut().unwrap();
        // The bar the player earns by dodging missiles is the real source; the test fills it too (`Enable Cheat` of the PowerBar group) so that the run is short.
        if ticks % 600 == 0 {
            h.power = 100.0;
        }
        let d = h.session.damage.damage;
        if stages.last() != Some(&d) {
            stages.push(d);
        }
    }
    let outcome = sim.outcome().expect("the fourth hit destroyed the helicopter");
    let h = sim.heli.as_ref().unwrap();
    assert!(h.session.damage.destroyed());
    assert_eq!(stages, vec![0, 4, 8, 12, 16], "four level-two hits of 4");
    assert!(outcome.scores.is_empty() && outcome.score == -1, "a time mode");
    assert_eq!(outcome.order.iter().position(|&r| r == 0), Some(times[1..].iter().filter(|&&t| t < outcome.time).count()));

    let src = ResidentSource(&resident);
    let played = Played { event: sel.event, track: &sel.track, subtrack: o.subtrack, mode: "QuickRace" };
    let s = menu.finish_race(&src, &played, &outcome).expect("results").clone();
    let name = format!("{}_{}_HELICOPTERREVENGE", event.track.to_ascii_uppercase(), event.sub_track.to_ascii_uppercase());
    let board = s.board.as_ref().expect("HELICOPTERREVENGE has a time board");
    assert_eq!((board.name.as_str(), s.points_mode), (name.as_str(), false));
    let r = menu.results().unwrap();
    assert!(r.failed.is_empty(), "{:?}", r.failed);
    assert!(results_lit(&mut menu) > 20_000, "the results movie draws");
    println!(
        "FIG modes_air.revenge.event={ep}/{ev}/{} modes_air.revenge.ticks={ticks} modes_air.revenge.time={:.2} modes_air.revenge.crashes={} modes_air.revenge.dodged={} modes_air.revenge.times={:?} modes_air.revenge.place={:?}",
        event.track, outcome.time, h.crashes, h.missiles_dodged, &times[1..], s.human_place
    );
}
