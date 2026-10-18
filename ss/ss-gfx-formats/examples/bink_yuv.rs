//! `bink_yuv <file.bik> <out.yuv> [frames]`: decodes the video to raw planar YUV 4:2:0 (cropped planes, frame after frame).
use ss_gfx_formats::bink::Bink;
use ss_gfx_formats::bink_video::Decoder;
use std::io::Write;

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let d = std::fs::read(&a[0]).unwrap();
    let b = Bink::parse(&d).unwrap();
    let n = a.get(2).map_or(b.header.frames as usize, |s| s.parse().unwrap()).min(b.header.frames as usize);
    let mut dec = Decoder::new(&b.header).unwrap();
    let mut out = std::io::BufWriter::new(std::fs::File::create(&a[1]).unwrap());
    let (w, h) = (b.header.width as usize, b.header.height as usize);
    for i in 0..n {
        let (_, v) = b.packets(i).unwrap();
        let f = match dec.decode(v) {
            Ok(f) => f,
            Err(e) => {
                eprintln!("frame {i}: {e}");
                std::process::exit(1);
            }
        };
        for y in 0..h {
            out.write_all(&f.y[y * f.stride_y..y * f.stride_y + w]).unwrap();
        }
        for p in [&f.u, &f.v] {
            for y in 0..h / 2 {
                out.write_all(&p[y * f.stride_c..y * f.stride_c + w / 2]).unwrap();
            }
        }
    }
}
