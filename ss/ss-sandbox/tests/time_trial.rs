//! A Time Trial on the real sim (docs/51 section 5): the autopilot drives one lap of the season event's track alone with its fixed car, the seven
//! generated times of the mode place it, and the result reaches the career and the `TIMETRIAL` leaderboard. Skipped without the game folder.
mod common;
use ss_assets::ark::ArkSource;
use ss_career::data::Season;
use ss_career::{Boards, Career, Outcome, Played, Profile};
use ss_driving::car::Controls;
use ss_modes::setup::{file_of, Setup};
use ss_modes::timetrial::{ai_times, order, overlay_path, randomness, time_to_beat, Curve};
use ss_modes::Rules;
use ss_sandbox::ai::AiOptions;
use ss_sandbox::archives::entry;
use ss_sandbox::{Archives, Options, Sim};

fn text(a: &Archives, path: &str) -> String {
    String::from_utf8_lossy(&entry(a.resident, path).unwrap_or_else(|| panic!("{path}"))).into_owned()
}

#[test]
fn a_lap_alone_is_placed_among_the_seven_generated_times_and_recorded() {
    let data = data_or_skip!();
    let resident = common::resident(&data);
    let season = Season::parse(&String::from_utf8_lossy(&entry(&resident, "ui/logic/season.xml").expect("season.xml")));
    let mut career = Career::new(season.clone(), Profile::named("x"));
    let (ep, ev) = (0..12).flat_map(|e| (0..6).map(move |v| (e, v))).find(|&(e, v)| season.episodes[e].events[v].game_mode == "TimeTrial" && season.episodes[e].events[v].kind == ss_career::EventKind::Qualifier).expect("a time trial qualifier");
    career.profile.episodes[ep].play_order = 0;
    assert_ne!(career.event_state(ep, ev), ss_career::EventState::Locked);
    let event = season.episodes[ep].events[ev].clone();
    let (_, main, statics, stream) = common::levels(&data).into_iter().find(|l| l.0.eq_ignore_ascii_case(&event.track)).unwrap();
    let a = Archives { resident: &resident as &dyn ArkSource, main: &main, statics: &statics, stream: &stream };
    let rules = Rules::from_setup(&Setup::parse(&text(&a, &file_of("TimeTrial")))).unwrap();
    assert_eq!((rules.laps, rules.max_players), (Some(1), 1));
    let o = Options { level: event.track.to_ascii_lowercase(), subtrack: event.sub_track.to_ascii_lowercase().chars().next().unwrap(), race: true, laps: rules.laps.unwrap(), car: event.fixed_car.clone().unwrap().to_ascii_lowercase(), ai: Some(AiOptions { count: 0, drive_player: true, ..AiOptions::default() }), ..Options::default() };
    let mut sim = Sim::new(&a, &o).unwrap();
    let mut ticks = 0;
    while sim.outcome().is_none() && ticks < 60 * 300 {
        sim.tick(&Controls::default());
        ticks += 1;
    }
    let lap = sim.outcome().expect("one lap within 300 s");
    assert_eq!(lap.order, vec![0], "alone on the track");

    let overlay = Setup::parse(&text(&a, &overlay_path(&event.track, &event.sub_track, event.variation)));
    let curve = Curve::from_overlay(&overlay).unwrap();
    let (skill, mut seed) = (0.5f32, 0x1234_5678u32);
    let mut rand = || {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (seed >> 8) as f32 / (1u32 << 24) as f32
    };
    let times = ai_times(time_to_beat(&overlay).unwrap(), curve.eval(skill), randomness(&overlay).unwrap(), &mut rand);
    let order = order(lap.time, &times);
    assert_eq!(order.len(), 8);
    let place = order.iter().position(|&r| r == 0).unwrap();

    career.boards = Boards::parse(&text(&a, "ui/network/leaderboard_def.xml"));
    let summary = career.finish_race(&Played { event: Some((ep, ev)), track: "", subtrack: 'a', mode: "" }, &Outcome { order, ..lap.clone() });
    assert_eq!(summary.human_place, Some(place));
    assert_eq!(summary.board.as_ref().map(|b| b.name.clone()), Some(format!("{}_{}_TIMETRIAL", event.track.to_ascii_uppercase(), event.sub_track.to_ascii_uppercase())));
    assert_eq!(summary.reward.credits, career.season.credit_rewards[place], "episode {ep} event {ev}");
    println!("FIG time_trial.event={ep}/{ev} time_trial.lap_s={:.2} time_trial.to_beat={:.0} time_trial.place={place} time_trial.car={}", lap.time, times[1], o.car);
}
