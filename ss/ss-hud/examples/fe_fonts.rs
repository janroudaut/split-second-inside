//! `fe_fonts <gfxfontlib.gfx>`: font export names of the shared library.
use ss_gfx_formats::GfxFile;
use ss_hud::FontLib;

fn main() {
    let lib = FontLib::new(&GfxFile::parse(&std::fs::read(std::env::args().nth(1).unwrap()).unwrap()).unwrap());
    for n in lib.names() {
        println!("{n}");
    }
}
