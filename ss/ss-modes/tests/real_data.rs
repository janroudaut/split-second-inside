//! The game-mode files and the season over the extracted data (skipped without `out/resident`): the audit of docs/51 and an Elimination race
//! of eight synthetic racers handed to the career.
use ss_career::data::Season;
use ss_career::{Boards, Career, Played, Profile};
use ss_modes::setup::file_of;
use ss_modes::{Kind, Rules, Session, Setup, Status};
use std::collections::BTreeMap;

fn root() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn text(rel: &str) -> Option<String> {
    std::fs::read(root().join(rel)).ok().map(|b| String::from_utf8_lossy(&b).into_owned())
}

fn hash_path(p: &str) -> u32 {
    p.bytes().fold(0u32, |h, c| h.wrapping_mul(31).wrapping_add(u32::from(c)))
}

fn setup(game_mode: &str) -> Option<Setup> {
    text(&format!("out/resident/_unnamed/{:08x}.txt", hash_path(&file_of(game_mode)))).map(|t| Setup::parse(&t))
}

const SEASON_MODES: [&str; 8] = ["QuickRace", "ChampRace", "FinalChampRace", "Elimination", "TimeTrial", "Nemesis", "HelicopterSurvival", "HelicopterRevenge"];

#[test]
fn every_season_mode_file_reads_and_its_type_matches_the_table() {
    for m in SEASON_MODES {
        let Some(s) = setup(m) else { return };
        assert_eq!(s.kind(), Kind::of_season_mode(m), "{m}");
        assert!(Rules::from_setup(&s).is_some(), "{m}");
    }
}

#[test]
fn the_72_events_split_by_mode_as_documented() {
    let Some(x) = text("out/resident/ui/logic/season.xml") else { return };
    let s = Season::parse(&x);
    let mut by: BTreeMap<Kind, usize> = BTreeMap::new();
    let mut names: BTreeMap<String, usize> = BTreeMap::new();
    for e in s.episodes.iter().flat_map(|e| &e.events) {
        *by.entry(Kind::of_season_mode(&e.game_mode).unwrap_or(Kind::Other)).or_default() += 1;
        *names.entry(e.game_mode.clone()).or_default() += 1;
    }
    let count = |k: Kind| by.get(&k).copied().unwrap_or(0);
    assert_eq!(Kind::ALL.map(count), [33, 11, 11, 8, 4, 5, 0]);
    assert_eq!(names["QuickRace"], 21);
    assert_eq!((names["ChampRace"], names["FinalChampRace"]), (11, 1));
    assert_eq!(by.values().sum::<usize>(), 72);
    let by_status = |s: Status| Kind::ALL.iter().filter(|k| k.status() == s).map(|&k| count(k)).sum::<usize>();
    assert_eq!((by_status(Status::Playable), by_status(Status::Partial), by_status(Status::Absent)), (33, 39, 0));
    println!("FIG modes.playable_events=33 modes.partial_events=39 modes.absent_events=0 modes.counts={:?}", Kind::ALL.map(count));
}

#[test]
fn the_elimination_file_gives_the_documented_windows_and_end_conditions() {
    let Some(s) = setup("Elimination") else { return };
    let r = Rules::from_setup(&s).unwrap();
    assert_eq!((r.kind, r.laps, r.max_players, r.end_on_laps, r.end_on_elimination, r.end_on_last_players, r.players_to_end), (Kind::Elimination, Some(8), 8, false, true, true, 1));
    let sess = Session::new(&s, 8).expect("time-based elimination");
    assert_eq!(sess.elim.cfg.times, [60.0, 20.0, 20.0, 20.0, 20.0, 20.0, 20.0]);
    assert_eq!((sess.elim.cfg.start_delay, sess.elim.cfg.delay), (0.0, 0.1));
    assert!(setup("QuickRace").and_then(|q| Session::new(&q, 8)).is_none(), "a plain race is not an elimination");
}

#[test]
fn the_other_modes_differ_from_a_race_where_the_audit_says() {
    let (Some(q), Some(t), Some(n), Some(a), Some(v)) = (setup("QuickRace"), setup("TimeTrial"), setup("Nemesis"), setup("HelicopterSurvival"), setup("HelicopterRevenge")) else { return };
    let rules = |s: &Setup| Rules::from_setup(s).unwrap();
    let (q, t, n, a, v) = (rules(&q), rules(&t), rules(&n), rules(&a), rules(&v));
    assert_eq!((q.laps, q.max_players, q.hardcore_powerplays, q.triggered_powerplays), (None, 8, false, true));
    assert_eq!((t.laps, t.max_players, t.fill_with_dummies, t.hardcore_powerplays, t.triggered_powerplays, t.lap_time_goals), (Some(1), 1, true, true, false, true));
    assert_eq!((n.kind, n.laps, n.max_players), (Kind::Survival, Some(42), 1));
    assert_eq!((a.kind, v.kind), (Kind::AirStrike, Kind::AirRevenge));
    assert_eq!(n.keys[0].0, ss_modes::Key::Score);
}

/// Eight racers at fixed speeds (racer 0 the slowest, so the human is the first one out): seven eliminations, the fastest racer wins.
#[test]
fn an_elimination_race_ends_with_one_survivor_and_pays_the_career() {
    let (Some(s), Some(x)) = (setup("Elimination"), text("out/resident/ui/logic/season.xml")) else { return };
    let mut sess = Session::new(&s, 8).unwrap();
    let speed: Vec<f32> = (0..8).map(|i| 30.0 + 4.0 * i as f32).collect();
    let dt = 1.0f32 / 60.0;
    let mut dist = vec![0.0f32; 8];
    let mut ticks = 0;
    while !sess.finished(0) && ticks < 60 * 400 {
        for (d, v) in dist.iter_mut().zip(&speed) {
            *d += v * dt;
        }
        sess.update(dt, &dist);
        ticks += 1;
    }
    assert_eq!(sess.out, vec![0], "the slowest racer, the human, is the first one out");
    let t = sess.finish_time(0).unwrap();
    assert!((60.0..60.3).contains(&t), "{t}");
    assert!(!sess.over(), "the others race on");
    while !sess.over() && ticks < 60 * 400 {
        for (i, (d, v)) in dist.iter_mut().zip(&speed).enumerate() {
            if !sess.finished(i) {
                *d += v * dt;
            }
        }
        sess.update(dt, &dist);
        ticks += 1;
    }
    assert!(sess.over());
    assert_eq!(sess.out, vec![0, 1, 2, 3, 4, 5, 6], "worst rank first, seven eliminations");
    assert_eq!(sess.order(), vec![7, 6, 5, 4, 3, 2, 1, 0], "the survivor first, the last one out second");
    let secs = ticks as f32 / 60.0;
    assert!((180.0..181.0).contains(&secs), "60 + 6 x 20 s: {secs}");
    println!("FIG elimination.end_s={secs:.2} elimination.order={:?}", sess.order());

    let mut career = Career::new(Season::parse(&x), Profile::named("x"));
    if let Some(b) = text("out/resident/ui/network/leaderboard_def.xml") {
        career.boards = Boards::parse(&b);
    }
    let (ep, ev) = career.season.episodes.iter().enumerate().find_map(|(e, ep)| ep.events.iter().position(|v| v.game_mode == "Elimination").map(|v| (e, v))).unwrap();
    let human_first_out = sess.outcome();
    assert_eq!(human_first_out.order.last(), Some(&0));
    let summary = career.finish_race(&Played { event: Some((ep, ev)), track: "", subtrack: 'a', mode: "" }, &human_first_out);
    assert_eq!(summary.human_place, Some(7));
    assert!(summary.board.is_none(), "ELIMINATION has no leaderboard definition");
    assert_eq!(career.profile.records.used(), 0);
    assert_eq!(summary.reward.credits, career.season.credit_rewards[7]);
}

#[test]
fn the_eleven_time_trial_events_have_an_overlay_with_a_time_to_beat_and_the_same_curve() {
    use ss_modes::timetrial::{overlay_path, randomness, time_to_beat, Curve};
    let Some(x) = text("out/resident/ui/logic/season.xml") else { return };
    let s = Season::parse(&x);
    let mut beat = Vec::new();
    for e in s.episodes.iter().flat_map(|e| &e.events).filter(|e| e.game_mode == "TimeTrial") {
        let p = overlay_path(&e.track, &e.sub_track, e.variation);
        let Some(t) = text(&format!("out/resident/_unnamed/{:08x}.txt", hash_path(&p))) else { return };
        let o = Setup::parse(&t);
        let c = Curve::from_overlay(&o).unwrap_or_else(|| panic!("{p}"));
        assert_eq!((c.samples.len(), c.samples[0], c.samples[9], c.abscissa_max), (10, 56.0, 29.0, 1.0), "{p}");
        assert_eq!(randomness(&o), Some(0.5));
        beat.push(time_to_beat(&o).unwrap());
    }
    beat.sort_by(f32::total_cmp);
    assert_eq!(beat, [69.0, 70.0, 77.0, 81.0, 85.0, 88.0, 89.0, 95.0, 98.0, 109.0, 114.0]);
}

#[test]
fn the_game_events_of_the_race_modes_name_the_start_line_powerplays_and_two_and_a_half_seconds() {
    use ss_modes::gameevents::Config;
    let Some(statics) = text("out/resident/gamelogic/racesetupstatic.params").map(|t| Setup::parse(&t)) else { return };
    let Some(race) = setup("QuickRace") else { return };
    let c = Config::from_setup(&race, Some(&statics));
    println!("FIG gameevents.quickrace={:?} lap_s={} race_s={}", c.names, c.lap_s, c.race_s);
    assert_eq!(c.names[1], ["PGE_Start_R_P", "PGE_Start_L_P"]);
    assert_eq!(c.names[2], ["PGE_Lap_L_P", "PGE_Lap_R_P"]);
    assert_eq!(c.names[3], ["PGE_End_R_P", "PGE_End_L_P"]);
    assert_eq!((c.lap_s, c.race_s), (2.5, 2.5));
    let Some(elim) = setup("Elimination") else { return };
    let e = Config::from_setup(&elim, Some(&statics));
    assert_eq!(e.names[1], ["PGE_Start_R_P", "PGE_Start_L_P"]);
    assert!(e.names[2].is_empty() && e.names[3].is_empty());
}
