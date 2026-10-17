//! The `alphatest` pass: how many pixel shaders discard by themselves (`texkill`). The fixed-function test of the exe is guarded
//! by `[0xd71560]` (BSS, a tweak variable no data file sets), so the shaders decide whether the pass tests at all.
mod common;
use ss_assets::ark::{sniff, ArkSource, Kind};
use ss_assets::model::Model;
use ss_materials::{model_materials, passes, Library};
use ss_shader::Op;
use std::collections::BTreeMap;

#[test]
fn alphatest_shaders_discard_themselves() {
    let data = data_or_skip!();
    let mut by_pass: BTreeMap<&str, (usize, usize)> = BTreeMap::new();
    for (_, main, statics, _) in common::levels(&data) {
        let lib = Library::from_ark(&main);
        for e in statics.entries().iter().filter(|e| e.stored > 0) {
            let Some(d) = statics.read(e) else { continue };
            if sniff(&d) != Kind::R0108 {
                continue;
            }
            let Ok(m) = Model::parse(&d) else { continue };
            for en in model_materials(&m, &[&lib], 1).entries {
                let (Ok(mat), Some(name)) = (en.material, passes::pass_name(en.pass_key)) else { continue };
                let Ok(ps) = ss_shader::parse(mat.shader.ps_code()) else { continue };
                let c = by_pass.entry(name).or_default();
                c.0 += 1;
                c.1 += usize::from(ps.insts.iter().any(|i| i.op == Op::TexKill));
            }
        }
    }
    for (p, (n, k)) in &by_pass {
        println!("FIG alphatest.{p}: entries={n} with_texkill={k}");
    }
    let (n, k) = by_pass["alphatest"];
    assert!(n > 1000 && k * 100 >= n * 99, "{k} of {n}");
}
