//! `fev_survey DIR OUT_PREFIX`: every FEV1 file of DIR (the unnamed `resident.ark` entries extracted to out/resident/_unnamed)
//! parsed to the last byte. Writes OUT_PREFIX-projects.tsv (one line per file) and OUT_PREFIX-events.tsv (one line per event).
use ss_audio_formats::{Fev, Fsb};
use std::fmt::Write as _;
use std::fs;

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let mut files: Vec<_> = fs::read_dir(&a[1]).unwrap().map(|e| e.unwrap().path()).collect();
    files.sort();
    let mut projects = String::from("hash\tproject\tbanks\tcategories\tevents\tsound_defs\twaves_bank\twaves_osc\twaves_silent\treverbs\tchunks\trecords\tbytes\n");
    let mut events = String::from("hash\tproject\tpath\tkind\tcategory\tvolume\tpriority\tmax_playbacks\tparams\tlayers\tsounds\tenvelopes\tproperties\n");
    let mut fsb_links = std::collections::HashMap::new();
    for p in &files {
        let d = fs::read(p).unwrap();
        if d.starts_with(b"FSB4") {
            let f = Fsb::parse(&d).unwrap_or_else(|e| panic!("{}: {e}", p.display()));
            fsb_links.insert(f.header.bank_link, p.file_stem().unwrap().to_string_lossy().into_owned());
        }
    }
    for p in files {
        let d = fs::read(&p).unwrap();
        if !d.starts_with(b"FEV1") {
            continue;
        }
        let hash = p.file_stem().unwrap().to_string_lossy().into_owned();
        let f = Fev::parse(&d).unwrap_or_else(|e| panic!("{}: {e}", p.display()));
        let banks: Vec<String> = f
            .banks
            .iter()
            .map(|b| format!("{}->{}", b.name, fsb_links.get(&b.link).map_or("-", |s| s.as_str())))
            .collect();
        let kinds = |t: u32| f.sound_defs.iter().flat_map(|s| &s.waves).filter(|w| w.flags == t).count();
        let _ = writeln!(
            projects,
            "{hash}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
            f.project,
            banks.join(";"),
            f.category_names().join(","),
            f.event_count(),
            f.sound_defs.len(),
            kinds(0),
            kinds(1),
            kinds(2),
            f.reverbs.len(),
            f.chunks.len(),
            f.unknown_records.len(),
            f.total_bytes
        );
        for (path, e) in f.events() {
            let params: Vec<String> = e.params.iter().map(|q| format!("{}:{}..{}", q.name, q.min, q.max)).collect();
            let sounds: Vec<String> = e
                .sounds()
                .map(|s| {
                    let sd = &f.sound_defs[s.sound_def as usize];
                    let w = sd.waves.first().map_or(String::new(), |w| match w.flags {
                        0 => format!("{}@{}#{}", w.file.rsplit(['/', '\\']).next().unwrap_or(""), w.bank, w.fsb_index),
                        1 => format!("osc{}", w.oscillator.map_or(0.0, |o| o.1)),
                        _ => "silent".into(),
                    });
                    format!("{}[{}x{}]", sd.name, sd.waves.len(), w)
                })
                .collect();
            let envs: Vec<String> = e
                .layers
                .iter()
                .flat_map(|l| &l.envelopes)
                .map(|v| format!("{}:{}:{}pt:ctl{}", v.target, if v.dsp.is_empty() { "-" } else { &v.dsp }, v.points.len(), v.control))
                .collect();
            let _ = writeln!(
                events,
                "{hash}\t{}\t{path}\t{}\t{}\t{:.3}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
                f.project,
                if e.kind == 8 { "complex" } else { "simple" },
                e.category,
                e.props.volume(),
                e.props.priority(),
                e.props.max_playbacks(),
                params.join(","),
                e.layers.len(),
                sounds.join(";"),
                envs.join(","),
                e.properties.len()
            );
        }
    }
    fs::write(format!("{}-projects.tsv", a[2]), projects).unwrap();
    fs::write(format!("{}-events.tsv", a[2]), events).unwrap();
}
