//! `render_hud <movie.gfx> <script> <out_prefix> [--lib gfxfontlib.gfx] [--bg w h file.rgba] [--size w h] [--scale s] [--at x y]`
//! Script lines: `call Name args...` (numbers, quoted strings, true/false), `tick N`, `shot name`.
use ss_gfx_formats::GfxFile;
use ss_gfx_vm::Arg;
use ss_hud::{Canvas, FontLib, Movie, Options};

fn arg(tok: &str) -> Arg {
    match tok {
        "true" => Arg::Bool(true),
        "false" => Arg::Bool(false),
        t if t.starts_with('"') => Arg::Str(t.trim_matches('"').to_string()),
        t => t.parse::<f64>().map_or(Arg::Str(t.into()), Arg::Num),
    }
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let opt = |k: &str, n: usize| {
        a.iter()
            .position(|x| x == k)
            .map(|i| a[i + 1..i + 1 + n].to_vec())
    };
    let lib = FontLib::new(
        &GfxFile::parse(
            &std::fs::read(
                opt("--lib", 1).map_or("out/resident/_unnamed/48533c4e.gfx".into(), |v| {
                    v[0].clone()
                }),
            )
            .expect("lib"),
        )
        .expect("parse lib"),
    );
    let file = GfxFile::parse(&std::fs::read(&a[0]).expect("movie")).expect("parse");
    let mut m = Movie::new(&file, &lib);
    let (w, h) = opt("--size", 2).map_or((m.stage.0 as usize, m.stage.1 as usize), |v| {
        (v[0].parse().unwrap(), v[1].parse().unwrap())
    });
    let scale: f32 = opt("--scale", 1).map_or(1.0, |v| v[0].parse().unwrap());
    let (ox, oy): (f32, f32) = opt("--at", 2).map_or((0.0, 0.0), |v| {
        (v[0].parse().unwrap(), v[1].parse().unwrap())
    });
    let bg = opt("--bg", 3).map(|v| {
        (
            v[0].parse::<usize>().unwrap(),
            v[1].parse::<usize>().unwrap(),
            std::fs::read(&v[2]).unwrap(),
        )
    });
    for line in std::fs::read_to_string(&a[1]).unwrap().lines() {
        let t: Vec<&str> = line.split_whitespace().collect();
        match t.first().copied() {
            Some("call") => {
                let args: Vec<Arg> = t[2..].iter().map(|x| arg(x)).collect();
                if let Err(e) = m.vm.invoke(t[1], &args) {
                    eprintln!("call {}: {e}", t[1]);
                }
            }
            Some("tick") => {
                for _ in 0..t[1].parse::<u32>().unwrap() {
                    m.vm.tick();
                }
            }
            Some("shot") => {
                let mut c = Canvas::new(w, h);
                let stats = m.render(
                    &mut c,
                    &[scale, 0.0, 0.0, scale, ox, oy],
                    &Options {
                        bitmap_placeholder: std::env::var_os("PLACEHOLDER")
                            .map(|_| [0.0, 0.8, 1.0, 0.25]),
                    },
                );
                let mut px = vec![0u8; w * h * 4];
                for i in 0..w * h {
                    px[i * 4..i * 4 + 4].copy_from_slice(&[24, 24, 28, 255]);
                }
                if let Some((bw, bh, d)) = &bg {
                    assert_eq!((*bw, *bh), (w, h));
                    px.copy_from_slice(d);
                }
                c.resolve_onto(&mut px);
                let path = format!("{}_{}.png", a[2], t[1]);
                std::fs::write(&path, ss_hud::png::encode(w as u32, h as u32, &px)).unwrap();
                println!("{path}: {stats:?}");
            }
            _ => {}
        }
    }
    for d in &m.vm.diag {
        println!("diag: {d}");
    }
}
