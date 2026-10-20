//! Coverage over every shader of the extracted data (`out/`): parse, translate, validate with naga.
use ss_shader::*;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn walk(dir: &Path, ext: &str, out: &mut Vec<PathBuf>) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        // out/preview and out/viewer hold copies of extracted files
        if p.is_dir() && p.parent().is_some_and(|q| q.ends_with("out")) && matches!(p.file_name().and_then(|n| n.to_str()), Some("preview" | "viewer")) {
            continue;
        }
        if p.is_dir() {
            walk(&p, ext, out);
        } else if p.extension().is_some_and(|x| x == ext) {
            out.push(p);
        }
    }
}

/// Distinct bytecodes with their multiplicity, plus the total count.
pub fn corpus() -> Option<Vec<(Vec<u8>, usize)>> {
    let out = root().join("out");
    let (mut files, mut fxc) = (Vec::new(), Vec::new());
    walk(&out, "cxf", &mut files);
    walk(&out.join("resident/global_shader_combos"), "fxc", &mut fxc);
    files.sort();
    fxc.sort();
    files.extend(fxc);
    if files.is_empty() {
        return None;
    }
    let mut m: BTreeMap<Vec<u8>, usize> = BTreeMap::new();
    for f in files {
        let d = std::fs::read(f).unwrap();
        for (_, b) in scan(&d) {
            *m.entry(b.to_vec()).or_default() += 1;
        }
    }
    Some(m.into_iter().collect())
}

#[derive(Default)]
struct Tally {
    total: usize,
    distinct: usize,
    parsed: usize,
    translated: usize,
    validated: usize,
    with_ctab: usize,
    ctab_names: BTreeMap<String, usize>,
    parse_err: BTreeMap<String, usize>,
    unsupported: BTreeMap<String, usize>,
    invalid: BTreeMap<String, usize>,
    op_hist: BTreeMap<&'static str, usize>,
}

fn validate(w: &str) -> Result<(), String> {
    let m = naga::front::wgsl::parse_str(w).map_err(|e| e.emit_to_string(w))?;
    naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::all())
        .validate(&m)
        .map(|_| ())
        .map_err(|e| format!("{:?}", e.into_inner()))
}

#[test]
fn coverage() {
    let Some(all) = corpus() else {
        eprintln!("skip: out/ absent");
        return;
    };
    let n_threads = 3;
    let chunk = all.len().div_ceil(n_threads);
    let tallies: Vec<Tally> = std::thread::scope(|sc| {
        let hs: Vec<_> = all
            .chunks(chunk)
            .map(|c| {
                sc.spawn(move || {
                    let mut t = Tally::default();
                    for (b, w) in c {
                        let w = *w;
                        t.total += w;
                        t.distinct += 1;
                        let sh = match parse(b) {
                            Ok(s) => s,
                            Err(e) => {
                                *t.parse_err.entry(e.to_string()).or_default() += w;
                                continue;
                            }
                        };
                        t.parsed += w;
                        if !sh.ctab.is_empty() {
                            t.with_ctab += w;
                        }
                        for c in sh.ctab.iter().filter(|c| c.name.contains("Luminance_Consts")) {
                            *t.ctab_names.entry(c.name.clone()).or_default() += w;
                        }
                        for i in &sh.insts {
                            *t.op_hist.entry(i.op.name()).or_default() += w;
                        }
                        match wgsl::translate(&sh) {
                            Err(e) => *t.unsupported.entry(e).or_default() += w,
                            Ok(tr) => {
                                t.translated += w;
                                match validate(&tr.wgsl) {
                                    Ok(()) => t.validated += w,
                                    Err(e) => *t.invalid.entry(e.lines().next().unwrap_or("").chars().take(160).collect()).or_default() += 1,
                                }
                            }
                        }
                    }
                    t
                })
            })
            .collect();
        hs.into_iter().map(|h| h.join().unwrap()).collect()
    });
    let mut t = Tally::default();
    for x in tallies {
        t.total += x.total;
        t.distinct += x.distinct;
        t.parsed += x.parsed;
        t.translated += x.translated;
        t.validated += x.validated;
        t.with_ctab += x.with_ctab;
        for (k, v) in x.ctab_names {
            *t.ctab_names.entry(k).or_default() += v;
        }
        for (m, s) in [(&mut t.parse_err, x.parse_err), (&mut t.unsupported, x.unsupported), (&mut t.invalid, x.invalid)] {
            for (k, v) in s {
                *m.entry(k).or_default() += v;
            }
        }
        for (k, v) in x.op_hist {
            *t.op_hist.entry(k).or_default() += v;
        }
    }
    println!("COVERAGE total={} distinct={} parsed={} translated={} validated={}", t.total, t.distinct, t.parsed, t.translated, t.validated);
    println!("CTAB shaders={} {:?}", t.with_ctab, t.ctab_names);
    println!("PARSE_ERRORS {:?}", t.parse_err);
    println!("UNSUPPORTED {:?}", t.unsupported);
    println!("INVALID {:?}", t.invalid);
    let mut h: Vec<_> = t.op_hist.iter().collect();
    h.sort_by_key(|x| std::cmp::Reverse(*x.1));
    println!("OPS {h:?}");
    assert_eq!(t.total, 75262);
    assert_eq!(t.parsed, t.total);
    assert!(t.ctab_names.contains_key("LogLuminance_Consts") && t.ctab_names.contains_key("ExpLuminance_Consts"));
    assert_eq!(t.translated, t.total);
    assert_eq!(t.validated, t.total);
}
