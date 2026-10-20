//! The in-race HUD of the sandbox (docs/43): `Hud` race data into the `ss-hud` movies, drawn by the `ss-render` overlay pass.
use crate::archives::entry;
use crate::menu::ResidentSource;
use crate::race::Hud;
use ss_assets::ark::ArkSource;
use ss_gfx_formats::GfxFile;
use ss_frontend::dict::Dict;
use ss_frontend::screens::{load_bank, path, Language};
use std::rc::Rc;
use ss_hud::feed::{HudMovies, Labels, Layout, RaceHud, CHASE_ELIMINATION, CHASE_QUICKRACE, CHASE_TIME_TRIAL};
use ss_hud::{Canvas, FontLib, Options};
use ss_render::overlay::Overlay;

/// Infobar placement in the chase view, fitted on one original screenshot (docs/43 section 5): centre as fractions of the frame, scale in
/// movie pixels per 1600 pixels of frame height.
const CENTER: (f32, f32) = (0.5, 0.7753);
const SCALE: f32 = 1.76 / 1600.0;

pub struct HudLayer {
    movies: HudMovies,
    overlay: Overlay,
    layout: Layout,
    /// `TEXT_ELIMINATION_IN` in the language of the string table; set when the countdown overlay is loaded.
    countdown: Option<String>,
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
        let layout = layout_of(game_mode);
        let elimination = game_mode.and_then(ss_modes::Kind::of_season_mode) == Some(ss_modes::Kind::Elimination);
        let lib = FontLib::new(&gfx(resident, "ui/fonts/gfxfontlib.gfx")?);
        let mut movies = HudMovies::new(&gfx(resident, "ui/hud/dialsinfo.gfx")?, &gfx(resident, "ui/hud/dialspower.gfx")?, &gfx(resident, "ui/hud/hud.gfx")?, &lib, labels, layout);
        let bank = load_bank(&ResidentSource(resident), [path::HUD]).ok_or("ui/hud/textures/hud.textures: unreadable")?;
        let mut countdown = None;
        if elimination || layout.target_time.is_some() {
            let dict = Rc::new(Dict::parse(entry(resident, lang.dict_path()).ok_or("no string table")?).ok_or("string table")?);
            if elimination {
                countdown = Some(dict.text("TEXT_ELIMINATION_IN").to_string());
                movies.attach_overlay(&gfx(resident, "ui/hud/timeroverlay.gfx")?, &lib);
            }
            movies.set_localizer(Rc::new(move |k| dict.get(k).map(str::to_string)));
        }
        movies.attach_bitmaps(|stem| bank.get(stem).cloned());
        Ok(HudLayer { movies, overlay: Overlay::new(device, format), layout, countdown })
    }

    pub fn data(h: &Hud) -> RaceHud {
        RaceHud { position: h.position, racers: h.racers, lap: h.lap, laps: h.laps, ..RaceHud::default() }
    }

    /// Advances the movies by `dt` seconds with the race data of this frame.
    pub fn update(&mut self, h: &Hud, dt: f64) {
        self.movies.update(&Self::data(h), dt);
    }

    /// [`HudLayer::update`] plus the mode's elements: the Elimination countdown and the time to beat of a Time Trial (`time_trial[1]`).
    pub fn update_sim(&mut self, sim: &crate::Sim, dt: f64) {
        let Some(h) = sim.hud() else { return };
        self.update(&h, dt);
        if let (Some(label), Some(mode)) = (&self.countdown, &sim.elimination) {
            self.movies.set_countdown(label, mode.elim.racers[0].remaining);
        }
        if self.layout.timer.is_some() {
            self.movies.set_race_time(h.race_time);
        }
        if let (Some(_), Some(t)) = (self.layout.target_time, &sim.time_trial) {
            self.movies.set_target_time(&clock(t[1]));
        }
    }

    /// Rasterises the movies at `size` and draws them over `target`.
    pub fn draw(&mut self, queue: &wgpu::Queue, enc: &mut wgpu::CommandEncoder, target: &wgpu::TextureView, size: (u32, u32)) {
        let (w, h) = (size.0 as usize, size.1 as usize);
        let s = SCALE * size.1 as f32;
        let info = [s, 0.0, 0.0, s, CENTER.0 * w as f32 - 512.0 * s, CENTER.1 * h as f32 - 256.0 * s];
        let ms = size.1 as f32 / 720.0;
        let mut canvas = Canvas::new(w, h);
        self.movies.render(&mut canvas, &info, &info, &[ms, 0.0, 0.0, ms, 0.0, 0.0], &Options::default());
        let (over, add) = canvas.to_overlay();
        self.overlay.upload(queue, size.0, size.1, &over, &add);
        self.overlay.draw(enc, target);
    }
}
