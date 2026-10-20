//! Data tests on the extracted `resident.ark` (`out/resident`, skipped when absent).
use ss_frontend::screens::{Assets, Language, MainMenu, Source, Title};
use ss_gfx_vm::Arg;
use ss_hud::Canvas;

struct Dir(std::path::PathBuf);

impl Source for Dir {
    fn read(&self, p: &str) -> Option<Vec<u8>> {
        std::fs::read(self.0.join(p)).ok()
    }
}

fn dir() -> Option<Dir> {
    let d = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../out/resident");
    d.join("ui/hud/dialsinfo.gfx").exists().then(|| Dir(d))
}

#[test]
fn every_language_resolves_the_menu_keys() {
    let Some(src) = dir() else { return };
    let expect = [
        (Language::French, "TEXT_BACK", "RETOUR"),
        (Language::French, "TEXT_SELECT", "SÉLECT."),
        (Language::French, "TEXT_MAIN_MENU", "MENU PRINCIPAL"),
        (Language::French, "TEXT_PRESS_START", "APPUIE SUR ENTRÉE POUR DÉMARRER"),
        (Language::English, "TEXT_BACK", "BACK"),
        (Language::English, "TEXT_QUICKPLAY", "QUICK PLAY"),
        (Language::Spanish, "TEXT_BACK", "VOLVER"),
        (Language::German, "TEXT_BACK", "ZURÜCK"),
        (Language::Italian, "TEXT_BACK", "TORNA"),
    ];
    for (lang, key, want) in expect {
        let a = Assets::load(&src, lang).expect("assets");
        assert_eq!(a.dict.get(key), Some(want), "{lang:?} {key}");
    }
}

#[test]
fn ordinal_and_lap_labels_match_the_screenshots() {
    let Some(src) = dir() else { return };
    let a = Assets::load(&src, Language::French).unwrap();
    assert_eq!(a.dict.get("TEXT_LAP"), Some("TR"));
    assert_eq!(a.dict.get("TEXT_POSITION_1_SUFFIX"), Some("ER"));
    assert_eq!(a.dict.get("TEXT_POSITION_2_SUFFIX"), Some("E"));
    assert_eq!(a.dict.get("TEXT_DRIFT"), Some("DÉRAPAGE"));
}

#[test]
fn the_front_end_bank_has_real_pixels() {
    let Some(src) = dir() else { return };
    let a = Assets::load(&src, Language::English).unwrap();
    let b = a.bank.get("FE_cornerBracketSmall").expect("bracket");
    assert_eq!((b.w, b.h), (64, 64));
    assert!(b.rgba.iter().any(|&v| v != 0));
    assert!(a.bank.len() > 150);
}

#[test]
fn the_streamtex_files_give_the_doubled_banks_their_full_images() {
    use ss_assets::texture::Sxet;
    let Some(src) = dir() else { return };
    for (sxet, stream) in std::iter::once(ss_frontend::screens::path::HUD).chain(ss_frontend::screens::path::INGAME) {
        let bytes = src.read(sxet).unwrap();
        let sx = Sxet::parse(&bytes).unwrap();
        assert!(sx.has_streamtex_halves(), "{sxet}");
        let bank = ss_frontend::screens::load_bank(&src, [(sxet, stream)]).unwrap();
        let n = sx.entries.len() / 2;
        let wide = (0..n).filter(|&j| sx.entries[j + n].width * sx.entries[j + n].height > 1 && sx.entries[j + n].faces == 1).count();
        assert_eq!(bank.len(), wide, "{sxet}: {n} entries");
    }
    let hud = ss_frontend::screens::load_bank(&src, [ss_frontend::screens::path::HUD]).unwrap();
    assert_eq!(hud.len(), 116);
    let b = hud.get("Dials_Info_Brackets").unwrap();
    assert_eq!((b.w, b.h), (128, 128));
    assert!(b.rgba.chunks_exact(4).any(|p| p[3] > 200));
}

#[test]
fn text_metrics_reach_the_movie() {
    let Some(src) = dir() else { return };
    let a = Assets::load(&src, Language::French).unwrap();
    let mut m = a.movie(&src, ss_frontend::screens::path::MEDIA_MODULE).unwrap();
    let _ = m.vm.invoke("SetActive", &[Arg::str("SAISON"), Arg::Bool(true)]);
    m.advance(0.5);
    let t = "mc_MMText.mc_moduleTextAnim.mc_moduleText.txt";
    let w = |m: &ss_hud::Movie, p: &str| match m.vm.get_path(&format!("{t}.{p}")) {
        Some(Arg::Num(n)) => n,
        o => panic!("{p}: {o:?}"),
    };
    let long = w(&m, "textWidth");
    assert!(w(&m, "textHeight") > 5.0);
    let _ = m.vm.invoke("SetActive", &[Arg::str("SAISON SAISON"), Arg::Bool(true)]);
    let longer = w(&m, "textWidth");
    assert!(long > 20.0 && longer > 1.5 * long, "{long} {longer}");
    match m.vm.get_path("Glow._width") {
        Some(Arg::Num(n)) => assert!(n > 10.0, "Glow._width {n}"),
        o => panic!("{o:?}"),
    }
}

#[test]
fn title_and_main_menu_draw_the_localised_strings() {
    let Some(src) = dir() else { return };
    let a = Assets::load(&src, Language::French).unwrap();
    let mut t = Title::new(&a, &src).unwrap();
    t.advance(1.0);
    let mut c = Canvas::new(960, 540);
    t.draw(&mut c);
    let lit = |c: &Canvas| c.over.iter().filter(|p| p[3] > 0.5).count();
    assert!(lit(&c) > 500, "press start text drawn");
    let mut m = MainMenu::new(&a, &src, &ss_frontend::screens::ORIGINAL_CARDS).unwrap();
    m.advance(1.5);
    let mut c2 = Canvas::new(960, 540);
    m.draw(&mut c2);
    assert!(lit(&c2) > 2000, "menu drawn");
}

#[test]
fn the_menu_walks_from_the_title_to_a_race_and_saves_settings() {
    use ss_frontend::flow::{Key, Stage};
    use ss_frontend::menu::{Menu, MenuData};
    use ss_settings::{Env, MemoryStorage, Settings, Storage};
    use std::{cell::RefCell, rc::Rc};

    struct Shared(Rc<RefCell<MemoryStorage>>);
    impl Storage for Shared {
        fn load(&self) -> Option<String> {
            self.0.borrow().load()
        }
        fn store(&mut self, t: &str) -> Result<(), String> {
            self.0.borrow_mut().store(t)
        }
    }

    let Some(src) = dir() else { return };
    let data = MenuData {
        modes: vec!["TEXT_GAMEMODE_NAME_RACE".into()],
        tracks: vec![("downtown".into(), "DOWNTOWN".into()), ("docks".into(), "DOCKS".into())],
        cars: vec![("a".into(), "A".into())],
        ..Default::default()
    };
    let store = Rc::new(RefCell::new(MemoryStorage::default()));
    let mut m = Menu::new(&src, Language::French, data, Settings::default(), Env::default(), Box::new(Shared(store.clone()))).unwrap();
    for k in [Key::Accept, Key::Down, Key::Accept, Key::Right, Key::Back] {
        m.key(k);
        m.update(0.1);
    }
    assert_eq!(m.flow.stage, Stage::MainMenu);
    let text = store.borrow().load().expect("settings stored when the screen closed");
    assert!(text.contains("[display]"), "{text}");
    for k in [Key::Up, Key::Accept, Key::Accept, Key::Down, Key::Accept, Key::Accept] {
        m.key(k);
    }
    let s = m.selection().expect("race");
    assert_eq!((s.track.as_str(), s.car.as_str()), ("docks", "a"));
    assert!(m.warnings.is_empty());
}
