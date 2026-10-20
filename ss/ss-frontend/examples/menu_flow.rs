//! `menu_flow <resident dir> <out prefix> [lang]`: drives the menu through title, main menu, quick play, settings and writes one PNG per step.
use ss_frontend::flow::Key;
use ss_frontend::menu::{Menu, MenuData};
use ss_frontend::screens::{Language, Source};
use ss_hud::{Canvas, png};
use ss_settings::{Env, MemoryStorage, PadInfo, Settings};

struct Dir(std::path::PathBuf);

impl Source for Dir {
    fn read(&self, p: &str) -> Option<Vec<u8>> {
        std::fs::read(self.0.join(p)).ok()
    }
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let data = MenuData {
        modes: vec!["TEXT_GAMEMODE_NAME_RACE".into(), "TEXT_GAMEMODE_NAME_CHAMPRACE".into()],
        tracks: ["downtown", "docks", "airport", "powerplant", "graveyard"].map(|t| (t.to_string(), t.to_uppercase())).to_vec(),
        cars: ["ryback_brawler", "ryback_thunder", "hanzo_gsx"].map(|t| (t.to_string(), t.replace('_', " ").to_uppercase())).to_vec(),
        ..Default::default()
    };
    let env = Env {
        resolutions: vec![(1280, 720), (1920, 1080), (2560, 1440)],
        pads: vec![PadInfo { id: 0, name: "Xbox 360 Controller".into(), vendor: 0x45e, product: 0x28e, standard: true }],
        ..Env::default()
    };
    let lang = Language::from_lang(a.get(2).map_or(2, |s| s.parse().unwrap()));
    let mut m = Menu::new(&Dir(a[0].clone().into()), lang, data, Settings::default(), env, Box::new(MemoryStorage::default())).expect("menu");
    let (w, h) = (1280, 720);
    let steps: [(&str, &[Key]); 8] = [
        ("title", &[]),
        ("main", &[Key::Accept]),
        ("mode", &[Key::Accept]),
        ("track", &[Key::Accept]),
        ("vehicle", &[Key::Accept, Key::Down]),
        ("main2", &[Key::Back, Key::Back, Key::Back, Key::Down]),
        ("settings", &[Key::Accept, Key::Down, Key::Down, Key::Right]),
        ("race", &[Key::Back, Key::Up, Key::Accept, Key::Accept, Key::Accept, Key::Accept]),
    ];
    for (name, keys) in steps {
        for &k in keys {
            m.key(k);
        }
        for _ in 0..45 {
            m.update(1.0 / 30.0);
        }
        let t = std::time::Instant::now();
        let mut c = Canvas::new(w, h);
        m.draw(&mut c);
        eprintln!("{name}: draw {:.1} ms", t.elapsed().as_secs_f64() * 1e3);
        let mut px: Vec<u8> = [10u8, 10, 18, 255].repeat(w * h);
        c.resolve_onto(&mut px);
        std::fs::write(format!("{}_{name}.png", a[1]), png::encode(w as u32, h as u32, &px)).unwrap();
        println!("{name}: stage {:?} selection {:?}", m.flow.stage, m.selection());
    }
}
