//! Vertex declarations against the vertex shaders of the models (docs/35 section 8).
mod common;
use ss_assets::ark::{sniff, ArkSource, Kind};
use ss_assets::model::Model;
use ss_materials::render_state::{vertex_elements, vertex_layout};
use ss_materials::{model_materials, Library};
use std::collections::BTreeMap;
use std::path::PathBuf;

macro_rules! data_or_skip {
    () => {
        match common::game_data() {
            Some(d) => d,
            None => {
                eprintln!("SKIP: game data absent");
                return;
            }
        }
    };
}

fn library_path(ark: &common::FileArk) -> PathBuf {
    let name = ark.name();
    match name.strip_suffix(".static.ark") {
        Some(n) => ark.path.parent().unwrap().parent().unwrap().parent().unwrap().join(format!("{n}.ark")),
        None => ark.path.clone(),
    }
}

#[test]
fn declarations_feed_the_vertex_shaders() {
    let data = data_or_skip!();
    let arks = common::all_arks(&data);
    let libs: BTreeMap<PathBuf, Library> =
        arks.iter().filter_map(|a| Some((a.path.clone(), Library::from_ark(a))).filter(|(_, l)| !l.irds.is_empty())).collect();
    let empty = Library::default();
    let (mut pairs, mut missing, mut unused, mut unsupported, mut attrs) = (0usize, 0usize, 0usize, 0usize, 0usize);
    let mut missing_kinds: BTreeMap<(u8, u8), usize> = BTreeMap::new();
    let mut bad_decl = 0;
    for ark in &arks {
        for e in ark.entries().iter().filter(|e| e.stored > 0) {
            if sniff(&ark.head(e, 16).unwrap()) != Kind::R0108 {
                continue;
            }
            let Ok(m) = Model::parse(&ark.read(e).unwrap()) else { continue };
            let own = libs.get(&library_path(ark)).unwrap_or(&empty);
            let mm = model_materials(&m, &[own], 0);
            for pe in &mm.entries {
                let Ok(mat) = &pe.material else { continue };
                let Some(decl) = m.decls.get(pe.decl as usize) else {
                    bad_decl += 1;
                    continue;
                };
                let Ok(vs) = ss_shader::parse(mat.shader.vs_code()) else { continue };
                let l = vertex_layout(&vertex_elements(decl), &vs);
                pairs += 1;
                missing += usize::from(!l.missing.is_empty());
                for (u, i, _) in &l.missing {
                    *missing_kinds.entry((*u, *i)).or_default() += 1;
                }
                unused += usize::from(l.unused > 0);
                unsupported += l.unsupported;
                attrs += l.attributes.len();
            }
        }
    }
    println!("FIG decl_pairs={pairs} bad_decl_index={bad_decl} with_missing_input={missing} with_unused_element={unused} unsupported_elements={unsupported} attributes={attrs}");
    println!("FIG missing_inputs={missing_kinds:?}");
    assert_eq!(unsupported, 0, "every element type the data uses has a wgpu format");
    assert_eq!(missing, 0, "every vertex-shader input is declared by the model");
}
