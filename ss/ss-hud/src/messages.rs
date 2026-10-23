//! The 2D message path of the race HUD (docs/43 section 10): the message queue that drives `hud.gfx` (`ShowNewMessage`, `OverrideMessage`, `Message2DAnimOut`), the gap-to-the-next-place rule of `0x4c7dd0` and the lap and position triggers.

/// `zPositivity` of `ShowNewMessage`: the third argument of the exe's `0x5619e0` / `0x561db0` / `0x561e10`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Positive = 0,
    Neutral = 1,
    Negative = 2,
}

/// `UI/HUD/Time For Message to remain onscreen` (`0xd1cc34`, registered by `0xb72fe0` with the range 0..2): the life of a message posted with no duration.
pub const MESSAGE_S: f32 = 1.0;

/// HUD message ids the port posts (the numbering of `0x55a890`, docs/43 section 10).
pub mod id {
    pub const LAP_X: u32 = 0xa;
    pub const FINAL_LAP: u32 = 0xc;
    pub const WRECKED: u32 = 0x21;
    pub const TOOK_PLACE: u32 = 0x3e;
    pub const HAS_BEEN_ELIMINATED: u32 = 0x55;
    pub const ELIMINATED: u32 = 0x56;
    pub const DANGER: u32 = 0x57;
    pub const ELIM_SECONDS_TO_PLACE: u32 = 0x5a;
    pub const SECONDS_TO_PLACE: u32 = 0x5b;
    pub const SECONDS_TO_LAST: u32 = 0x5c;
    pub const SECONDS_AHEAD: u32 = 0x88;
    pub const NEW_PERSONAL_BEST: u32 = 0x89;
}

/// An argument of [`printf`].
#[derive(Clone, Copy, Debug)]
pub enum Fmt<'a> {
    I(i64),
    F(f64),
    S(&'a str),
}

/// The `%d`, `%s` and `%.1f` (and `%%`) of the string table's templates.
pub fn printf(template: &str, args: &[Fmt]) -> String {
    let mut out = String::new();
    let mut args = args.iter();
    let mut it = template.chars().peekable();
    while let Some(c) = it.next() {
        if c != '%' {
            out.push(c);
            continue;
        }
        let mut spec = String::new();
        while let Some(&n) = it.peek() {
            it.next();
            spec.push(n);
            if n.is_ascii_alphabetic() || n == '%' {
                break;
            }
        }
        match (spec.as_str(), args.next()) {
            ("%", _) => out.push('%'),
            ("d", Some(Fmt::I(v))) => out.push_str(&v.to_string()),
            ("s", Some(Fmt::S(v))) => out.push_str(v),
            (".1f", Some(Fmt::F(v))) => out.push_str(&format!("{v:.1}")),
            _ => {}
        }
    }
    out
}

/// What the movie has to be told; [`Queue`] produces these and `HudMovies` calls the functions.
#[derive(Clone, Debug, PartialEq)]
pub enum Cmd {
    /// `Show2DMessage` once, then `ShowNewMessage(text, tone)`.
    Show(String, Tone),
    /// `OverrideMessage(text)`: the element was already showing.
    Override(String),
    /// `Message2DAnimOut` (`0x570a3e`; `Message2DClear` belongs to hiding the element, `0x570870`).
    End,
}

#[derive(Clone, Debug, PartialEq)]
struct Current {
    id: u32,
    text: String,
    left: f32,
}

/// One message on screen at a time (`0x570900`, state 1 new, 2 text change, 3 end). A message with the id on screen only changes the text (`0x5619e0` finds the slot
/// by id); another id replaces it. **[inf]** The exe keeps a list of slots and shows the head; the order in which it serves several is not read.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Queue {
    cur: Option<Current>,
}

impl Queue {
    pub fn post(&mut self, id: u32, text: &str, tone: Tone, seconds: f32) -> Cmd {
        let was = self.cur.replace(Current { id, text: text.into(), left: seconds });
        match was {
            Some(_) => Cmd::Override(text.into()),
            None => Cmd::Show(text.into(), tone),
        }
    }

    pub fn tick(&mut self, dt: f32) -> Option<Cmd> {
        let c = self.cur.as_mut()?;
        c.left -= dt;
        (c.left <= 0.0).then(|| {
            self.cur = None;
            Cmd::End
        })
    }

    pub fn showing(&self) -> bool {
        self.cur.is_some()
    }

    /// `0x561960`: a message of this id is queued.
    pub fn has(&self, id: u32) -> bool {
        self.cur.as_ref().is_some_and(|c| c.id == id)
    }
}

/// `Hud Controller` parameters of the proximity messages (`0x4c8e60` reads them, `0x4c9af0` holds the defaults; no shipped params file sets them **[inf]**).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ProximityCfg {
    /// `Distance Ahead before showing proximity message` (`+0x2cc`, 50): the leader's gap to the car behind.
    pub lead_m: f32,
    /// `Distance Behind before showing proximity message` (`+0x2d0`, 100): the gap to the car in front.
    pub behind_m: f32,
    /// `Time before intiial proximity message` (`+0x2d4`, 5).
    pub initial_s: f32,
    /// `Time before repeat proximity message` (`+0x2d8`, 30).
    pub repeat_s: f32,
}

impl Default for ProximityCfg {
    fn default() -> ProximityCfg {
        ProximityCfg { lead_m: 50.0, behind_m: 100.0, initial_s: 5.0, repeat_s: 30.0 }
    }
}

/// `0xba0d54`: the gap the sort leaves when there is no car on that side.
pub const NO_CAR: f32 = -1.0;

/// `0x4c76a0`: the distances to the car in front and to the car behind, from the race distances of all racers (sorted ascending, the player found in the sorted
/// list). `(NO_CAR, NO_CAR)` for a single racer.
pub fn gaps(distances: &[f32], me: usize) -> (f32, f32) {
    let mut v: Vec<(f32, usize)> = distances.iter().copied().take(8).zip(0..).collect();
    v.sort_by(|a, b| a.0.total_cmp(&b.0));
    let Some(r) = v.iter().position(|&(_, i)| i == me) else { return (NO_CAR, NO_CAR) };
    let ahead = v.get(r + 1).map_or(NO_CAR, |n| n.0 - v[r].0);
    let behind = r.checked_sub(1).map_or(NO_CAR, |p| v[r].0 - v[p].0);
    (ahead, behind)
}

/// The proximity message to post.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Gap {
    /// `0x88` `TEXT_YOU_ARE_X_SECONDS_AHEAD`.
    Ahead { seconds: f32 },
    /// `0x5b` `TEXT_X_SECONDS_TO_POSITION_Y`; `place` is the 1-based place of the car in front (the player's 0-based position).
    Behind { seconds: f32, place: u32 },
}

/// The state of `0x4c7dd0` for one player: the timer at `+0xac` of the player's stats block.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Proximity {
    pub cfg: ProximityCfg,
    timer: f32,
}

/// Seconds per mile-per-hour-metre: `speed [mph] x 1609 x (1 / 3600)` (`0xbb849c`, `0xbb8498`).
const MPH_TO_MS: f32 = 1609.0 * (1.0 / 3600.0);

impl Proximity {
    pub fn new(cfg: ProximityCfg) -> Proximity {
        Proximity { cfg, timer: cfg.initial_s }
    }

    /// One frame. `position` is the player's 0-based place; `gap_ahead` / `gap_behind` come from [`gaps`]; `active` is the race running (state 6) with the player
    /// driving. The condition false sets the timer back to the initial time; true counts it down and posts when it has run out, then waits the repeat time.
    pub fn update(&mut self, dt: f32, position: u32, gap_ahead: f32, gap_behind: f32, mph: f32, active: bool) -> Option<Gap> {
        if !active {
            return None;
        }
        let leader = position == 0;
        let (gap, far) = if leader { (gap_behind, self.cfg.lead_m) } else { (gap_ahead, self.cfg.behind_m) };
        if gap <= far {
            self.timer = self.cfg.initial_s;
            return None;
        }
        self.timer -= dt;
        if (leader && self.timer > 0.0) || (!leader && self.timer >= 0.0) || mph <= 0.0 {
            return None;
        }
        self.timer = self.cfg.repeat_s;
        let seconds = (gap / (mph * MPH_TO_MS)).max(0.1);
        Some(if leader { Gap::Ahead { seconds } } else { Gap::Behind { seconds, place: position } })
    }
}

/// `0x4c53c0`: the message of a new lap number `lap` (1-based) of `laps`: `LAP n`, or `FINAL LAP` on the last one; none for the first lap.
pub fn lap_message(lap: u32, laps: u32) -> Option<u32> {
    (lap > 1 && lap <= laps).then_some(if lap < laps { id::LAP_X } else { id::FINAL_LAP })
}

/// `0x4c6400`: `TOOK nTH PLACE!` when the player's 1-based place improves into the top three after `MIN_RACE_S` of racing (single-player branch, message `0x3e`).
pub fn took_place(old: u32, new: u32, race_s: f32) -> bool {
    (1..4).contains(&new) && new < old && race_s > MIN_RACE_S
}

/// `[feeder + 0x2c8]` (15, default of `0x4c9af0`): racing time before a position gain is announced.
pub const MIN_RACE_S: f32 = 15.0;

/// The personal-best watcher of the HUD feeder (`0x4c7570`, state at `+0x2e0 .. +0x2f0`): `stored` is the board value read at the start (`0x4c3560`,
/// 0 without a record). A points mode posts `0x89` the first time the score is strictly above a stored value; a time mode posts nothing, it only gives
/// up once the race clock is past the stored time (`(0x5f5e100 - stored) / 100` seconds).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PersonalBest {
    stored: u64,
    armed: bool,
}

impl PersonalBest {
    pub fn new(stored: Option<u64>) -> PersonalBest {
        PersonalBest { stored: stored.unwrap_or(0), armed: true }
    }

    pub fn armed(&self) -> bool {
        self.armed
    }

    /// Points branch: true once, on the frame the score passes the stored one.
    pub fn on_score(&mut self, score: u32) -> bool {
        let beaten = self.armed && self.stored != 0 && self.stored >> 32 == 0 && u64::from(score) > self.stored;
        self.armed &= !beaten;
        beaten
    }

    /// Time branch (no points stat in the ranking): disarms when the clock has gone past the stored time.
    pub fn on_clock(&mut self, race_s: f32) {
        let stored_s = crate::messages::time_of(self.stored);
        if self.stored != 0 && race_s > stored_s {
            self.armed = false;
        }
    }
}

/// `(0x5f5e100 - score) x 0.01`: the stored time in seconds (`0xbc07ac`).
fn time_of(stored: u64) -> f32 {
    (100_000_000u64.wrapping_sub(stored)) as f32 * 0.01
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gaps_find_the_cars_either_side() {
        let d = [100.0, 250.0, 130.0, 0.0];
        assert_eq!(gaps(&d, 0), (30.0, 100.0));
        assert_eq!(gaps(&d, 1), (NO_CAR, 120.0));
        assert_eq!(gaps(&d, 3), (100.0, NO_CAR));
        assert_eq!(gaps(&[5.0], 0), (NO_CAR, NO_CAR));
    }

    #[test]
    fn the_chaser_waits_the_initial_time_then_posts_and_repeats_every_thirty_seconds() {
        let mut p = Proximity::new(ProximityCfg::default());
        let mut out = Vec::new();
        for k in 0..2400 {
            // 120 m behind the car in front at 30 mph (13.4 m/s), 40 s of 60 Hz frames
            if let Some(g) = p.update(1.0 / 60.0, 7, 120.0, NO_CAR, 30.0, true) {
                out.push((k, g));
            }
        }
        assert_eq!(out.len(), 2, "{out:?}");
        assert!((out[0].0 as f32 / 60.0 - 5.0).abs() < 0.1);
        assert!((out[1].0 as f32 / 60.0 - 35.0).abs() < 0.1);
        let Gap::Behind { seconds, place } = out[0].1 else { panic!() };
        assert_eq!(place, 7);
        assert!((seconds - 120.0 / (30.0 * MPH_TO_MS)).abs() < 1e-3);
    }

    #[test]
    fn a_close_car_resets_the_timer_and_the_leader_gets_the_ahead_message() {
        let mut p = Proximity::new(ProximityCfg::default());
        for _ in 0..240 {
            assert_eq!(p.update(1.0 / 60.0, 3, 90.0, 10.0, 50.0, true), None);
        }
        assert_eq!(p.timer, 5.0, "within 100 m the timer stays at the initial time");
        let g = (0..400).find_map(|_| p.update(1.0 / 60.0, 0, NO_CAR, 80.0, 60.0, true));
        assert!(matches!(g, Some(Gap::Ahead { seconds }) if (seconds - 80.0 / (60.0 * MPH_TO_MS)).abs() < 1e-3), "{g:?}");
        assert_eq!(p.update(1.0, 7, 500.0, NO_CAR, 20.0, false), None);
    }

    #[test]
    fn a_message_lasts_one_second_and_the_same_id_only_changes_the_text() {
        let mut q = Queue::default();
        assert_eq!(q.post(id::SECONDS_TO_PLACE, "a", Tone::Negative, MESSAGE_S), Cmd::Show("a".into(), Tone::Negative));
        assert_eq!(q.tick(0.5), None);
        assert_eq!(q.post(id::SECONDS_TO_PLACE, "b", Tone::Negative, MESSAGE_S), Cmd::Override("b".into()));
        assert_eq!(q.tick(0.9), None);
        assert_eq!(q.tick(0.2), Some(Cmd::End));
        assert!(!q.showing());
    }

    #[test]
    fn printf_fills_the_templates_of_the_string_table() {
        assert_eq!(printf("\u{c0} %.1fs DE LA %s PLACE", &[Fmt::F(5.26), Fmt::S("7E")]), "\u{c0} 5.3s DE LA 7E PLACE");
        assert_eq!(printf("LAP %d", &[Fmt::I(2)]), "LAP 2");
        assert_eq!(printf("%d%%", &[Fmt::I(9)]), "9%");
    }

    #[test]
    fn the_personal_best_posts_once_when_a_stored_score_is_passed() {
        let mut p = PersonalBest::new(Some(5000));
        assert!(!p.on_score(5000) && !p.on_score(100));
        assert!(p.on_score(5001) && !p.armed());
        assert!(!p.on_score(9000), "once");
        assert!(!PersonalBest::new(None).on_score(1_000_000), "no record: no message");
        assert!(!PersonalBest::new(Some(1 << 32)).on_score(u32::MAX), "a stored value above 32 bits cannot be passed");
    }

    #[test]
    fn a_time_record_gives_up_when_the_clock_passes_it() {
        let mut p = PersonalBest::new(Some(100_000_000 - 9000));
        p.on_clock(89.0);
        assert!(p.armed());
        p.on_clock(90.5);
        assert!(!p.armed());
        let mut none = PersonalBest::new(None);
        none.on_clock(1e6);
        assert!(none.armed());
    }

    #[test]
    fn lap_and_place_triggers() {
        assert_eq!(lap_message(1, 3), None);
        assert_eq!(lap_message(2, 3), Some(id::LAP_X));
        assert_eq!(lap_message(3, 3), Some(id::FINAL_LAP));
        assert!(took_place(5, 3, 30.0) && !took_place(5, 4, 30.0) && !took_place(5, 3, 10.0) && !took_place(3, 3, 30.0));
    }
}

/// What `0x4c81a0` posts for a player of an Elimination race.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Elim {
    /// `0x5a`: seconds to catch the car ahead and reach `place` (the elimination output `+8`).
    Position { seconds: f32, place: u32 },
    /// `0x57`.
    Danger,
    /// `0x5c`: seconds before the car behind arrives.
    Last { seconds: f32 },
}

/// The per-player toggle of `0x4c81a0` (`+0xcc` of the player block): in the zone the feeder alternates the countdown to the place and `DANGER`, each when the other has left the queue.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ElimPoster {
    flag: bool,
}

impl ElimPoster {
    /// One call. `danger` and `previous` are the elimination output `+0x18` and `+0x1c` (0 safe, 1 next to the zone, 2 in it); `target` is `+8`; `ahead` / `behind` the gaps of
    /// [`gaps`]; `queued(id)` asks the 2D message queue (`0x561960`); a `TEXT_CRASHED` message (`0x16`) holds the countdown back.
    #[allow(clippy::too_many_arguments)]
    pub fn step(&mut self, danger: u8, previous: u8, target: i32, ahead: f32, behind: f32, mph: f32, queued: &dyn Fn(u32) -> bool) -> Option<Elim> {
        let speed = mph * MPH_TO_MS;
        match danger {
            2 if !queued(0x16) => {
                if self.flag {
                    if queued(id::ELIM_SECONDS_TO_PLACE) {
                        return None;
                    }
                    self.flag = false;
                    Some(Elim::Danger)
                } else {
                    if queued(id::DANGER) {
                        return None;
                    }
                    self.flag = true;
                    Some(Elim::Position { seconds: (ahead / speed).max(0.1), place: target.max(0) as u32 })
                }
            }
            1 if previous != 1 && previous != 2 => Some(Elim::Last { seconds: (behind / speed).max(0.1) }),
            _ => None,
        }
    }
}
