//! The pre-race screen (docs/49 section 5e): the in-game `EventObjectives.gfx` movie filled the way `0x805920` fills it from the block that `0x7d5d70` (season)
//! or `0x7d6770` (quick play) builds. The functions of the movie and their parameter names are read from its bytecode; the order of the calls is the exe's.
use ss_career::screens::{format_value, window, Kind, ModeWord, Objective, PreRow};
use ss_gfx_vm::Arg;
use ss_hud::messages::{printf, Fmt};
use ss_hud::{Canvas, Movie, Options};

use crate::results::Call;
use crate::screens::{Assets, Source};
use crate::Dict;

pub const MOVIE: &str = "ui/ingame/eventobjectives.gfx";

/// What the season screen shows beyond the table: `0x7d5d70`.
pub struct SeasonInput {
    /// 0-based episode, and `TEXT_WEEK` number (`0x772b40`: the episode's play order plus one).
    pub episode: usize,
    pub week: usize,
    /// `0x774ab0 <= 0`: no credit earned in the episode yet.
    pub fresh: bool,
    pub game_mode: String,
    pub championship: bool,
    /// Lines 1 to 3 of the episode name, empty when the string table says `BLANK`.
    pub episode_lines: [String; 3],
    pub objective: Objective,
    /// Fixed car of the event (Time Trial helper line), and the laps of a race.
    pub fixed_car: Option<String>,
    pub laps: u32,
}

/// What the quick-play screen shows: `0x7d6770`.
pub struct QuickInput {
    pub players: u32,
    pub online: bool,
    pub tutorial: bool,
    pub laps: u32,
    /// The player's row of `0x7d6770`: the stored best of the board (`Kind::None` when there is none), shown as the objective line.
    pub personal_best: Option<(Kind, u64)>,
}

pub struct Screen<'a> {
    pub dict: &'a Dict,
    pub mode: ModeWord,
    /// `TEXT_<TRACK>_<SUBTRACK>` (`0xbbb50c`).
    pub track_key: String,
    /// The table, sorted (`ss_career::screens::sort_rows`).
    pub rows: Vec<PreRow>,
    pub season: Option<SeasonInput>,
    pub quick: Option<QuickInput>,
}

fn s(x: impl Into<String>) -> Arg {
    Arg::Str(x.into())
}

fn num(x: usize) -> Arg {
    Arg::Num(x as f64)
}

fn call(name: &'static str, args: Vec<Arg>) -> Call {
    Call { name, args }
}

/// `"%i%s"` of an ordinal and its `TEXT_POSITION_<n>_SUFFIX`.
fn ordinal(d: &Dict, n: usize) -> String {
    format!("{n}{}", d.text(&format!("TEXT_POSITION_{n}_SUFFIX")))
}

fn car_name(d: &Dict, id: &str) -> String {
    d.text(&format!("TEXT_{id}")).to_string()
}

/// The objective line of the season screen (`+0x1ae8`).
pub fn objective_text(d: &Dict, o: &Objective) -> String {
    let Some(key) = o.key() else { return String::new() };
    let t = d.text(key);
    match o {
        Objective::Qualify { place: Some(p) } | Objective::Credits { place: Some(p) } => printf(t, &[Fmt::S(&ordinal(d, p + 1))]),
        Objective::Car { place: Some(p), car } => printf(t, &[Fmt::S(&ordinal(d, p + 1)), Fmt::S(&car_name(d, car))]),
        Objective::Car { place: None, car } => printf(t, &[Fmt::S(&car_name(d, car))]),
        _ => t.to_string(),
    }
}

/// The command list of `0x805920`.
pub fn calls(sc: &Screen) -> Vec<Call> {
    let d = sc.dict;
    let mode = sc.mode;
    let label = mode.icon();
    let championship = sc.season.as_ref().is_some_and(|x| x.championship);
    let n = sc.rows.len();
    let mut v = vec![call("SetTrack", vec![s(d.text(&sc.track_key))])];

    let (lap_text, objective, left) = match (&sc.season, &sc.quick) {
        (Some(x), _) => {
            let desc = match mode {
                ModeWord::Race => printf(d.text("TEXT_LAP_DESCRIPTION"), &[Fmt::I(x.laps.into())]),
                ModeWord::TimeTrial => printf(d.text("TEXT_PRE_RACE_TIME_TRIAL_CAR_HELPER"), &[Fmt::S(&x.fixed_car.as_deref().map_or(String::new(), |c| car_name(d, c)))]),
                _ => String::new(),
            };
            (desc, objective_text(d, &x.objective), None)
        }
        (None, Some(q)) => {
            let desc = if mode == ModeWord::Race { printf(d.text("TEXT_LAP_DESCRIPTION"), &[Fmt::I(q.laps.into())]) } else { String::new() };
            let left = if q.tutorial {
                ""
            } else if q.online {
                "TEXT_FE_online_play_NAME"
            } else if q.players > 1 {
                "TEXT_SPLIT_SCREEN"
            } else {
                "TEXT_QUICKPLAY"
            };
            let objective = match q.personal_best {
                Some((k, v)) if mode != ModeWord::Elimination && q.players == 1 => printf(d.text("TEXT_PRE_RACE_OBJECTIVE_PERSONAL_BEST"), &[Fmt::S(&format_value_quick(k, v))]),
                _ => String::new(),
            };
            (desc, objective, Some(if left.is_empty() { String::new() } else { d.text(left).to_string() }))
        }
        (None, None) => (String::new(), String::new(), None),
    };
    v.push(call("SetNumberOfLaps", vec![s(lap_text.clone()), Arg::Num(f64::from(u8::from(!lap_text.is_empty())))]));

    match &sc.season {
        Some(x) => {
            v.push(call("ShowEpisodeName", std::iter::once(num(x.episode + 1)).chain(x.episode_lines.iter().map(|l| s(l.as_str()))).collect()));
            let key = format!("TEXT_GAMEMODE_NAME_{}", x.game_mode.to_uppercase());
            let key = if key.eq_ignore_ascii_case("TEXT_GAMEMODE_NAME_FINALCHAMPRACE") { "TEXT_GAMEMODE_NAME_CHAMPRACE".to_string() } else { key };
            v.push(call("ShowSeasonTickerThing", vec![s(format!("{} {}", d.text("TEXT_WEEK"), x.week)), s(d.text(&key)), Arg::Num(f64::from(u8::from(x.fresh)))]));
        }
        None => {
            v.push(call("SetLeftText", vec![s(left.unwrap_or_default()), s(label)]));
            v.push(call("HideEpisodeName", vec![]));
            v.push(call("HideSeasonTickerThing", vec![]));
        }
    }
    v.push(call("SetObjective", vec![s(objective.clone()), s(label), Arg::Num(f64::from(u8::from(!objective.is_empty())))]));
    let title = if championship { Some("TEXT_CHAMPIONSHIP_STANDINGS_TITLE") } else if sc.season.is_some() { mode.target_title() } else { mode.best_title() };
    v.push(call("SetLeaderboardTitle", vec![s(title.map_or(String::new(), |t| d.text(t).to_string()))]));
    v.push(call("SetGameModeIcon", vec![s(if championship { "championship" } else { label })]));
    v.push(call("HideAllPlayerRows", vec![]));

    let shown = n > 1 && !(mode == ModeWord::Race && !championship) && mode != ModeWord::Elimination;
    v.push(call("SetLeaderboardVisible", vec![Arg::Bool(shown)]));
    if shown {
        let plain = sc.quick.is_some();
        let range = window(n, sc.rows.iter().position(|r| r.player));
        for (slot, i) in range.clone().enumerate() {
            let r = &sc.rows[i];
            let (pos, result) = if r.kind == Kind::None {
                ("--".to_string(), "--".to_string())
            } else {
                (if plain { format!("{}", i + 1) } else { ordinal(d, i + 1) }, format_value(r.kind, r.value))
            };
            v.push(call("SetPlayerRowDetails", vec![num(slot), s(pos), s(r.name.as_str()), s(result), s(if r.player { "player" } else { "AI" })]));
        }
    }
    v.push(call("TransitionIn", vec![]));
    v
}

/// `0x7d6770` prints a plain `%d` for a score here, not the grouped form of the table rows.
fn format_value_quick(k: Kind, v: u64) -> String {
    if k == Kind::Score { format!("{}", v as u32 as i32) } else { format_value(k, v) }
}

pub struct PreRace {
    movie: Movie,
    pub calls: Vec<Call>,
    pub failed: Vec<String>,
}

impl PreRace {
    pub fn new(a: &Assets, src: &dyn Source, screen: &Screen) -> Option<PreRace> {
        let mut movie = a.movie(src, MOVIE)?;
        let calls = calls(screen);
        let mut failed = Vec::new();
        for c in &calls {
            if let Err(e) = movie.vm.invoke(c.name, &c.args) {
                failed.push(format!("{}: {}", c.name, e.0));
            }
        }
        Some(PreRace { movie, calls, failed })
    }

    pub fn advance(&mut self, dt: f64) {
        self.movie.advance(dt);
    }

    /// Host calls the movie made (`FSCommand`s, sounds), with the movie frame.
    pub fn events(&self) -> &[(u32, ss_gfx_vm::Event)] {
        &self.movie.vm.host.events
    }

    pub fn draw(&self, c: &mut Canvas) {
        let k = c.w as f32 / self.movie.stage.0;
        self.movie.render(c, &[k, 0.0, 0.0, k, 0.0, (c.h as f32 - self.movie.stage.1 * k) / 2.0], &Options::default());
    }
}
