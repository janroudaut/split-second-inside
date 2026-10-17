//! `cargo run -p ss-gfx-vm --example funcs -- movie.gfx`: named functions the movie defines (parameter count) and its FSCommand names.
use ss_gfx_formats::{ActionData, GfxFile};

fn main() {
    let path = std::env::args().nth(1).expect("movie path");
    let f = GfxFile::parse(&std::fs::read(&path).expect("read")).expect("parse");
    let mut fs = std::collections::BTreeSet::new();
    for (_, block) in f.action_blocks() {
        for a in block {
            match &a.data {
                ActionData::DefineFunction { name, params, .. } if !name.is_empty() => println!("{name}/{}", params.len()),
                ActionData::DefineFunction2 { name, params, .. } if !name.is_empty() => println!("{name}/{}", params.len()),
                ActionData::GetUrl { url, target } => {
                    fs.insert(format!("{url} {target}"));
                }
                _ => {}
            }
        }
    }
    for c in fs {
        println!("geturl {c}");
    }
}
