//! `fe_texts <movie.gfx>...`: lists every `DefineEditText` with its variable binding, initial text and font.
use ss_gfx_formats::{GfxFile, Tag};

fn main() {
    for p in std::env::args().skip(1) {
        let f = GfxFile::parse(&std::fs::read(&p).unwrap()).unwrap();
        println!("== {p}");
        f.walk(&mut |t| {
            if let Tag::DefineEditText(e) = t {
                println!("  id={} var={:?} text={:?} font={:?}/{:?} h={:?}", e.id, e.variable, e.text, e.font_id, e.font_class, e.font_height);
            }
        });
    }
}
