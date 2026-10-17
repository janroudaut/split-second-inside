//! Lists the constants the material records do not supply (engine-fed) over the models of one level, by stage and name.
#[path = "../tests/common/mod.rs"]
mod common;
use ss_assets::ark::{sniff, ArkSource, Kind};
use ss_assets::model::Model;
use ss_materials::materials::Source;
use ss_materials::{model_materials, Library};
use std::collections::BTreeMap;

fn main() {
    let level = std::env::args().nth(1).unwrap_or_else(|| "downtown".into());
    let data = common::game_data().expect("game data");
    let (_, main, statics, _) = common::levels(&data).into_iter().find(|l| l.0 == level).expect("level");
    let lib = Library::from_ark(&main);
    let mut names: BTreeMap<(String, String, u32, u32), usize> = BTreeMap::new();
    for e in statics.entries().iter().filter(|e| e.stored > 0) {
        let Some(d) = statics.read(e) else { continue };
        if sniff(&d) != Kind::R0108 {
            continue;
        }
        let Ok(m) = Model::parse(&d) else { continue };
        for en in model_materials(&m, &[&lib], 1).entries {
            let Ok(mat) = en.material else { continue };
            for b in mat.bindings().unwrap() {
                if matches!(b.source, Source::Engine) && b.kind == ss_materials::cxf::FLOAT4 {
                    *names.entry((format!("{:?}", b.stage), b.name.to_owned(), b.code_register(), b.count)).or_default() += 1;
                }
            }
        }
    }
    let mut v: Vec<_> = names.into_iter().collect();
    v.sort_by_key(|x| std::cmp::Reverse(x.1));
    for ((st, n, r, c), k) in v.iter().take(70) {
        println!("{k:7} {st:6} {n} reg {r} x{c}");
    }
}
