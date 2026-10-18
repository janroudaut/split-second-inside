//! `fe_stems <movie.gfx>...`: prints `movie<TAB>stem` for every external image.
use ss_gfx_formats::GfxFile;
use ss_hud::{FontLib, Movie};

fn main() {
    let lib = FontLib::new(&GfxFile::parse(&std::fs::read("../out/resident/_unnamed/48533c4e.gfx").unwrap()).unwrap());
    for p in std::env::args().skip(1) {
        let m = Movie::new(&GfxFile::parse(&std::fs::read(&p).unwrap()).unwrap(), &lib);
        for s in m.external_stems() {
            println!("{}\t{s}", p.rsplit('/').next().unwrap());
        }
    }
}
