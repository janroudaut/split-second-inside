//! `race_hud <resident dir> <out.png> <w> <h> [bg.rgba]`: the race HUD with the bitmaps of the HUD banks, over a flat or given backdrop.
use ss_frontend::screens::{load_bank, path, Source};
use ss_gfx_formats::GfxFile;
use ss_hud::feed::{HudMovies, Labels, RaceHud, CHASE_QUICKRACE};
use ss_hud::{png, Canvas, FontLib, Options};

struct Dir(std::path::PathBuf);

impl Source for Dir {
    fn read(&self, p: &str) -> Option<Vec<u8>> {
        std::fs::read(self.0.join(p)).ok()
    }
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let src = Dir(a[0].clone().into());
    let (w, h): (usize, usize) = (a[2].parse().unwrap(), a[3].parse().unwrap());
    let gfx = |p: &str| GfxFile::parse(&src.read(p).unwrap_or_else(|| panic!("{p}"))).expect("parse");
    let lib = FontLib::new(&gfx(path::FONT_LIB));
    let mut hud = HudMovies::new(&gfx("ui/hud/dialsinfo.gfx"), &gfx("ui/hud/dialspower.gfx"), &gfx("ui/hud/hud.gfx"), &lib, Labels::french(), CHASE_QUICKRACE);
    let bank = load_bank(&src, [path::HUD]).expect("bank");
    let bound = hud.attach_bitmaps(|s| bank.get(s).cloned());
    let d = RaceHud { position: 8, racers: 8, lap: 1, laps: 3, power: [0.0; 3], action: std::env::var("ACTION").ok(), message: std::env::var("MSG").ok() };
    for _ in 0..90 {
        hud.update(&d, 1.0 / 30.0);
    }
    let s = h as f32 / 1600.0 * 1.76;
    let info = [s, 0.0, 0.0, s, 0.5 * w as f32 - 512.0 * s, 0.7753 * h as f32 - 256.0 * s];
    let ms = h as f32 / 720.0;
    let mut c = Canvas::new(w, h);
    let st = hud.render(&mut c, &info, &info, &[ms, 0.0, 0.0, ms, 0.0, 0.0], &Options::default());
    let mut px = vec![30u8; w * h * 4];
    if let Some(p) = a.get(4) {
        px = std::fs::read(p).unwrap();
    }
    c.resolve_onto(&mut px);
    std::fs::write(&a[1], png::encode(w as u32, h as u32, &px)).unwrap();
    println!("bank {} images, {bound} bitmaps bound, {st:?}", bank.len());
}
