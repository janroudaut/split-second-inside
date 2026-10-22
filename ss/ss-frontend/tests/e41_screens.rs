//! The pre-race screen and the race-end strip on the real movies (docs/49 section 5e), skipped without `out/resident`. `E41_OUT=<dir>` writes the frames
//! (1280 x 720, CPU rasteriser) as PNG files.
use ss_career::data::Season;
use ss_career::screens::{format_value, sort_rows, Kind, ModeWord, PreRow, Verdict};
use ss_career::{Boards, Career, Played, Profile};
use ss_frontend::prerace::{self, PreRace, QuickInput, SeasonInput};
use ss_frontend::raceend::{self, RaceEnd};
use ss_frontend::screens::{Assets, Language, Source};
use ss_hud::Canvas;

struct Dir(std::path::PathBuf);

impl Source for Dir {
    fn read(&self, p: &str) -> Option<Vec<u8>> {
        std::fs::read(self.0.join(p)).ok()
    }
}

fn dir() -> Option<Dir> {
    let d = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../out/resident");
    d.join("ui/ingame/eventobjectives.gfx").exists().then(|| Dir(d))
}

fn career(src: &Dir) -> Career {
    let text = |p: &str| String::from_utf8_lossy(&src.read(p).unwrap()).into_owned();
    let mut c = Career::new(Season::parse(&text("ui/logic/season.xml")), Profile::named("Tester"));
    c.boards = Boards::parse(&text("ui/network/leaderboard_def.xml"));
    c
}

/// Rasterises a drawn screen, optionally writes it, and returns the number of lit pixels.
fn frame(name: &str, draw: impl Fn(&mut Canvas)) -> usize {
    let mut canvas = Canvas::new(1280, 720);
    draw(&mut canvas);
    let mut px = [20u8, 24, 32, 255].repeat(1280 * 720);
    canvas.resolve_onto(&mut px);
    if let Ok(out) = std::env::var("E41_OUT") {
        std::fs::write(format!("{out}/{name}.png"), ss_hud::png::encode(1280, 720, &px)).unwrap();
    }
    px.chunks(4).filter(|p| p[0] > 70 || p[1] > 70 || p[2] > 70).count()
}

fn season_screen<'a>(c: &Career, a: &'a Assets, (ep, ev): (usize, usize), rows: Vec<PreRow>, laps: u32) -> prerace::Screen<'a> {
    let event = &c.season.episodes[ep].events[ev];
    let mode = ModeWord::from_game_mode(&event.game_mode);
    let line = |n: u32| match a.dict.text(&format!("TEXT_EPISODE{}_NAME_LINE{n}", ep + 1)) {
        "BLANK" => String::new(),
        t => t.to_string(),
    };
    let championship = event.kind == ss_career::EventKind::Championship;
    let mut rows = rows;
    sort_rows(&mut rows);
    prerace::Screen {
        dict: &a.dict,
        mode,
        track_key: format!("TEXT_{}_{}", event.track, event.sub_track),
        rows,
        season: Some(SeasonInput {
            episode: ep,
            week: c.profile.episodes[ep].play_order.max(0) as usize + 1,
            fresh: c.episode_credits(ep) <= 0,
            game_mode: event.game_mode.clone(),
            championship,
            episode_lines: [line(1), line(2), line(3)],
            objective: c.objective(ep, ev),
            fixed_car: event.fixed_car.clone(),
            laps,
        }),
        quick: None,
    }
}

fn args(p: &PreRace, name: &str) -> Vec<Vec<String>> {
    p.calls.iter().filter(|c| c.name == name).map(|c| c.args.iter().map(|a| format!("{a:?}")).collect()).collect()
}

#[test]
fn the_season_pre_race_screens_of_a_race_a_time_trial_and_a_championship_event() {
    let Some(src) = dir() else { return };
    let a = Assets::load(&src, Language::English).unwrap();
    let c = career(&src);

    // 1. the first event: a race with its lap line and the objective that names the first car
    let screen = season_screen(&c, &a, (0, 0), Vec::new(), 3);
    let mut p = PreRace::new(&a, &src, &screen).unwrap();
    assert!(p.failed.is_empty(), "{:?}", p.failed);
    assert_eq!(args(&p, "SetTrack")[0], [format!("Str({:?})", a.dict.text("TEXT_AIRPORT_TEST_03_A"))]);
    assert_eq!(args(&p, "SetNumberOfLaps")[0], ["Str(\"3 LAPS\")", "Num(1.0)"]);
    assert_eq!(args(&p, "SetLeaderboardVisible")[0], ["Bool(false)"], "a race lists nothing before the start");
    let objective = args(&p, "SetObjective")[0].clone();
    assert!(objective[0] == "Str(\"PLACE 8TH OR BETTER TO EARN MORE CREDITS\")" && objective[1] == "Str(\"race\")" && objective[2] == "Num(1.0)", "{objective:?}");
    let lit = { p.advance(4.0); frame("prerace_1_race", |cv| p.draw(cv)) };
    assert!(lit > 3000, "{lit}");

    // 2. a Time Trial (event 4 of the first episode): seven generated times and the player's row, target times
    let times = ss_modes::timetrial::ai_times(114.0, 10.0, 0.5, &mut || 0.5);
    let mut rows: Vec<PreRow> = (1..8).map(|i| PreRow::new(&format!("RACER {}", i + 1), false, Kind::Time, (times[i] * 100.0) as u64)).collect();
    rows.push(PreRow::new("TESTER", true, Kind::None, 0));
    let screen = season_screen(&c, &a, (0, 4), rows, 1);
    let mut p = PreRace::new(&a, &src, &screen).unwrap();
    assert!(p.failed.is_empty(), "{:?}", p.failed);
    assert_eq!(args(&p, "SetLeaderboardTitle")[0], ["Str(\"TARGET TIMES\")"]);
    let details = args(&p, "SetPlayerRowDetails");
    assert_eq!(details.len(), 8);
    assert_eq!(details[0][4], "Str(\"AI\")");
    assert_eq!(details[7], ["Num(7.0)", "Str(\"--\")", "Str(\"TESTER\")", "Str(\"--\")", "Str(\"player\")"], "no time yet: the player is last, with dashes");
    assert!(details[0][1] == "Str(\"1ST\")" && details[0][3].starts_with("Str(\"01:5"), "{:?}", details[0]);
    assert!(args(&p, "SetNumberOfLaps")[0][0].contains("YOU WILL BE USING THE"), "the fixed car helper line");
    let lit = { p.advance(4.0); frame("prerace_2_timetrial", |cv| p.draw(cv)) };
    assert!(lit > 3000, "{lit}");

    // 3. the championship event: the standings in points, a goal that states the elite race
    let standings: Vec<PreRow> = (0..8).map(|d| PreRow::new(&if d == 0 { "TESTER".into() } else { format!("RACER {}", d + 1) }, d == 0, Kind::Score, [0, 8, 7, 6, 5, 4, 3, 2][d] as u64)).collect();
    let screen = season_screen(&c, &a, (0, 5), standings, 3);
    let mut p = PreRace::new(&a, &src, &screen).unwrap();
    assert!(p.failed.is_empty(), "{:?}", p.failed);
    assert_eq!(args(&p, "SetLeaderboardTitle")[0], ["Str(\"CHAMPIONSHIP STANDINGS\")"]);
    assert_eq!(args(&p, "SetGameModeIcon")[0], ["Str(\"championship\")"]);
    assert_eq!(args(&p, "SetObjective")[0][0], "Str(\"PLACE 3RD OR BETTER IN THE ELITE RACE TO UNLOCK THE NEXT EPISODE\")");
    assert_eq!(args(&p, "ShowSeasonTickerThing")[0][1], "Str(\"ELITE RACE\")");
    let lit = { p.advance(4.0); frame("prerace_3_championship", |cv| p.draw(cv)) };
    assert!(lit > 3000, "{lit}");
}

#[test]
fn the_quick_play_pre_race_shows_the_stored_best_as_the_objective() {
    let Some(src) = dir() else { return };
    let a = Assets::load(&src, Language::English).unwrap();
    let mut c = career(&src);
    let played = Played { event: None, track: "downtown", subtrack: 'a', mode: "QuickRace" };
    let board = c.board_for(&played);
    let make = |c: &Career| {
        let (kind, value) = c.best_row(&board, ModeWord::Race);
        prerace::Screen {
            dict: &a.dict,
            mode: ModeWord::Race,
            track_key: "TEXT_DOWNTOWN_A".into(),
            rows: Vec::new(),
            season: None,
            quick: Some(QuickInput { players: 1, online: false, tutorial: false, laps: 3, personal_best: Some((kind, value)) }),
        }
    };
    let none = PreRace::new(&a, &src, &make(&c)).unwrap();
    assert_eq!(args(&none, "SetObjective")[0][0], "Str(\"PERSONAL BEST: --\")");
    assert_eq!(args(&none, "SetLeftText")[0][0], "Str(\"QUICK PLAY\")");
    c.record_board(&c.boards.clone(), &board, ss_career::records::time_score(8347));
    let mut p = PreRace::new(&a, &src, &make(&c)).unwrap();
    assert!(p.failed.is_empty(), "{:?}", p.failed);
    assert_eq!(args(&p, "SetObjective")[0][0], "Str(\"PERSONAL BEST: 01:23:47\")");
    let lit = { p.advance(4.0); frame("prerace_4_quickplay", |cv| p.draw(cv)) };
    assert!(lit > 3000, "{lit}");
}

#[test]
fn the_race_end_strip_shows_the_position_the_credits_and_the_unlock_messages() {
    let Some(src) = dir() else { return };
    let a = Assets::load(&src, Language::English).unwrap();
    let mut c = career(&src);
    let base = |c: &Career| raceend::Input {
        dict: &a.dict,
        season: true,
        mode: ModeWord::Race,
        place: Some(0),
        dnf: false,
        dnq: false,
        event_credits: 0,
        total_before: 0,
        total: c.total_credits(),
        verdict: None,
        teasers: Vec::new(),
        quick_time: None,
    };

    // 1. a win in the first qualifier: the credits it paid and the teasers (elite race, next car, bonus event)
    let o = ss_career::Outcome { order: (0..8).collect(), time: 100.0, score: -1, stats: [0; 7], scores: Vec::new() };
    let s = c.finish_race(&Played { event: Some((0, 0)), track: "", subtrack: 'a', mode: "" }, &o);
    let mut i = base(&c);
    (i.event_credits, i.total_before, i.teasers) = (s.reward.credits, c.total_credits() - s.reward.credits, c.teasers(0, s.flags));
    assert!(i.event_credits > 0 && i.teasers.len() == 3, "{:?}", i.teasers);
    let mut r = RaceEnd::new(&a, &src, &i).unwrap();
    assert!(r.failed.is_empty(), "{:?}", r.failed);
    assert!(r.pages[0].0.contains("ELITE RACE IN:") && r.pages[0].1.contains("MORE CREDITS TO WIN"), "{:?}", r.pages);
    assert!(r.pages[1].0.contains("TO UNLOCK THE BONUS EVENT"));
    let lit = { r.advance(3.0); frame("raceend_1_win", |cv| r.draw(cv)) };
    assert!(lit > 2000, "{lit}");

    // 2. the championship podium of the first episode: the verdict, the next episode
    for v in 0..5 {
        c.record_result(0, v, 0, -1, 100.0, [0; 7]);
    }
    let mut o2 = o.clone();
    o2.order = vec![1, 0, 2, 3, 4, 5, 6, 7];
    let s = c.finish_race(&Played { event: Some((0, 5)), track: "", subtrack: 'a', mode: "" }, &o2);
    let mut i = base(&c);
    (i.place, i.mode, i.verdict, i.event_credits, i.total_before) = (s.human_place, ModeWord::Race, c.verdict(0, 5), s.reward.credits, c.total_credits() - s.reward.credits);
    assert_eq!(i.verdict, Some(Verdict::UnlockedNextEpisode));
    assert!(s.flags.next_episode && !s.flags.finale);
    let mut r = RaceEnd::new(&a, &src, &i).unwrap();
    assert!(r.failed.is_empty(), "{:?}", r.failed);
    assert_eq!(r.pages, [("YOU QUALIFIED FOR THE NEXT EPISODE!".to_string(), String::new())]);
    assert!({ r.advance(3.0); frame("raceend_2_podium", |cv| r.draw(cv)) } > 2000);

    // 3. behind the podium of a championship event: DNQ and the retry message
    let mut c2 = career(&src);
    for v in 0..5 {
        c2.record_result(0, v, 0, -1, 100.0, [0; 7]);
    }
    let mut o3 = o.clone();
    o3.order = vec![1, 2, 3, 4, 0, 5, 6, 7];
    let s = c2.finish_race(&Played { event: Some((0, 5)), track: "", subtrack: 'a', mode: "" }, &o3);
    let mut i = base(&c2);
    (i.place, i.dnq, i.verdict) = (s.human_place, true, c2.verdict(0, 5));
    assert_eq!(i.verdict, Some(Verdict::RetryElite));
    let mut r = RaceEnd::new(&a, &src, &i).unwrap();
    assert!(r.failed.is_empty(), "{:?}", r.failed);
    assert!(r.pages[0].0.starts_with("RETRY THE ELITE RACE"));
    assert!({ r.advance(3.0); frame("raceend_3_dnq", |cv| r.draw(cv)) } > 1500);

    // 4. a quick race: the time block with the result and NEW PERSONAL BEST once a stored best is beaten; the first result is no best
    let mut q = career(&src);
    let played = Played { event: None, track: "downtown", subtrack: 'a', mode: "QuickRace" };
    let quick = |q: &mut Career, time: f32| {
        let s = q.finish_race(&played, &ss_career::Outcome { time, ..o.clone() });
        let t = Career::centiseconds(time);
        let best = s.board.as_ref().is_some_and(|b| ss_career::screens::new_best(ModeWord::Race, b.previous, t, false));
        (format_value(Kind::Time, t), best)
    };
    let first = quick(&mut q, 100.0);
    assert_eq!(first, ("01:40:00".to_string(), false), "the first result is no personal best");
    let faster = quick(&mut q, 95.5);
    assert_eq!(faster, ("01:35:50".to_string(), true));
    let mut i = base(&q);
    (i.season, i.quick_time) = (false, Some(faster));
    let mut r = RaceEnd::new(&a, &src, &i).unwrap();
    assert!(r.failed.is_empty(), "{:?}", r.failed);
    assert!(r.calls.iter().any(|c| c.name == "SetTimeText" && format!("{:?}", c.args) == "[Str(\"01:35:50\"), Str(\"TEXT_NEW_PERSONAL_BEST\")]"));
    assert!(r.calls.iter().all(|c| !matches!(c.name, "SetEventCredits" | "SetTotalCredits" | "ActivateUnlockMessages")), "a quick race has no credits and no unlock messages");
    r.advance(3.0);
    assert!(frame("raceend_4_quickrace_best", |cv| r.draw(cv)) > 1500);
}

#[test]
fn the_staff_credit_list_of_the_game_reads_as_styled_lines() {
    let Some(src) = dir() else { return };
    let a = Assets::load(&src, Language::English).unwrap();
    let list = ss_frontend::credits::parse_list(&src.read("ui/frontend/credits/creditlistpc.txt").unwrap());
    let count = |s: &str| list.iter().filter(|l| l.style == s).count();
    assert_eq!((list.len(), count("H1"), count("H2"), count("H3")), (443, 112, 17, 314));
    assert_eq!((list[0].shown(&a.dict).as_str(), list[1].shown(&a.dict).as_str(), list[2].shown(&a.dict).as_str()), ("DEVELOPED BY", "Black Rock Studio", "DIRECTOR"));
}
