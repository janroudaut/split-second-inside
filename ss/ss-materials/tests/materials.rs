//! Material data over the whole game: parse figures, CXF/RDHS/IRDS/CTAB agreement, model resolution.
mod common;
use common::FileArk;
use ss_assets::ark::{sniff, ArkSource, Kind};
use ss_assets::model::Model;
use ss_materials::cxf::{FLOAT4, SAMPLER};
use ss_materials::{model_materials, passes, Library, Missing};
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

fn pairs(lib: &Library) -> usize {
    lib.cxf.iter().map(|c| c.blocks.len()).sum()
}

#[test]
fn libraries_parse_and_agree() {
    let data = data_or_skip!();
    let (mut irds_files, mut records, mut rdhs_files, mut rdhs_blocks, mut cxf_files, mut cxf_blocks) = (0, 0, 0, 0, 0, 0);
    let (mut errors, mut dup, mut conflict, mut archives, mut conflicting) = (0, 0, 0, 0, 0);
    let (mut shaders_parsed, mut same, mut differ, mut packed, mut table_only, mut ctab_only) = (0, 0, 0, 0, 0, 0);
    let mut word2 = BTreeSet::new();
    let mut digits: BTreeMap<String, usize> = BTreeMap::new();
    for ark in common::all_arks(&data) {
        let lib = Library::from_ark(&ark);
        if lib.cxf.is_empty() && lib.irds.is_empty() && lib.rdhs.is_empty() {
            continue;
        }
        archives += 1;
        errors += lib.errors.len();
        dup += lib.duplicate_keys;
        conflicting += lib.conflicting_keys;
        conflict += lib.conflicting_shaders;
        irds_files += lib.irds.len();
        records += lib.records().count();
        rdhs_files += lib.rdhs.len();
        rdhs_blocks += lib.rdhs.iter().map(|r| r.blocks.len()).sum::<usize>();
        cxf_files += lib.cxf.len();
        cxf_blocks += pairs(&lib);
        let c: BTreeSet<&str> = lib.cxf.iter().flat_map(|f| f.blocks.iter().map(|b| b.name.as_str())).collect();
        let r: BTreeSet<&str> = lib.rdhs.iter().flat_map(|f| f.blocks.iter().map(|b| b.name.as_str())).collect();
        assert_eq!(c, r, "{}: CXF block names differ from RDHS block names", ark.name());
        for f in &lib.cxf {
            word2.insert(f.word2);
            let mut by_base: BTreeMap<&str, String> = BTreeMap::new();
            for b in &f.blocks {
                by_base.entry(&b.name[1..]).or_default().push(b.name.as_bytes()[0] as char);
                for (code, st) in [(f.code(&b.vs), &b.vs), (f.code(&b.ps), &b.ps)] {
                    let sh = ss_shader::parse(code).unwrap_or_else(|e| panic!("{} {}: {e}", ark.name(), b.name));
                    shaders_parsed += 1;
                    assert!(st.consts.iter().all(|c| c.kind == FLOAT4 || c.kind == SAMPLER));
                    let ctab: Vec<_> = sh.ctab.iter().filter(|c| c.reg_set == 2 || c.reg_set == 3).collect();
                    for t in &st.consts {
                        match ctab.iter().find(|c| c.name == t.name) {
                            None => table_only += 1,
                            Some(c) if u32::from(c.index) == t.register && u32::from(c.count) == t.count => same += 1,
                            Some(c) => {
                                differ += 1;
                                packed += usize::from(c.name == "gPackedOutput");
                            }
                        }
                    }
                    ctab_only += ctab.iter().filter(|c| !st.consts.iter().any(|t| t.name == c.name)).count();
                }
            }
            for (_, d) in by_base {
                *digits.entry(d).or_default() += 1;
            }
        }
    }
    println!("FIG archives_with_materials={archives} irds_files={irds_files} records={records} rdhs_files={rdhs_files} rdhs_blocks={rdhs_blocks}");
    println!("FIG cxf_files={cxf_files} cxf_blocks={cxf_blocks} errors={errors} duplicate_keys={dup} conflicting_keys={conflicting} conflicting_shaders={conflict}");
    println!("FIG shaders_parsed={shaders_parsed} same={same} differ={differ} differ_gpackedoutput={packed} table_only={table_only} ctab_only={ctab_only} word2_distinct={}", word2.len());
    println!("FIG digit_sets={digits:?}");
}

#[test]
fn records_bind_to_cxf_tables() {
    let data = data_or_skip!();
    let (mut records, mut no_shader, mut variant_hit) = (0, 0, 0);
    let mut hits = [0usize; 6];
    let (mut p_total, mut p_present, mut p_ok, mut s_total, mut s_present, mut s_ok) = (0, 0, 0, 0, 0, 0);
    for ark in common::all_arks(&data) {
        let lib = Library::from_ark(&ark);
        for r in lib.records() {
            records += 1;
            let Some(sh) = lib.shader(&r.shader, 0) else {
                no_shader += 1;
                continue;
            };
            variant_hit += usize::from(sh.variant_hit);
            for (v, h) in hits.iter_mut().enumerate() {
                let s = lib.shader(&r.shader, v as u8).expect("fallback to the base name");
                *h += usize::from(s.variant_hit);
            }
            for (params, st) in [(&r.vs, &sh.block.vs), (&r.ps, &sh.block.ps)] {
                for p in params {
                    p_total += 1;
                    if let Some(c) = st.consts.iter().find(|c| c.name == p.name && c.kind == FLOAT4) {
                        p_present += 1;
                        p_ok += usize::from(c.register == p.register && c.count as usize == p.values.len());
                    }
                }
            }
            for s in &r.samplers {
                s_total += 1;
                if let Some(c) = sh.block.ps.consts.iter().find(|c| c.name == s.name && c.kind == SAMPLER) {
                    s_present += 1;
                    s_ok += usize::from(c.register == s.slot);
                }
            }
        }
    }
    println!("FIG records={records} no_shader={no_shader} variant0_hit={variant_hit} hits_by_digit={hits:?}");
    println!("FIG params={p_total} params_in_table={p_present} params_register_ok={p_ok} samplers={s_total} samplers_in_table={s_present} samplers_slot_ok={s_ok}");
    assert_eq!(no_shader, 0);
    assert_eq!(p_present, p_ok);
    assert_eq!(s_present, s_ok);
}

fn library_path(ark: &FileArk) -> PathBuf {
    let name = ark.name();
    match name.strip_suffix(".static.ark") {
        Some(n) => ark.path.parent().unwrap().parent().unwrap().parent().unwrap().join(format!("{n}.ark")),
        None => ark.path.clone(),
    }
}

#[test]
fn model_materials_resolve() {
    let data = data_or_skip!();
    let arks = common::all_arks(&data);
    let libs: BTreeMap<PathBuf, Library> =
        arks.iter().filter_map(|a| Some((a.path.clone(), Library::from_ark(a))).filter(|(_, l)| !l.irds.is_empty())).collect();
    let all: Vec<&Library> = libs.values().collect();
    let empty = Library::default();
    let (mut models, mut errors, mut entries, mut resolved, mut elsewhere, mut variants) = (0, 0, 0, 0, 0, 0);
    let (mut no_record, mut no_shader, mut unref, mut draws_total, mut draws_no_entry_node) = (0, 0, 0, 0, 0);
    let mut hist: BTreeMap<(String, Missing), usize> = BTreeMap::new();
    let mut pass_hist: BTreeMap<u32, usize> = BTreeMap::new();
    let (mut unnamed_pass, mut ambiguous) = (0, 0);
    for ark in &arks {
        for e in ark.entries().iter().filter(|e| e.stored > 0) {
            if sniff(&ark.head(e, 16).unwrap()) != Kind::R0108 {
                continue;
            }
            let Ok(m) = Model::parse(&ark.read(e).unwrap()) else {
                errors += 1;
                continue;
            };
            models += 1;
            let own = libs.get(&library_path(ark)).unwrap_or(&empty);
            let mm = model_materials(&m, &[own], 0);
            draws_total += m.draws.len();
            unref += mm.unreferenced_draws.len();
            let grouped = mm.by_draw();
            assert_eq!(grouped.len() + mm.unreferenced_draws.len(), m.draws.len());
            assert_eq!(grouped.values().map(Vec::len).sum::<usize>(), mm.entries.iter().filter(|e| e.draw.is_some()).count());
            for pe in &mm.entries {
                entries += 1;
                draws_no_entry_node += usize::from(pe.draw.is_none());
                *pass_hist.entry(pe.pass_key).or_default() += 1;
                unnamed_pass += usize::from(passes::pass_name(pe.pass_key).is_none());
                match &pe.material {
                    Ok(mat) => {
                        resolved += 1;
                        ambiguous += usize::from(own.candidates(pe.material_key).any(|c| c != mat.record));
                        variants += usize::from(mat.shader.variant_hit);
                    }
                    Err(why) => {
                        match why {
                            Missing::Record => no_record += 1,
                            Missing::Shader => no_shader += 1,
                        }
                        *hist.entry((ark.name(), *why)).or_default() += 1;
                        if ss_materials::resolve(&all, pe.material_key, 0).is_ok() {
                            elsewhere += 1;
                        }
                    }
                }
            }
        }
    }
    println!("FIG models={models} model_errors={errors} draws={draws_total} entries={entries} entries_no_draw={draws_no_entry_node} unreferenced_draws={unref}");
    println!("FIG resolved={resolved} variant0_hit={variants} unresolved_record={no_record} unresolved_shader={no_shader} resolved_in_other_archive={elsewhere} ambiguous_entries={ambiguous}");
    println!("FIG pass_keys={} unnamed_pass_entries={unnamed_pass}", pass_hist.len());
    println!("FIG unresolved_by_archive={hist:?}");
}

#[test]
fn bindings_by_name() {
    use ss_materials::materials::Source;
    let data = data_or_skip!();
    let (mut mats, mut total, mut material, mut sampler, mut engine, mut no_ctab, mut vs_samplers) = (0, 0, 0, 0, 0, 0, 0);
    for ark in common::all_arks(&data) {
        let lib = Library::from_ark(&ark);
        for k in lib.keys() {
            let m = ss_materials::resolve(&[&lib], k, 0).unwrap();
            mats += 1;
            for b in m.bindings().unwrap() {
                total += 1;
                no_ctab += usize::from(b.ctab.is_none());
                match b.source {
                    Source::Material(_) => material += 1,
                    Source::Sampler(_) => sampler += 1,
                    Source::Engine => {
                        engine += 1;
                        vs_samplers += usize::from(b.kind == SAMPLER && b.stage == ss_shader::Stage::Vertex);
                    }
                }
            }
        }
    }
    println!("FIG materials={mats} bindings={total} from_record_params={material} from_record_samplers={sampler} engine={engine} no_ctab={no_ctab} vertex_samplers={vs_samplers}");
}

#[test]
fn truncated_files_never_panic() {
    let data = data_or_skip!();
    let ark = FileArk::open(&data.join("end_sequencepowerplays.ark"));
    let mut n = 0;
    for e in ark.entries().iter().filter(|e| e.stored > 0) {
        let k = sniff(&ark.head(e, 16).unwrap());
        if !matches!(k, Kind::Irds | Kind::Rdhs | Kind::Cxf) {
            continue;
        }
        let d = ark.read(e).unwrap();
        for cut in (0..d.len()).step_by((d.len() / 300).max(1)) {
            let t = d[..cut].to_vec();
            let failed = match k {
                Kind::Irds => ss_materials::irds::Irds::parse(&t).is_err(),
                Kind::Rdhs => ss_materials::rdhs::Rdhs::parse(&t).is_err(),
                _ => ss_materials::cxf::Cxf::parse(t).is_err(),
            };
            assert!(failed || k == Kind::Irds);
            n += 1;
        }
    }
    println!("FIG truncations={n}");
}

/// Which register the code itself reads for constants where the stage table and the CTAB disagree.
#[test]
fn registers_read_by_the_code() {
    use ss_shader::File;
    let data = data_or_skip!();
    let mut c = BTreeMap::<&str, usize>::new();
    let mut bump = |k: &'static str| *c.entry(k).or_default() += 1;
    for ark in common::all_arks(&data) {
        let lib = Library::from_ark(&ark);
        for f in &lib.cxf {
            for b in &f.blocks {
                for st in [&b.vs, &b.ps] {
                    let sh = ss_shader::parse(f.code(st)).unwrap();
                    let mut read = BTreeSet::new();
                    let mut rel = false;
                    for i in &sh.insts {
                        for s in &i.srcs {
                            if s.file == File::Const {
                                rel |= s.rel.is_some();
                                read.insert(s.index);
                            }
                        }
                    }
                    let hit = |lo: u32, n: u32| (lo..lo + n).any(|r| read.contains(&r));
                    let sampler_declared = |r: u32| sh.decls.iter().any(|d| d.file == File::Sampler && d.index == r);
                    for t in &st.consts {
                        let ct = sh.ctab.iter().find(|x| x.name == t.name && (x.reg_set == 3) == (t.kind == SAMPLER));
                        match (t.kind, ct) {
                            (FLOAT4, Some(x)) if u32::from(x.index) != t.register => {
                                bump("float rows with other registers");
                                let (a, z) = (hit(u32::from(x.index), u32::from(x.count)), hit(t.register, t.count));
                                bump(match (a, z) {
                                    (true, false) => "  code reads the CTAB register only",
                                    (false, true) => "  code reads the table register only",
                                    (true, true) => "  code reads both",
                                    (false, false) => "  code reads neither",
                                });
                                bump(if t.name == "gPackedOutput" { "  (gPackedOutput)" } else { "  (other name)" });
                                if t.name == "gPackedOutput" && a && !z {
                                    bump("  gPackedOutput: CTAB only");
                                }
                            }
                            (FLOAT4, None) => {
                                bump("float table-only rows");
                                bump(if hit(t.register, t.count) { "  code reads the table register" } else { "  code does not read it" });
                                bump(if rel { "  (stage has relative addressing)" } else { "  (no relative addressing)" });
                            }
                            (SAMPLER, None) => {
                                bump("sampler table-only rows");
                                bump(if sampler_declared(t.register) { "  declared in the code at the table register" } else { "  not declared there" });
                            }
                            _ => {}
                        }
                    }
                }
            }
        }
    }
    println!("FIG registers={c:?}");
}
