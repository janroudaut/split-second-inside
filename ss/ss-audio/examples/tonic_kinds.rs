//! `tonic_kinds DIR`: every Tonic bank among the files of DIR (unnamed `resident.ark` entries): one-shot kinds with count and duration range.
//! Columns: file, rate, sweeps, loops, then `kind:count:min_ms-max_ms` per one-shot kind.
use ss_audio_formats::TonicBank;
use std::collections::BTreeMap;
use std::fs;

fn main() {
    let dir = std::env::args().nth(1).expect("DIR");
    let mut files: Vec<_> = fs::read_dir(dir).unwrap().map(|e| e.unwrap().path()).collect();
    files.sort();
    for p in files {
        let d = fs::read(&p).unwrap();
        if d.len() < 1000 || d[..4] != [8, 0, 0, 0] {
            continue;
        }
        let Ok(b) = TonicBank::parse(&d) else { continue };
        let mut kinds: BTreeMap<u32, (usize, u32, u32)> = BTreeMap::new();
        for s in &b.one_shots {
            let e = kinds.entry(s.words[2]).or_insert((0, u32::MAX, 0));
            let ms = (s.samples as u64 * 1000 / b.sample_rate as u64) as u32;
            *e = (e.0 + 1, e.1.min(ms), e.2.max(ms));
        }
        let ks: Vec<String> = kinds.iter().map(|(k, (n, lo, hi))| format!("{k}:{n}:{lo}-{hi}")).collect();
        println!("{}\t{}\t{}\t{}\t{}", p.file_stem().unwrap().to_string_lossy(), b.sample_rate, b.sweeps.len(), b.loops.len(), ks.join(" "));
    }
}
