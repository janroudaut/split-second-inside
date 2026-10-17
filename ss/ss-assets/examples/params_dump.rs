//! `params_dump FILE...`: one line per file, `path entries lost empty int float bool str_q str_w array ranged`.
use ss_assets::params::{parse, Value};

fn main() {
    for path in std::env::args().skip(1) {
        let d = std::fs::read(&path).unwrap();
        let p = parse(&d);
        let mut c = [0usize; 7];
        for e in &p.entries {
            c[match &e.value {
                Value::Int(_) => 0,
                Value::Float(_) => 1,
                Value::Bool(_) => 2,
                Value::Str { quoted: true, .. } => 3,
                Value::Str { quoted: false, .. } => 4,
                _ => 5,
            }] += 1;
            c[6] += usize::from(e.range.is_some());
        }
        println!("{path} {} {} {} {} {} {} {} {} {} {}", p.entries.len(), p.lost_names + p.dropped_values, p.empty_values, c[0], c[1], c[2], c[3], c[4], c[5], c[6]);
    }
}
