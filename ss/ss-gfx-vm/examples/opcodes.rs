//! `cargo run -p ss-gfx-vm --example opcodes -- <dir of .gfx>`: opcode histogram of every movie below the directory, one `hex name count` line each.
use std::path::Path;

use ss_gfx_formats::{Coverage, GfxFile, mnemonic};

fn walk(dir: &Path, cov: &mut Coverage) {
    for e in std::fs::read_dir(dir).expect("dir").flatten() {
        let p = e.path();
        if p.is_dir() {
            walk(&p, cov);
        } else if p.extension().is_some_and(|x| x == "gfx") {
            cov.add(&GfxFile::parse(&std::fs::read(&p).expect("read")).expect("parse"));
        }
    }
}

fn main() {
    let mut cov = Coverage::default();
    walk(Path::new(&std::env::args().nth(1).expect("directory")), &mut cov);
    for (c, n) in &cov.opcodes {
        println!("{c:#04x} {} {n}", mnemonic(*c).unwrap_or("?"));
    }
}
