//! The screens around a race, as pure data (docs/49 section 5e): the pre-race screen `0x7d5d70` / `0x7d6770` (mode word, titles, objective, rows), the
//! personal-best decisions `0x807730` / `0x7d5c40`, the post-race flags of `0x773f50` and the unlock lines of the race-end strip `0x808a10`.
//! Texts are keys and arguments: the front end owns the string table.
use crate::career::Career;
use crate::data::{Criterion, EventKind};
use crate::records::TIME_BASE;

/// The mode word `[screen + 0x194c]`, chosen by `0x7d5290` from the game mode name (case-insensitive `0x530970`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModeWord {
    Race = 0,
    TimeTrial = 1,
    Elimination = 2,
    AirStrike = 3,
    AirRevenge = 4,
    Survival = 5,
    SurvivalSplit = 6,
    Weekly = 7,
    Other = 8,
}

impl ModeWord {
    pub fn from_game_mode(name: &str) -> ModeWord {
        let is = |s: &str| name.eq_ignore_ascii_case(s);
        if ["QUICKRACE", "CHAMPRACE", "FINALCHAMPRACE"].into_iter().any(is) {
            ModeWord::Race
        } else if is("TIMETRIAL") {
            ModeWord::TimeTrial
        } else if is("ELIMINATION") {
            ModeWord::Elimination
        } else if is("NEMESIS") {
            ModeWord::Survival
        } else if is("NEMESISSPLITSCREEN") || is("NEMESISMULTI") {
            ModeWord::SurvivalSplit
        } else if is("HELICOPTERREVENGE") {
            ModeWord::AirRevenge
        } else if is("HELICOPTERSURVIVAL") {
            ModeWord::AirStrike
        } else if is("WEEKLYCHALLENGE") {
            ModeWord::Weekly
        } else {
            ModeWord::Other
        }
    }

    /// Label of the game-mode icon (`SetGameModeIcon`, the table at `0xc1fdc8`).
    pub fn icon(self) -> &'static str {
        match self {
            ModeWord::Race => "race",
            ModeWord::TimeTrial => "timeTrial",
            ModeWord::Elimination => "elimination",
            ModeWord::AirStrike => "airStrike",
            ModeWord::AirRevenge => "airRevenge",
            ModeWord::Survival | ModeWord::SurvivalSplit => "survival",
            ModeWord::Weekly | ModeWord::Other => "bonus",
        }
    }

    /// Leaderboard title of the season screen (`0x7d5d70`): times for words 1 and 4, scores for 3 and 5.
    pub fn target_title(self) -> Option<&'static str> {
        match self {
            ModeWord::TimeTrial | ModeWord::AirRevenge => Some("TEXT_TARGET_TIMES_TITLE"),
            ModeWord::Survival | ModeWord::AirStrike => Some("TEXT_TARGET_SCORES_TITLE"),
            _ => None,
        }
    }

    /// Title of the quick-play screen (`0x7d6770`).
    pub fn best_title(self) -> Option<&'static str> {
        match self {
            ModeWord::TimeTrial | ModeWord::AirRevenge => Some("TEXT_BEST_TIME_TITLE"),
            ModeWord::Survival | ModeWord::AirStrike => Some("TEXT_BEST_SCORE_TITLE"),
            _ => None,
        }
    }

    /// Words 3, 5 and 6 rank by a score (larger is better); the others by a time.
    pub fn is_score(self) -> bool {
        matches!(self, ModeWord::AirStrike | ModeWord::Survival | ModeWord::SurvivalSplit)
    }
}

/// `kind` of a row (`[row + 0x2c]`): -1 no value, 0 a time in hundredths, 1 a score.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    None,
    Time,
    Score,
}

/// A row of the pre-race table (64 bytes at `+8 + 0x40 n` of the block, filled by `0x7d5730`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PreRow {
    pub name: String,
    /// `[row + 0x28] == 0`: the local player.
    pub player: bool,
    pub kind: Kind,
    pub value: u64,
}

impl PreRow {
    pub fn new(name: &str, player: bool, kind: Kind, value: u64) -> PreRow {
        PreRow { name: name.into(), player, kind, value }
    }
}

/// The comparator `0x7d53f0` (insertion order, the key at `+0x3c`, is the tie-break between rows without a value).
pub fn precedes(x: (usize, &PreRow), y: (usize, &PreRow)) -> bool {
    let ((i, a), (j, b)) = (x, y);
    if a.kind == Kind::None || b.kind == Kind::None {
        return match (a.kind, b.kind) {
            (Kind::None, Kind::None) => i < j,
            (_, Kind::None) => true,
            _ => false,
        };
    }
    // Only the left row's kind selects the rule; a time compares as a lower value, a score as a higher one.
    if a.kind == Kind::Time {
        a.value < b.value
    } else if a.value != b.value {
        a.value > b.value
    } else if a.value != 0 {
        a.player && !b.player
    } else {
        !a.player && b.player
    }
}

/// `0x7d5ad0` with `0x7d53f0`: the table sorted best first, rows without a value last.
pub fn sort_rows(rows: &mut Vec<PreRow>) {
    let mut v: Vec<(usize, PreRow)> = rows.drain(..).enumerate().collect();
    for i in 1..v.len() {
        let mut j = i;
        while j > 0 && precedes((v[j].0, &v[j].1), (v[j - 1].0, &v[j - 1].1)) {
            v.swap(j, j - 1);
            j -= 1;
        }
    }
    rows.extend(v.into_iter().map(|(_, r)| r));
}

/// The eight rows the screen shows (`0x805920`): everything when there are eight or fewer, else a window of eight that starts four rows above the
/// player's row (the first row when there is none), pushed back so that it ends on the last row.
pub fn window(n: usize, player: Option<usize>) -> std::ops::Range<usize> {
    if n <= 8 {
        return 0..n;
    }
    let Some(p) = player else { return 0..8 };
    let start = p - p.min(4);
    let end = (start + 8).min(n);
    let start = if end - start < 8 { end - 8 } else { start };
    start..end
}

/// `0x7d5c40`: after a plain single-player race the player's row takes the result if it is the first one or beats the stored one (a time
/// strictly lower, a score strictly higher), then the table is sorted again.
pub fn update_player_row(rows: &mut Vec<PreRow>, mode: ModeWord, result: u64) {
    if let Some(r) = rows.iter_mut().find(|r| r.player) {
        match r.kind {
            Kind::None => (r.kind, r.value) = (if mode.is_score() { Kind::Score } else { Kind::Time }, result),
            Kind::Score if result > r.value => r.value = result,
            Kind::Time if result < r.value => r.value = result,
            _ => {}
        }
    }
    sort_rows(rows);
}

/// `0x807730`: whether `result` (a time in hundredths, or a score) beats the stored board value (`0x5f5e100 - time`, or the score). Nothing stored,
/// or a flagged result, is never a new best.
pub fn new_best(mode: ModeWord, stored: Option<u64>, result: u64, flagged: bool) -> bool {
    match stored {
        Some(s) if !flagged => {
            if mode.is_score() {
                result > s
            } else {
                result < TIME_BASE.wrapping_sub(s)
            }
        }
        _ => false,
    }
}

/// The text of a row's value: `%.2d:%.2d:%.2d` (minutes, seconds, hundredths) for a time, the 32-bit score with `,` groups for a score, `--` for none.
pub fn format_value(kind: Kind, value: u64) -> String {
    match kind {
        Kind::None => "--".into(),
        Kind::Time => format!("{:02}:{:02}:{:02}", value / 6000, value / 100 % 60, value % 100),
        Kind::Score => {
            let v = value as u32 as i32;
            let (m, k, r) = (v / 1_000_000, v / 1000 % 1000, v - v / 1000 * 1000);
            if m > 0 {
                format!("{m},{k:03},{r:03}")
            } else if k > 0 {
                format!("{k},{r:03}")
            } else {
                format!("{r}")
            }
        }
    }
}

/// The objective line of the season screen (`[screen + 0x1ae8]`, `0x7d5d70`). `place` is the 0-based position to reach; `None` is the singular
/// form ("place 1st").
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Objective {
    None,
    MaxCredits,
    SeasonFinal,
    Championship,
    Qualify { place: Option<usize> },
    Car { place: Option<usize>, car: String },
    Credits { place: Option<usize> },
}

impl Objective {
    pub fn key(&self) -> Option<&'static str> {
        Some(match self {
            Objective::None => return None,
            Objective::MaxCredits => "TEXT_PRE_RACE_OBJECTIVE_MAX_CREDITS",
            Objective::SeasonFinal => "TEXT_PRE_RACE_OBJECTIVE_SEASON_FINAL",
            Objective::Championship => "TEXT_PRE_RACE_OBJECTIVE_CHAMPIONSHIP",
            Objective::Qualify { place: Some(_) } => "TEXT_PRE_RACE_OBJECTIVE_CHAMPIONSHIP_QUALIFY",
            Objective::Qualify { place: None } => "TEXT_PRE_RACE_OBJECTIVE_CHAMPIONSHIP_QUALIFY_SINGULAR",
            Objective::Car { place: Some(_), .. } => "TEXT_PRE_RACE_OBJECTIVE_CAR",
            Objective::Car { place: None, .. } => "TEXT_PRE_RACE_OBJECTIVE_CAR_SINGULAR",
            Objective::Credits { place: Some(_) } => "TEXT_PRE_RACE_OBJECTIVE_CREDITS",
            Objective::Credits { place: None } => "TEXT_PRE_RACE_OBJECTIVE_CREDITS_SINGULAR",
        })
    }
}

/// The next car the credits will open (`0xa05fe0`: `[+0x58]` the id, `[+0x5c]` its threshold).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NextCar {
    pub car: String,
    pub credits: i32,
}

/// What a result changed, in the exe's flag bytes `[career + 0x15 .. 0x20]` (`0x773f50`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Flags {
    /// `+0x15`: the result replaced the stored position.
    pub improved: bool,
    /// `+0x16`: a championship podium opened the next episode.
    pub next_episode: bool,
    /// `+0x20`: the podium of the last episode's championship.
    pub finale: bool,
    /// `+0x17`: a basic car opened.
    pub basic_car: bool,
    /// `+0x18`: an elite car opened.
    pub elite_car: bool,
    /// `+0x19`: the bonus event (fifth) opened.
    pub bonus_unlocked: bool,
    /// `+0x1a`: the championship event (sixth) opened.
    pub champ_unlocked: bool,
}

/// The state `0x773f50` samples before it records a result: the event's stored position and the locks of the fifth and sixth events.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Snapshot {
    pub position: i32,
    pub bonus_locked: bool,
    pub champ_locked: bool,
}

/// A line of the race-end strip's unlock messages (`0x808a10`), in the order the exe builds them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Teaser {
    /// `0x807a50`: credits left to the championship event (`TEXT_CHAMPIONSHIP_IN`); `episode` (0-based) prefixes the line of another episode.
    ChampionshipIn { episode: Option<usize>, credits: i32 },
    /// `0x807a50`: `TEXT_CHAMPIONSHIP_RACE_AVAILABLE`.
    ChampionshipAvailable { episode: Option<usize> },
    /// `0x807bf0`: `TEXT_X_MORE_CREDITS_CAR`.
    CarCredits { credits: i32, car: String },
    /// `0x807d80`: how to open the bonus event (line one), then `TEXT_TO_UNLOCK_THE_BONUS_EVENT`.
    BonusEvent(Requirement),
}

/// `0x779780`: the text of an event's lock criteria.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Requirement {
    /// `"%d %s"` of the credits still missing and `TEXT_CREDITS` (`0xba42c0`).
    Credits(i32),
    /// `TEXT_HOW_TO_UNLOCK_EVENT_<SINGULAR_|MORE_|><STAT>` with the remaining count (or the whole count when nothing is done yet).
    Stat { stat: &'static str, remaining: i32, needed: i32 },
}

impl Requirement {
    /// Key of the template and its `%d`.
    pub fn key(&self) -> (String, Option<i32>) {
        match self {
            Requirement::Credits(c) => ("%d %s".into(), Some(*c)),
            Requirement::Stat { stat, remaining, needed } => {
                let name = stat.to_uppercase();
                if *remaining == 1 {
                    (format!("TEXT_HOW_TO_UNLOCK_EVENT_SINGULAR_{name}"), None)
                } else if remaining < needed {
                    (format!("TEXT_HOW_TO_UNLOCK_EVENT_MORE_{name}"), Some(*remaining))
                } else {
                    (format!("TEXT_HOW_TO_UNLOCK_EVENT_{name}"), Some(*needed))
                }
            }
        }
    }
}

/// The messages the strip cycles through after a championship result (`0x8080b0`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// Stored position behind the podium.
    RetryElite,
    /// The last episode's championship on the podium.
    CompletedFinale,
    UnlockedNextEpisode,
}

impl Verdict {
    pub fn key(self) -> &'static str {
        match self {
            Verdict::RetryElite => "TEXT_RETRY_ELITE_FOR_NEXT_EPISODE",
            Verdict::CompletedFinale => "TEXT_COMPLETED_FINALE",
            Verdict::UnlockedNextEpisode => "TEXT_UNLOCKED_NEXT_EPISODE",
        }
    }
}

impl Career {
    /// `0x779500`: credits an event pays for its stored position (0 when locked, never played, or beyond the podium of a championship event).
    pub fn event_credits(&self, ep: usize, ev: usize) -> i32 {
        let locked = self.event(ep, ev).is_none_or(|_| self.event_state(ep, ev) == crate::EventState::Locked);
        self.event_credit(ep, ev, locked)
    }

    /// `0x775900`: credits missing to the next championship threshold, -1 once all are reached.
    pub fn credits_to_next_threshold(&self) -> i32 {
        let credits = self.total_credits();
        self.season.thresholds.iter().find(|&&t| credits < t).map_or(-1, |t| t - credits)
    }

    /// `0xa05fe0` `[+0x58]`: the first basic car after the last one the credits opened that is not unlocked yet.
    pub fn next_car(&self) -> Option<NextCar> {
        let credits = self.total_credits();
        let unlocked = self.unlocked_cars();
        let first = self.season.basic_cars.iter().rposition(|c| c.credits <= credits).map_or(0, |l| l + 1);
        self.season.basic_cars[first.min(self.season.basic_cars.len())..].iter().find(|c| !unlocked.contains(&c.car)).map(|c| NextCar { car: c.car.clone(), credits: c.credits })
    }

    /// `0xa05390`: every basic and every elite car is unlocked.
    pub fn all_cars_unlocked(&self) -> bool {
        let (credits, points, done) = (self.total_credits(), self.total_points(), self.finished_episodes() as i32);
        self.season.basic_cars.iter().all(|c| c.credits <= credits) && self.season.elite_cars.iter().all(|c| c.credits <= credits && c.points <= points && c.episodes <= done)
    }

    /// The objective line of the season screen for event `(ep, ev)` (`0x7d5d70`, `0x7d61fe` to `0x7d6733`).
    pub fn objective(&self, ep: usize, ev: usize) -> Objective {
        let Some(event) = self.event(ep, ev) else { return Objective::None };
        let rewards = &self.season.credit_rewards;
        let earned = self.event_credits(ep, ev);
        if rewards.first() == Some(&earned) {
            return Objective::MaxCredits;
        }
        if event.kind == EventKind::Championship {
            let cell = self.profile.champ_table[0][ep];
            if !(0..3).contains(&cell) {
                return if ep + 1 >= self.season.episodes.len() { Objective::SeasonFinal } else { Objective::Championship };
            }
        }
        // The lowest place that is worth `need` more credits than the event already paid, worst place first.
        let reach = |need: i32| (0..rewards.len()).rev().find(|&p| rewards[p] - earned >= need).map(|p| (p != 0).then_some(p));
        let to_threshold = self.credits_to_next_threshold();
        if to_threshold > 0
            && let Some(place) = reach(to_threshold)
        {
            return Objective::Qualify { place };
        }
        if !self.all_cars_unlocked()
            && let Some(next) = self.next_car()
            && let Some(place) = reach(next.credits - self.total_credits())
        {
            return Objective::Car { place, car: next.car };
        }
        match (0..rewards.len()).rev().find(|&p| rewards[p] > earned) {
            Some(p) => Objective::Credits { place: (p != 0).then_some(p) },
            None => Objective::None,
        }
    }

    /// The board value stored for a race (`0x4c3560`), before its result is recorded.
    pub fn stored_best(&self, p: &crate::finish::Played) -> Option<u64> {
        self.profile.records.best(&self.boards, &self.board_for(p))
    }

    /// `0x7d6770`: the player's row, the stored best of `board` as the table shows it (a time in hundredths, or a score); `Kind::None` without a record.
    pub fn best_row(&self, board: &str, mode: ModeWord) -> (Kind, u64) {
        match self.profile.records.best(&self.boards, board) {
            None => (Kind::None, 0),
            Some(rs) if mode.is_score() => (Kind::Score, rs),
            Some(rs) => (Kind::Time, TIME_BASE.wrapping_sub(rs)),
        }
    }

    /// `0x774ab0`: credits the events of an episode pay.
    pub fn episode_credits(&self, ep: usize) -> i32 {
        (0..crate::profile::EVENTS).map(|v| self.event_credits(ep, v)).sum()
    }

    /// `0x8080b0`: the verdict a championship event leaves in the strip (none for the other event kinds or outside the season).
    pub fn verdict(&self, ep: usize, ev: usize) -> Option<Verdict> {
        if self.event(ep, ev)?.kind != EventKind::Championship {
            return None;
        }
        let position = self.profile.episodes[ep].events[ev].position;
        Some(if position > 2 {
            Verdict::RetryElite
        } else if self.finale_done(ep) {
            Verdict::CompletedFinale
        } else {
            Verdict::UnlockedNextEpisode
        })
    }

    /// `0x772e20`: the current episode is the last one and its championship event ended on the podium.
    fn finale_done(&self, ep: usize) -> bool {
        ep + 1 == self.season.episodes.len() && (0..3).contains(&self.profile.episodes[ep].events[crate::profile::EVENTS - 1].position)
    }

    /// `0x808a10`: the teaser lines of the strip for the current episode `ep` (`0x807a50`, `0x807bf0`, `0x807d80`), given the flags of the last result.
    pub fn teasers(&self, ep: usize, flags: Flags) -> Vec<Teaser> {
        let mut out = Vec::new();
        if self.finale_done(ep) {
            return out;
        }
        if !flags.champ_unlocked
            && let Some(t) = self.championship_teaser(ep, flags.next_episode)
        {
            out.push(t);
        }
        if !flags.basic_car && !flags.elite_car {
            if let (false, Some(next)) = (self.all_cars_unlocked(), self.next_car()) {
                out.push(Teaser::CarCredits { credits: next.credits - self.total_credits(), car: next.car });
            }
        }
        if !flags.bonus_unlocked
            && let Some(r) = self.bonus_requirement(ep)
        {
            out.push(Teaser::BonusEvent(r));
        }
        out
    }

    /// `0x807a50`.
    fn championship_teaser(&self, ep: usize, next_episode: bool) -> Option<Teaser> {
        if self.finished_episodes() == self.season.episodes.len() {
            return None;
        }
        let started = (0..self.profile.episodes.len()).filter(|&e| self.episode_open(e)).count();
        let last = started.checked_sub(1)?;
        let remaining = self.season.thresholds.get(last)? - self.total_credits();
        let prefix = (ep != last).then_some(ep);
        if remaining > 0 {
            Some(Teaser::ChampionshipIn { episode: prefix, credits: remaining })
        } else if prefix.is_none() && next_episode {
            None
        } else {
            Some(Teaser::ChampionshipAvailable { episode: prefix })
        }
    }

    /// `0x7794b0` and `0x779780` for the fifth event (the bonus event) of the episode: why it is still locked.
    fn bonus_requirement(&self, ep: usize) -> Option<Requirement> {
        let event = self.event(ep, 4)?;
        if self.event_state(ep, 4) != crate::EventState::Locked {
            return None;
        }
        let progress = &self.profile.episodes.get(ep)?.stats;
        event.criteria.iter().find_map(|c| match c {
            Criterion::Stat { stat, needed } => Some(Requirement::Stat { stat: STAT_KEYS[*stat], remaining: (needed - progress[*stat]).max(0), needed: *needed }),
            _ => None,
        })
    }

    pub fn snapshot(&self, ep: usize, ev: usize) -> Snapshot {
        let locked = |v: usize| self.event_state(ep, v) == crate::EventState::Locked;
        Snapshot { position: self.profile.episodes.get(ep).and_then(|e| e.events.get(ev)).map_or(-1, |r| r.position), bonus_locked: locked(4), champ_locked: locked(5) }
    }

    /// The flags of `0x773f50` for a result recorded after `before` was sampled. **[inf]** The exe samples the two locks before the position is stored; the
    /// port compares them across the whole result.
    pub fn flags(&self, ep: usize, ev: usize, before: Snapshot, new_cars: &[String]) -> Flags {
        let locked = |v: usize| self.event_state(ep, v) == crate::EventState::Locked;
        let before_pos = before.position;
        let after = self.profile.episodes[ep].events[ev].position;
        let improved = after >= 0 && (before_pos < 0 || after < before_pos);
        let championship = self.event(ep, ev).is_some_and(|e| e.kind == EventKind::Championship);
        let podium = improved && championship && after < 3 && (before_pos < 0 || before_pos > 2);
        let is_basic = |c: &String| self.season.basic_cars.iter().any(|b| &b.car == c);
        let is_elite = |c: &String| self.season.elite_cars.iter().any(|b| &b.car == c);
        Flags {
            improved,
            next_episode: podium && !self.finale_done(ep) && ep + 1 < self.season.episodes.len(),
            finale: podium && ep + 1 == self.season.episodes.len(),
            basic_car: improved && new_cars.iter().any(is_basic),
            elite_car: improved && new_cars.iter().any(is_elite),
            bonus_unlocked: before.bonus_locked && !locked(4),
            champ_unlocked: before.champ_locked && !locked(5),
        }
    }
}

/// `UnlockCriteria` stat names of the template keys (`TEXT_HOW_TO_UNLOCK_EVENT_..._<NAME>`), by index in [`crate::leaf::STATS`].
const STAT_KEYS: [&str; 7] = ["POWERPLAYS_TRIGGERED", "CRASHES", "ROUTE_CHANGERS", "DISTANCE_DRIVEN", "NEAR_MISSES", "AIR_TIME", "RIVALS_WRECKED"];

/// Where Continue leads from the standings page (`0x801ec0` at `0x8020a2`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum After {
    /// Layer `0x62`: the event list of the episode.
    EventSelect,
    /// Layer `0x63`: the episode list (the next episode opened and some episodes are not started).
    EpisodeSelect,
    /// `[0xd66ad0] + 0x14 = 1`: the season ends (the finale, or the last episode opened with none left to start).
    Leave,
}

impl Career {
    /// `0x801ec0`: Continue on the standings page. `flags` are those of the result that opened the screen.
    pub fn after_continue(&self, flags: Flags) -> After {
        let unstarted = (0..self.profile.episodes.len()).filter(|&e| !self.episode_open(e)).count();
        match (flags.next_episode, flags.finale) {
            (true, _) if unstarted > 0 => After::EpisodeSelect,
            (true, _) | (_, true) => After::Leave,
            _ => After::EventSelect,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::Season;
    use crate::profile::Profile;

    fn row(n: &str, p: bool, k: Kind, v: u64) -> PreRow {
        PreRow::new(n, p, k, v)
    }

    #[test]
    fn the_mode_words_follow_the_string_compares_of_0x7d5290() {
        let w = |s: &str| ModeWord::from_game_mode(s) as u32;
        assert_eq!([w("QuickRace"), w("ChampRace"), w("FinalChampRace"), w("TimeTrial"), w("Elimination")], [0, 0, 0, 1, 2]);
        assert_eq!([w("HelicopterSurvival"), w("HelicopterRevenge"), w("Nemesis"), w("NemesisSplitScreen"), w("NemesisMulti")], [3, 4, 5, 6, 6]);
        assert_eq!([w("WeeklyChallenge"), w("anything")], [7, 8]);
        assert_eq!(ModeWord::TimeTrial.target_title(), Some("TEXT_TARGET_TIMES_TITLE"));
        assert_eq!(ModeWord::AirRevenge.target_title(), Some("TEXT_TARGET_TIMES_TITLE"));
        assert_eq!(ModeWord::Survival.target_title(), Some("TEXT_TARGET_SCORES_TITLE"));
        assert_eq!(ModeWord::AirStrike.target_title(), Some("TEXT_TARGET_SCORES_TITLE"));
        assert_eq!((ModeWord::Race.target_title(), ModeWord::SurvivalSplit.target_title()), (None, None));
    }

    #[test]
    fn rows_sort_by_value_and_the_rows_without_one_go_last() {
        let mut t = vec![row("me", true, Kind::None, 0), row("b", false, Kind::Time, 9000), row("a", false, Kind::Time, 8000)];
        sort_rows(&mut t);
        assert_eq!(t.iter().map(|r| r.name.as_str()).collect::<Vec<_>>(), ["a", "b", "me"]);
        let mut s = vec![row("a", false, Kind::Score, 10), row("me", true, Kind::Score, 10), row("c", false, Kind::Score, 99)];
        sort_rows(&mut s);
        assert_eq!(s.iter().map(|r| r.name.as_str()).collect::<Vec<_>>(), ["c", "me", "a"], "an equal non-zero score puts the player first");
        let mut z = vec![row("me", true, Kind::Score, 0), row("a", false, Kind::Score, 0)];
        sort_rows(&mut z);
        assert_eq!(z[0].name, "a", "an equal zero score puts the player last");
    }

    #[test]
    fn the_window_is_eight_rows_around_the_player() {
        assert_eq!(window(5, Some(4)), 0..5);
        assert_eq!(window(20, None), 0..8);
        assert_eq!(window(20, Some(1)), 0..8);
        assert_eq!(window(20, Some(10)), 6..14);
        assert_eq!(window(20, Some(19)), 12..20);
    }

    #[test]
    fn the_player_row_keeps_the_better_result() {
        let mut t = vec![row("me", true, Kind::None, 0), row("a", false, Kind::Time, 8000)];
        update_player_row(&mut t, ModeWord::TimeTrial, 9000);
        assert_eq!((t[1].kind, t[1].value), (Kind::Time, 9000));
        update_player_row(&mut t, ModeWord::TimeTrial, 9500);
        assert_eq!(t[1].value, 9000);
        update_player_row(&mut t, ModeWord::TimeTrial, 7000);
        assert_eq!((t[0].name.as_str(), t[0].value), ("me", 7000));
        let mut s = vec![row("me", true, Kind::Score, 500)];
        update_player_row(&mut s, ModeWord::Survival, 400);
        update_player_row(&mut s, ModeWord::Survival, 600);
        assert_eq!(s[0].value, 600);
    }

    #[test]
    fn a_new_best_needs_a_stored_record_and_a_strictly_better_result() {
        let stored = crate::records::time_score(9000);
        assert!(new_best(ModeWord::Race, Some(stored), 8999, false));
        assert!(!new_best(ModeWord::Race, Some(stored), 9000, false));
        assert!(!new_best(ModeWord::Race, None, 100, false), "the first result is no personal best");
        assert!(!new_best(ModeWord::Race, Some(stored), 100, true));
        assert!(new_best(ModeWord::Survival, Some(5000), 5001, false) && !new_best(ModeWord::Survival, Some(5000), 5000, false));
    }

    #[test]
    fn values_print_as_the_exe_does() {
        assert_eq!(format_value(Kind::Time, 8347), "01:23:47");
        assert_eq!(format_value(Kind::Score, 999), "999");
        assert_eq!(format_value(Kind::Score, 12_345), "12,345");
        assert_eq!(format_value(Kind::Score, 1_002_003), "1,002,003");
        assert_eq!(format_value(Kind::None, 0), "--");
    }

    fn career() -> Career {
        let mut xml = String::from(
            r#"<InitialCars><Car Name="a"/></InitialCars><UnlockableBasicCars><Car Name="b" Credits ="40"/><Car Name="c" Credits ="120"/></UnlockableBasicCars>
<UnlockableEliteCars><Car Name="e" Credits ="0" ChampionshipPoints="8" NumEpisodesThatMustBeFinished="1"/></UnlockableEliteCars>
<ChampionshipUnlockThresholds><Threshold Credits="100"/><Threshold Credits="200"/></ChampionshipUnlockThresholds>
<EventCreditRewards><Reward Position="1" Points="50"/><Reward Position="2" Points="40"/><Reward Position="3" Points="30"/><Reward Position="4" Points="25"/></EventCreditRewards>
<ChampionshipPointRewards><Reward Position="1" Points="8"/><Reward Position="2" Points="7"/></ChampionshipPointRewards>"#,
        );
        for n in 1..=2 {
            xml += &format!(r#"<Episode Number="{n}">"#);
            for _ in 0..4 {
                xml += r#"<Event Type="Qualifier" GameMode="QuickRace" Track="t" SubTrack="A"/>"#;
            }
            xml += r#"<Event Type="Extra" GameMode="TimeTrial" Track="t" SubTrack="B"><UnlockCriteria Type="RivalsWrecked" Data="20"/></Event>"#;
            xml += r#"<Event Type="Championship" GameMode="ChampRace" Track="t" SubTrack="C"><UnlockCriteria Type="Credits"/></Event></Episode>"#;
        }
        Career::new(Season::parse(&xml), Profile::named("x"))
    }

    #[test]
    fn the_objective_walks_the_chain_of_the_exe() {
        let mut c = career();
        assert_eq!(c.credits_to_next_threshold(), 100);
        assert_eq!(c.objective(0, 0), Objective::Car { place: Some(1), car: "b".into() }, "2nd (40 credits) opens the 40-credit car");
        c.record_result(0, 0, 1, -1, 100.0, [0; 7]);
        assert_eq!((c.event_credits(0, 0), c.next_car().map(|n| n.car)), (40, Some("c".into())));
        assert_eq!(c.objective(0, 0), Objective::Credits { place: None }, "40 credits earned: only 1st pays more");
        c.record_result(0, 0, 0, -1, 100.0, [0; 7]);
        assert_eq!(c.objective(0, 0), Objective::MaxCredits);
        assert_eq!(c.objective(0, 5), Objective::Championship, "the championship event states its own goal until the podium");
        assert_eq!(c.objective(1, 5), Objective::SeasonFinal);
    }

    #[test]
    fn the_verdict_and_the_flags_of_a_championship_podium() {
        let mut c = career();
        for v in 0..4 {
            c.record_result(0, v, 0, -1, 100.0, [0; 7]);
        }
        assert_eq!(c.verdict(0, 5), Some(Verdict::UnlockedNextEpisode));
        assert_eq!(c.verdict(0, 0), None);
        let before = c.snapshot(0, 5);
        assert_eq!(before.position, -1);
        c.record_result(0, 5, 2, -1, 100.0, [0; 7]);
        let f = c.flags(0, 5, before, &[]);
        assert!(f.improved && f.next_episode && !f.finale);
        assert_eq!(c.after_continue(f), After::EpisodeSelect);
        c.record_result(0, 5, 5, -1, 100.0, [0; 7]);
        assert_eq!(c.verdict(0, 5), Some(Verdict::UnlockedNextEpisode), "a worse result is not stored");
        assert_eq!(c.after_continue(Flags::default()), After::EventSelect);
        assert_eq!(c.after_continue(Flags { finale: true, ..Flags::default() }), After::Leave);
    }

    #[test]
    fn the_teasers_name_the_next_car_and_the_bonus_event() {
        let c = career();
        let t = c.teasers(0, Flags::default());
        assert_eq!(t[0], Teaser::ChampionshipIn { episode: None, credits: 100 });
        assert_eq!(t[1], Teaser::CarCredits { credits: 40, car: "b".into() });
        assert_eq!(t[2], Teaser::BonusEvent(Requirement::Stat { stat: "RIVALS_WRECKED", remaining: 20, needed: 20 }));
        assert_eq!(Requirement::Stat { stat: "RIVALS_WRECKED", remaining: 20, needed: 20 }.key(), ("TEXT_HOW_TO_UNLOCK_EVENT_RIVALS_WRECKED".into(), Some(20)));
        assert_eq!(Requirement::Stat { stat: "RIVALS_WRECKED", remaining: 7, needed: 20 }.key(), ("TEXT_HOW_TO_UNLOCK_EVENT_MORE_RIVALS_WRECKED".into(), Some(7)));
        assert_eq!(Requirement::Stat { stat: "RIVALS_WRECKED", remaining: 1, needed: 20 }.key().0, "TEXT_HOW_TO_UNLOCK_EVENT_SINGULAR_RIVALS_WRECKED");
        let f = Flags { basic_car: true, ..Flags::default() };
        assert!(c.teasers(0, f).iter().all(|t| !matches!(t, Teaser::CarCredits { .. })), "a car just opened: no credits-to-car line");
    }
}
