//! The in-race HUD of the sandbox (docs/43): `Hud` race data into the `ss-hud` movies, drawn by the `ss-render` overlay pass.
use crate::archives::entry;
use crate::menu::ResidentSource;
use crate::race::Hud;
use ss_assets::ark::ArkSource;
use ss_gfx_formats::GfxFile;
use ss_frontend::screens::{load_bank, path};
use ss_hud::feed::{HudMovies, Labels, RaceHud, CHASE_QUICKRACE};
use ss_hud::{Canvas, FontLib, Options};
use ss_render::overlay::Overlay;

/// Infobar placement in the chase view, fitted on one original screenshot (docs/43 section 5): centre as fractions of the frame, scale in
/// movie pixels per 1600 pixels of frame height.
const CENTER: (f32, f32) = (0.5, 0.7753);
const SCALE: f32 = 1.76 / 1600.0;

pub struct HudLayer {
    movies: HudMovies,
    overlay: Overlay,
}

fn gfx(a: &dyn ArkSource, path: &str) -> Result<GfxFile, String> {
    GfxFile::parse(&entry(a, path).ok_or(format!("{path}: not in the archive"))?).map_err(|e| format!("{path}: {e}"))
}

impl HudLayer {
    pub fn new(device: &wgpu::Device, format: wgpu::TextureFormat, resident: &dyn ArkSource, labels: Labels) -> Result<HudLayer, String> {
        let lib = FontLib::new(&gfx(resident, "ui/fonts/gfxfontlib.gfx")?);
        let mut movies = HudMovies::new(&gfx(resident, "ui/hud/dialsinfo.gfx")?, &gfx(resident, "ui/hud/dialspower.gfx")?, &gfx(resident, "ui/hud/hud.gfx")?, &lib, labels, CHASE_QUICKRACE);
        let bank = load_bank(&ResidentSource(resident), [path::HUD]).ok_or("ui/hud/textures/hud.textures: unreadable")?;
        movies.attach_bitmaps(|stem| bank.get(stem).cloned());
        Ok(HudLayer { movies, overlay: Overlay::new(device, format) })
    }

    pub fn data(h: &Hud) -> RaceHud {
        RaceHud { position: h.position, racers: h.racers, lap: h.lap, laps: h.laps, ..RaceHud::default() }
    }

    /// Advances the movies by `dt` seconds with the race data of this frame.
    pub fn update(&mut self, h: &Hud, dt: f64) {
        self.movies.update(&Self::data(h), dt);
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
