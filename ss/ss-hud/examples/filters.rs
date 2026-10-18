use ss_gfx_formats::{GfxFile, Tag};
fn main() {
    for p in std::env::args().skip(1) {
        let f = GfxFile::parse(&std::fs::read(&p).unwrap()).unwrap();
        let mut h = std::collections::BTreeMap::new();
        f.walk(&mut |t| {
            if let Tag::PlaceObject(pl) = t {
                for fl in &pl.filters {
                    *h.entry((fl.kind, fl.data.clone())).or_insert(0) += 1
                }
            }
        });
        println!("{p}");
        for ((k, d), n) in h {
            println!(
                "  kind {k} x{n} {}",
                d.iter().map(|b| format!("{b:02x}")).collect::<String>()
            );
        }
    }
}
