use ss_gfx_formats::GfxFile;
fn main() {
    let f = GfxFile::parse(&std::fs::read(std::env::args().nth(1).unwrap()).unwrap()).unwrap();
    for ft in f.fonts().filter(|x| x.id == 17 || x.id == 20) {
        let l = ft.layout.as_ref().unwrap();
        let ix = ft.codes.iter().position(|&c| c == '8' as u16).unwrap();
        println!(
            "{} ascent {} descent {} leading {} adv8 {} bounds8 {:?} nglyph {}",
            ft.name,
            l.ascent,
            l.descent,
            l.leading,
            l.advances[ix],
            l.bounds.get(ix),
            ft.glyphs.len()
        );
        println!("{:?}", &ft.glyphs[ix][..4.min(ft.glyphs[ix].len())]);
    }
}
