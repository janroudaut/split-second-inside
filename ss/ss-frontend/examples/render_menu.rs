//! `render_menu <resident dir> <out.png> title|main [selected] [lang] [seconds]`: offscreen render of a front-end screen at 1920 x 1080.
use ss_frontend::screens::{Assets, Language, MainMenu, Source, Title};
use ss_hud::{Canvas, png};

struct Dir(std::path::PathBuf);

impl Source for Dir {
    fn read(&self, p: &str) -> Option<Vec<u8>> {
        std::fs::read(self.0.join(p)).ok()
    }
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let src = Dir(a[0].clone().into());
    let lang = Language::from_lang(a.get(4).map_or(2, |s| s.parse().unwrap()));
    let secs: f64 = a.get(5).map_or(3.0, |s| s.parse().unwrap());
    let assets = Assets::load(&src, lang).expect("assets");
    let (w, h) = (1920, 1080);
    let mut c = Canvas::new(w, h);
    match a[2].as_str() {
        "title" => {
            let mut t = Title::new(&assets, &src).expect("title");
            for _ in 0..(secs * 30.0) as usize {
                t.advance(1.0 / 30.0);
            }
            t.draw(&mut c);
        }
        _ => {
            let mut m = MainMenu::new(&assets, &src).expect("menu");
            m.select(a.get(3).map_or(0, |s| s.parse().unwrap()));
            for _ in 0..(secs * 30.0) as usize {
                m.advance(1.0 / 30.0);
            }
            m.draw(&mut c);
            eprintln!("bank {} images, skipped {}; card bitmaps {} of {:?}", assets.bank.len(), assets.bank.skipped, m.cards[0].external_stems().len(), m.cards[0].external_stems());
        }
    }
    let mut px = vec![0u8; w * h * 4];
    for p in px.chunks_exact_mut(4) {
        p.copy_from_slice(&[10, 10, 18, 255]);
    }
    c.resolve_onto(&mut px);
    std::fs::write(&a[1], png::encode(w as u32, h as u32, &px)).unwrap();
}
