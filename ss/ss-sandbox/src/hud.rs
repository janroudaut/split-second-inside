//! The in-race HUD of the sandbox (docs/43): `Hud` race data into the `ss-hud` movies, drawn by the `ss-render` overlay pass.
use crate::archives::entry;
use crate::menu::ResidentSource;
use crate::race::Hud;
use ss_assets::ark::ArkSource;
use ss_gfx_formats::GfxFile;
use ss_frontend::dict::Dict;
use ss_frontend::screens::{load_bank, path, Language, Source};
use std::rc::Rc;
use ss_hud::feed::{HudMovies, Labels, Layout, RaceHud, CHASE_AIR_REVENGE, CHASE_ELIMINATION, CHASE_QUICKRACE, CHASE_SURVIVAL, CHASE_TIME_TRIAL, SURVIVAL_LARGE_SCORE, SURVIVAL_MULTIPLIER};
use ss_hud::messages::{self, id, printf, Fmt, Gap, PersonalBest, Proximity, ProximityCfg, Tone};
use ss_hud::{Canvas, FontLib, Options};
use ss_render::overlay::Overlay;

/// Infobar placement in the chase view, fitted on one original screenshot (docs/43 section 5): centre as fractions of the frame, scale in
/// movie pixels per 1600 pixels of frame height.
const CENTER: (f32, f32) = (0.5, 0.7753);
const SCALE: f32 = 1.76 / 1600.0;

pub struct HudLayer {
    movies: HudMovies,
    overlay: Option<Overlay>,
    layout: Layout,
    /// `TEXT_ELIMINATION_IN` in the language of the string table; set when the countdown overlay is loaded.
    countdown: Option<String>,
    survival: Option<SurvivalFeed>,
    /// The string table of the language, for the 2D messages (`None` when it cannot be read: no messages).
    texts: Option<Rc<Dict>>,
    prox: Proximity,
    last_lap: Option<u32>,
    last_place: Option<u32>,
    /// Air Strike: the last Large Score sent (the points of `heli::Run`).
    strike_score: Option<i32>,
    /// The stored best of the board of this race (`0x4c3560`), watched for the `0x89` message (`0x4c7570`).
    best: Option<PersonalBest>,
    /// `0x4c56b0`: the wrong-way flag of the human and whether `ShowWrongWay` was sent (the element only acts on a change, `0x4c2850`).
    wrong_way: (ss_modes::wrongway::Poster, bool),
    /// `0x4c81a0`: the Elimination feeder's toggle, the danger of the last frame and the racers already announced as out.
    elim: (messages::ElimPoster, u8, Vec<bool>),
    /// Seconds since the overlay textures were rasterised, and their size: the movies run at 30 fps, so [`HudLayer::frame`] rasterises at that rate.
    since: f64,
    frames: u32,
    /// Frames to present between two rasterisations: a loop whose raster costs more than a frame (the browser) raises it so the rate cannot fall to the raster's own.
    pub frames_between: u32,
    uploaded: (u32, u32),
    scratch: Option<Canvas>,
}

/// What the Survival HUD has sent so far: the strings (`TEXT_COUNTDOWN`, `TEXT_OVERTAKE`), the last total and the trucks already announced.
struct SurvivalFeed {
    countdown: String,
    overtake: String,
    score: Option<i32>,
    awards: u32,
    /// `TEXT_SECONDS`, and the countdown of the last frame (`0x4c5110` compares it with the one before).
    seconds: String,
    remaining: Option<f32>,
    /// The rider was off the track on the last frame.
    down: bool,
    wrecked: String,
}

/// `%.2d:%.2d.%.2d` of the time modes' scores (`0x485c30`, docs/49 section 5c); the HUD's own timer format is not read **[inf]**.
fn clock(seconds: f32) -> String {
    let t = (seconds.max(0.0) * 100.0) as u64;
    format!("{:02}:{:02}.{:02}", t / 6000, t / 100 % 60, t % 100)
}

/// The Chase section of the `GameModeHUDs` file of the mode (docs/51 section 4).
pub fn layout_of(game_mode: Option<&str>) -> Layout {
    match game_mode.and_then(ss_modes::Kind::of_season_mode) {
        Some(ss_modes::Kind::Elimination) => CHASE_ELIMINATION,
        Some(ss_modes::Kind::TimeTrial) => CHASE_TIME_TRIAL,
        Some(ss_modes::Kind::Survival | ss_modes::Kind::AirStrike) => CHASE_SURVIVAL,
        Some(ss_modes::Kind::AirRevenge) => CHASE_AIR_REVENGE,
        _ => CHASE_QUICKRACE,
    }
}

fn gfx(a: &dyn ArkSource, path: &str) -> Result<GfxFile, String> {
    GfxFile::parse(&entry(a, path).ok_or(format!("{path}: not in the archive"))?).map_err(|e| format!("{path}: {e}"))
}

impl HudLayer {
    pub fn new(device: &wgpu::Device, format: wgpu::TextureFormat, resident: &dyn ArkSource, labels: Labels) -> Result<HudLayer, String> {
        Self::for_mode(device, format, resident, labels, None, Language::English)
    }

    pub fn for_mode(device: &wgpu::Device, format: wgpu::TextureFormat, resident: &dyn ArkSource, labels: Labels, game_mode: Option<&str>, lang: Language) -> Result<HudLayer, String> {
        let mut layer = Self::headless(resident, labels, game_mode, lang)?;
        layer.overlay = Some(Overlay::new(device, format));
        Ok(layer)
    }

    /// The loops' HUD: labels of the language, built from the options' mode; `None` (and a line on stderr) when an asset is missing.
    pub fn for_loop(device: &wgpu::Device, format: wgpu::TextureFormat, resident: &dyn ArkSource, game_mode: Option<&str>, lang: Language) -> Option<HudLayer> {
        let labels = if lang == Language::French { Labels::french() } else { Labels::english() };
        Self::for_mode(device, format, resident, labels, game_mode, lang).map_err(|e| eprintln!("no HUD: {e}")).ok()
    }

    /// Everything but the GPU overlay: [`HudLayer::canvas`] still rasterises, [`HudLayer::draw`] draws nothing.
    pub fn headless(resident: &dyn ArkSource, labels: Labels, game_mode: Option<&str>, lang: Language) -> Result<HudLayer, String> {
        let layout = layout_of(game_mode);
        let kind = game_mode.and_then(ss_modes::Kind::of_season_mode);
        let elimination = kind == Some(ss_modes::Kind::Elimination);
        let survival = kind == Some(ss_modes::Kind::Survival);
        let lib = FontLib::new(&gfx(resident, "ui/fonts/gfxfontlib.gfx")?);
        let mut movies = HudMovies::new(&gfx(resident, "ui/hud/dialsinfo.gfx")?, &gfx(resident, "ui/hud/dialspower.gfx")?, &gfx(resident, "ui/hud/hud.gfx")?, &lib, labels, layout);
        let bank = load_bank(&ResidentSource(resident), [path::HUD]).ok_or("ui/hud/textures/hud.textures: unreadable")?;
        let mut countdown = None;
        let mut survival_feed = None;
        let texts = ResidentSource(resident).read(lang.dict_path()).and_then(Dict::parse).map(Rc::new);
        if elimination || survival || layout.target_time.is_some() {
            let dict = texts.clone().ok_or("no string table")?;
            if elimination {
                countdown = Some(dict.text("TEXT_ELIMINATION_IN").to_string());
                movies.attach_overlay(&gfx(resident, "ui/hud/timeroverlay.gfx")?, &lib);
            }
            if survival {
                survival_feed = Some(SurvivalFeed { countdown: dict.text("TEXT_COUNTDOWN").to_string(), overtake: dict.text("TEXT_OVERTAKE").to_string(), score: None, awards: 0, seconds: dict.text("TEXT_SECONDS").to_string(), remaining: None, down: false, wrecked: dict.text("TEXT_WRECKED").to_string() });
                movies.attach_overlay(&gfx(resident, "ui/hud/timeroverlay.gfx")?, &lib);
                movies.show_large_score(SURVIVAL_LARGE_SCORE);
                movies.show_multiplier(SURVIVAL_MULTIPLIER);
            }
            movies.set_localizer(Rc::new(move |k| dict.get(k).map(str::to_string)));
        }
        if kind == Some(ss_modes::Kind::AirStrike) {
            movies.show_large_score(SURVIVAL_LARGE_SCORE);
        }
        movies.attach_bitmaps(|stem| bank.get(stem).cloned());
        Ok(HudLayer { movies, overlay: None, layout, countdown, survival: survival_feed, texts, prox: Proximity::new(ProximityCfg::default()), last_lap: None, last_place: None, strike_score: None, best: None, wrong_way: Default::default(), elim: Default::default(), since: 0.0, frames: 0, frames_between: 1, uploaded: (0, 0), scratch: None })
    }

    pub fn data(h: &Hud) -> RaceHud {
        RaceHud { position: h.position, racers: h.racers, lap: h.lap, laps: h.laps, ..RaceHud::default() }
    }

    /// Advances the movies by `dt` seconds with the race data of this frame.
    pub fn update(&mut self, h: &Hud, dt: f64) {
        self.movies.update(&Self::data(h), dt);
    }

    /// [`HudLayer::update`] plus the mode's elements: the Elimination countdown and the time to beat of a Time Trial (`time_trial[1]`).
    pub fn update_sim(&mut self, sim: &crate::Sim, dt: f64) -> bool {
        let Some(h) = sim.hud() else { return false };
        self.update(&h, dt);
        self.post_messages(sim, &h, dt);
        self.post_elimination(sim);
        if let Some((warning, normal)) = sim.wrong_way() {
            use ss_modes::wrongway::Post;
            let (poster, visible) = &mut self.wrong_way;
            match poster.step(warning, normal, true) {
                Some(Post::Show) if !*visible => *visible = self.movies.set_wrong_way(true) || *visible,
                Some(Post::Hide) if *visible => *visible = !self.movies.set_wrong_way(false) && *visible,
                _ => {}
            }
        }
        if let (Some(label), Some(mode)) = (&self.countdown, &sim.elimination) {
            self.movies.set_countdown(label, mode.elim.racers[0].remaining);
        }
        if let (Some(f), Some(run)) = (&mut self.survival, sim.survival.as_ref().and_then(|s| s.run.as_ref())) {
            self.movies.set_survival_countdown(&f.countdown, run.countdown.remaining);
            if f.score != Some(run.points()) {
                f.score = Some(run.points());
                self.movies.set_large_score(run.points());
            }
            if f.awards != run.awards {
                f.awards = run.awards;
                self.movies.show_overtake(&f.overtake, run.last_award);
                self.movies.fill_pip(run.awards.min(3));
            }
            let rem = run.countdown.remaining;
            if let Some(prev) = f.remaining.filter(|&p| rem > p) {
                self.movies.add_time(&printf("+%d%s", &[Fmt::I((rem - prev).ceil() as i64), Fmt::S(&f.seconds)]));
            }
            f.remaining = Some(rem);
            let down = sim.survival.as_ref().is_some_and(|s| s.human_down());
            if down && !f.down {
                self.movies.post_message(id::WRECKED, &f.wrecked, Tone::Negative);
                self.movies.clear_pips(f.awards.min(3));
            }
            f.down = down;
        }
        if let Some(run) = sim.heli.as_ref().filter(|r| r.session.mode == ss_modes::heli::Mode::Strike) {
            if self.strike_score != Some(run.points()) {
                self.strike_score = Some(run.points());
                self.movies.set_large_score(run.points());
            }
        }
        let points = sim.survival.as_ref().and_then(|s| s.run.as_ref()).map(|r| r.points()).or_else(|| sim.heli.as_ref().filter(|r| r.session.mode == ss_modes::heli::Mode::Strike).map(|r| r.points()));
        if let (Some(best), Some(points), Some(dict)) = (&mut self.best, points, &self.texts) {
            if best.on_score(points.max(0) as u32) {
                self.movies.post_message(id::NEW_PERSONAL_BEST, dict.text("TEXT_NEW_PERSONAL_BEST"), Tone::Positive);
            }
        }
        if self.layout.timer.is_some() {
            self.movies.set_race_time(h.race_time);
        }
        let target = sim.time_trial.as_ref().or(sim.heli.as_ref().filter(|r| r.session.mode == ss_modes::heli::Mode::Revenge).map(|r| &r.scores));
        if let (Some(_), Some(t)) = (self.layout.target_time, target) {
            self.movies.set_target_time(&clock(t[1]));
        }
        true
    }

    /// The 2D messages of the plain race (docs/43 section 10; the mode layouts keep their own feeds): lap and final lap (`0x4c53c0`), a place gained into the top three (`0x4c6400`), the gap to the next
    /// place or to the car behind (`0x4c7dd0`).
    fn post_messages(&mut self, sim: &crate::Sim, h: &Hud, dt: f64) {
        let plain = sim.elimination.is_none() && sim.survival.is_none() && sim.heli.is_none() && sim.time_trial.is_none();
        let Some(dict) = self.texts.clone().filter(|_| plain) else { return };
        let ordinal = |n: u32| format!("{n}{}", dict.get(&format!("TEXT_POSITION_{n}_SUFFIX")).unwrap_or(""));
        let post = |m: &mut HudMovies, id: u32, key: &str, args: &[Fmt], tone: Tone| m.post_message(id, &printf(dict.text(key), args), tone);
        if self.last_lap.is_some_and(|l| l != h.lap) {
            match messages::lap_message(h.lap, h.laps) {
                Some(id::FINAL_LAP) => post(&mut self.movies, id::FINAL_LAP, "TEXT_FINAL_LAP", &[], Tone::Neutral),
                Some(m) => post(&mut self.movies, m, "TEXT_LAP_X", &[Fmt::I(h.lap.into())], Tone::Neutral),
                None => {}
            }
        }
        self.last_lap = Some(h.lap);
        if self.last_place.is_some_and(|old| messages::took_place(old, h.position, h.race_time)) {
            post(&mut self.movies, id::TOOK_PLACE, "TEXT_TOOK_X_PLACE", &[Fmt::S(&ordinal(h.position))], Tone::Positive);
        }
        self.last_place = Some(h.position);
        let Some(d) = sim.racer_distances().filter(|d| d.len() > 1) else { return };
        let (ahead, behind) = messages::gaps(&d, 0);
        let active = h.countdown.is_none() && h.race_time > 0.0 && !h.finished;
        match self.prox.update(dt as f32, h.position.saturating_sub(1), ahead, behind, sim.speed_mph(), active) {
            Some(Gap::Ahead { seconds }) => post(&mut self.movies, id::SECONDS_AHEAD, "TEXT_YOU_ARE_X_SECONDS_AHEAD", &[Fmt::F(seconds.into())], Tone::Positive),
            Some(Gap::Behind { seconds, place }) => post(&mut self.movies, id::SECONDS_TO_PLACE, "TEXT_X_SECONDS_TO_POSITION_Y", &[Fmt::F(seconds.into()), Fmt::S(&ordinal(place))], Tone::Negative),
            None => {}
        }
    }

    /// The Elimination messages of `0x4c81a0` for the human: the countdown to the place and `DANGER` while in the zone, the time to last place on entering the margin, and
    /// `ELIMINATED` / `X HAS BEEN ELIMINATED` when a racer goes out (the exe reads `cEndGame` output `+9`, the frame an eliminated racer finishes **[inf]**).
    fn post_elimination(&mut self, sim: &crate::Sim) {
        let (Some(session), Some(dict)) = (&sim.elimination, self.texts.clone()) else { return };
        let ordinal = |n: u32| format!("{n}{}", dict.get(&format!("TEXT_POSITION_{n}_SUFFIX")).unwrap_or(""));
        let me = &session.elim.racers[0];
        let (ahead, behind) = sim.racer_distances().map_or((messages::NO_CAR, messages::NO_CAR), |d| messages::gaps(&d, 0));
        let (poster, previous, seen) = &mut self.elim;
        let danger = me.danger as u8;
        let post = poster.step(danger, *previous, me.target, ahead, behind, sim.speed_mph(), &|m| self.movies.message_has(m));
        *previous = danger;
        match post {
            Some(messages::Elim::Position { seconds, place }) => self.movies.post_message(id::ELIM_SECONDS_TO_PLACE, &printf(dict.text("TEXT_X_SECONDS_TO_POSITION_Y"), &[Fmt::F(seconds.into()), Fmt::S(&ordinal(place))]), Tone::Negative),
            Some(messages::Elim::Danger) => self.movies.post_message(id::DANGER, dict.text("TEXT_DANGER"), Tone::Negative),
            Some(messages::Elim::Last { seconds }) => self.movies.post_message(id::SECONDS_TO_LAST, &printf(dict.text("TEXT_X_SECONDS_TO_LAST_PLACE"), &[Fmt::F(seconds.into())]), Tone::Negative),
            None => {}
        }
        seen.resize(session.elim.racers.len(), false);
        for (r, racer) in session.elim.racers.iter().enumerate() {
            if racer.eliminated && !seen[r] {
                seen[r] = true;
                if r == 0 {
                    self.movies.post_message(id::ELIMINATED, dict.text("TEXT_ELIMINATED"), Tone::Negative);
                } else {
                    let name = printf(dict.text("TEXT_PLAYER_X"), &[Fmt::I(r as i64 + 1)]);
                    self.movies.post_message(id::HAS_BEEN_ELIMINATED, &printf(dict.text("TEXT_X_HAS_BEEN_ELIMINATED"), &[Fmt::S(&name)]), Tone::Neutral);
                }
            }
        }
    }

    /// Arms the `TEXT_NEW_PERSONAL_BEST` message of the points modes with the board value stored before the race (`Career::stored_best`).
    pub fn set_personal_best(&mut self, stored: Option<u64>) {
        self.best = Some(PersonalBest::new(stored));
    }

    /// The movies, to drive an element by hand (examples and tests).
    pub fn movies_mut(&mut self) -> &mut HudMovies {
        &mut self.movies
    }

    /// The texts the 2D message element holds.
    pub fn message_texts(&self) -> Vec<String> {
        self.movies.message_texts()
    }

    /// Rasterises the movies at `size` on the CPU.
    pub fn canvas(&self, size: (u32, u32)) -> Canvas {
        let mut canvas = Canvas::new(size.0 as usize, size.1 as usize);
        self.render_into(&mut canvas, size);
        canvas
    }

    fn render_into(&self, canvas: &mut Canvas, size: (u32, u32)) {
        let h = size.1 as usize;
        let s = SCALE * size.1 as f32;
        let info = [s, 0.0, 0.0, s, CENTER.0 * size.0 as f32 - 512.0 * s, CENTER.1 * h as f32 - 256.0 * s];
        let ms = size.1 as f32 / 720.0;
        self.movies.render(canvas, &info, &info, &[ms, 0.0, 0.0, ms, 0.0, 0.0], &Options::default());
    }

    /// Rasterises the movies at `size` and draws them over `target`.
    pub fn draw(&mut self, queue: &wgpu::Queue, enc: &mut wgpu::CommandEncoder, target: &wgpu::TextureView, size: (u32, u32)) {
        let mut canvas = self.scratch.take().filter(|c| (c.w, c.h) == (size.0 as usize, size.1 as usize)).unwrap_or_else(|| Canvas::new(size.0 as usize, size.1 as usize));
        canvas.clear();
        self.render_into(&mut canvas, size);
        let (over, add) = canvas.to_overlay();
        self.scratch = Some(canvas);
        if let Some(o) = &mut self.overlay {
            o.upload(queue, size.0, size.1, &over, &add);
            o.draw(enc, target);
        }
    }

    /// What an interactive loop calls once per rendered frame, after the scene: feeds the movies from the live sim and draws them over `view`.
    pub fn frame(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, view: &wgpu::TextureView, size: (u32, u32), sim: &crate::Sim, dt: f64) {
        if !self.update_sim(sim, dt.clamp(0.0, 0.1)) {
            return;
        }
        self.since += dt;
        self.frames += 1;
        let mut enc = device.create_command_encoder(&Default::default());
        if (self.since >= 1.0 / 30.0 && self.frames >= self.frames_between) || self.uploaded != size {
            self.since = 0.0;
            self.frames = 0;
            self.uploaded = size;
            self.draw(queue, &mut enc, view, size);
        } else if let Some(o) = &self.overlay {
            o.draw(&mut enc, view);
        }
        queue.submit([enc.finish()]);
    }
}
