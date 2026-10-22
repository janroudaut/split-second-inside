//! End-of-race screen (docs/49 section 5d): the in-game `RaceResults.gfx` movie filled the way the exe's `cRaceResults` does.
//! Commands and their argument types are the ActionScript functions of the movie; the values and their order come from the row builders
//! `0x801500` (`SetResultsRow`) and `0x8018a0` (`SetChampionshipData`).
use ss_career::Summary;
use ss_gfx_vm::Arg;
use ss_hud::{Canvas, Movie, Options};

use crate::screens::{Assets, Source};
use crate::Dict;

pub const MOVIE: &str = "ui/ingame/raceresults.gfx";

/// What a results item does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Item {
    Continue,
    /// `TEXT_RESTART`, or `TEXT_REPLAY_EVENT` in the season.
    Replay,
    Stats,
}

/// The captions of `0x801be0`: `TEXT_CONTINUE;TEXT_RESTART;TEXT_GO_TO_STATS` out of the season, `TEXT_REPLAY_EVENT` for the second in it. In the season the second is hidden
/// once the result opens the next episode (`+0x16`) or ends the season (`+0x20`) **[inf: the mask bit 2 of `0x801c88`, tested on `bl` set by those flags]**.
pub fn items(season: bool, f: ss_career::screens::Flags) -> Vec<(Item, &'static str)> {
    let replay = if season { "TEXT_REPLAY_EVENT" } else { "TEXT_RESTART" };
    let hidden = season && (f.next_episode || f.finale);
    let mut v = vec![(Item::Continue, "TEXT_CONTINUE")];
    if !hidden {
        v.push((Item::Replay, replay));
    }
    v.push((Item::Stats, "TEXT_GO_TO_STATS"));
    v
}

/// What the screen needs besides the summary.
pub struct Context<'a> {
    pub dict: &'a Dict,
    pub player: &'a str,
    /// Episode of a season event (0-based), `None` for a quick race.
    pub episode_index: Option<usize>,
    /// Line 1..3 of the episode name (`TEXT_EPISODEn_NAME_LINEm`), empty outside the season.
    pub episode: [String; 3],
    /// Name of the track as the menu shows it.
    pub track: &'a str,
    /// Title of the race for a quick race (the mode name).
    pub mode: &'a str,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Call {
    pub name: &'static str,
    pub args: Vec<Arg>,
}

fn call(name: &'static str, args: Vec<Arg>) -> Call {
    Call { name, args }
}

fn text(s: impl Into<String>) -> Arg {
    Arg::Str(s.into())
}

/// `TEXT_POSITION_%d_SUFFIX` through `"%i%s"` (`0x801500`).
pub fn position_string(dict: &Dict, place: usize) -> String {
    format!("{}{}", place + 1, dict.text(&format!("TEXT_POSITION_{}_SUFFIX", place + 1)))
}

/// `"%.2d:%.2d:%.2d"` of `0x7fffe0` over the timer in hundredths: minutes, seconds, hundredths **[inf: the field order]**.
pub fn race_time(hundredths: u64) -> String {
    format!("{:02}:{:02}:{:02}", hundredths / 6000, hundredths / 100 % 60, hundredths % 100)
}

fn racer_name(ctx: &Context, racer: usize) -> String {
    if racer == 0 { ctx.player.to_uppercase() } else { format!("RACER {}", racer + 1) }
}

/// Page 0: the classification of the race (`0x801500`); page 1: the championship standings (`0x8018a0`), present after a championship event. The
/// order of the calls is the port's **[inf]**: only the two row builders and the two heading helpers (`0x800450`: data column `TEXT_TIME`,
/// `0x8004f0`: title `TEXT_EVENT_RESULTS`) were read in the exe. Texts that are keys go through as keys: the movie's localizer resolves them.
pub fn calls(s: &Summary, ctx: &Context, page: usize) -> Vec<Call> {
    let hundredths = ss_career::Career::centiseconds(s.time);
    let episode = ctx.episode.iter().filter(|l| !l.is_empty()).cloned().collect::<Vec<_>>().join(" ");
    let statics = call("SetStaticData", vec![text(if episode.is_empty() { ctx.mode.to_string() } else { episode }), text(ctx.track), Arg::Num(1.0)]);
    let show = |n: usize| call("SetRowVisibilty", vec![Arg::Num(n as f64), Arg::Bool(true)]);
    let name = match ctx.episode_index {
        Some(e) => call("ShowEpisodeName", std::iter::once(Arg::Num((e + 1) as f64)).chain(ctx.episode.iter().map(|l| text(l.as_str()))).collect()),
        None => call("HideEpisodeName", vec![]),
    };
    let mut v = vec![call("HideAll", vec![]), name];
    if page == 0 {
        v.extend([call("HideChampionshipData", vec![]), call("HideChampionshipDeltaData", vec![]), statics, call("SetResultsData", vec![text("TEXT_EVENT_RESULTS"), text(if s.points_mode { "TEXT_LOBBY_POINTS" } else { "TEXT_TIME" }), Arg::Bool(false)])]);
        for (n, r) in s.rows.iter().enumerate() {
            let data = match (s.points_mode, r.score) {
                (true, Some(n)) => ss_modes::results::points_text(n),
                (true, None) => String::new(),
                _ if r.racer == 0 => race_time(hundredths),
                _ => String::new(),
            };
            let active = if r.racer == 0 { 1.0 } else { 0.0 };
            v.push(call("SetResultsRow", vec![Arg::Num((n + 1) as f64), text(position_string(ctx.dict, r.place)), text(racer_name(ctx, r.racer)), text(data), Arg::Num(active), Arg::Num(-1.0), Arg::Num(-1.0)]));
            v.push(show(n + 1));
        }
        v.extend([call("ShowResultsData", vec![]), call("TransitionIn", vec![])]);
    } else {
        v.extend([call("HideResultsData", vec![]), statics]);
        for x in &s.standings {
            v.push(call(
                "SetChampionshipData",
                vec![Arg::Num((x.rank + 1) as f64), text(position_string(ctx.dict, x.rank)), text(racer_name(ctx, x.driver)), Arg::Num(f64::from(x.points)), Arg::Num(if x.driver == 0 { 1.0 } else { 0.0 }), Arg::Num(f64::from(x.rank_delta)), Arg::Num(f64::from(x.earned))],
            ));
            v.push(show(x.rank + 1));
        }
        v.extend([call("ShowChampionshipData", vec![]), call("ShowChampionshipDeltaData", vec![])]);
    }
    v
}

pub struct Results {
    movie: Movie,
    pub summary: Summary,
    /// Command lists of the pages, in order.
    pub pages: Vec<Vec<Call>>,
    pub page: usize,
    /// Commands the movie refused, with its message.
    pub failed: Vec<String>,
    pub items: Vec<String>,
    pub actions: Vec<Item>,
    pub selected: usize,
}

impl Results {
    pub fn new(a: &Assets, src: &dyn Source, summary: Summary, ctx: &Context) -> Option<Results> {
        let movie = a.movie(src, MOVIE)?;
        let pages = (0..1 + usize::from(!summary.standings.is_empty())).map(|p| calls(&summary, ctx, p)).collect();
        let list = items(ctx.episode_index.is_some(), summary.flags);
        let (actions, items) = (list.iter().map(|x| x.0).collect(), list.iter().map(|x| ctx.dict.text(x.1).to_string()).collect());
        let mut r = Results { movie, summary, pages, page: 0, failed: Vec::new(), items, actions, selected: 0 };
        r.issue();
        Some(r)
    }

    fn issue(&mut self) {
        for c in &self.pages[self.page] {
            if let Err(e) = self.movie.vm.invoke(c.name, &c.args) {
                self.failed.push(format!("{}: {}", c.name, e.0));
            }
        }
    }

    /// Continue: the standings page follows the classification of a championship event; false when there is no page left.
    pub fn next_page(&mut self) -> bool {
        if self.page + 1 >= self.pages.len() {
            return false;
        }
        self.page += 1;
        self.issue();
        true
    }

    pub fn advance(&mut self, dt: f64) {
        self.movie.advance(dt);
    }

    pub fn draw(&self, c: &mut Canvas) {
        let k = c.w as f32 / self.movie.stage.0;
        self.movie.render(c, &[k, 0.0, 0.0, k, 0.0, (c.h as f32 - self.movie.stage.1 * k) / 2.0], &Options::default());
    }
}
