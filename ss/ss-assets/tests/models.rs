//! r0108 figures of docs/17 sections 5.2 to 5.5 (check_r0108_format.py, check_formats_open.py).
mod common;
use ss_assets::ark::{find, sniff, stream_hash, ArkSource, Kind};
use ss_assets::model::{AuxStreams, Model, StreamLoc, Variant};
use std::collections::BTreeMap;

#[derive(Default, Debug)]
struct Tally(BTreeMap<&'static str, u64>);
impl Tally {
    fn add(&mut self, k: &'static str, n: u64) {
        *self.0.entry(k).or_default() += n;
    }
    fn get(&self, k: &str) -> u64 {
        self.0.get(k).copied().unwrap_or(0)
    }
}

fn model_entries<'a>(a: &'a common::FileArk) -> impl Iterator<Item = ss_assets::ark::Entry> + 'a {
    a.entries().iter().filter(|e| e.stored > 0 && sniff(&a.head(e, 16).unwrap()) == Kind::R0108).copied()
}

#[test]
fn models_over_all_archives() {
    let data = data_or_skip!();
    let arks = common::all_arks(&data);
    let by_name: BTreeMap<String, usize> = arks.iter().enumerate().map(|(i, a)| (a.name(), i)).collect();
    let mut t = Tally::default();
    for a in &arks {
        let name = a.name();
        let is_static = name.ends_with(".static.ark");
        let sibling = match name.strip_suffix(".static.ark") {
            Some(n) => Some(&arks[by_name[&format!("{n}.stream.ark")]]),
            None => Some(a),
        };
        for e in model_entries(a) {
            let d = a.read(&e).unwrap();
            t.add("models", 1);
            let m = match Model::parse(&d) {
                Ok(m) => m,
                Err(_) => {
                    t.add("parse_fail", 1);
                    continue;
                }
            };
            let is_b = m.variant == Variant::B;
            t.add("all_decls", m.decls.len() as u64);
            t.add("all_buffers", m.buffers.len() as u64);
            t.add("all_bounds", m.bounds.len() as u64);
            t.add("all_records", m.bounds.iter().map(|b| b.records.len() as u64).sum());
            t.add("all_members", m.members().count() as u64);
            t.add("all_nodes", m.nodes.len() as u64);
            t.add("all_draws", m.draws.len() as u64);
            t.add(if is_b { "B" } else { "A" }, 1);
            if is_b {
                t.add(if name.ends_with("powerplays.ark") || name == "resident.ark" { "B_in_pp_resident" } else { "B_elsewhere" }, 1);
            }
            let loc = m.stream_loc(&d);
            t.add(
                match loc {
                    StreamLoc::Internal(_) => "stream_internal",
                    StreamLoc::External => "stream_external",
                    StreamLoc::None => "stream_none",
                },
                1,
            );
            if !is_b {
                t.add("A_nodes", m.nodes.len() as u64);
                t.add("A_draws", m.draws.len() as u64);
                t.add("A_nodes_bound", m.nodes.iter().filter(|n| n.draw.is_some()).count() as u64);
                t.add("A_draw_eq_node", m.nodes.iter().enumerate().filter(|(i, n)| n.draw == Some(*i)).count() as u64);
                t.add("A_minmax_ok", u64::from(m.nodes.iter().all(|n| (0..3).all(|k| n.min[k] <= n.max[k]))));
            }
            let bin;
            let stream: Option<&[u8]> = match loc {
                StreamLoc::Internal(s) => {
                    if let Some(p) = &m.prefix {
                        t.add("B_footer_ok", u64::from(d[p.stream_start - 20..p.stream_start] == footer(d.len() - p.stream_start)));
                    } else {
                        t.add("A_footer_int_ok", u64::from(d[s - 20..s] == footer(d.len() - s)));
                    }
                    Some(&d[s..])
                }
                StreamLoc::External => {
                    if !is_b {
                        t.add("A_footer_ext_ok", 1);
                    }
                    if !is_static {
                        t.add("R_external", 1);
                    }
                    match sibling {
                        Some(sib) => {
                            let h = stream_hash(e.hash);
                            match find(sib.entries(), h) {
                                Some(be) => {
                                    bin = sib.read(be).unwrap();
                                    let sz = u32::from_le_bytes(bin[4..8].try_into().unwrap()) as usize;
                                    t.add(if is_static { "ext_bin" } else { "R_ext_bin" }, 1);
                                    t.add(if is_static { "ext_hdr_ok" } else { "R_ext_hdr_ok" }, u64::from(bin[..4] == [0; 4] && bin[8..12] == [0; 4] && sz == bin.len() - 12));
                                    let end = m.buffers.iter().map(|b| (b.offset + b.size) as usize).max().unwrap_or(0);
                                    t.add(if is_static { "ext_size_ok" } else { "R_ext_size_ok" }, u64::from(end >= sz && sz + 40 >= end));
                                    Some(&bin[12..])
                                }
                                None => {
                                    t.add("ext_missing", 1);
                                    None
                                }
                            }
                        }
                        None => None
                    }
                }
                StreamLoc::None => None,
            };
            let Some(st) = stream else { continue };
            let ms = m.meshes(st);
            let resident_ext = !is_static && loc == StreamLoc::External;
            let (dk, mk, gk): (&'static str, &'static str, &'static str) = if is_b {
                ("B_draws", "B_meshes", "B_good")
            } else if resident_ext {
                ("R_draws", "R_meshes", "R_good")
            } else {
                ("A_draws_decoded", "A_meshes", "A_good")
            };
            t.add(dk, m.draws.len() as u64);
            t.add(mk, ms.len() as u64);
            t.add(gk, ms.iter().filter(|x| x.score > 0.95).count() as u64);
            for x in ms.iter().filter(|x| m.draws[x.draw].wide()) {
                t.add("wide_meshes", 1);
                t.add("wide_good", u64::from(x.score > 0.95));
                t.add("wide_triangles_not_fanned", u64::from(x.indices.chunks_exact(3).filter(|t| t[1] == 0).count() * 10 < x.indices.len() / 3));
            }
            t.add("big_not_wide", m.draws.iter().filter(|d| d.count > 0xFFFF && !d.wide()).count() as u64);
            t.add("wide_bound", m.nodes.iter().filter(|n| n.buffer.is_some() && n.draw.is_some_and(|d| m.draws[d].wide())).count() as u64);
            t.add("wide_draws", m.draws.iter().filter(|d| d.wide()).count() as u64);
            if !is_b && !resident_ext && !m.bounds.is_empty() && !m.nodes.is_empty() && !ms.is_empty() {
                let (mut lo, mut hi) = ([f32::INFINITY; 3], [f32::NEG_INFINITY; 3]);
                for x in &ms {
                    let (l, h) = x.used_extent(&m.decls[x.decl]).unwrap();
                    for k in 0..3 {
                        lo[k] = lo[k].min(l[k]);
                        hi[k] = hi[k].max(h[k]);
                    }
                }
                let (blo, bhi) = m.header_box().unwrap();
                let err = (0..3).map(|k| (lo[k] - blo[k]).abs().max((hi[k] - bhi[k]).abs())).fold(0f32, f32::max);
                let diag = (0..3).map(|k| ((bhi[k] - blo[k]) as f64).powi(2)).sum::<f64>().sqrt();
                t.add("union_models", 1);
                t.add("union_ok", u64::from((err as f64) < 0.005 * diag + 0.1));
            }
            if let Some(p) = &m.prefix {
                for g in &p.groups {
                    let Some(buf) = m.buffers.get(g.buffer as usize) else { continue };
                    let Some(aux) = p.aux(st, g) else { continue };
                    let n = (g.c * g.m) as usize;
                    t.add("B_groups", 1);
                    t.add("B_sizes_ok", u64::from(g.size == [16 * n as u32, 8 * n as u32, 8 * n as u32] && g.off[1] == g.off[0] + g.size[0] && g.off[2] == g.off[1] + g.size[1]));
                    let k = buf.count as usize;
                    let Some(decl) = m.decls.iter().find(|x| x.stride == buf.stride) else { continue };
                    let vb = &st[buf.offset as usize..buf.offset as usize + k * buf.stride as usize];
                    let pos = ss_assets::model::decode_positions(vb, buf.stride as usize, decl).unwrap();
                    for (i, pv) in pos.iter().enumerate().take(k.min(aux.rows())) {
                        let r: [f32; 8] = AuxStreams::f16_row(aux.pos_normal, i);
                        t.add("B_rows", 1);
                        let eq = (0..3).all(|c| (r[c] - pv[c]).abs() <= 1e-3 + (2f32).powi(-10) * pv[c].abs() || (r[c].is_nan() && pv[c].is_nan()));
                        t.add("B_pos_eq", u64::from(eq));
                        t.add("B_w_is_1", u64::from(r[3] == 1.0));
                        let ix: [f32; 4] = AuxStreams::f16_row(aux.indices, i);
                        t.add("B_idx_int", u64::from(ix.iter().all(|x| *x == x.round())));
                        let w: [f32; 4] = AuxStreams::f16_row(aux.weights, i);
                        let sm: f64 = w.iter().map(|x| *x as f64).sum();
                        t.add("B_w_ok", u64::from(w.iter().all(|x| (0.0..=1.0).contains(x)) && ((sm - 1.0).abs() < 0.02 || sm == 0.0)));
                        t.add("B_w_zero", u64::from(sm == 0.0));
                    }
                }
            }
        }
    }
    for (k, v) in &t.0 {
        println!("FIG model.{k}={v}");
    }
    assert_eq!(t.get("parse_fail"), 0);
    // docs/17 quotes the 12,346 extracted files; the 15 entries whose resolved name has another extension add
    // 11 variant A files (77 nodes, draws, meshes) and 4 variant B files (32 draws, meshes).
    assert_eq!((t.get("models"), t.get("A"), t.get("B")), (12_361, 11_396, 965));
    assert_eq!(t.get("B_in_pp_resident"), 965);
    assert_eq!(t.get("A_minmax_ok"), 11_396);
    assert_eq!(t.get("A_nodes") - t.get("A_nodes_bound"), 16);
    assert_eq!((t.get("stream_external"), t.get("stream_none")), (4_220, 26));
    assert_eq!(t.get("A_footer_ext_ok"), 4_220);
    assert_eq!((t.get("ext_bin"), t.get("ext_hdr_ok"), t.get("ext_size_ok")), (4_165, 4_165, 4_165));
    // the 55 external models of resident find their .bin in resident itself (docs/17 section 6.2)
    assert_eq!((t.get("R_external"), t.get("R_ext_bin"), t.get("R_ext_hdr_ok"), t.get("R_ext_size_ok"), t.get("ext_missing")), (55, 55, 55, 55, 0));
    assert_eq!(t.get("B_good"), 4_337);
    // bit 1 of the draw offset marks 32-bit indices (V29): 87 draws, all above 65,535 indices, and no 16-bit draw has that bit; each one bound to a node gives a mesh, none a fan to vertex 0
    let wide = t.get("wide_draws");
    assert_eq!(wide, 87);
    assert_eq!(t.get("big_not_wide"), 0);
    assert_eq!(t.get("wide_meshes"), t.get("wide_bound"));
    assert_eq!(t.get("wide_triangles_not_fanned"), t.get("wide_meshes"));
    // docs/17: the union of the meshes matches the header box for 11,021 of 11,265 models (+11 / +11 for the odd files)
    assert_eq!((t.get("union_models"), t.get("union_ok")), (11_276, 11_035));
    assert_eq!(t.get("B_footer_ok"), 965);
    assert_eq!(t.get("A_footer_int_ok"), 7_111);
    assert_eq!((t.get("A_nodes"), t.get("A_draw_eq_node")), (299_537, 299_338));
    assert_eq!((t.get("A_draws_decoded"), t.get("A_meshes"), t.get("A_good")), (298_593, 298_503, 297_248));
    assert_eq!((t.get("B_draws"), t.get("B_meshes")), (6_067, 6_067));
    assert_eq!((t.get("B_groups"), t.get("B_sizes_ok")), (1_907, 1_907));
    let rows = t.get("B_rows");
    assert_eq!(rows - t.get("B_pos_eq"), 376);
    assert_eq!((t.get("B_idx_int"), t.get("B_w_ok")), (rows, rows));
}

#[test]
fn truncated_input_never_panics() {
    let data = data_or_skip!();
    let a = common::FileArk::open(&data.join("environments/levels/end_sequence/sectors/end_sequence.static.ark"));
    let e = a.entries().iter().find(|e| e.stored > 2000).unwrap();
    let d = a.read(e).unwrap();
    for cut in (0..d.len().min(4000)).step_by(7) {
        let _ = Model::parse(&d[..cut]);
    }
    let mut x = d.clone();
    for i in (0..x.len().min(3000)).step_by(13) {
        x[i] ^= 0xa5;
        let _ = Model::parse(&x).map(|m| m.meshes(&x));
    }
}

fn footer(p: usize) -> Vec<u8> {
    [1u32, 0, 0, p as u32, 0].iter().flat_map(|x| x.to_le_bytes()).collect()
}
