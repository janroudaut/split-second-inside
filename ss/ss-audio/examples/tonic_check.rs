//! `tonic_check FILE.tonic OUTDIR`: steady-rpm renders (rpm 0 to 1 by 0.1 at full load, 4 s each) and one run (rpm 0 to 1 in 8 s,
//! then down to 0.3, load 1 then 0), block by block at the bank rate, for the numeric analysis of `specs/checks/check_grain.py`.
//! Writes `steady_<rpm>.wav`, `run.wav` and `blocks.tsv` (`kind rpm_index start len`).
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
    let bank = TonicBank::parse(&d).unwrap();
    let rate = bank.sample_rate;
    let mut tsv = String::from("kind\tindex\tstart\tlen\n");
    for k in 0..=10 {
        let rpm = k as f32 / 10.0;
        let mut e = GrainEngine::from_bank(&bank, rate).unwrap();
        e.tuning.master = 0.4;
        let (mut pcm, mut start) = (Vec::new(), 0usize);
        while pcm.len() < 4 * rate as usize {
            let b = e.next_block(rpm, 1.0);
            tsv += &format!("steady\t{k}\t{start}\t{}\n", b.len());
            start += b.len();
            pcm.extend(b);
        }
        fs::write(out.join(format!("steady_{k}.wav")), wav_bytes(&pcm, 1, rate)).unwrap();
    }
    let mut e = GrainEngine::from_bank(&bank, rate).unwrap();
    e.tuning.master = 0.4;
    let (mut pcm, mut start) = (Vec::new(), 0usize);
    while pcm.len() < 12 * rate as usize {
        let t = pcm.len() as f32 / rate as f32;
        let (rpm, load) = if t < 8.0 { (t / 8.0, 1.0) } else { (1.0 - 0.7 * (t - 8.0) / 4.0, 0.0) };
        let b = e.next_block(rpm, load);
        tsv += &format!("run\t0\t{start}\t{}\n", b.len());
        start += b.len();
        pcm.extend(b);
    }
    fs::write(out.join("run.wav"), wav_bytes(&pcm, 1, rate)).unwrap();
    fs::write(out.join("blocks.tsv"), tsv).unwrap();
    println!("ok {} blocks", start);
}
