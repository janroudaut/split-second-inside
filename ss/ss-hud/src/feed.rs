//! The engine side of the HUD: race data in, movie function calls out, the way the exe drives `DialsInfo`,
//! `DialsPower` and `Hud` (docs/43 section 3).
use ss_gfx_formats::GfxFile;
use ss_gfx_vm::Arg;

use crate::messages::{Cmd, Queue, Tone, MESSAGE_S};
use crate::movie::{FontLib, Movie, Options, Stats};
use crate::raster::{Canvas, Mat};

/// What the game tells the HUD each frame.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RaceHud {
    pub position: u32,
    pub racers: u32,
    pub lap: u32,
    pub laps: u32,
    /// Charge of the three power levels, 0 to 100.
    pub power: [f32; 3],
    /// Action label (drift, near miss ...); `None` hides the element.
    pub action: Option<String>,
    /// 2D message text (`hud.gfx` `theMessage`).
    pub message: Option<String>,
}

/// Localised strings the movies leave to the engine or to the translator (docs/43 section 6).
#[derive(Clone, Debug, PartialEq)]
pub struct Labels {
    pub lap: String,
    /// Ordinal suffix of the position: first, second, third, other.
    pub ordinal: [String; 4],
}

impl Labels {
    pub fn english() -> Labels {
        Labels {
            lap: "LAP".into(),
            ordinal: ["ST", "ND", "RD", "TH"].map(String::from),
        }
    }

    /// Strings read off the original's French screenshots (`TR 1/3`, `8E`).
    pub fn french() -> Labels {
        Labels {
            lap: "TR".into(),
            ordinal: ["ER", "E", "E", "E"].map(String::from),
        }
    }

    fn suffix(&self, n: u32) -> &str {
        &self.ordinal[match n {
            1 => 0,
            2 => 1,
            3 => 2,
            _ => 3,
        }]
    }
}

/// Infobar functions that hide an element the race mode does not use (`Enable ... Element` = false in `GameModeHUDs`).
const INFO_HIDE: &[&str] = &[
    "ComboHide",
    "ScoreHide",
    "SecondaryScoreHide",
    "TimerHide",
    "TimerTargetHide",
    "TargetBarrelHide",
    "TargetPlayerNameHide",
    "LivesHide",
    "ElimTimerHide",
    "ElimPosHide",
    "DemoPosHide",
    "DemoTimerHide",
    "DistanceTravelledHide",
    "DistanceTravelledTargetHide",
    "NemesisMultiplierHide",
    "LargeTimerHide",
    "LargeScoreHide",
    "ActionHide",
];

/// `hud.gfx` start-up calls: warm-up, then the debug, profile, tutorial, wrong-way and camera elements hidden, the 2D message cleared (`0x570870`: `Message2DClear`
/// and the icons' hide).
const MSG_INIT: &[&str] = &[
    "WarmUp",
    "PostWarmUp",
    "DebugHide",
    "ProfileHide",
    "HideTutorialSubtitle",
    "InstantHideWrongWay",
    "CameraIconInstantHide",
    "ConfigureTextFields",
    "Message2DClear",
    "HideLargeIcon",
    "HideSmallIcon",
];

/// Element positions of `GameModeHUDs/quickrace.params`, camera section Chase: fractions of the 512 x 256 infobar.
pub const CHASE_QUICKRACE: Layout = Layout {
    position: (0.1375, 0.5),
    lap: (0.6914063, 0.5),
    action: (0.25, 0.533594),
    show_lap: true,
    target_time: None,
    timer: None,
    power_bar: true,
};

/// `GameModeHUDs/elimination.params`, Chase: the lap element is off (docs/51 section 4); the countdown and target-position elements are off in every section of the file.
pub const CHASE_ELIMINATION: Layout = Layout { show_lap: false, ..CHASE_QUICKRACE };

/// `GameModeHUDs/timetrial.params`, Chase: no lap, no power bar, the target time and the timer (`mc_largeTimer`, `LargeTimer*`) on.
pub const CHASE_TIME_TRIAL: Layout = Layout {
    position: (0.0968749, 0.5117188),
    lap: (0.6523438, 0.5),
    action: (0.25, 0.553906),
    show_lap: false,
    target_time: Some((0.7101563, 0.5515625)),
    timer: Some((0.6656249, 0.1921875)),
    power_bar: false,
};

/// `GameModeHUDs/nemesis.params`, Chase: no lap, no power bar; Large Score, Multiplier and Opponent Score are on, and the timer counts down (`Is Timer Using
/// Countdown`). Only the Large Score and the countdown overlay are fed (docs/51 section 9).
pub const CHASE_SURVIVAL: Layout = Layout { position: (0.0968749, 0.5117188), lap: (0.6523438, 0.5), action: (0.25, 0.553906), show_lap: false, power_bar: false, ..CHASE_QUICKRACE };

/// `GameModeHUDs/helicopterrevenge.params`, Chase: no lap, the power bar on, the target time and the timer on (`Show Race Time In 2D` false).
/// `helicoptersurvival.params` has the Survival Chase layout exactly (position, action, Large Score, no power bar).
pub const CHASE_AIR_REVENGE: Layout = Layout {
    position: (0.1039063, 0.5),
    lap: (0.6914063, 0.5),
    action: (0.2390629, 0.566406),
    show_lap: false,
    target_time: Some((0.7539063, 0.5671875)),
    timer: Some((0.6812499, 0.2640625)),
    power_bar: true,
};

/// `Large Score Element X` and `Y` of the same section.
pub const SURVIVAL_LARGE_SCORE: (f64, f64) = (0.2687499, 0.440625);

/// `Multiplier Element X` and `Y` of the same section (`cMultiplierElement`, `NemesisMultiplier*`).
pub const SURVIVAL_MULTIPLIER: (f64, f64) = (0.3671875, 0.5179688);

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Layout {
    pub position: (f64, f64),
    pub lap: (f64, f64),
    pub action: (f64, f64),
    pub show_lap: bool,
    /// `Enable Target Time Element` and its position.
    pub target_time: Option<(f64, f64)>,
    /// `Enable Timer Element` and its position (`cTimerElement`, vtable `0xbd1488`).
    pub timer: Option<(f64, f64)>,
    /// `Power Bar Turned On`.
    pub power_bar: bool,
}

pub struct HudMovies {
    pub info: Movie,
    pub power: Movie,
    pub message: Movie,
    labels: Labels,
    last: RaceHud,
    started: bool,
    target: Option<String>,
    clock: Option<(i32, i32, i32)>,
    overlay: Option<Overlay>,
    queue: Queue,
    /// `Power Bar Turned On`: the power movie is neither fed (`0x4c6840`) nor drawn (`0x568080`) without it.
    power_on: bool,
}

/// `timeroverlay.gfx` and the exe's feed of the Elimination countdown (`0x4c5760`, `0x55ca60`, docs/51 section 4): the label once, the whole seconds when they
/// change, the count animation from `COUNT_ANIMATION_S` down.
struct Overlay {
    movie: Movie,
    started: bool,
    last: Option<i32>,
    counting: bool,
}

/// `[element + 0x4c4]` set to 10 by the constructor `0x55bd20`.
pub const COUNT_ANIMATION_S: i32 = 10;

fn call(m: &mut Movie, name: &str, args: &[Arg]) {
    let _ = m.vm.invoke(name, args);
}

impl HudMovies {
    pub fn new(
        info: &GfxFile,
        power: &GfxFile,
        message: &GfxFile,
        lib: &FontLib,
        labels: Labels,
        layout: Layout,
    ) -> HudMovies {
        let mut h = HudMovies {
            info: Movie::new(info, lib),
            power: Movie::new(power, lib),
            message: Movie::new(message, lib),
            labels,
            last: RaceHud::default(),
            started: false,
            target: None,
            clock: None,
            overlay: None,
            queue: Queue::default(),
            power_on: layout.power_bar,
        };
        h.start(layout);
        h
    }

    /// Binds the external images of the three movies through `lookup(stem)`; returns how many bitmaps are bound.
    pub fn attach_bitmaps(&mut self, mut lookup: impl FnMut(&str) -> Option<crate::Image>) -> usize {
        let timer = self.overlay.as_mut().map(|o| &mut o.movie);
        [Some(&mut self.info), Some(&mut self.power), Some(&mut self.message), timer].into_iter().flatten().map(|m| m.attach_bitmaps(&mut lookup)).sum()
    }

    fn start(&mut self, l: Layout) {
        let (i, p) = (&mut self.info, &mut self.power);
        call(i, "SetMode", &[Arg::Num(0.0)]);
        call(p, "SetMode", &[Arg::Num(0.0)]);
        call(i, "SwitchOnDials", &[]);
        call(p, "SwitchOnDials", &[]);
        for f in INFO_HIDE {
            call(i, f, &[]);
        }
        call(
            i,
            "SetPositionPositionOverride",
            &[Arg::Num(l.position.0), Arg::Num(l.position.1)],
        );
        call(
            i,
            "SetLapPositionOverride",
            &[Arg::Num(l.lap.0), Arg::Num(l.lap.1)],
        );
        call(
            i,
            "SetActionPositionOverride",
            &[Arg::Num(l.action.0), Arg::Num(l.action.1)],
        );
        if let Some((x, y)) = l.target_time {
            call(i, "SetTargetTimePositionOverride", &[Arg::Num(x), Arg::Num(y)]);
            call(i, "TimerTargetShow", &[]);
        }
        if let Some((x, y)) = l.timer {
            call(i, "LargeTimerPositionOverride", &[Arg::Num(x), Arg::Num(y)]);
            call(i, "LargeTimerShow", &[]);
        }
        call(i, "InfoBarShow", &[]);
        call(i, "PositionShow", &[]);
        call(i, if l.show_lap { "LapShow" } else { "LapHide" }, &[]);
        if l.power_bar {
            call(p, "PowerBarShow", &[]);
        }
        for f in MSG_INIT {
            call(&mut self.message, f, &[]);
        }
        self.message
            .vm
            .set_path("theMessage._visible", &Arg::Bool(false));
        if l.power_bar {
            call(p, "ChaseCamPowerBarShow", &[]);
        }
        let lap = self.labels.lap.clone();
        i.vm.set_path(
            "Dials_Info.lapcounter.laps_txt.laps_divider_txt.text",
            &Arg::Str(lap),
        );
    }

    /// Translates the `TEXT_...` placeholders the three movies carry as static text (the engine's translator, docs/43 section 3).
    pub fn set_localizer(&mut self, f: std::rc::Rc<dyn Fn(&str) -> Option<String>>) {
        let timer = self.overlay.as_mut().map(|o| &mut o.movie);
        for m in [Some(&mut self.info), Some(&mut self.power), Some(&mut self.message), timer].into_iter().flatten() {
            let f = f.clone();
            m.set_localizer(move |k| f(k));
        }
    }

    /// Loads `timeroverlay.gfx` for [`HudMovies::set_countdown`]: minutes and milliseconds off (`0x55c420`, `0x55c480`), the overlay hidden until a value comes.
    pub fn attach_overlay(&mut self, gfx: &GfxFile, lib: &FontLib) {
        let mut movie = Movie::new(gfx, lib);
        call(&mut movie, "SetMinutesEnabled", &[Arg::Bool(false)]);
        call(&mut movie, "SetMillisecondsEnabled", &[Arg::Bool(false)]);
        call(&mut movie, "HideRaceEnds", &[]);
        self.overlay = Some(Overlay { movie, started: false, last: None, counting: false });
    }

    /// Texts the 2D message element currently holds, for tests.
    pub fn message_texts(&self) -> Vec<String> {
        self.message.vm.render_nodes().into_iter().filter_map(|n| if let ss_gfx_vm::NodeKind::Text { text, .. } = n.kind { Some(text) } else { None }).filter(|t| !t.is_empty()).collect()
    }

    /// Texts the countdown overlay currently holds, for tests.
    pub fn overlay_texts(&self) -> Vec<String> {
        let Some(o) = &self.overlay else { return Vec::new() };
        o.movie.vm.render_nodes().into_iter().filter_map(|n| if let ss_gfx_vm::NodeKind::Text { text, .. } = n.kind { Some(text) } else { None }).filter(|t| !t.is_empty()).collect()
    }

    /// The Elimination countdown: `remaining` is the window's seconds left, `label` the text of `TEXT_ELIMINATION_IN`. Nothing is sent while `ceil(remaining)` is -1
    /// (no window yet, `0xba0d54`).
    pub fn set_countdown(&mut self, label: &str, remaining: f32) {
        let sec = remaining.ceil() as i32;
        if sec != -1 {
            self.send_countdown(label, sec);
        }
    }

    /// The Survival countdown (`cCountdown` output, feed `0x4c5110`, docs/51 section 9): label `TEXT_COUNTDOWN`, the whole seconds while `ceil(remaining)` is above 0;
    /// at 0 the overlay keeps its last value (sudden death has no message of its own in this feed).
    pub fn set_survival_countdown(&mut self, label: &str, remaining: f32) {
        let sec = remaining.ceil() as i32;
        if sec > 0 {
            self.send_countdown(label, sec);
        }
    }

    fn send_countdown(&mut self, label: &str, sec: i32) {
        let Some(o) = &mut self.overlay else { return };
        if o.last == Some(sec) {
            return;
        }
        if !o.started {
            o.started = true;
            call(&mut o.movie, "ShowRaceEnds", &[]);
            call(&mut o.movie, "SetTimerString", &[Arg::Str(label.into())]);
        }
        let counting = sec <= COUNT_ANIMATION_S;
        if counting != o.counting {
            o.counting = counting;
            if counting {
                call(&mut o.movie, "PlayElimCountAnimation", &[]);
            } else {
                call(&mut o.movie, "EnableFlashAnimation", &[Arg::Bool(false)]);
            }
        }
        o.last = Some(sec);
        call(&mut o.movie, "SetRaceEndsSec", &[Arg::Num(f64::from(sec))]);
    }

    /// `Enable Large Score Element` (`cLargeScoreElement`, `LargeScore*` of `dialsinfo.gfx`) at the file's position.
    pub fn show_large_score(&mut self, (x, y): (f64, f64)) {
        call(&mut self.info, "LargeScorePositionOverride", &[Arg::Num(x), Arg::Num(y)]);
        call(&mut self.info, "LargeScoreShow", &[]);
    }

    /// `Enable Multiplier Element`: the pips of the score multiplier at the file's position, the multiplier at 1 (the reset `0x56ac40` stores 1 at `+0x238` **[inf]** for the start).
    pub fn show_multiplier(&mut self, (x, y): (f64, f64)) {
        call(&mut self.info, "NemesisMultiplierSetPositionOverride", &[Arg::Num(x), Arg::Num(y)]);
        call(&mut self.info, "NemesisMultiplierShow", &[]);
        call(&mut self.info, "NemesisMultiplierSet", &[Arg::Num(1.0)]);
    }

    /// Message `0x79` (`0x56ac40`): each of the `pips` filled (1 to 3) drains (`NemesisMultiplierDrainPip(k)`, the loop of the exe tweening pip `k` out **[inf]**: the function name
    /// is the movie's; `MULTIPLIER_LOST` plays) and the multiplier returns to 1. False when the movie lacks a function.
    pub fn clear_pips(&mut self, pips: u32) -> bool {
        let m = &mut self.info.vm;
        (1..=pips).fold(true, |ok, k| m.invoke("NemesisMultiplierDrainPip", &[Arg::Num(f64::from(k))]).is_ok() & ok) & m.invoke("NemesisMultiplierSet", &[Arg::Num(1.0)]).is_ok()
    }

    /// Message `0x7a` (`0x56ab30`): pip `n` (1 to 3) of the multiplier fills.
    pub fn fill_pip(&mut self, n: u32) {
        call(&mut self.info, "NemesisMultiplierFillPip", &[Arg::Num(f64::from(n))]);
    }

    /// The "+N" award of the race-ends overlay (`0x55c7d0`): `addTimeV2(title, amount)` with the key `TEXT_BONUS` and the text `+%d%s` (`TEXT_SECONDS`).
    pub fn add_time(&mut self, amount: &str) {
        if let Some(o) = &mut self.overlay {
            call(&mut o.movie, "addTimeV2", &[Arg::Str("TEXT_BONUS".into()), Arg::Str(amount.into())]);
        }
    }

    /// `0x560970`: the running total as `%d`.
    pub fn set_large_score(&mut self, points: i32) {
        call(&mut self.info, "SetLargeScore", &[Arg::Str(points.to_string())]);
    }

    /// The overtake message of the action element (HUD message `0x73`, `TEXT_OVERTAKE` and the truck's points, `0x4c43f0`): text and score, then the in-animation.
    pub fn show_overtake(&mut self, label: &str, points: i32) {
        let i = &mut self.info;
        call(i, "SetActionText", &[Arg::Str(label.into())]);
        call(i, "SetActionScore", &[Arg::Str(points.to_string())]);
        call(i, "ActionShow", &[]);
        call(i, "ActionIn", &[]);
    }

    /// A HUD message on the 2D message element (`0x5619e0`, shown by `0x570900`): `ShowNewMessage(text, tone)`, or `OverrideMessage(text)` when one is on screen, and
    /// out again after [`MESSAGE_S`].
    pub fn post_message(&mut self, id: u32, text: &str, tone: Tone) {
        let cmd = self.queue.post(id, text, tone, MESSAGE_S);
        self.run_message(cmd);
    }

    /// `0x561960`: a message of `id` is queued.
    pub fn message_has(&self, id: u32) -> bool {
        self.queue.has(id)
    }

    /// HUD messages `0x17` / `0x18` (`0x4c2850` on `cWrongWayElement`, drawn by `0x570b20`): `ShowWrongWay`, or `HideWrongWay` after it showed. False when the movie has no such function.
    pub fn set_wrong_way(&mut self, show: bool) -> bool {
        self.message.vm.invoke(if show { "ShowWrongWay" } else { "HideWrongWay" }, &[]).is_ok()
    }

    fn run_message(&mut self, cmd: Cmd) {
        let m = &mut self.message;
        match cmd {
            Cmd::Show(t, tone) => {
                call(m, "Show2DMessage", &[]);
                call(m, "ShowNewMessage", &[Arg::Str(t), Arg::Num(f64::from(tone as u8))]);
            }
            Cmd::Override(t) => call(m, "OverrideMessage", &[Arg::Str(t)]),
            Cmd::End => call(m, "Message2DAnimOut", &[]),
        }
    }

    /// `SetTargetTime` of the time-trial target element (`mc_timeTrialTarget`).
    pub fn set_target_time(&mut self, text: &str) {
        if self.target.as_deref() != Some(text) {
            call(&mut self.info, "SetTargetTime", &[Arg::Str(text.into())]);
            self.target = Some(text.into());
        }
    }

    /// The timer element's value (`0x5596f0`): whole minutes and seconds of `seconds` and the hundredths of the fraction, each sent only when it changes
    /// (`cTimerElement` `0x56a130`). Nothing happens when the layout has no timer.
    pub fn set_race_time(&mut self, seconds: f32) {
        let n = seconds.max(0.0) as i32;
        let cur = (n / 60, n % 60, ((seconds.max(0.0) - n as f32) * 100.0) as i32);
        let old = self.clock.unwrap_or((-1, -1, -1));
        for (v, o, f) in [(cur.0, old.0, "LargeTimerSetMins"), (cur.1, old.1, "LargeTimerSetSecs"), (cur.2, old.2, "LargeTimerSetHundreths")] {
            if v != o {
                call(&mut self.info, f, &[Arg::Num(f64::from(v))]);
            }
        }
        self.clock = Some(cur);
    }

    /// Pushes the changes since the last call into the movies, then advances them by `dt` seconds.
    pub fn update(&mut self, d: &RaceHud, dt: f64) {
        let first = !self.started;
        self.started = true;
        let l = &self.last;
        let i = &mut self.info;
        if first || d.racers != l.racers {
            call(i, "SetNumRacers", &[Arg::Num(d.racers as f64)]);
        }
        if first || d.position != l.position {
            call(
                i,
                "SetPosition",
                &[
                    Arg::Num(d.position as f64),
                    Arg::Str(self.labels.suffix(d.position).into()),
                ],
            );
        }
        if first || d.laps != l.laps {
            call(i, "SetNumLaps", &[Arg::Num(d.laps as f64)]);
        }
        if first || d.lap != l.lap {
            call(i, "SetLap", &[Arg::Num(d.lap as f64)]);
        }
        if first || d.action != l.action {
            match &d.action {
                Some(t) => {
                    call(i, "SetActionText", &[Arg::Str(t.clone())]);
                    call(i, "SetActionScore", &[Arg::Str(String::new())]);
                    call(i, "ActionShow", &[]);
                    call(i, "ActionIn", &[]);
                    for c in ["action_score", "mc_nemesisScore", "total_score"] {
                        i.vm.set_path(
                            &format!("Dials_Info.action_msg_score.{c}._visible"),
                            &Arg::Bool(false),
                        );
                    }
                }
                None => call(i, "ActionHide", &[]),
            }
        }
        for (k, name) in ["SetPowerLevel1", "SetPowerLevel2", "SetPowerLevel3"]
            .into_iter()
            .enumerate()
        {
            if self.power_on && ((first && (k == 0 || d.power[k] > 0.0)) || d.power[k] != l.power[k]) {
                call(&mut self.power, name, &[Arg::Num(d.power[k] as f64)]);
            }
        }
        if d.message != l.message {
            let m = &mut self.message;
            match &d.message {
                Some(t) => {
                    call(m, "Set2DMessageText", &[Arg::Str(t.clone())]);
                    call(m, "SetIsPositiveMessage", &[Arg::Bool(false)]);
                    call(m, "Show2DMessage", &[]);
                }
                None => call(m, "Hide2DMessage", &[]),
            }
        }
        self.last = d.clone();
        if let Some(c) = self.queue.tick(dt as f32) {
            self.run_message(c);
        }
        self.info.advance(dt);
        self.power.advance(dt);
        self.message.advance(dt);
        if let Some(o) = &mut self.overlay {
            o.movie.advance(dt);
        }
    }

    /// Draws the three movies. `info_view` maps infobar movie pixels to canvas pixels, `power_view` the power bar's, `message_view` the 2D messages'.
    pub fn render(
        &self,
        canvas: &mut Canvas,
        info_view: &Mat,
        power_view: &Mat,
        message_view: &Mat,
        opt: &Options,
    ) -> Stats {
        let mut s = self.info.render(canvas, info_view, opt);
        for st in [
            self.power_on.then(|| self.power.render(canvas, power_view, opt)),
            Some(self.message.render(canvas, message_view, opt)),
            self.overlay.as_ref().map(|o| o.movie.render(canvas, message_view, opt)),
        ]
        .into_iter()
        .flatten()
        {
            s.bitmap_fills += st.bitmap_fills;
            s.missing_glyphs += st.missing_glyphs;
            s.nodes += st.nodes;
        }
        s
    }
}
