//! An Elimination race (docs/51) on the real sim: seven AI cars and the autopilot on downtown, the time-based windows of
//! `gamelogic/gamemodes/elimination.params` run by `Options::game_mode` on the distances the sim measures, and the end of the human's race handed to
//! the career. Skipped without the game folder.
mod common;
use ss_assets::ark::ArkSource;
use ss_career::data::Season;
use ss_career::{Boards, Career, Played, Profile};
use ss_driving::car::Controls;
use ss_sandbox::ai::AiOptions;
use ss_sandbox::archives::entry;
use ss_sandbox::race::Phase;
use ss_sandbox::{Archives, Options, Sim};

#[test]
fn seven_windows_eliminate_the_last_ranked_racer_each_time_and_one_car_is_left() {
    let data = data_or_skip!();
    let resident = common::resident(&data);
    let (_, main, statics, stream) = common::levels(&data).into_iter().find(|l| l.0 == "downtown").unwrap();
    let a = Archives { resident: &resident as &dyn ArkSource, main: &main, statics: &statics, stream: &stream };
    let file = ss_ai::difficulty::FILES.iter().position(|f| *f == "elimination").unwrap();
    let o = Options { level: "downtown".into(), subtrack: 'a', race: true, ai: Some(AiOptions { count: 7, file, drive_player: true, ..AiOptions::default() }), game_mode: Some("Elimination".into()), ..Options::default() };
    let mut sim = Sim::new(&a, &o).unwrap();
    assert!(sim.elimination.is_some(), "the setup file of the mode is read");
    let (mut last_alive, mut out_at, mut human_out, mut ticks) = (None, Vec::new(), None, 0u32);
    while !sim.elimination.as_ref().unwrap().over() && ticks < 60 * 260 {
        sim.tick(&Controls::default());
        ticks += 1;
        if sim.race.as_ref().unwrap().phase != Phase::Racing {
            continue;
        }
        let (race, track, ai) = (sim.race.as_ref().unwrap(), sim.track.as_ref().unwrap(), sim.ai.as_ref().unwrap());
        let dist: Vec<f32> = std::iter::once(race.distance(track)).chain(ai.cars.iter().map(|c| c.race.distance(track))).collect();
        let mode = sim.elimination.as_ref().unwrap();
        if mode.elim.fire {
            last_alive = (0..8).filter(|&i| !mode.elim.racers[i].eliminated).min_by(|&x, &y| dist[x].total_cmp(&dist[y]));
        }
        for &v in &mode.out[out_at.len()..] {
            assert_eq!(Some(v), last_alive, "the racer out is the last one ranked when the window ended");
            out_at.push((v, mode.now));
        }
        if human_out.is_none() && sim.outcome().is_some() {
            human_out = Some((ticks, sim.outcome().unwrap()));
        }
    }
    let mode = sim.elimination.as_ref().unwrap();
    assert!(mode.over(), "seven windows end the race (60 + 6 x 20 s)");
    assert_eq!(out_at.len(), 7);
    let t: Vec<f32> = out_at.iter().map(|x| x.1).collect();
    assert!((60.0..60.3).contains(&t[0]), "{t:?}");
    assert!(t.windows(2).all(|w| (20.0..20.2).contains(&(w[1] - w[0]))), "{t:?}");
    let survivor = mode.order()[0];
    assert!(!mode.elim.racers[survivor].eliminated && mode.finished(survivor));
    assert_eq!(sim.hud().unwrap().racers, 8);

    let (at, outcome) = human_out.expect("the human's race ended with its elimination or as the last survivor");
    assert_eq!(outcome.order.len(), 8);
    let text = |p: &str| String::from_utf8_lossy(&entry(a.resident, p).unwrap()).into_owned();
    let mut career = Career::new(Season::parse(&text("ui/logic/season.xml")), Profile::named("x"));
    career.boards = Boards::parse(&text("ui/network/leaderboard_def.xml"));
    let (ep, ev) = (0..12).flat_map(|e| (0..6).map(move |v| (e, v))).find(|&(e, v)| career.season.episodes[e].events[v].game_mode == "Elimination").unwrap();
    career.profile.episodes[ep].play_order = 0;
    let summary = career.finish_race(&Played { event: Some((ep, ev)), track: "", subtrack: 'a', mode: "" }, &outcome);
    assert!(summary.board.is_none(), "ELIMINATION has no leaderboard definition");
    assert_eq!(summary.reward.credits, career.season.credit_rewards[summary.human_place.unwrap()]);
    println!("FIG elimination_sim.ticks={ticks} elimination_sim.out={:?} elimination_sim.times={:?} elimination_sim.survivor={survivor} elimination_sim.human_end_tick={at} elimination_sim.human_place={:?}", out_at.iter().map(|x| x.0).collect::<Vec<_>>(), t, summary.human_place);
}
