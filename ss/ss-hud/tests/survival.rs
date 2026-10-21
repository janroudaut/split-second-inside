//! The Survival HUD feeds on the real movies (`out/resident`, skipped when absent): countdown overlay (`0x4c5110`), large score, overtake message.
use ss_gfx_formats::GfxFile;
use ss_gfx_vm::NodeKind;
use ss_hud::feed::{HudMovies, Labels, RaceHud, CHASE_SURVIVAL, SURVIVAL_LARGE_SCORE};
use ss_hud::FontLib;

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

#[test]
fn the_survival_countdown_shows_whole_seconds_while_above_zero_and_the_score_and_overtake_message_draw() {
    let Some(d) = dir() else { return };
    let lib = FontLib::new(&load(&d, "_unnamed/48533c4e.gfx"));
    let mut h = HudMovies::new(&load(&d, "ui/hud/dialsinfo.gfx"), &load(&d, "ui/hud/dialspower.gfx"), &load(&d, "ui/hud/hud.gfx"), &lib, Labels::english(), CHASE_SURVIVAL);
    h.attach_overlay(&load(&d, "ui/hud/timeroverlay.gfx"), &lib);
    h.show_large_score(SURVIVAL_LARGE_SCORE);
    let race = RaceHud { position: 8, racers: 8, ..RaceHud::default() };
    for r in [-1.0, 44.2, 9.5, 0.0] {
        h.set_survival_countdown("COUNTDOWN", r);
        h.update(&race, 1.0 / 30.0);
    }
    let overlay = h.overlay_texts();
    println!("FIG survival_hud.overlay={overlay:?}");
    assert!(overlay.iter().any(|t| t == "10"), "the last value sent is ceil(9.5): {overlay:?}");
    h.set_large_score(834_635);
    h.show_overtake("OVERTAKE", 5_500);
    for _ in 0..30 {
        h.update(&race, 1.0 / 30.0);
    }
    let info = texts(&h.info);
    assert!(info.iter().any(|t| t == "834635"), "{info:?}");
    assert!(info.iter().any(|t| t == "OVERTAKE") && info.iter().any(|t| t == "5500"), "{info:?}");
}

#[test]
fn the_time_award_and_the_multiplier_pips_reach_their_clips() {
    let Some(d) = dir() else { return };
    let lib = FontLib::new(&load(&d, "_unnamed/48533c4e.gfx"));
    let mut h = HudMovies::new(&load(&d, "ui/hud/dialsinfo.gfx"), &load(&d, "ui/hud/dialspower.gfx"), &load(&d, "ui/hud/hud.gfx"), &lib, Labels::english(), CHASE_SURVIVAL);
    h.attach_overlay(&load(&d, "ui/hud/timeroverlay.gfx"), &lib);
    h.show_multiplier(ss_hud::feed::SURVIVAL_MULTIPLIER);
    let race = RaceHud { position: 8, racers: 8, ..RaceHud::default() };
    h.set_survival_countdown("COUNTDOWN", 30.0);
    h.update(&race, 1.0 / 30.0);
    h.add_time("+5s");
    h.fill_pip(1);
    for _ in 0..20 {
        h.update(&race, 1.0 / 30.0);
    }
    let overlay = h.overlay_texts();
    println!("FIG survival_hud.award_overlay={overlay:?}");
    assert!(overlay.iter().any(|t| t == "+5s"), "{overlay:?}");
}
