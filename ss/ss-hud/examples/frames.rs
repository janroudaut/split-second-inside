use ss_gfx_formats::GfxFile;
fn main() {
    for p in std::env::args().skip(1) {
        let f = GfxFile::parse(&std::fs::read(&p).unwrap()).unwrap();
        println!("{p}: {:?} fps {}", f.frame_size, f.frame_rate);
    }
}
