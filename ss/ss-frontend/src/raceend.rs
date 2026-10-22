//! The race-end strip (docs/49 section 5e): the in-game `RaceEnd.gfx` movie filled the way `cRaceEnd` does (`0x808600` activation, `0x8082d0` the strip, `0x8080b0` and
//! `0x808a10` the unlock messages, `0x807ea0` the credit count-up).
use ss_career::screens::{ModeWord, Teaser, Verdict};
use ss_gfx_vm::Arg;
use ss_hud::messages::{printf, Fmt};
use ss_hud::{Canvas, Movie, Options};

use crate::results::Call;
use crate::screens::{Assets, Source};
use crate::Dict;

pub const MOVIE: &str = "ui/ingame/raceend.gfx";

pub struct Input<'a> {
    pub dict: &'a Dict,
    pub season: bool,
    pub mode: ModeWord,
    /// 0-based place of the human.
    pub place: Option<usize>,
    pub dnf: bool,
    /// A championship event whose stored position is behind the podium (`0x8082d0`: `ShowDNQ`).
    pub dnq: bool,
    /// Credits this result added, the total before it and after it.
    pub event_credits: i32,
    pub total_before: i32,
    pub total: i32,
    /// `0x8080b0`: the verdict of a championship event.
    pub verdict: Option<Verdict>,
    /// `0x808a10`: the teaser lines (none after the finale: `0x772e20`).
    pub teasers: Vec<Teaser>,
    /// A quick race (`[strip + 0x800]`, the byte `0x808686` stores as "not season"): the result text `0x807730` formats (`[strip + 0x814]`) and whether it is a new
    /// personal best (`[strip + 0x810]`); `SetTimeText` shows them instead of the credits and the unlock messages.
    pub quick_time: Option<(String, bool)>,
}

fn call(name: &'static str, args: Vec<Arg>) -> Call {
    Call { name, args }
}

fn s(x: impl Into<String>) -> Arg {
    Arg::Str(x.into())
}

fn b(x: bool) -> Arg {
    Arg::Num(f64::from(u8::from(x)))
}

fn credits_text(d: &Dict, n: i32) -> String {
    format!("{n} {}", d.text("TEXT_CREDITS"))
}

/// One teaser line as `0x807a50` / `0x807bf0` / `0x807d80` write it.
pub fn teaser_text(d: &Dict, t: &Teaser) -> String {
    let words = d.text("TEXT_POINTS");
    match t {
        Teaser::ChampionshipIn { episode: None, credits } => format!("{} {credits} {words}", d.text("TEXT_CHAMPIONSHIP_IN")),
        Teaser::ChampionshipIn { episode: Some(e), credits } => format!("{} {} - {} {credits} {words}", d.text("TEXT_EPISODE"), e + 1, d.text("TEXT_CHAMPIONSHIP_IN")),
        Teaser::ChampionshipAvailable { episode: None } => d.text("TEXT_CHAMPIONSHIP_RACE_AVAILABLE").to_string(),
        Teaser::ChampionshipAvailable { episode: Some(e) } => format!("{} {} - {}", d.text("TEXT_EPISODE"), e + 1, d.text("TEXT_CHAMPIONSHIP_RACE_AVAILABLE")),
        Teaser::CarCredits { credits, car } => printf(d.text("TEXT_X_MORE_CREDITS_CAR"), &[Fmt::I((*credits).into()), Fmt::S(d.text(&format!("TEXT_{car}")))]),
        Teaser::BonusEvent(r) => {
            let (key, n) = r.key();
            let line = match n {
                Some(n) if key == "%d %s" => credits_text(d, n),
                Some(n) => printf(d.text(&key), &[Fmt::I(n.into())]),
                None => d.text(&key).to_string(),
            };
            format!("{line} {}", d.text("TEXT_TO_UNLOCK_THE_BONUS_EVENT"))
        }
    }
}

/// The pairs `(SetUnlockMessage, SetUnlockMessage2)` the strip alternates between: a championship event repeats its verdict; the other events show the
/// teaser slots two by two (`0x8080b0` reads slots 0 and 1, then 2 and 3).
pub fn message_pages(i: &Input) -> Vec<(String, String)> {
    if let Some(v) = i.verdict {
        return vec![(i.dict.text(v.key()).to_string(), String::new())];
    }
    let lines: Vec<String> = i.teasers.iter().map(|t| teaser_text(i.dict, t)).collect();
    lines.chunks(2).map(|p| (p[0].clone(), p.get(1).cloned().unwrap_or_default())).collect()
}

/// The commands of the activation and of the first frames of the strip.
pub fn calls(i: &Input) -> Vec<Call> {
    let word = i.mode as u32;
    let position_visible = i.season || !matches!(word, 1 | 3 | 4 | 5);
    let time_visible = !i.season && i.mode != ModeWord::Elimination;
    let credits_visible = i.season && !i.dnf && !i.dnq;
    let mut v = vec![
        call("TransitionIn", vec![b(!position_visible)]),
        call("SetVisibility", vec![b(position_visible), b(credits_visible), b(i.season), b(time_visible)]),
    ];
    v.push(if i.dnq {
        call("ShowDNQ", vec![])
    } else if i.dnf {
        call("ShowDNF", vec![])
    } else {
        call("ShowPosition", vec![Arg::Num(i.place.map_or(1.0, |p| (p + 1) as f64))])
    });
    v.push(call("SetWinText", vec![s(if i.place == Some(0) { "TEXT_YOU_WON" } else { "" })]));
    if i.season {
        v.push(call("SetEventCredits", vec![s(credits_text(i.dict, i.event_credits))]));
        v.push(call("SetUnlockMessage", vec![s("")]));
        v.push(call("SetUnlockMessage2", vec![s("")]));
        v.push(call("SetTotalCredits", vec![Arg::Num(f64::from(i.total_before)), Arg::Bool(false)]));
        v.push(call("SetTotalCredits", vec![Arg::Num(f64::from(i.total)), Arg::Bool(true)]));
        if let Some((first, second)) = message_pages(i).into_iter().next() {
            v.push(call("SetUnlockMessage", vec![s(first)]));
            v.push(call("SetUnlockMessage2", vec![s(second)]));
            v.push(call("ActivateUnlockMessages", vec![]));
        }
    } else if let Some((time, best)) = &i.quick_time {
        v.push(call("SetTimeText", vec![s(time.as_str()), s(if *best { "TEXT_NEW_PERSONAL_BEST" } else { "" })]));
    }
    v
}

pub struct RaceEnd {
    movie: Movie,
    pub calls: Vec<Call>,
    pub pages: Vec<(String, String)>,
    pub failed: Vec<String>,
}

impl RaceEnd {
    pub fn new(a: &Assets, src: &dyn Source, i: &Input) -> Option<RaceEnd> {
        let mut movie = a.movie(src, MOVIE)?;
        let calls = calls(i);
        let mut failed = Vec::new();
        for c in &calls {
            if let Err(e) = movie.vm.invoke(c.name, &c.args) {
                failed.push(format!("{}: {}", c.name, e.0));
            }
        }
        Some(RaceEnd { movie, calls, pages: message_pages(i), failed })
    }

    pub fn advance(&mut self, dt: f64) {
        self.movie.advance(dt);
    }

    /// Host calls the movie made (`FSCommand`s, sounds), with the movie frame.
    pub fn events(&self) -> &[(u32, ss_gfx_vm::Event)] {
        &self.movie.vm.host.events
    }

    fn fired(&self, name: &str) -> bool {
        self.events().iter().any(|(_, e)| matches!(e, ss_gfx_vm::Event::FsCommand(c, _) if c == name))
    }

    /// `TransInFinished` (command 0 of `0x8091f0`) enables the layer's input.
    pub fn input_ready(&self) -> bool {
        self.fired("TransInFinished")
    }

    /// The Continue press: starts the movie's `TransitionOut`; false when the movie refuses it.
    pub fn transition_out(&mut self) -> bool {
        self.movie.vm.invoke("TransitionOut", &[]).is_ok()
    }

    /// `TransOutFinished` (command 1 of `0x8091f0`): the strip is gone and the results follow.
    pub fn finished(&self) -> bool {
        self.fired("TransOutFinished")
    }

    pub fn draw(&self, c: &mut Canvas) {
        let k = c.w as f32 / self.movie.stage.0;
        self.movie.render(c, &[k, 0.0, 0.0, k, 0.0, (c.h as f32 - self.movie.stage.1 * k) / 2.0], &Options::default());
    }
}
