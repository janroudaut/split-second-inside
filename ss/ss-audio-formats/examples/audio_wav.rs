//! `audio_wav fsb|tonic <file> list` prints one TSV row per sound; `audio_wav fsb|tonic <file> wav <id>` and
//! `audio_wav mp2 <file>` write a 16-bit PCM WAV to stdout.
#![forbid(unsafe_code)]
use ss_audio_formats::*;
use std::io::Write;

fn wav(channels: u16, rate: u32, pcm: &[i16]) -> Vec<u8> {
    let n = (pcm.len() * 2) as u32;
    let mut o = Vec::with_capacity(44 + n as usize);
    o.extend(b"RIFF");
    o.extend((36 + n).to_le_bytes());
    o.extend(b"WAVEfmt ");
    o.extend(16u32.to_le_bytes());
    o.extend(1u16.to_le_bytes());
    o.extend(channels.to_le_bytes());
    o.extend(rate.to_le_bytes());
    o.extend((rate * channels as u32 * 2).to_le_bytes());
    o.extend((channels * 2).to_le_bytes());
    o.extend(16u16.to_le_bytes());
    o.extend(b"data");
    o.extend(n.to_le_bytes());
    pcm.iter().for_each(|s| o.extend(s.to_le_bytes()));
    o
}

fn q(d: &Decoded) -> Vec<i16> {
    d.samples.iter().map(|s| (s * 32768.0).round().clamp(-32768.0, 32767.0) as i16).collect()
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let d = std::fs::read(&a[1]).expect("read");
    let list = a.get(2).map(String::as_str) == Some("list");
    let id = a.get(3).map(String::as_str).unwrap_or("");
    let out = match a[0].as_str() {
        "mp2" => {
            let m = decode_mpeg(&d).unwrap_or_else(|e| fail(e));
            wav(m.channels as u16, m.sample_rate, &q(&m))
        }
        "fsb" => {
            let f = Fsb::parse(&d).unwrap_or_else(|e| fail(e));
            if list {
                for (i, s) in f.samples.iter().enumerate() {
                    let r = f.sample_range(i).map(|r| r.start as usize..r.end as usize).unwrap_or(0..0);
                    let c = d.get(r).map_or(Codec::Unknown, |p| f.codec(i, p));
                    println!("{i}\t{}\t{}\t{}\t{}\t{}\t{c:?}", s.name, s.default_freq, s.channels, s.length_samples, s.compressed_bytes);
                }
                return;
            }
            let i: usize = id.parse().expect("index");
            let r = f.sample_range(i).expect("range");
            let p = &d[r.start as usize..r.end as usize];
            let m = match f.codec(i, p) {
                Codec::MpegLayer2 => decode_mpeg(p).unwrap_or_else(|e| fail(e)),
                Codec::ImaAdpcm => decode_ima_adpcm_xbox(p, f.samples[i].channels as u8, f.samples[i].default_freq).unwrap_or_else(|e| fail(e)),
                Codec::Unknown => fail("unknown codec"),
            };
            wav(m.channels as u16, m.sample_rate, &q(&m))
        }
        "tonic" => {
            let b = TonicBank::parse(&d).unwrap_or_else(|e| fail(e));
            let mono = |it: &TonicItem| it.decode();
            if list {
                for (s, sw) in b.sweeps.iter().enumerate() {
                    let n: u32 = sw.grains.iter().map(|g| g[0].samples).sum();
                    println!("s{s}\tsweep {s} ({})\t{}\t{}\t{n}", ["Accel", "OverRun"].get(sw.kind as usize).unwrap_or(&"?"), b.sample_rate, sw.channels);
                }
                for (i, it) in b.one_shots.iter().enumerate() {
                    println!("o{i}\tone-shot {i} (kind {})\t{}\t1\t{}", it.words[2], b.sample_rate, it.samples);
                }
                for (i, it) in b.loops.iter().enumerate() {
                    println!("l{i}\tloop {i}\t{}\t1\t{}", b.sample_rate, it.samples);
                }
                return;
            }
            let k: usize = id[1..].parse().expect("index");
            match &id[..1] {
                "s" => {
                    let sw = &b.sweeps[k];
                    let ch = sw.channels as usize;
                    let mut pcm = Vec::new();
                    for g in &sw.grains {
                        let cols: Vec<Vec<i16>> = g.iter().map(mono).collect();
                        for t in 0..cols[0].len() {
                            for c in &cols {
                                pcm.push(c.get(t).copied().unwrap_or(0));
                            }
                        }
                    }
                    wav(ch as u16, b.sample_rate, &pcm)
                }
                "o" => wav(1, b.sample_rate, &mono(&b.one_shots[k])),
                _ => wav(1, b.sample_rate, &mono(&b.loops[k])),
            }
        }
        _ => fail("usage: audio_wav fsb|tonic <file> list|wav <id> | audio_wav mp2 <file>"),
    };
    std::io::stdout().write_all(&out).unwrap();
}

fn fail(e: impl std::fmt::Display) -> ! {
    eprintln!("{e}");
    std::process::exit(1)
}
