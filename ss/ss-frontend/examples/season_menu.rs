//! `season_menu <resident dir> <out prefix> [original.sav]`: the season screens of a fresh (or imported) profile, one PNG per step.
use ss_career::data::{car_ids, Catalog, Season};
use ss_career::original::{import, Names};
use ss_career::{Career, Profile};
use ss_frontend::flow::Key;
use ss_frontend::menu::{Menu, MenuData};
use ss_frontend::screens::{Language, Source};
use ss_hud::{png, Canvas};
use ss_settings::{Env, MemoryStorage, Settings};

struct Dir(std::path::PathBuf);

impl Source for Dir {
    fn read(&self, p: &str) -> Option<Vec<u8>> {
        std::fs::read(self.0.join(p)).ok()
    }
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let dir = Dir(a[0].clone().into());
    let text = |p: &str| String::from_utf8_lossy(&dir.read(p).expect(p)).into_owned();
    let cars = car_ids(&text("vehicles/vehicledatabase.xml"));
    let catalog = Catalog::parse(&text("ui/logic/trackfiltration.xml"));
    let profile = match a.get(2) {
        Some(f) => {
            let imp = import(&std::fs::read(f).unwrap(), &Names::from_catalog(&catalog, &cars)).unwrap();
            imp.warnings.iter().for_each(|w| eprintln!("import: {w}"));
            imp.profile
        }
        None => Profile::named("Player"),
    };
    let career = Career::new(Season::parse(&text("ui/logic/season.xml")), profile);
    println!("credits {} points {} cars {:?}", career.total_credits(), career.total_points(), career.unlocked_cars());
    let data = MenuData {
        modes: vec!["TEXT_GAMEMODE_NAME_RACE".into()],
        tracks: ["downtown", "docks", "airport_test_03", "powerplant", "graveyard"].map(|t| (t.to_string(), t.to_uppercase())).to_vec(),
        cars: cars.iter().map(|c| (c.to_ascii_lowercase(), c.replace('_', " ").to_uppercase())).collect(),
        ..Default::default()
    };
    let mut m = Menu::new(&dir, Language::from_lang(1), data, Settings::default(), Env::default(), Box::new(MemoryStorage::default())).expect("menu");
    m.attach_career(&dir, career, Box::new(MemoryStorage::default())).expect("career");
    let steps: [(&str, &[Key]); 4] = [("main", &[Key::Accept, Key::Accept]), ("episode", &[Key::Accept]), ("event", &[Key::Accept]), ("vehicle", &[Key::Accept])];
    for (name, keys) in steps {
        for &k in keys {
            m.key(k);
        }
        for _ in 0..45 {
            m.update(1.0 / 30.0);
        }
        let mut c = Canvas::new(1280, 720);
        m.draw(&mut c);
        let mut px: Vec<u8> = [10u8, 10, 18, 255].repeat(1280 * 720);
        c.resolve_onto(&mut px);
        std::fs::write(format!("{}_{name}.png", a[1]), png::encode(1280, 720, &px)).unwrap();
        println!("{name}: stage {:?} selection {:?}", m.flow.stage, m.selection());
    }
}
