//! `tonic_engine FILE.tonic OUTDIR`: decodes both sweeps of a Tonic bank to stereo WAVs (left = first item of each grain,
//! right = second) and renders a 12 s run (rpm 0 to 1 at full load over 8 s, then 1 to 0.3 off load) with `GrainEngine`.
use ss_audio::grain::GrainEngine;
use ss_audio::wav::wav_bytes;
use ss_audio_formats::TonicBank;
use std::fs;
use std::path::Path;

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let d = fs::read(&a[1]).unwrap();
    let out = Path::new(&a[2]);
    fs::create_dir_all(out).unwrap();
    let stem = Path::new(&a[1]).file_stem().unwrap().to_string_lossy().into_owned();
    let bank = TonicBank::parse(&d).unwrap();
    for s in &bank.sweeps {
        let mut pcm = Vec::new();
        for g in &s.grains {
            let ch: Vec<Vec<i16>> = g.iter().map(|it| it.decode()).collect();
            for i in 0..ch[0].len() {
                pcm.push(ch[0][i] as f32 / 32768.0);
                pcm.push(ch[1][i] as f32 / 32768.0);
            }
        }
        println!("sweep kind {} grains {} frames {} seconds {:.3}", s.kind, s.grains.len(), pcm.len() / 2, pcm.len() as f32 / 2.0 / bank.sample_rate as f32);
        fs::write(out.join(format!("{stem}_sweep{}.wav", s.kind)), wav_bytes(&pcm, 2, bank.sample_rate)).unwrap();
    }
    let rate = 44100;
    let mut eng = GrainEngine::from_bank(&bank, rate).unwrap();
    eng.tuning.master = 0.4;
    let mut pcm = Vec::new();
    let mut tsv = String::from("t\trpm\tload\n");
    for b in 0..(12 * rate as usize / 441) {
        let t = b as f32 * 0.01;
        let (rpm, load) = if t < 8.0 { (t / 8.0, 1.0) } else { (1.0 - 0.7 * (t - 8.0) / 4.0, 0.0) };
        if b % 50 == 0 {
            tsv += &format!("{t:.2}\t{rpm:.3}\t{load}\n");
        }
        let mut blk = vec![0f32; 441];
        eng.render(rpm, load, &mut blk);
        pcm.extend(blk);
    }
    println!("rendered {} frames, peak {:.3}", pcm.len(), pcm.iter().fold(0f32, |m, x| m.max(x.abs())));
    fs::write(out.join(format!("{stem}_run.wav")), wav_bytes(&pcm, 1, rate)).unwrap();
    fs::write(out.join(format!("{stem}_run.tsv")), tsv).unwrap();
}
