//! `fe_place <movie.gfx> <sprite id> [from] [to]`: placements of a sprite timeline per frame.
use ss_gfx_formats::{GfxFile, Tag};

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let f = GfxFile::parse(&std::fs::read(&a[0]).unwrap()).unwrap();
    let id: u16 = a[1].parse().unwrap();
    let (lo, hi): (usize, usize) = (a.get(2).map_or(1, |s| s.parse().unwrap()), a.get(3).map_or(999, |s| s.parse().unwrap()));
    if id == 0 {
        let mut frame = 1;
        for t in &f.tags {
            match t {
                Tag::ShowFrame => frame += 1,
                Tag::PlaceObject(p) if frame >= lo && frame <= hi => println!("f{frame} depth {} ch {:?} cx {:?} m {:?}", p.depth, p.character, p.color_transform, p.matrix.as_ref().map(|m| m.translate)),
                Tag::FrameLabel { label, .. } => println!("f{frame} label {label}"),
                _ => {}
            }
        }
    }
    f.walk(&mut |t| {
        if let Tag::DefineSprite(s) = t {
            if s.id == id {
                let mut frame = 1;
                for t in &s.tags {
                    match t {
                        Tag::ShowFrame => frame += 1,
                        Tag::PlaceObject(p) if frame >= lo && frame <= hi => println!("f{frame} depth {} ch {:?} name {:?} cx {:?} m {:?}", p.depth, p.character, p.name, p.color_transform, p.matrix.as_ref().map(|m| m.translate)),
                        Tag::FrameLabel { label, .. } => println!("f{frame} label {label}"),
                        Tag::DoAction(a) if frame >= lo && frame <= hi => println!("f{frame} action {} ops", a.len()),
                        _ => {}
                    }
                }
            }
        }
    });
}
