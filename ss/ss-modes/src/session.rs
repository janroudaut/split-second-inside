//! An Elimination race as the game logic runs it (docs/51 section 3): ranking, arm and fire, the per-racer update and `cEndGame` for the
//! Elimination and "Last x Num Player" conditions, in the order of the root update (`0x446a30`). The caller supplies the distance raced of each racer.
use crate::elimination::{Config, Elimination};
use crate::rank::{rank_of, Row};
use crate::setup::{Kind, Rules, Setup};

#[derive(Clone, Debug)]
pub struct Session {
    pub rules: Rules,
    pub elim: Elimination,
    /// Race time, seconds, accumulated in f32 each frame like the root's `+0x8`.
    pub now: f32,
    rows: Vec<Row>,
    finished_at: Vec<Option<f32>>,
    /// Racers in the order they were eliminated.
    pub out: Vec<usize>,
}

impl Session {
    /// `None` when the setup is not an Elimination race the port can run (another kind, or an unported variant enabled).
    pub fn new(setup: &Setup, racers: usize) -> Option<Session> {
        let rules = Rules::from_setup(setup)?;
        let cfg = Config::from_setup(setup);
        (rules.kind == Kind::Elimination && cfg.time_based && cfg.unported.is_empty()).then(|| Session { elim: Elimination::new(cfg, racers), rules, now: 0.0, rows: vec![Row::default(); racers], finished_at: vec![None; racers], out: Vec::new() })
    }

    pub fn racers(&self) -> usize {
        self.rows.len()
    }

    /// One logic frame of `dt` seconds. `distance[i]` is what racer `i` has raced; an eliminated racer's distance stays where it was.
    pub fn update(&mut self, dt: f32, distance: &[f32]) {
        self.now += dt;
        for (i, row) in self.rows.iter_mut().enumerate() {
            row.disqualified = self.elim.racers[i].eliminated;
            if !row.disqualified {
                row.distance = distance[i];
            }
            row.time = self.finished_at[i].unwrap_or(self.now);
        }
        let ranks: Vec<usize> = (0..self.rows.len()).map(|i| rank_of(&self.rules.keys, &self.rows, i)).collect();
        self.elim.pre_update(self.now);
        for (i, &rank) in ranks.iter().enumerate() {
            let was = self.elim.racers[i].eliminated;
            self.elim.update_racer(i, self.now, rank, dt);
            if self.elim.racers[i].eliminated && !was {
                self.out.push(i);
            }
        }
        for i in 0..self.rows.len() {
            if self.finished_at[i].is_some() {
                continue;
            }
            let finished = self.finished_at.iter().filter(|f| f.is_some()).count();
            let last_x = self.rules.end_on_last_players && self.rows.len().saturating_sub(finished) <= self.rules.players_to_end as usize;
            if (self.rules.end_on_elimination && self.elim.racers[i].eliminated) || last_x {
                self.finished_at[i] = Some(self.now);
            }
        }
    }

    /// The cue racer `racer` owes this frame (only a local player plays it).
    pub fn cue(&self, racer: usize) -> Option<crate::sound::Cue> {
        self.elim.racers[racer].cue()
    }

    pub fn finished(&self, racer: usize) -> bool {
        self.finished_at[racer].is_some()
    }

    /// Race time at which `racer` finished (eliminated, or the last one standing).
    pub fn finish_time(&self, racer: usize) -> Option<f32> {
        self.finished_at[racer]
    }

    pub fn over(&self) -> bool {
        self.finished_at.iter().all(Option::is_some)
    }

    /// Racers from first to last: survivors by distance raced, then the eliminated, the last one out first.
    pub fn order(&self) -> Vec<usize> {
        let mut v: Vec<usize> = (0..self.rows.len()).collect();
        v.sort_by_key(|&i| rank_of(&self.rules.keys, &self.rows, i));
        v
    }

    /// The hand-over to `Career::finish_race` for the human (racer 0): the classification at the time of the call and the race time of the human's end.
    pub fn outcome(&self) -> ss_career::Outcome {
        ss_career::Outcome { order: self.order(), time: self.finished_at[0].unwrap_or(self.now), score: -1, stats: [0; 7], scores: Vec::new() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(position_based: bool) -> String {
        format!(
            "/RaceSetup/Game Mode:\n\tType = Elimination;\n/RaceSetup/Logic/Elimination/Time Based:\n\tEnabled = true;\n\t'Start Time Delay' = 0.0 (0.0, 300.0);\n\t'Elimination Time 1' = 5.0 (0.0, 180.0);\n\t'Elimination Time 2' = 5.0 (0.0, 180.0);\n\
/RaceSetup/Logic/Elimination/Position Based:\n\tEnabled = {position_based};\n/RaceSetup/Logic/Elimination:\n\t'Delay before player is eliminated' = 0.1 (0.0, 300.0);\n\
/RaceSetup/Logic/EndGame:\n\t'End Condition Elimination' = true;\n\t'End Condition Last x Num Player' = true;\n\t'Num Players To End Race' = 1 (1, 7);\n\
/RaceSetup/Logic/Ranking/Ranking 0:\n\t'Rank By' = Disqualified;\n\t'Sort By' = 'Lowest First';\n/RaceSetup/Logic/Ranking/Ranking 1:\n\t'Rank By' = 'Distance Raced';\n\t'Sort By' = 'Highest First';\n"
        )
    }

    #[test]
    fn two_racers_make_one_window_and_the_survivor_finishes_with_the_eliminated() {
        let mut s = Session::new(&Setup::parse(&text(false)), 2).unwrap();
        let dt = 1.0f32 / 60.0;
        let mut d = [0.0f32; 2];
        while !s.over() && s.now < 30.0 {
            d[0] += 1.0;
            d[1] += 2.0;
            s.update(dt, &d);
        }
        assert!(s.over());
        assert_eq!((s.out.clone(), s.order()), (vec![0], vec![1, 0]));
        assert_eq!(s.elim.idx, 1, "racers - 1 windows");
        assert!((5.0..5.3).contains(&s.finish_time(0).unwrap()));
        assert_eq!(s.finish_time(1), s.finish_time(0), "the last racer finishes on the frame the other one goes out");
    }

    #[test]
    fn an_enabled_unported_variant_or_another_kind_is_refused() {
        assert!(Session::new(&Setup::parse(&text(true)), 8).is_none());
        assert!(Session::new(&Setup::parse(&text(false).replace("Elimination;", "Race;")), 8).is_none());
    }
}
