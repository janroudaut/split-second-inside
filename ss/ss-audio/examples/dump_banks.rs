//! Decodes every sample of every FSB bank to out/audio/<bank>/NNN_name.wav and writes out/audio/manifest.tsv.
use ss_audio::wav::wav_bytes;
use ss_audio_formats::{decode_mpeg, Fsb};
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

const GAME: &str = "/mnt/c/Program Files (x86)/Disney Interactive Studios/Split Second/data/audio/release";

fn banks(dir: &Path, v: &mut Vec<PathBuf>) {
    for e in fs::read_dir(dir).unwrap().flatten() {
        let p = e.path();
        if p.is_dir() {
            banks(&p, v)
        } else if p.extension().is_some_and(|x| x == "fsb") {
            v.push(p)
        }
    }
}

fn main() {
    let out = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../out/audio");
    let mut files = vec![];
    banks(Path::new(GAME), &mut files);
    files.sort();
    let mut manifest = String::from("bank\tindex\tname\tchannels\trate\tframes\tloop\twav_bytes\n");
    for path in files {
        let bank = path.file_stem().unwrap().to_string_lossy().to_string();
        let mut f = File::open(&path).unwrap();
        let mut head = vec![0u8; 0x30];
        f.read_exact(&mut head).unwrap();
        let mut buf = vec![0u8; Fsb::headers_len(&head).unwrap()];
        f.seek(SeekFrom::Start(0)).unwrap();
        f.read_exact(&mut buf).unwrap();
        let fsb = Fsb::parse(&buf).unwrap();
        fs::create_dir_all(out.join(&bank)).unwrap();
        let n = fsb.samples.len();
        let rows: Vec<String> = std::thread::scope(|sc| {
            let hs: Vec<_> = (0..8)
                .map(|t| {
                    let (fsb, path, out, bank) = (&fsb, &path, &out, &bank);
                    sc.spawn(move || {
                        let mut f = File::open(path).unwrap();
                        let mut rows = vec![];
                        for i in (t..n).step_by(8) {
                            let r = fsb.sample_range(i).unwrap();
                            let mut p = vec![0u8; (r.end - r.start) as usize];
                            f.seek(SeekFrom::Start(r.start)).unwrap();
                            f.read_exact(&mut p).unwrap();
                            if let Ok(dir) = std::env::var("SS_RAW") {
                                fs::write(format!("{dir}/{bank}_{i}.mp2"), &p).unwrap();
                            }
                            let d = decode_mpeg(&p).unwrap_or_else(|e| panic!("{bank} #{i}: {e:?}"));
                            let s = &fsb.samples[i];
                            let safe: String = s.name.chars().map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '-' || c == '.' { c } else { '_' }).collect();
                            let wav = wav_bytes(&d.samples, d.channels as u16, d.sample_rate);
                            File::create(out.join(bank).join(format!("{i:03}_{safe}.wav"))).unwrap().write_all(&wav).unwrap();
                            rows.push((i, format!("{bank}\t{i}\t{}\t{}\t{}\t{}\t{}\t{}\n", s.name, d.channels, d.sample_rate, d.frames(), s.is_looping() as u8, wav.len())));
                        }
                        rows
                    })
                })
                .collect();
            let mut all: Vec<_> = hs.into_iter().flat_map(|h| h.join().unwrap()).collect();
            all.sort();
            all.into_iter().map(|r| r.1).collect()
        });
        for r in rows {
            manifest += &r;
        }
        eprintln!("{bank}: {n} samples");
    }
    fs::write(out.join("manifest.tsv"), manifest).unwrap();
}
