use ss_gfx_formats::{GfxFile, Tag};
fn main() {
    for p in std::env::args().skip(1) {
        let f = GfxFile::parse(&std::fs::read(&p).unwrap()).unwrap();
        let mut h = std::collections::BTreeMap::new();
        f.walk(&mut |t| {
            if let Tag::PlaceObject(pl) = t {
                if let Some(b) = pl.blend_mode {
                    *h.entry(b).or_insert(0) += 1
                }
            }
        });
        println!("{p}: {h:?}");
    }
}
