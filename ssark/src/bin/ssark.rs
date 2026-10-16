#![forbid(unsafe_code)]
use ssark::*;
use std::{fs, path::Path};

fn main() {
    let a: Vec<String> = std::env::args().collect();
    if a.len() < 3 || !matches!(a[1].as_str(), "list" | "extract" | "verify") {
        eprintln!("usage: ssark list <ark> [_ names.tsv] | ssark extract <ark> <outdir> [names.tsv] | ssark verify <ark>");
        std::process::exit(2);
    }
    let d = fs::read(&a[2]).expect("lecture ark");
    let entries = parse_table(&d).expect("en-tête invalide");
    let mut names = names_by_hash(name_table(&d, &entries).unwrap_or_default());
    if let Some(t) = a.get(4).and_then(|p| fs::read_to_string(p).ok()) {
        names.extend(load_names(&t));
    }
    if a[1] == "verify" {
        let bad = entries.iter().filter(|e| read_entry(&d, e).is_none()).count();
        println!("entries={} ok={} fail={bad}", entries.len(), entries.len() - bad);
        std::process::exit(i32::from(bad > 0));
    }
    let (mut ok, mut bad) = (0, 0);
    for e in &entries {
        let known = names.get(&e.hash).cloned();
        let label = known.clone().unwrap_or_else(|| format!("_unnamed/{:08x}", e.hash));
        if a[1] == "list" {
            println!("{:08x} f{} {:>9} {:>9} {}", e.hash, e.flag, e.stored, e.size, label);
            continue;
        }
        match read_entry(&d, e) {
            Some(b) => {
                let name = known.unwrap_or_else(|| format!("{label}.{}", ext_for(&b)));
                let p = Path::new(&a[3]).join(&name);
                fs::create_dir_all(p.parent().unwrap()).unwrap();
                fs::write(p, b).unwrap();
                ok += 1;
            }
            None => {
                eprintln!("échec {label}");
                bad += 1;
            }
        }
    }
    if a[1] == "extract" {
        println!("{ok} extraits, {bad} échecs, {} entrées, {} noms", entries.len(), names.len());
    }
}
