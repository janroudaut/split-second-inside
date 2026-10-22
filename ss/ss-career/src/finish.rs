//! End of a race (docs/49 section 5d): the final classification, the points of each place, the career update and the local leaderboard,
//! in the order of the exe's end-of-race handler `0x802870`: leaderboard write (`0x795b60`), then the championship hook (`0x801440`).
use crate::career::{Career, EventState, Outcome, Reward};
use crate::data::EventKind;
use crate::records::{board_name, points_score, time_score};

/// What was raced. For a season event the track, subtrack and mode come from the season file and the three fields are ignored.
#[derive(Clone, Copy, Debug)]
pub struct Played<'a> {
    pub event: Option<(usize, usize)>,
    pub track: &'a str,
    pub subtrack: char,
    pub mode: &'a str,
}

/// One line of the final classification: `place` 0-based, `racer` 0 the human, `points` the `ChampionshipPointRewards` entry of the place, `score` the racer's
/// score in a points mode.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub place: usize,
    pub racer: usize,
    pub points: i32,
    pub score: Option<i32>,
}

/// One driver of the championship standings after the event (`FUN_008018a0`): `rank_delta` is the new rank minus the old one (positive = lost
/// places), `earned` the points of this event's cell when the event wrote the table, else 0.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Standing {
    pub driver: usize,
    pub rank: usize,
    pub points: i32,
    pub rank_delta: i32,
    pub earned: i32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BoardResult {
    pub name: String,
    pub score: u64,
    pub previous: Option<u64>,
    pub improved: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Summary {
    pub event: Option<(usize, usize)>,
    pub rows: Vec<Row>,
    /// Place of the human (0-based) in `rows`.
    pub human_place: Option<usize>,
    pub time: f32,
    /// The results show scores instead of times (the outcome carried per-racer scores).
    pub points_mode: bool,
    pub reward: Reward,
    /// `FUN_00801440` wrote the championship table.
    pub championship_written: bool,
    /// Standings after a championship event, best first; empty for any other race.
    pub standings: Vec<Standing>,
    pub board: Option<BoardResult>,
    pub new_cars: Vec<String>,
    pub opened_episode: Option<usize>,
    /// The flags of the exe's result hook `0x773f50` (docs/49 section 9); default outside the season.
    pub flags: crate::screens::Flags,
}

impl Career {
    /// Hundredths of a second of a race time, truncated **[inf]** (the exe's timer `0x4296a0` counts hundredths; its producer was not traced).
    pub fn centiseconds(time: f32) -> u64 {
        (f64::from(time) * 100.0).floor().max(0.0) as u64
    }

    /// Leaderboard name of a race: from the season event, else from the quick-play choice.
    pub fn board_for(&self, p: &Played) -> String {
        match p.event.and_then(|(e, v)| self.event(e, v)) {
            Some(ev) => board_name(&ev.track, &ev.sub_track, &ev.game_mode),
            None => board_name(p.track, &p.subtrack.to_string(), p.mode),
        }
    }

    /// Result hook of any race. Only the human's own result is written (docs/49 5b, 5c); returns what the results screen shows.
    pub fn finish_race(&mut self, p: &Played, o: &Outcome) -> Summary {
        let (cars, open) = (self.unlocked_cars(), (0..self.profile.episodes.len()).map(|e| self.episode_open(e)).collect::<Vec<_>>());
        let rank_before: Vec<i32> = (0..crate::profile::PLAYERS as i32).map(|d| self.profile.leaderboard.iter().position(|l| l.0 == d).map_or(d, |r| r as i32)).collect();
        let table_before = self.profile.champ_table.clone();
        let championship = p.event.and_then(|(e, v)| self.event(e, v)).is_some_and(|e| e.kind == EventKind::Championship);
        let human_place = o.order.iter().position(|&r| r == 0);

        let name = self.board_for(p);
        let previous = self.profile.records.best(&self.boards, &name);
        let points_mode = !o.scores.is_empty();
        let score = if points_mode { points_score(o.score) } else { time_score(Self::centiseconds(o.time)) };
        let board = (human_place.is_some() && self.boards.find(&name).is_some()).then(|| {
            self.record_board(&self.boards.clone(), &name, score);
            let now = self.profile.records.best(&self.boards, &name);
            BoardResult { name, score, previous, improved: now == Some(score) && previous.is_none_or(|b| b < score) }
        });

        let snap = p.event.map(|(e, v)| self.snapshot(e, v));
        let reward = match p.event {
            Some((e, v)) if human_place.is_some() => self.finish_event(e, v, o),
            _ => Reward::default(),
        };
        let championship_written = self.profile.champ_table != table_before;
        let standings = if championship && p.event.is_some_and(|(e, v)| self.event_state(e, v) != EventState::Locked) {
            let ep = p.event.map_or(0, |x| x.0);
            self.profile
                .leaderboard
                .iter()
                .enumerate()
                .map(|(rank, &(d, points))| {
                    let d = d.max(0) as usize;
                    let cell = self.profile.champ_table[d][ep];
                    let earned = if championship_written && cell >= 0 { self.season.point_rewards.get(cell as usize).copied().unwrap_or(0) } else { 0 };
                    Standing { driver: d, rank, points, rank_delta: rank as i32 - rank_before.get(d).copied().unwrap_or(rank as i32), earned }
                })
                .collect()
        } else {
            Vec::new()
        };
        let rows = o.order.iter().enumerate().map(|(place, &racer)| Row { place, racer, points: self.season.point_rewards.get(place).copied().unwrap_or(0), score: o.scores.get(racer).copied() }).collect();
        let after = self.unlocked_cars();
        let new_cars: Vec<String> = after.into_iter().filter(|c| !cars.contains(c)).collect();
        let flags = match (p.event, snap) {
            (Some((e, v)), Some(s)) if human_place.is_some() => self.flags(e, v, s, &new_cars),
            _ => Default::default(),
        };
        Summary {
            event: p.event,
            rows,
            human_place,
            time: o.time,
            points_mode,
            reward,
            championship_written,
            standings,
            board,
            new_cars,
            opened_episode: (0..self.profile.episodes.len()).find(|&e| self.episode_open(e) && !open.get(e).copied().unwrap_or(false)),
            flags,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::Season;
    use crate::profile::Profile;
    use crate::records::Boards;

    fn career() -> Career {
        let mut xml = String::from(
            r#"<InitialCars><Car Name="a"/></InitialCars><UnlockableBasicCars><Car Name="b" Credits ="50"/></UnlockableBasicCars>
<ChampionshipUnlockThresholds><Threshold Credits="100"/><Threshold Credits="200"/></ChampionshipUnlockThresholds>
<EventCreditRewards><Reward Position="1" Points="50"/><Reward Position="2" Points="40"/><Reward Position="3" Points="30"/><Reward Position="4" Points="25"/></EventCreditRewards>
<ChampionshipPointRewards><Reward Position="1" Points="8"/><Reward Position="2" Points="7"/><Reward Position="3" Points="6"/><Reward Position="4" Points="5"/></ChampionshipPointRewards>"#,
        );
        for n in 1..=2 {
            xml += &format!(r#"<Episode Number="{n}"><Event Type="Qualifier" GameMode="QuickRace" Track="Downtown" SubTrack="A"/>"#);
            for _ in 0..4 {
                xml += r#"<Event Type="Qualifier" GameMode="QuickRace" Track="Downtown" SubTrack="A"/>"#;
            }
            xml += r#"<Event Type="Championship" GameMode="ChampRace" Track="Downtown" SubTrack="C"/></Episode>"#;
        }
        let mut c = Career::new(Season::parse(&xml), Profile::named("x"));
        c.boards = Boards::parse(r#"<Leaderboard Name="DOWNTOWN_A_QUICKRACE"/><Leaderboard Name="DOCKS_B_QUICKRACE"/>"#);
        c
    }

    fn outcome(human: usize, time: f32) -> Outcome {
        let mut order: Vec<usize> = (1..8).collect();
        order.insert(human, 0);
        Outcome { order, time, score: -1, stats: [0; 7], scores: Vec::new() }
    }

    #[test]
    fn a_quick_race_writes_the_board_and_only_a_better_time_replaces_it() {
        let mut c = career();
        let q = Played { event: None, track: "downtown", subtrack: 'a', mode: "QuickRace" };
        let s = c.finish_race(&q, &outcome(2, 128.5));
        let b = s.board.unwrap();
        assert_eq!((b.name.as_str(), b.score, b.previous, b.improved), ("DOWNTOWN_A_QUICKRACE", 100_000_000 - 12_850, None, true));
        assert_eq!(s.human_place, Some(2));
        assert_eq!(s.rows.iter().map(|r| r.points).collect::<Vec<_>>(), [8, 7, 6, 5, 0, 0, 0, 0]);
        assert_eq!(s.reward, Reward::default());
        let worse = c.finish_race(&q, &outcome(0, 130.0)).board.unwrap();
        assert!(!worse.improved && worse.previous == Some(b.score));
        assert_eq!(c.profile.records.best(&c.boards, "DOWNTOWN_A_QUICKRACE"), Some(b.score));
        let better = c.finish_race(&q, &outcome(0, 120.0)).board.unwrap();
        assert!(better.improved);
    }

    #[test]
    fn a_points_mode_writes_the_score_not_the_time_and_keeps_every_racer_s_score() {
        let mut c = career();
        c.boards = Boards::parse(r#"<Leaderboard Name="DOWNTOWN_A_NEMESIS"/>"#);
        let mut o = outcome(1, 171.3);
        o.score = 834_635;
        o.scores = vec![834_635, 900_000, 700_000, 600_000, 500_000, 400_000, 300_000, 200_000];
        let s = c.finish_race(&Played { event: None, track: "downtown", subtrack: 'a', mode: "Nemesis" }, &o);
        let b = s.board.unwrap();
        assert_eq!((b.score, b.improved, s.points_mode), (834_635, true, true));
        assert_eq!(s.rows.iter().map(|r| r.score).collect::<Vec<_>>()[..3], [Some(900_000), Some(834_635), Some(700_000)]);
        let time = c.finish_race(&Played { event: None, track: "downtown", subtrack: 'a', mode: "QuickRace" }, &outcome(0, 90.0));
        assert!(!time.points_mode && time.rows.iter().all(|r| r.score.is_none()));
    }

    #[test]
    fn a_race_on_a_track_without_a_board_records_none() {
        let mut c = career();
        let s = c.finish_race(&Played { event: None, track: "docks", subtrack: 'd', mode: "QuickRace" }, &outcome(0, 90.0));
        assert!(s.board.is_none() && c.profile.records.used() == 0);
    }

    #[test]
    fn a_season_qualifier_pays_credits_and_writes_its_board() {
        let mut c = career();
        let s = c.finish_race(&Played { event: Some((0, 0)), track: "", subtrack: 'a', mode: "" }, &outcome(0, 100.0));
        assert_eq!(s.reward.credits, 50);
        assert_eq!(s.board.map(|b| b.name), Some("DOWNTOWN_A_QUICKRACE".into()));
        assert!(!s.championship_written && s.standings.is_empty());
        assert_eq!(s.new_cars, ["b"]);
    }

    #[test]
    fn a_championship_podium_writes_the_table_once_and_only_when_better() {
        let mut c = career();
        let ch = Played { event: Some((0, 5)), track: "", subtrack: 'a', mode: "" };
        for v in 0..5 {
            c.finish_race(&Played { event: Some((0, v)), track: "", subtrack: 'a', mode: "" }, &outcome(0, 100.0));
        }
        let off = c.finish_race(&ch, &outcome(5, 100.0));
        assert!(!off.championship_written && off.standings.iter().all(|x| x.earned == 0 && x.points == 0), "beyond the podium");
        let s = c.finish_race(&ch, &outcome(1, 100.0));
        assert!(s.championship_written);
        assert_eq!(s.standings.iter().map(|x| (x.driver, x.points)).take(3).collect::<Vec<_>>(), [(1, 8), (0, 7), (2, 6)]);
        assert_eq!(s.standings[1].earned, 7);
        assert_eq!(s.standings.iter().find(|x| x.driver == 0).unwrap().rank_delta, 1);
        let again = c.finish_race(&ch, &outcome(1, 100.0));
        assert!(!again.championship_written, "an equal position does not rewrite");
        let better = c.finish_race(&ch, &outcome(0, 100.0));
        assert!(better.championship_written && better.standings[0].driver == 0);
    }
}
