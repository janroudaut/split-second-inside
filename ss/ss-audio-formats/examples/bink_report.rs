//! `bink_report <file.bik>`: one JSON line per audio track (decoded whole): rate, channels, samples per channel, seconds, RMS, peak, non-finite count.
use ss_audio_formats::BinkAudio;
use ss_gfx_formats::bink::Bink;

fn main() {
    let path = std::env::args().nth(1).unwrap();
    let d = std::fs::read(&path).unwrap();
    let b = Bink::parse(&d).unwrap();
    let h = &b.header;
    let mut tracks = Vec::new();
    for (t, tr) in h.audio.iter().enumerate() {
        let mut dec = BinkAudio::new(u32::from(tr.sample_rate), tr.flags).expect("DCT track");
        let (mut n, mut sq, mut peak, mut bad) = (0u64, 0f64, 0f32, 0u64);
        for i in 0..h.frames as usize {
            for s in dec.decode_packet(b.packets(i).unwrap().0[t]) {
                if !s.is_finite() {
                    bad += 1;
                    continue;
                }
                n += 1;
                sq += f64::from(s) * f64::from(s);
                peak = peak.max(s.abs());
            }
        }
        let ch = dec.channels as u64;
        tracks.push(format!(
            "{{\"track\":{t},\"id\":{},\"rate\":{},\"flags\":{},\"channels\":{ch},\"samples\":{},\"seconds\":{:.4},\"rms\":{:.5},\"peak\":{:.4},\"bad\":{bad}}}",
            tr.id, tr.sample_rate, tr.flags, n / ch, (n / ch) as f64 / f64::from(tr.sample_rate), (sq / n.max(1) as f64).sqrt(), peak
        ));
    }
    println!("{{\"file\":\"{path}\",\"frames\":{},\"fps\":{:.5},\"video_seconds\":{:.4},\"tracks\":[{}]}}", h.frames, b.fps(), f64::from(h.frames) / b.fps(), tracks.join(","));
}
