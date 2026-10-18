//! `resident_banks DIR OUT.tsv`: the FEV1 and FSB4 files held in `resident.ark` (extracted to DIR, e.g. out/resident/_unnamed).
//! One line per file: kind, entry hash, project or bank link, events or samples, decoded frames, first wave names.
use ss_audio_formats::{decode_mpeg, Codec, Fev, Fsb};
use std::fs;

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let mut files: Vec<_> = fs::read_dir(&a[1]).unwrap().map(|e| e.unwrap().path()).collect();
    files.sort();
    let mut tsv = String::from("kind\thash\tname\tcount\tdecoded_samples\tframes\tcodecs\tfirst\n");
    for p in files {
        let d = fs::read(&p).unwrap();
        let hash = p.file_stem().unwrap().to_string_lossy().into_owned();
        if d.starts_with(b"FEV1") {
            let f = match Fev::parse(&d) {
                Ok(f) => f,
                Err(e) => {
                    tsv += &format!("fev\t{hash}\tPARSE ERROR\t0\t0\t0\t-\t{e}\n");
                    continue;
                }
            };
            let first = f.sound_defs.first().and_then(|s| s.waves.first()).map(|w| format!("{}@{}", w.file, w.bank)).unwrap_or_default();
            let ev: Vec<String> = f.event_paths().into_iter().take(6).collect();
            tsv += &format!("fev\t{hash}\t{}\t{}\t0\t0\t-\t{first} events {}\n", f.project, f.event_count(), ev.join(";"));
        } else if d.starts_with(b"FSB4") {
            let f = match Fsb::parse(&d) {
                Ok(f) => f,
                Err(e) => {
                    tsv += &format!("fsb\t{hash}\tPARSE ERROR\t0\t0\t0\t-\t{e}\n");
                    continue;
                }
            };
            let (mut ok, mut frames, mut codecs) = (0, 0usize, Vec::new());
            for i in 0..f.samples.len() {
                let r = f.sample_range(i).unwrap();
                let pay = &d[r.start as usize..r.end as usize];
                let c = f.codec(i, pay);
                codecs.push(format!("{c:?}"));
                if c == Codec::MpegLayer2 {
                    if let Ok(x) = decode_mpeg(pay) {
                        ok += 1;
                        frames += x.frames();
                    }
                }
            }
            codecs.sort();
            codecs.dedup();
            let first = f.samples.first().map(|s| format!("{}:{}Hz:{}ch", s.name, s.default_freq, s.channels)).unwrap_or_default();
            tsv += &format!("fsb\t{hash}\t{}\t{}\t{ok}\t{frames}\t{}\t{first}\n", f.header.bank_link.iter().map(|b| format!("{b:02x}")).collect::<String>(), f.samples.len(), codecs.join("+"));
        }
    }
    fs::write(&a[2], tsv).unwrap();
}
