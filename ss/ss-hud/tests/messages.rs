//! The 2D message element on the real `hud.gfx` (`out/resident`, skipped when absent): `ShowNewMessage` draws its text and `Message2DAnimOut` takes it away.
use ss_gfx_formats::GfxFile;
use ss_gfx_vm::NodeKind;
use ss_hud::feed::{HudMovies, Labels, RaceHud, CHASE_QUICKRACE};
use ss_hud::messages::{id, Tone};
use ss_hud::{Canvas, FontLib, Options};

fn dir() -> Option<std::path::PathBuf> {
    let d = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../out/resident");
    d.join("ui/hud/dialsinfo.gfx").exists().then_some(d)
}

fn load(d: &std::path::Path, p: &str) -> GfxFile {
    GfxFile::parse(&std::fs::read(d.join(p)).expect("read")).expect("parse")
}

fn texts(m: &ss_hud::Movie) -> Vec<String> {
    m.vm.render_nodes().into_iter().filter_map(|n| if let NodeKind::Text { text, .. } = n.kind { Some(text) } else { None }).filter(|t| !t.is_empty()).collect()
}

fn lit(h: &HudMovies, w: usize, hh: usize) -> usize {
    let mut c = Canvas::new(w, hh);
    let ms = hh as f32 / 720.0;
    h.message.render(&mut c, &[ms, 0.0, 0.0, ms, 0.0, 0.0], &Options::default());
    let mut bg = vec![30u8; w * hh * 4];
    c.resolve_onto(&mut bg);
    if let Ok(dir) = std::env::var("HUD_OUT") {
        let n = std::fs::read_dir(&dir).map_or(0, |r| r.count());
        std::fs::write(format!("{dir}/m{n:02}.png"), ss_hud::png::encode(w as u32, hh as u32, &bg)).unwrap();
    }
    bg.chunks_exact(4).filter(|p| p[0] > 60 || p[1] > 60 || p[2] > 60).count()
}

#[test]
fn a_posted_message_draws_its_text_then_leaves() {
    let Some(d) = dir() else { return };
    let lib = FontLib::new(&load(&d, "_unnamed/48533c4e.gfx"));
    let mut h = HudMovies::new(&load(&d, "ui/hud/dialsinfo.gfx"), &load(&d, "ui/hud/dialspower.gfx"), &load(&d, "ui/hud/hud.gfx"), &lib, Labels::french(), CHASE_QUICKRACE);
    let race = RaceHud { position: 8, racers: 8, ..RaceHud::default() };
    h.update(&race, 1.0 / 30.0);
    let before = lit(&h, 1280, 720);
    let text = "\u{c0} 5.3s DE LA 7E PLACE";
    h.post_message(id::SECONDS_TO_PLACE, text, Tone::Negative);
    let mut peak = 0;
    let mut series = Vec::new();
    for k in 1..=90 {
        h.update(&race, 1.0 / 30.0);
        if k % 10 == 0 {
            let n = lit(&h, 1280, 720);
            peak = peak.max(n);
            series.push((k, n));
        }
    }
    let shown = texts(&h.message);
    println!("FIG messages.lit_before={before} series(frame,lit)={series:?}");
    assert!(shown.iter().any(|t| t.contains("5.3s")), "{shown:?}");
    assert!(peak > 1500, "the message draws: {series:?}");
    assert!(series.last().unwrap().1 < peak / 10, "and leaves after its second: {series:?}");
}
