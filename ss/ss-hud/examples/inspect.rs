use ss_gfx_formats::{GfxFile, Tag, shape::FillStyle};
fn main() {
    for p in std::env::args().skip(1) {
        let f = GfxFile::parse(&std::fs::read(&p).unwrap()).unwrap();
        println!("== {p}");
        for ft in f.fonts() {
            println!(
                " font id={} {:?} glyphs={} flags={:#x}",
                ft.id,
                ft.name,
                ft.glyphs.len(),
                ft.flags
            );
        }
        for (u, id, n) in f.imports() {
            println!(" import {u} {id} {n}");
        }
        let mut fonts = std::collections::BTreeMap::new();
        let (mut bm, mut grad, mut sol, mut skew, mut blend, mut clipd, mut filt, mut morph) =
            (0, 0, 0, 0, 0, 0, 0, 0);
        let mut shp = 0;
        f.walk(&mut |t| match t {
            Tag::DefineEditText(e) => {
                *fonts.entry((e.font_class.clone(), e.font_id)).or_insert(0) += 1;
            }
            Tag::DefineShape(s) => {
                shp += 1;
                for fs in &s.shape.styles.fills {
                    match fs {
                        FillStyle::Bitmap { .. } => bm += 1,
                        FillStyle::Solid(_) => sol += 1,
                        _ => grad += 1,
                    }
                }
            }
            Tag::PlaceObject(pl) => {
                if pl.matrix.map_or(false, |m| m.rotate_skew.is_some()) {
                    skew += 1
                }
                if pl.blend_mode.is_some() {
                    blend += 1
                }
                if pl.clip_depth.is_some() {
                    clipd += 1
                }
                if !pl.filters.is_empty() {
                    filt += 1
                }
            }
            Tag::DefineMorphShape { .. } => morph += 1,
            _ => {}
        });
        for (i, n) in f.exports() {
            println!(" export {i} {n}");
        }
        println!(
            " shapes={shp} fills solid={sol} grad={grad} bitmap={bm}; place skew={skew} blend={blend} clipdepth={clipd} filters={filt} morph={morph}"
        );
        println!(" text fonts {fonts:?}");
        for i in f.external_images() {
            println!(
                " img {} {} {}x{} {}",
                i.id, i.name, i.width, i.height, i.file_name
            );
        }
    }
}
