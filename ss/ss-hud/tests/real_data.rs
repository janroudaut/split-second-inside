//! Data tests on the extracted movies (`out/resident`, skipped when absent). `FIG` lines are read by `specs/checks/check_hud.py`.
use ss_gfx_formats::GfxFile;
use ss_gfx_vm::NodeKind;
use ss_hud::feed::{CHASE_QUICKRACE, HudMovies, Labels, RaceHud};
use ss_hud::{Canvas, FontLib, Options};

fn dir() -> Option<std::path::PathBuf> {
    let d = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../out/resident");
    d.join("ui/hud/dialsinfo.gfx").exists().then_some(d)
}

fn load(d: &std::path::Path, p: &str) -> GfxFile {
    GfxFile::parse(&std::fs::read(d.join(p)).expect("read")).expect("parse")
}

fn hud(d: &std::path::Path) -> HudMovies {
    let lib = FontLib::new(&load(d, "_unnamed/48533c4e.gfx"));
    HudMovies::new(
        &load(d, "ui/hud/dialsinfo.gfx"),
        &load(d, "ui/hud/dialspower.gfx"),
        &load(d, "ui/hud/hud.gfx"),
        &lib,
        Labels::french(),
        CHASE_QUICKRACE,
    )
}

fn race() -> RaceHud {
    RaceHud {
        position: 8,
        racers: 8,
        lap: 1,
        laps: 3,
        ..RaceHud::default()
    }
}

#[test]
fn the_infobar_shows_the_race_data() {
    let Some(d) = dir() else { return };
    let mut h = hud(&d);
    for _ in 0..90 {
        h.update(&race(), 1.0 / 30.0);
    }
    let texts: Vec<String> = h
        .info
        .vm
        .render_nodes()
        .into_iter()
        .filter_map(|n| {
            if let NodeKind::Text { text, .. } = n.kind {
                Some(text)
            } else {
                None
            }
        })
        .filter(|t| !t.is_empty())
        .collect();
    for want in ["8", "E", "/", "TR", "1", "3"] {
        assert!(texts.iter().any(|t| t == want), "{want} in {texts:?}");
    }
    println!("FIG hud.info_texts={}", texts.len());
}

#[test]
fn fonts_resolve_and_the_picture_is_not_empty() {
    let Some(d) = dir() else { return };
    let mut h = hud(&d);
    for _ in 0..90 {
        h.update(&race(), 1.0 / 30.0);
    }
    let (w, hh) = (2560usize, 1600usize);
    let s = 1.76f32;
    let info = [
        s,
        0.0,
        0.0,
        s,
        0.5 * w as f32 - 512.0 * s,
        0.7753 * hh as f32 - 256.0 * s,
    ];
    let mut c = Canvas::new(w, hh);
    let st = h.render(
        &mut c,
        &info,
        &info,
        &[2.0, 0.0, 0.0, 2.0, 0.0, 0.0],
        &Options::default(),
    );
    let mut px = vec![30u8; w * hh * 4];
    c.resolve_onto(&mut px);
    assert_eq!(st.missing_glyphs, 0);
    let (mut x0, mut x1, mut y0, mut y1) = (usize::MAX, 0, usize::MAX, 0);
    for y in 1200..1320 {
        for x in 950..1030 {
            let p = &px[(y * w + x) * 4..];
            if p[0].min(p[1]).min(p[2]) > 235 {
                (x0, x1, y0, y1) = (x0.min(x), x1.max(x), y0.min(y), y1.max(y));
            }
        }
    }
    println!(
        "FIG hud.missing_glyphs={} hud.bitmap_fills={} hud.core_x0={x0} hud.core_x1={x1} hud.core_y0={y0} hud.core_y1={y1}",
        st.missing_glyphs, st.bitmap_fills
    );
    assert!(x1 > x0 && y1 > y0);
}

#[test]
fn glow_filters_are_applied() {
    let Some(d) = dir() else { return };
    let mut h = hud(&d);
    for _ in 0..90 {
        h.update(&race(), 1.0 / 30.0);
    }
    let filtered = h
        .info
        .vm
        .render_nodes()
        .iter()
        .filter(|n| !n.filters.is_empty())
        .count();
    println!("FIG hud.filtered_nodes={filtered}");
    assert!(filtered > 0);
}

#[test]
fn the_power_bar_ring_draws_segments() {
    let Some(d) = dir() else { return };
    let mut h = hud(&d);
    let mut r = race();
    r.power = [100.0, 60.0, 0.0];
    for _ in 0..90 {
        h.update(&r, 1.0 / 30.0);
    }
    let mut c = Canvas::new(768, 384);
    let st = h.power.render(
        &mut c,
        &[1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
        &Options {
            bitmap_placeholder: Some([0.0, 0.8, 1.0, 0.25]),
        },
    );
    let lit = c.over.iter().filter(|p| p[3] > 0.05).count();
    println!(
        "FIG hud.power_bitmap_fills={} hud.power_lit_px={lit}",
        st.bitmap_fills
    );
    assert!(lit > 1000);
}

fn texts(m: &ss_hud::Movie) -> Vec<String> {
    m.vm.render_nodes().into_iter().filter_map(|n| if let NodeKind::Text { text, .. } = n.kind { Some(text) } else { None }).filter(|t| !t.is_empty()).collect()
}

#[test]
fn the_elimination_layout_hides_the_lap_and_the_countdown_shows_the_whole_seconds() {
    let Some(d) = dir() else { return };
    let lib = FontLib::new(&load(&d, "_unnamed/48533c4e.gfx"));
    let mut h = HudMovies::new(&load(&d, "ui/hud/dialsinfo.gfx"), &load(&d, "ui/hud/dialspower.gfx"), &load(&d, "ui/hud/hud.gfx"), &lib, Labels::french(), ss_hud::feed::CHASE_ELIMINATION);
    h.attach_overlay(&load(&d, "ui/hud/timeroverlay.gfx"), &lib);
    for r in [-1.0, 25.3, 25.2, 9.5] {
        h.set_countdown("ELIMINATION IN", r);
        h.update(&race(), 1.0 / 30.0);
    }
    for _ in 0..90 {
        h.update(&race(), 1.0 / 30.0);
    }
    let info = texts(&h.info);
    assert!(!info.iter().any(|t| t == "TR"), "no lap label: {info:?}");
    assert!(info.iter().any(|t| t == "8"), "the position stays: {info:?}");
    let top = h.overlay_texts();
    assert!(top.iter().any(|t| t == "10"), "ceil(9.5) is shown: {top:?}");
    let mut g = HudMovies::new(&load(&d, "ui/hud/dialsinfo.gfx"), &load(&d, "ui/hud/dialspower.gfx"), &load(&d, "ui/hud/hud.gfx"), &lib, Labels::french(), ss_hud::feed::CHASE_ELIMINATION);
    g.attach_overlay(&load(&d, "ui/hud/timeroverlay.gfx"), &lib);
    g.set_countdown("ELIMINATION IN", 25.3);
    g.update(&race(), 1.0 / 30.0);
    assert!(g.overlay_texts().iter().any(|t| t == "26"), "ceil(25.3) comes from the call, the movie's own texts do not hold it: {:?}", g.overlay_texts());
    println!("FIG hud.countdown_texts={top:?}");
}

#[test]
fn the_time_trial_layout_shows_the_target_time_and_no_power_bar() {
    let Some(d) = dir() else { return };
    let lib = FontLib::new(&load(&d, "_unnamed/48533c4e.gfx"));
    let mut h = HudMovies::new(&load(&d, "ui/hud/dialsinfo.gfx"), &load(&d, "ui/hud/dialspower.gfx"), &load(&d, "ui/hud/hud.gfx"), &lib, Labels::french(), ss_hud::feed::CHASE_TIME_TRIAL);
    h.set_target_time("01:54.00");
    for _ in 0..90 {
        h.update(&race(), 1.0 / 30.0);
    }
    let info = texts(&h.info);
    assert!(info.iter().any(|t| t == "01:54.00"), "{info:?}");
    assert!(!info.iter().any(|t| t == "TR"));
}

#[test]
fn the_time_trial_timer_shows_the_race_time() {
    let Some(d) = dir() else { return };
    let lib = FontLib::new(&load(&d, "_unnamed/48533c4e.gfx"));
    let mut h = HudMovies::new(&load(&d, "ui/hud/dialsinfo.gfx"), &load(&d, "ui/hud/dialspower.gfx"), &load(&d, "ui/hud/hud.gfx"), &lib, Labels::french(), ss_hud::feed::CHASE_TIME_TRIAL);
    h.set_race_time(83.47);
    for _ in 0..90 {
        h.update(&race(), 1.0 / 30.0);
    }
    let info = texts(&h.info);
    println!("FIG hud.timer_texts={info:?}");
    for want in ["23", "47"] {
        assert!(info.iter().any(|t| t == want), "{want} in {info:?}");
    }
}
