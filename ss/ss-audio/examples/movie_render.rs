//! `movie_render <file.bik> <track> <out_rate> <out.wav>`: renders the movie sound through `MovieSound` in 512-frame blocks, writes a 16-bit WAV
//! and prints one JSON line (seconds, RMS, peak, final video frame by the audio clock, video frames, video seconds).
use ss_audio::movie::MovieSound;
use ss_audio::wav::wav_bytes;

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let (track, rate): (usize, u32) = (a[1].parse().unwrap(), a[2].parse().unwrap());
    let mut m = MovieSound::open(std::fs::read(&a[0]).unwrap(), track).unwrap();
    let (mut pcm, mut block) = (Vec::new(), vec![0f32; 1024]);
    while !m.finished() {
        block.fill(0.0);
        m.render(&mut block, rate, 1.0);
        pcm.extend_from_slice(&block);
    }
    let (frame, pos) = (m.frame(), m.position());
    let sq: f64 = pcm.iter().map(|s| f64::from(*s).powi(2)).sum();
    let peak = pcm.iter().fold(0f32, |p, s| p.max(s.abs()));
    std::fs::write(&a[3], wav_bytes(&pcm, 2, rate)).unwrap();
    println!(
        "{{\"seconds\":{:.4},\"position\":{pos:.4},\"rms\":{:.5},\"peak\":{peak:.4},\"last_frame\":{frame},\"frames\":{},\"video_seconds\":{:.4}}}",
        pcm.len() as f64 / 2.0 / f64::from(rate), (sq / pcm.len().max(1) as f64).sqrt(), m.frames(), m.frames() as f64 / m.fps()
    );
}
