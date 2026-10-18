//! `bink_frames <file.bik> <out dir> [first] [count] [step]`: decodes the video and writes `f<N>.png` for every `step`-th frame (offline check).
use ss_gfx_formats::bink::Bink;
use ss_gfx_formats::bink_video::Decoder;

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let d = std::fs::read(&a[0]).unwrap();
    let b = Bink::parse(&d).unwrap();
    let num = |i: usize, def: usize| a.get(i).map_or(def, |s| s.parse().unwrap());
    let (first, count, step) = (num(2, 0), num(3, 1), num(4, 1).max(1));
    std::fs::create_dir_all(&a[1]).unwrap();
    let mut dec = Decoder::new(&b.header).unwrap();
    let last = (first + (count - 1) * step).min(b.header.frames as usize - 1);
    for i in 0..=last {
        let f = dec.decode(b.packets(i).expect("packet").1).unwrap_or_else(|e| panic!("frame {i}: {e}"));
        if i >= first && (i - first) % step == 0 {
            std::fs::write(format!("{}/f{i}.png", a[1]), ss_hud::png::encode(f.width as u32, f.height as u32, &f.to_rgba())).unwrap();
        }
    }
}
