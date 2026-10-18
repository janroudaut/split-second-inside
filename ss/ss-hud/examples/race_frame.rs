//! `race_frame <data dir> <out.png> <w> <h> [bg.rgba] [fx fy scale]`: the race HUD over a backdrop (offline check).
use ss_gfx_formats::GfxFile;
use ss_hud::feed::{CHASE_QUICKRACE, HudMovies, Labels, RaceHud};
use ss_hud::{Canvas, FontLib, Options};

fn load(p: String) -> GfxFile {
    GfxFile::parse(&std::fs::read(&p).unwrap_or_else(|e| panic!("{p}: {e}"))).expect("parse")
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let dir = &a[0];
    let (w, h): (usize, usize) = (a[2].parse().unwrap(), a[3].parse().unwrap());
    let lib = FontLib::new(&load(format!("{dir}/_unnamed/48533c4e.gfx")));
    let mut hud = HudMovies::new(
        &load(format!("{dir}/ui/hud/dialsinfo.gfx")),
        &load(format!("{dir}/ui/hud/dialspower.gfx")),
        &load(format!("{dir}/ui/hud/hud.gfx")),
        &lib,
        Labels::french(),
        CHASE_QUICKRACE,
    );
    let d = RaceHud {
        position: 8,
        racers: 8,
        lap: 1,
        laps: 3,
        power: [0.0; 3],
        action: std::env::var("ACTION").ok(),
        message: std::env::var("MSG").ok(),
    };
    for _ in 0..90 {
        hud.update(&d, 1.0 / 30.0);
    }
    let f: Vec<f32> = a.iter().skip(5).map(|x| x.parse().unwrap()).collect();
    let (fx, fy, s) = if f.len() == 3 {
        (f[0], f[1], f[2])
    } else {
        (0.5, 0.7753, h as f32 / 1600.0 * 1.76)
    };
    let info: [f32; 6] = [
        s,
        0.0,
        0.0,
        s,
        fx * w as f32 - 512.0 * s,
        fy * h as f32 - 256.0 * s,
    ];
    let ms = h as f32 / 720.0;
    let mut c = Canvas::new(w, h);
    let st = hud.render(
        &mut c,
        &info,
        &info,
        &[ms, 0.0, 0.0, ms, 0.0, 0.0],
        &Options {
            bitmap_placeholder: std::env::var_os("PLACEHOLDER").map(|_| [0.0, 0.8, 1.0, 0.25]),
        },
    );
    let mut px = vec![30u8; w * h * 4];
    if let Some(p) = a.get(4).filter(|p| p.as_str() != "-") {
        px = std::fs::read(p).unwrap();
    }
    c.resolve_onto(&mut px);
    std::fs::write(&a[1], ss_hud::png::encode(w as u32, h as u32, &px)).unwrap();
    println!("{st:?}");
}
