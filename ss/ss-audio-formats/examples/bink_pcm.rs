//! `bink_pcm <file.bik> <track> <frames> <out.f32>`: decodes the first `frames` frames of audio track `track` to interleaved little-endian f32.
use ss_audio_formats::BinkAudio;
use ss_gfx_formats::bink::Bink;

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let d = std::fs::read(&a[0]).unwrap();
    let b = Bink::parse(&d).unwrap();
    let t: usize = a[1].parse().unwrap();
    let n: usize = a[2].parse().unwrap();
    let tr = b.header.audio[t];
    let mut dec = BinkAudio::new(u32::from(tr.sample_rate), tr.flags).expect("DCT track");
    let mut pcm = Vec::new();
    for i in 0..n.min(b.header.frames as usize) {
        pcm.extend(dec.decode_packet(b.packets(i).unwrap().0[t]).iter().flat_map(|s| s.to_le_bytes()));
    }
    std::fs::write(&a[3], pcm).unwrap();
}
