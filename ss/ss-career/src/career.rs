//! Progression rules (docs/49 section 5): credits, championship points, episode order, event and car unlocks. Evidence per rule is in
//! the doc; the functions mirror `FUN_00779d00` (event lock), `FUN_00779500` (credits of an event), `FUN_007755b0` (play order),
//! `FUN_00a05fe0` (car thresholds) and `FUN_00775210` (finished episodes).
use crate::data::{Criterion, Event, EventKind, Season};
use crate::profile::{Profile, EPISODES, EVENTS, PLAYERS};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EventState {
    Locked,
    Open,
    /// Best finishing position so far (0-based).
    Done(i32),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Reward {
    pub credits: i32,
    pub points: i32,
}

/// What a finished race hands to the career: `order[n]` is the racer that finished n-th (0 = the human), `score` -1 when the mode has none,
/// `stats` the seven counters of an episode gained during the race. `scores` holds the points of every racer (index = racer) in a points mode and is empty
/// in a time mode: the choice of `[esi + 0x2c] == 1` in `0x802870`, which writes `0x5f5e100 - T` for a time and the integer `score` otherwise (docs/49 section 5c).
#[derive(Clone, Debug, PartialEq)]
pub struct Outcome {
    pub order: Vec<usize>,
    pub time: f32,
    pub score: i32,
    pub stats: [i32; 7],
    pub scores: Vec<i32>,
}

#[derive(Clone, Debug)]
pub struct Career {
    pub season: Season,
    pub profile: Profile,
    /// Leaderboard definitions (`ui/network/leaderboard_def.xml`); empty records no board.
    pub boards: crate::records::Boards,
}

impl Career {
    /// Pads the profile to the season's shape and settles the play order, as the exe does after loading a profile.
    pub fn new(season: Season, mut profile: Profile) -> Career {
        profile.episodes.resize(EPISODES, Default::default());
        let mut c = Career { season, profile, boards: Default::default() };
        c.assign_play_order();
        c
    }

    pub(crate) fn event(&self, ep: usize, ev: usize) -> Option<&Event> {
        self.season.episodes.get(ep)?.events.get(ev)
    }

    /// Position of the championship event of an episode (its last event), -1 when never finished.
    fn championship_position(&self, ep: usize) -> i32 {
        self.profile.episodes[ep].events[EVENTS - 1].position
    }

    /// An episode counts as finished when its championship event ended on the podium.
    pub fn finished_episodes(&self) -> usize {
        (0..EPISODES).filter(|&e| (0..3).contains(&self.championship_position(e))).count()
    }

    pub fn episode_open(&self, ep: usize) -> bool {
        self.profile.episodes.get(ep).is_some_and(|e| e.play_order >= 0)
    }

    /// The next episode gets order `max + 1` once every started episode is finished.
    pub fn assign_play_order(&mut self) {
        let max = self.profile.episodes.iter().map(|e| e.play_order).max().unwrap_or(-1);
        let started = (0..EPISODES).filter(|&e| self.episode_open(e)).count();
        if started == self.finished_episodes()
            && let Some(e) = (0..EPISODES).find(|&e| !self.episode_open(e))
        {
            self.profile.episodes[e].play_order = max + 1;
        }
    }

    fn event_locked(&self, ep: usize, event: &Event) -> bool {
        let p = &self.profile.episodes[ep];
        if !self.episode_open(ep) {
            return true;
        }
        event.criteria.iter().any(|c| match c {
            Criterion::Credits => self.season.thresholds.get(p.play_order as usize).is_some_and(|t| self.total_credits() < *t),
            Criterion::Stat { stat, needed } => p.stats[*stat] < *needed,
            Criterion::Other(_) => true,
        })
    }

    pub(crate) fn event_credit(&self, ep: usize, ev: usize, locked: bool) -> i32 {
        let kind = self.event(ep, ev).map(|e| e.kind);
        let pos = self.profile.episodes[ep].events[ev].position;
        if locked || pos < 0 || (kind == Some(EventKind::Championship) && pos >= 3) {
            return 0;
        }
        self.season.credit_rewards.get(pos as usize).copied().unwrap_or(0)
    }

    fn credits_where(&self, keep: impl Fn(usize, usize) -> bool) -> i32 {
        let mut total = 0;
        for ep in 0..self.season.episodes.len().min(EPISODES) {
            for ev in 0..self.season.episodes[ep].events.len().min(EVENTS) {
                if keep(ep, ev) {
                    total += self.event_credit(ep, ev, self.criteria_locked(ep, ev));
                }
            }
        }
        total
    }

    /// Lock test that ignores the credit criterion (a played event is already open; this avoids a loop through the total).
    fn criteria_locked(&self, ep: usize, ev: usize) -> bool {
        let Some(event) = self.event(ep, ev) else { return true };
        let p = &self.profile.episodes[ep];
        !self.episode_open(ep)
            || event.criteria.iter().any(|c| match c {
                Criterion::Credits => false,
                Criterion::Stat { stat, needed } => p.stats[*stat] < *needed,
                Criterion::Other(_) => true,
            })
    }

    /// Sum over the events finished and unlocked of the reward for their best position (the total is derived, never stored).
    pub fn total_credits(&self) -> i32 {
        self.credits_where(|_, _| true)
    }

    /// Points of a driver: each cell of the championship table holds a finishing position, -1 for none, indexing `ChampionshipPointRewards`
    /// (`FUN_00775fe0` sums `rewards[cell]` over the twelve episodes).
    pub(crate) fn driver_points(&self, driver: usize) -> i32 {
        self.profile.champ_table[driver].iter().filter(|&&c| c >= 0).map(|&c| self.season.point_rewards.get(c as usize).copied().unwrap_or(0)).sum()
    }

    /// The human driver's championship points: row 0 of the table.
    pub fn total_points(&self) -> i32 {
        self.driver_points(0)
    }

    pub fn event_state(&self, ep: usize, ev: usize) -> EventState {
        let Some(event) = self.event(ep, ev) else { return EventState::Locked };
        if self.event_locked(ep, event) {
            return EventState::Locked;
        }
        match self.profile.episodes[ep].events[ev].position {
            p if p >= 0 => EventState::Done(p),
            _ => EventState::Open,
        }
    }

    /// Cars the garage offers: initial, basic by credits, elite by credits + points + finished episodes, DLC by the profile's flags.
    pub fn unlocked_cars(&self) -> Vec<String> {
        let (credits, points, done) = (self.total_credits(), self.total_points(), self.finished_episodes() as i32);
        let mut cars: Vec<String> = self.season.initial_cars.clone();
        cars.extend(self.season.basic_cars.iter().filter(|c| c.credits <= credits).map(|c| c.car.clone()));
        cars.extend(self.season.elite_cars.iter().filter(|c| c.credits <= credits && c.points <= points && c.episodes <= done).map(|c| c.car.clone()));
        cars.extend(self.season.dlc_cars.iter().zip(self.profile.dlc).filter(|(_, on)| *on).map(|(c, _)| c.clone()));
        cars
    }

    /// Records a finished event. Only a better position replaces the stored one; the per-episode counters add up and the totals follow.
    /// `stats` are the seven episode counters gained in the race. Returns the credits and championship points this result adds.
    pub fn record_result(&mut self, ep: usize, ev: usize, position: i32, score: i32, time: f32, stats: [i32; 7]) -> Reward {
        if ep >= EPISODES || ev >= EVENTS || self.event_state(ep, ev) == EventState::Locked {
            return Reward::default();
        }
        let before = self.total_credits();
        let e = &mut self.profile.episodes[ep];
        for (d, s) in e.stats.iter_mut().zip(stats) {
            *d += s;
        }
        let r = &mut e.events[ev];
        if r.position < 0 || position < r.position {
            r.position = position;
        }
        r.score = r.score.max(score);
        if r.time < 0.0 || (time >= 0.0 && time < r.time) {
            r.time = time;
        }
        for (d, s) in self.profile.totals.iter_mut().zip(stats) {
            *d += s;
        }
        let points = if self.event(ep, ev).map(|e| e.kind) == Some(EventKind::Championship) { self.season.point_rewards.get(position.max(0) as usize).copied().unwrap_or(0) } else { 0 };
        self.assign_play_order();
        Reward { credits: self.total_credits() - before, points }
    }

    /// Result hook of a finished season event: the human's position goes through [`Career::record_result`]; a championship event then writes
    /// the standings of all drivers (`FUN_00801440`).
    pub fn finish_event(&mut self, ep: usize, ev: usize, o: &Outcome) -> Reward {
        let Some(position) = o.order.iter().position(|&d| d == 0) else { return Reward::default() };
        let r = self.record_result(ep, ev, position as i32, o.score, o.time, o.stats);
        if self.event(ep, ev).map(|e| e.kind) == Some(EventKind::Championship) && self.event_state(ep, ev) != EventState::Locked {
            self.record_championship(ep, &o.order);
        }
        r
    }

    /// Result of an event with a local leaderboard (`0x802870` -> `0x795b60`, docs/49 section 5c): `score` from [`crate::records::time_score`] or
    /// [`crate::records::points_score`]. Returns the slot touched.
    pub fn record_board(&mut self, boards: &crate::records::Boards, name: &str, score: u64) -> Option<usize> {
        self.profile.records.update(boards, name, score)
    }

    /// Championship event end (`FUN_00801440`): `order[n]` is the driver (0 = the human) that finished n-th. Nothing is written unless the human
    /// is on the podium and beats the stored cell (or there is none); then every driver's cell takes its finishing position.
    /// Returns whether the table changed.
    pub fn record_championship(&mut self, ep: usize, order: &[usize]) -> bool {
        let Some(human) = order.iter().position(|&d| d == 0).filter(|&p| ep < EPISODES && p < 3) else { return false };
        let old = self.profile.champ_table[0][ep];
        if old >= 0 && human as i16 >= old {
            return false;
        }
        for (pos, &driver) in order.iter().enumerate().take(PLAYERS) {
            if driver < PLAYERS {
                self.profile.champ_table[driver][ep] = pos as i16;
            }
        }
        self.rebuild_leaderboard();
        true
    }

    /// The standings of `FUN_00776160`: per driver the sum of the earned cells, best first, the previous table dropped.
    fn rebuild_leaderboard(&mut self) {
        let mut board: Vec<(i32, i32)> = (0..PLAYERS).map(|d| (d as i32, self.driver_points(d))).collect();
        board.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        self.profile.leaderboard = board;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::Season;

    fn season() -> Season {
        let mut xml = String::from(
            r#"<InitialCars><Car Name="a"/></InitialCars><UnlockableBasicCars><Car Name="b" Credits ="50"/></UnlockableBasicCars>
<UnlockableEliteCars><Car Name="e" Credits ="0" ChampionshipPoints="8" NumEpisodesThatMustBeFinished="1"/></UnlockableEliteCars>
<ChampionshipUnlockThresholds><Threshold Credits="100"/><Threshold Credits="200"/></ChampionshipUnlockThresholds>
<EventCreditRewards><Reward Position="1" Points="50"/><Reward Position="2" Points="40"/><Reward Position="3" Points="30"/><Reward Position="4" Points="25"/></EventCreditRewards>
<ChampionshipPointRewards><Reward Position="1" Points="8"/><Reward Position="2" Points="7"/></ChampionshipPointRewards>"#,
        );
        for n in 1..=2 {
            xml += &format!(r#"<Episode Number="{n}"><Event Type="Qualifier" GameMode="QuickRace" Track="t" SubTrack="A"/>"#);
            xml += r#"<Event Type="Extra" GameMode="TimeTrial" Track="t" SubTrack="B"><UnlockCriteria Type="RivalsWrecked" Data="20"/></Event>"#;
            for _ in 0..3 {
                xml += r#"<Event Type="Qualifier" GameMode="QuickRace" Track="t" SubTrack="A"/>"#;
            }
            xml += r#"<Event Type="Championship" GameMode="ChampRace" Track="t" SubTrack="C"><UnlockCriteria Type="Credits"/></Event></Episode>"#;
        }
        Season::parse(&xml)
    }

    #[test]
    fn a_fresh_profile_opens_episode_zero_only() {
        let c = Career::new(season(), Profile::named("x"));
        assert!(c.episode_open(0) && !c.episode_open(1));
        assert_eq!(c.event_state(0, 0), EventState::Open);
        assert_eq!(c.event_state(0, 1), EventState::Locked);
        assert_eq!(c.event_state(0, 5), EventState::Locked);
        assert_eq!(c.event_state(1, 0), EventState::Locked);
        assert_eq!(c.unlocked_cars(), ["a"]);
    }

    #[test]
    fn credits_come_from_the_best_position_and_unlock_the_championship() {
        let mut c = Career::new(season(), Profile::named("x"));
        assert_eq!(c.record_result(0, 0, 0, 100, 60.0, [0; 7]).credits, 50);
        assert_eq!(c.record_result(0, 0, 3, 90, 70.0, [0; 7]).credits, 0, "a worse run adds nothing");
        assert_eq!(c.profile.episodes[0].events[0].position, 0);
        assert_eq!(c.record_result(0, 2, 1, 0, 0.0, [0; 7]).credits, 40);
        assert_eq!(c.event_state(0, 5), EventState::Locked, "90 credits < 100");
        c.record_result(0, 3, 2, 0, 0.0, [0; 7]);
        assert_eq!(c.total_credits(), 120);
        assert_eq!(c.event_state(0, 5), EventState::Open);
        assert_eq!(c.unlocked_cars(), ["a", "b"]);
    }

    #[test]
    fn the_extra_event_needs_wrecked_rivals_and_finishing_the_podium_opens_the_next_episode() {
        let mut c = Career::new(season(), Profile::named("x"));
        c.record_result(0, 0, 0, 0, 0.0, [0, 0, 0, 0, 0, 0, 19]);
        assert_eq!(c.event_state(0, 1), EventState::Locked);
        c.record_result(0, 0, 0, 0, 0.0, [0, 0, 0, 0, 0, 0, 1]);
        assert_eq!(c.event_state(0, 1), EventState::Open);
        for ev in 0..4 {
            c.record_result(0, ev, 0, 0, 0.0, [0; 7]);
        }
        assert!(!c.episode_open(1));
        let r = c.record_result(0, 5, 1, 0, 0.0, [0; 7]);
        assert_eq!(r.points, 7);
        assert_eq!(c.finished_episodes(), 1);
        assert!(c.episode_open(1));
        assert_eq!(c.profile.episodes[1].play_order, 1);
    }

    #[test]
    fn a_championship_result_alone_stores_the_points_and_opens_the_elite_car() {
        let mut p = Profile::named("x");
        p.episodes[0].events[5].position = -1;
        let mut c = Career::new(season(), p);
        for ev in 0..4 {
            c.record_result(0, ev, 0, 0, 0.0, [0; 7]);
        }
        assert_eq!(c.record_result(0, 5, 0, 0, 0.0, [0; 7]).points, 8);
        assert!(c.record_championship(0, &[0, 3, 1]));
        assert_eq!((c.total_points(), c.profile.leaderboard[0]), (8, (0, 8)));
        assert!(c.unlocked_cars().contains(&"e".to_string()), "8 points and one finished episode");
        c.record_result(0, 5, 1, 0, 0.0, [0; 7]);
        assert!(!c.record_championship(0, &[3, 0, 1]), "a worse run never lowers the points");
        assert_eq!(c.total_points(), 8);
    }

    #[test]
    fn finish_event_records_the_position_and_the_standings() {
        let mut c = Career::new(season(), Profile::named("x"));
        let out = |order: &[usize]| Outcome { order: order.to_vec(), time: 61.5, score: -1, stats: [0; 7], scores: Vec::new() };
        assert_eq!(c.finish_event(0, 0, &out(&[2, 0, 1])).credits, 40);
        assert_eq!(c.profile.episodes[0].events[0].position, 1);
        assert_eq!(c.finish_event(0, 5, &out(&[0, 1])), Reward::default(), "a locked event records nothing");
        for ev in 1..5 {
            c.finish_event(0, ev, &out(&[0, 1]));
        }
        assert_eq!(c.finish_event(0, 5, &out(&[1, 0])).points, 7);
        assert_eq!((c.total_points(), c.profile.champ_table[1][0]), (7, 0));
        assert!(c.episode_open(1), "the podium finishes the episode");
        assert_eq!(c.finish_event(0, 0, &out(&[1, 2])), Reward::default(), "the human is absent");
    }

    #[test]
    fn the_championship_table_feeds_the_elite_cars() {
        let mut c = Career::new(season(), Profile::named("x"));
        assert!(c.record_championship(0, &[0, 3, 1]));
        assert_eq!(c.total_points(), 8);
        assert_eq!(c.profile.leaderboard[0], (0, 8));
        assert_eq!(c.profile.champ_table[3][0], 1, "the cell is the position, worth 7 points");
        assert_eq!(c.profile.leaderboard[1], (3, 7));
        assert!(!c.record_championship(1, &[3, 4, 5, 0]), "off the podium: nothing written");
        assert!(!c.unlocked_cars().contains(&"e".to_string()), "no finished episode yet");
        c.profile.episodes[0].events[5].position = 0;
        assert!(c.unlocked_cars().contains(&"e".to_string()));
    }
}
