//! `.params` figures of docs/review/13 section 5.1 (check_params_format.py, check_params_parser.py).
mod common;
use ss_assets::ark::{sniff, ArkSource, Kind};
use ss_assets::params::{parse, Value};
use std::collections::BTreeMap;

#[test]
fn params_over_all_archives() {
    let data = data_or_skip!();
    let mut t: BTreeMap<&str, u64> = BTreeMap::new();
    let mut add = |k, n| *t.entry(k).or_default() += n;
    for a in &common::all_arks(&data) {
        for e in a.entries().iter().filter(|e| e.stored > 0) {
            if sniff(&a.head(e, 16).unwrap()) != Kind::Params {
                continue;
            }
            let d = a.read(e).unwrap();
            add("non_ascii_files", u64::from(!d.is_ascii()));
            let p = parse(&d);
            add("files", 1);
            add("directories", p.directories.len() as u64);
            add("empty", p.empty_values as u64);
            add("lost_names", p.lost_names as u64);
            add("dropped_values", p.dropped_values as u64);
            add("too_long", p.too_long as u64);
            add("entries", p.entries.len() as u64);
            add("crlf", u64::from(d.windows(2).filter(|w| *w == b"\r\n").count() == d.iter().filter(|&&c| c == b'\n').count()));
            for en in &p.entries {
                add(
                    match &en.value {
                        Value::Int(_) => "int",
                        Value::Float(_) => "float",
                        Value::Bool(_) => "bool",
                        Value::Str { quoted: true, .. } => "str_quoted",
                        Value::Str { quoted: false, .. } => "str_word",
                        Value::IntList(_) | Value::FloatList(_) => "array",
                    },
                    1,
                );
                add("ranged", u64::from(en.range.is_some()));
            }
        }
    }
    for (k, v) in &t {
        println!("FIG params.{k}={v}");
    }
    assert_eq!(t["files"], 1302);
    // docs/review/13 counts 390,935 assignment lines with a regular expression; the exe's lexer loads fewer:
    // 6,306 `NAME0; = bool;` lines lose their name, 24 values have a malformed range, 1 list starts with a word.
    assert_eq!((t["float"], t["int"], t["str_quoted"], t["empty"]), (243_981, 13_194, 24_912, 10_248));
    assert_eq!(t["bool"] + 6_306, 84_052);
    assert_eq!((t["str_word"] + 24, t["array"] + 1, t["dropped_values"]), (9_669, 4_879, 25));
    assert_eq!(t["entries"] + t["empty"] + t["dropped_values"] + 6_306, 390_935);
    assert_eq!((t["too_long"], t["crlf"]), (0, 1_302));
    assert_eq!(t.get("non_ascii_files").copied().unwrap_or(0), 0);
}
