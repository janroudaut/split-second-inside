mod common;
use ss_assets::ark::ArkSource;
use ss_level::description::{LevelArchives, LevelDescription};
use ss_level::names::LevelFile;
use ss_powerplay::anim;

#[test]
fn bindings() {
    let data = data_or_skip!();
    let pp = common::powerplays(&data);
    let res = common::resident(&data);
    for (name, main, _st, stream) in common::levels(&data).iter().filter(|l| l.0 == "downtown") {
        let a = LevelArchives { name, main, stream, powerplays: pp.iter().map(|x| x as &dyn ArkSource).collect(), resident: Some(&res) };
        let d = LevelDescription::build(&a);
        for st in &d.subtracks {
            let Some(b) = a.file(&LevelFile::PowerplayBodies(st.letter)) else { continue };
            let pack = anim::read(&b).unwrap();
            let (mut n5, mut hit, mut dup) = (0, 0, 0);
            for (_, tl) in &st.timelines {
                for e in tl.effects.iter().filter(|e| e.kind == 5) {
                    n5 += 1;
                    let key = ss_level::names::model_path(&e.name).trim_end_matches(".model").to_ascii_lowercase();
                    let m = pack.systems.iter().filter(|s| s.key() == key).count();
                    hit += (m > 0) as usize;
                    if m == 0 && std::env::var_os("SHOW").is_some() { println!("  no system: {key}"); }
                    dup += (m > 1) as usize;
                }
            }
            println!("{name} {}: definitions {} timelines {} type5 entries {n5}, with a system {hit}, with several {dup}; systems {} bodies {}", st.letter, st.definitions.len(), st.timelines.len(), pack.systems.len(), pack.bodies.len());
        }
    }
}

fn load_model(pp: &[common::FileArk], path: &str) -> Option<Vec<u8>> {
    let h = ss_level::names::hash(path);
    pp.iter().find_map(|a| ss_level::description::fetch(a as &dyn ArkSource, h))
}

#[test]
fn palette_mapping() {
    let data = data_or_skip!();
    let pp = common::powerplays(&data);
    let res = common::resident(&data);
    for (name, main, _st, stream) in common::levels(&data).iter().filter(|l| l.0 == "downtown") {
        let a = LevelArchives { name, main, stream, powerplays: pp.iter().map(|x| x as &dyn ArkSource).collect(), resident: Some(&res) };
        let b = a.file(&LevelFile::PowerplayBodies('b')).unwrap();
        let pack = anim::read(&b).unwrap();
        for key in ["pa03_heli_explode01_a", "pp09_crn_girder_drpt_a", "pp12_cab_trailer_01_a", "pp09_crn_girder_drpb_a"] {
            let s = pack.systems.iter().find(|s| s.key().ends_with(key)).unwrap();
            let Some(d) = load_model(&pp, &format!("{}.model", s.key())) else { println!("{key}: no model"); continue };
            let m = ss_assets::model::Model::parse(&d).unwrap();
            let Some(prefix) = &m.prefix else { println!("{key}: variant A"); continue };
            let st = &d[prefix.stream_start..];
            let sk = s.skeleton.as_ref().unwrap();
            let rest = ss_powerplay::pose::world(sk, &sk.reference);
            let (mut sum_id, mut sum_map, mut n) = (0.0f64, 0.0f64, 0usize);
            let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
            for g in &prefix.groups { let aux = prefix.aux(st, g).unwrap(); for i in 0..aux.rows() { let p = ss_assets::model::AuxStreams::f16_row::<4>(aux.pos_normal, i); for k in 0..3 { lo[k] = lo[k].min(p[k]); hi[k] = hi[k].max(p[k]); } } }
            let (mut blo, mut bhi) = ([f32::MAX; 3], [f32::MIN; 3]);
            for r in &rest { for k in 0..3 { blo[k] = blo[k].min(r.t[k]); bhi[k] = bhi[k].max(r.t[k]); } }
            println!("{key}: vertices {lo:?}..{hi:?} bones {blo:?}..{bhi:?} root {:?}", rest[0].t);
            for g in &prefix.groups {
                let aux = prefix.aux(st, g).unwrap();
                for i in 0..aux.rows() {
                    let idx = ss_assets::model::AuxStreams::f16_row::<4>(aux.indices, i);
                    let w = ss_assets::model::AuxStreams::f16_row::<4>(aux.weights, i);
                    let p = ss_assets::model::AuxStreams::f16_row::<4>(aux.pos_normal, i);
                    let k = (0..4).max_by(|&x, &y| w[x].total_cmp(&w[y])).unwrap();
                    if w[k] < 0.99 { continue }
                    let bi = idx[k] as usize;
                    let dist = |bone: usize| { let t = rest[bone].t; (((p[0]-t[0]).powi(2) + (p[1]-t[1]).powi(2) + (p[2]-t[2]).powi(2)) as f64).sqrt() };
                    if bi >= rest.len() || bi >= s.bone_indices.len() { continue }
                    let nearest = (0..rest.len()).min_by(|&x, &y| dist(x).total_cmp(&dist(y))).unwrap();
                    sum_id += (nearest == bi) as usize as f64;
                    sum_map += (nearest == s.bone_indices[bi] as usize) as usize as f64;
                    n += 1;
                }
            }
            {
                let mut acc = vec![([0.0f64; 3], 0usize); rest.len()];
                for g in &prefix.groups { let aux = prefix.aux(st, g).unwrap(); for i in 0..aux.rows() {
                    let idx = ss_assets::model::AuxStreams::f16_row::<4>(aux.indices, i);
                    let w = ss_assets::model::AuxStreams::f16_row::<4>(aux.weights, i);
                    let p = ss_assets::model::AuxStreams::f16_row::<4>(aux.pos_normal, i);
                    let k = (0..4).max_by(|&x, &y| w[x].total_cmp(&w[y])).unwrap();
                    if w[k] < 0.99 { continue }
                    let bi = idx[k] as usize; if bi >= acc.len() { continue }
                    for c in 0..3 { acc[bi].0[c] += p[c] as f64; } acc[bi].1 += 1;
                } }
                let (mut d1, mut d2, mut nb) = (0.0f64, 0.0f64, 0);
                for (b, (sum, n)) in acc.iter().enumerate() { if *n < 20 { continue } let c: Vec<f64> = sum.iter().map(|x| x / *n as f64).collect();
                    let t = rest[b].t; d1 += ((c[0]-t[0] as f64).powi(2) + (c[1]-t[1] as f64).powi(2) + (c[2]-t[2] as f64).powi(2)).sqrt(); d2 += (c[0]*c[0]+c[1]*c[1]+c[2]*c[2]).sqrt(); nb += 1; }
                println!("{key}: bones with >=20 rigid vertices {nb}: mean |centroid - joint| {:.3}, mean |centroid| {:.3}", d1 / nb.max(1) as f64, d2 / nb.max(1) as f64);
            }
            {
                for (label, remap) in [("identity", false), ("remapped", true)] {
                    let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
                    for g in &prefix.groups { let aux = prefix.aux(st, g).unwrap(); for i in 0..aux.rows() {
                        let idx = ss_assets::model::AuxStreams::f16_row::<4>(aux.indices, i);
                        let w = ss_assets::model::AuxStreams::f16_row::<4>(aux.weights, i);
                        let p = ss_assets::model::AuxStreams::f16_row::<4>(aux.pos_normal, i);
                        let k = (0..4).max_by(|&x, &y| w[x].total_cmp(&w[y])).unwrap();
                        if w[k] < 0.99 { continue }
                        let mut bi = idx[k] as usize; if bi >= s.bone_indices.len() { continue }
                        if remap { bi = s.bone_indices[bi] as usize; }
                        let q = rest[bi].apply([p[0], p[1], p[2]]);
                        for c in 0..3 { lo[c] = lo[c].min(q[c]); hi[c] = hi[c].max(q[c]); }
                    } }
                    println!("{key}: world bbox ({label}) {lo:?}..{hi:?}");
                }
            }
            {
                let mut acc = vec![([0.0f64; 3], 0usize); rest.len()];
                for g in &prefix.groups { let aux = prefix.aux(st, g).unwrap(); for i in 0..aux.rows() {
                    let idx = ss_assets::model::AuxStreams::f16_row::<4>(aux.indices, i);
                    let w = ss_assets::model::AuxStreams::f16_row::<4>(aux.weights, i);
                    let p = ss_assets::model::AuxStreams::f16_row::<4>(aux.pos_normal, i);
                    let k = (0..4).max_by(|&x, &y| w[x].total_cmp(&w[y])).unwrap();
                    if w[k] < 0.99 { continue }
                    let bi = idx[k] as usize; if bi >= acc.len() { continue }
                    for c in 0..3 { acc[bi].0[c] += p[c] as f64; } acc[bi].1 += 1;
                } }
                for mapped in [false, true] {
                    let mut offs: Vec<[f64; 3]> = Vec::new();
                    for (b, (sum, n)) in acc.iter().enumerate() { if *n < 20 { continue }
                        let jb = if mapped { s.bone_indices[b] as usize } else { b };
                        let t = rest[jb].t; offs.push([t[0] as f64 - sum[0] / *n as f64, t[1] as f64 - sum[1] / *n as f64, t[2] as f64 - sum[2] / *n as f64]); }
                    let m: Vec<f64> = (0..3).map(|c| offs.iter().map(|o| o[c]).sum::<f64>() / offs.len() as f64).collect();
                    let rms = (offs.iter().map(|o| (0..3).map(|c| (o[c] - m[c]).powi(2)).sum::<f64>()).sum::<f64>() / offs.len() as f64).sqrt();
                    println!("{key}: joint - centroid offset ({}) mean {:?} rms residual {:.3} over {} bones", if mapped { "remapped" } else { "identity" }, m, rms, offs.len());
                }
            }
            {
                let spl = s.clips[0].decode().unwrap();
                let end = spl.sample(0.0).len();
                let _ = end;
                for time in [0.0f32, 2.0, 4.0] {
                  let tr = spl.sample(time);
                  let pal = ss_powerplay::pose::palette(sk, &tr, &s.clips[0].bone_of_track);
                  let mut inv = vec![0usize; s.bone_indices.len()];
                  for (i, &b) in s.bone_indices.iter().enumerate() { if (b as usize) < inv.len() { inv[b as usize] = i; } }
                  for (label, mode) in [("identity", 1), ("remapped", 2), ("inverse-remap", 3)] {
                    let mut pts: Vec<([f32; 3], usize)> = Vec::new();
                    for g in &prefix.groups { let aux = prefix.aux(st, g).unwrap(); for i in 0..aux.rows() {
                        let idx = ss_assets::model::AuxStreams::f16_row::<4>(aux.indices, i);
                        let w = ss_assets::model::AuxStreams::f16_row::<4>(aux.weights, i);
                        let p = ss_assets::model::AuxStreams::f16_row::<4>(aux.pos_normal, i);
                        if i % 7 != 0 { continue }
                        let mut q = [0.0f32; 3]; let mut tot = 0.0;
                        for k in 0..4 { if w[k] <= 0.0 { continue } let bi = idx[k] as usize; if bi >= s.bone_indices.len() { continue }
                            let b = match mode { 2 => s.bone_indices[bi] as usize, 3 => inv[bi], _ => bi };
                            let r = pal[b].apply([p[0], p[1], p[2]]); for c in 0..3 { q[c] += w[k] * r[c]; } tot += w[k]; }
                        if tot > 0.0 { pts.push((q, idx[0] as usize)); } else { pts.push(([p[0], p[1], p[2]], 9999)); }
                    } }
                    let mut close = 0usize;
                    for (a, (pa, ba)) in pts.iter().enumerate() {
                        let mut best = f32::MAX;
                        for (b, (pb, bb)) in pts.iter().enumerate() { if a == b || ba == bb { continue } let d = (0..3).map(|c| (pa[c] - pb[c]).powi(2)).sum::<f32>(); best = best.min(d); }
                        close += (best < 0.25 * 0.25) as usize;
                    }
                    println!("{key}: t={time} H1 skin {label}: vertices {} near another piece: {:.3}", pts.len(), close as f32 / pts.len().max(1) as f32);
                  }
                }
            }
            for (label, mode) in [("raw", 0), ("identity", 1), ("remapped", 2), ("inverse-remap", 3)] {
                let mut inv = vec![0usize; s.bone_indices.len()];
                for (i, &b) in s.bone_indices.iter().enumerate() { if (b as usize) < inv.len() { inv[b as usize] = i; } }
                let mut pts: Vec<([f32; 3], usize)> = Vec::new();
                for g in &prefix.groups { let aux = prefix.aux(st, g).unwrap(); for i in 0..aux.rows() {
                    let idx = ss_assets::model::AuxStreams::f16_row::<4>(aux.indices, i);
                    let w = ss_assets::model::AuxStreams::f16_row::<4>(aux.weights, i);
                    let p = ss_assets::model::AuxStreams::f16_row::<4>(aux.pos_normal, i);
                    let k = (0..4).max_by(|&x, &y| w[x].total_cmp(&w[y])).unwrap();
                    if w[k] < 0.99 || i % 7 != 0 { continue }
                    let bi = idx[k] as usize; if bi >= s.bone_indices.len() { continue }
                    let b = match mode { 2 => s.bone_indices[bi] as usize, 3 => inv[bi], _ => bi };
                    let q = if mode == 0 { [p[0], p[1], p[2]] } else { rest[b].apply([p[0], p[1], p[2]]) };
                    pts.push((q, bi));
                } }
                let mut close = 0usize;
                for (a, (pa, ba)) in pts.iter().enumerate() {
                    let mut best = f32::MAX;
                    for (b, (pb, bb)) in pts.iter().enumerate() { if a == b || ba == bb { continue } let d = (0..3).map(|c| (pa[c] - pb[c]).powi(2)).sum::<f32>(); best = best.min(d); }
                    close += (best < 0.25 * 0.25) as usize;
                }
                println!("{key}: {label}: vertices {} with another piece within 0.25 m: {:.3}", pts.len(), close as f32 / pts.len().max(1) as f32);
            }
            if let Some(dir) = std::env::var_os("DUMP") {
                let spl = s.clips[0].decode().unwrap();
                for (label, remap, time) in [("id0", false, 0.0f32), ("map0", true, 0.0), ("id1", false, 3.0), ("map1", true, 3.0)] {
                    let tr = spl.sample(time);
                    let pal = ss_powerplay::pose::palette(sk, &tr, &s.clips[0].bone_of_track);
                    let world_now = ss_powerplay::pose::world(sk, &ss_powerplay::pose::locals(sk, &tr, &s.clips[0].bone_of_track));
                    let mut out = String::new();
                    for g in &prefix.groups { let aux = prefix.aux(st, g).unwrap(); for i in 0..aux.rows() {
                        let idx = ss_assets::model::AuxStreams::f16_row::<4>(aux.indices, i);
                        let w = ss_assets::model::AuxStreams::f16_row::<4>(aux.weights, i);
                        let p = ss_assets::model::AuxStreams::f16_row::<4>(aux.pos_normal, i);
                        let mut q = [0.0f32; 3]; let mut tot = 0.0;
                        for k in 0..4 { if w[k] <= 0.0 { continue } let mut bi = idx[k] as usize; if remap { bi = s.bone_indices[bi] as usize; }
                            let r = world_now[bi].apply([p[0], p[1], p[2]]); for c in 0..3 { q[c] += w[k] * r[c]; } tot += w[k]; }
                        let _ = &pal;
                        if tot > 0.0 { out += &format!("{} {} {} {}\n", q[0], q[1], q[2], idx[0] as usize); }
                    } }
                    std::fs::write(std::path::Path::new(&dir).join(format!("{key}_{label}.txt")), out).unwrap();
                }
            }
            println!("{key}: rigid vertices {n} fraction whose assigned bone is the nearest: identity {:.3} remapped {:.3}", sum_id / n.max(1) as f64, sum_map / n.max(1) as f64);
        }
    }
}

#[test]
fn mapping_vote() {
    let data = data_or_skip!();
    let pp = common::powerplays(&data);
    let res = common::resident(&data);
    let (mut win_id, mut win_map, mut tie) = (0, 0, 0);
    for (name, main, _st, stream) in common::levels(&data).iter().filter(|l| l.0 == "downtown") {
        let a = LevelArchives { name, main, stream, powerplays: pp.iter().map(|x| x as &dyn ArkSource).collect(), resident: Some(&res) };
        for sub in ['a', 'b', 'c'] {
            let pack = anim::read(&a.file(&LevelFile::PowerplayBodies(sub)).unwrap()).unwrap();
            let mut seen = std::collections::BTreeSet::new();
            for s in &pack.systems {
                if s.clips.is_empty() || s.bone_indices.iter().enumerate().all(|(i, &b)| b as usize == i) || !seen.insert(s.key()) { continue }
                let Some(d) = load_model(&pp, &format!("{}.model", s.key())) else { continue };
                let Ok(m) = ss_assets::model::Model::parse(&d) else { continue };
                let Some(prefix) = &m.prefix else { continue };
                let Ok(spl) = s.clips[0].decode() else { continue };
                let st = &d[prefix.stream_start..];
                let sk = s.skeleton.as_ref().unwrap();
                let tr = spl.sample(0.0);
                let pal = ss_powerplay::pose::world(sk, &ss_powerplay::pose::locals(sk, &tr, &s.clips[0].bone_of_track));
                let mut score = [0.0f32; 2];
                for (mi, map) in [false, true].into_iter().enumerate() {
                    let mut pts: Vec<[f32; 3]> = Vec::new();
                    let mut bones: Vec<usize> = Vec::new();
                    for g in &prefix.groups { let aux = prefix.aux(st, g).unwrap(); for i in (0..aux.rows()).step_by(9) {
                        let idx = ss_assets::model::AuxStreams::f16_row::<4>(aux.indices, i);
                        let w = ss_assets::model::AuxStreams::f16_row::<4>(aux.weights, i);
                        let p = ss_assets::model::AuxStreams::f16_row::<4>(aux.pos_normal, i);
                        let k = (0..4).max_by(|&x, &y| w[x].total_cmp(&w[y])).unwrap();
                        if w[k] < 0.99 { continue }
                        let bi = idx[k] as usize; if bi >= s.bone_indices.len() { continue }
                        let b = if map { s.bone_indices[bi] as usize } else { bi };
                        pts.push(pal[b].apply([p[0], p[1], p[2]])); bones.push(bi);
                    } }
                    let mut close = 0;
                    for a in 0..pts.len() {
                        let mut best = f32::MAX;
                        for b in 0..pts.len() { if a == b || bones[a] == bones[b] { continue } best = best.min((0..3).map(|c| (pts[a][c] - pts[b][c]).powi(2)).sum::<f32>()); }
                        close += (best < 0.5 * 0.5) as usize;
                    }
                    score[mi] = close as f32 / pts.len().max(1) as f32;
                }
                if (score[0] - score[1]).abs() < 0.02 { tie += 1 } else if score[0] > score[1] { win_id += 1 } else { win_map += 1 }
                println!("{}: identity {:.3} remapped {:.3}", s.key(), score[0], score[1]);
            }
        }
    }
    println!("identity wins {win_id}, remapped wins {win_map}, ties {tie}");
}

#[test]
fn stretch_semantics() {
    let data = data_or_skip!();
    let pp = common::powerplays(&data);
    let res = common::resident(&data);
    let (mut n5, mut ok5, mut n4, mut ok4) = (0, 0, 0, 0);
    let mut shown = 0;
    for (name, main, _st, stream) in common::levels(&data).iter().filter(|l| l.0 == "downtown") {
        let a = LevelArchives { name, main, stream, powerplays: pp.iter().map(|x| x as &dyn ArkSource).collect(), resident: Some(&res) };
        let d = LevelDescription::build(&a);
        for st in &d.subtracks {
            let pack = anim::read(&a.file(&LevelFile::PowerplayBodies(st.letter)).unwrap()).unwrap();
            for (_, tl) in &st.timelines {
                for e in &tl.effects {
                    if e.end < e.start { continue }
                    if e.kind == 5 {
                        let key = ss_level::names::model_path(&e.name).trim_end_matches(".model").to_ascii_lowercase();
                        let Some(s) = pack.systems.iter().find(|s| s.key() == key && !s.clips.is_empty()) else { continue };
                        let dur = s.clips[0].raw.duration;
                        n5 += 1;
                        let r = (e.end - e.start) / dur;
                        if (r - e.stretch).abs() < 0.02 * e.stretch.max(1.0) { ok5 += 1 } else if shown < 12 { shown += 1; println!("type5 {key}: window {:.3} dur {dur:.3} stretch {} ratio {r:.3}", e.end - e.start, e.stretch); }
                    } else if e.kind == 4 {
                        let path = ss_level::names::normalize(&e.name);
                        let path = if path.ends_with(".xml") { path } else { format!("{path}.xml") };
                        let Some(b) = a.by_path(ss_level::names::Mount::Powerplays, &path) else { continue };
                        let Ok(t) = ss_level::powerplay::parse_timeline(&b) else { continue };
                        n4 += 1;
                        let r = (e.end - e.start) / t.total_time;
                        if (r - e.stretch).abs() < 0.02 * e.stretch.max(1.0) { ok4 += 1 } else if shown < 24 { shown += 1; println!("type4 {path}: window {:.3} total {:.3} stretch {} ratio {r:.3}", e.end - e.start, t.total_time, e.stretch); }
                    }
                }
            }
        }
    }
    println!("type5 with clip {n5}, window/duration = stretch for {ok5}; type4 {n4}, window/total = stretch for {ok4}");
}

#[test]
fn placement_fit() {
    let data = data_or_skip!();
    let pp = common::powerplays(&data);
    let res = common::resident(&data);
    let mut shown = 0;
    for (name, main, _st, stream) in common::levels(&data).iter().filter(|l| l.0 == "downtown") {
        let a = LevelArchives { name, main, stream, powerplays: pp.iter().map(|x| x as &dyn ArkSource).collect(), resident: Some(&res) };
        let d = LevelDescription::build(&a);
        for st in &d.subtracks {
            let pack = anim::read(&a.file(&LevelFile::PowerplayBodies(st.letter)).unwrap()).unwrap();
            for s in pack.systems.iter().filter(|s| s.skeleton.is_some()) {
                let sk = s.skeleton.as_ref().unwrap();
                let rest = ss_powerplay::pose::world(sk, &sk.reference);
                for b in pack.bodies.iter().filter(|b| b.system == s.event_name) {
                    let leaf = b.name.rsplit('|').next().unwrap();
                    let Some(bi) = sk.bones.iter().position(|n| *n == format!("joint_{leaf}")) else { continue };
                    if shown < 25 { shown += 1; println!("{} body {} world {:?} bone rest {:?} rot {:?}", st.letter, b.name, b.position, rest[bi].t, b.rotation[0]); }
                }
            }
        }
    }
}

#[test]
fn debri() {
    let data = data_or_skip!();
    let pp = common::powerplays(&data);
    let res = common::resident(&data);
    for (name, main, _st, stream) in common::levels(&data).iter().filter(|l| l.0 == "downtown") {
        let a = LevelArchives { name, main, stream, powerplays: pp.iter().map(|x| x as &dyn ArkSource).collect(), resident: Some(&res) };
        let pack = anim::read(&a.file(&LevelFile::PowerplayBodies('a')).unwrap()).unwrap();
        for s in pack.systems.iter().filter(|s| s.event_name.contains("debri_export") || s.skeleton.as_ref().is_some_and(|k| k.name.contains("debri"))) {
            let sk = s.skeleton.as_ref().unwrap();
            println!("system {} skeleton {} bones {:?} parents {:?}", s.event_name, sk.name, sk.bones, sk.parents);
            for (i, r) in sk.reference.iter().enumerate() { println!("  ref {i} t {:?} q {:?} s {:?}", r.t, r.q, r.s); }
            let rest = ss_powerplay::pose::world(sk, &sk.reference);
            for b in pack.bodies.iter().filter(|b| b.system == s.event_name) { println!("  body {} pos {:?}", b.name, b.position); }
            println!("  rest world {:?}", rest.iter().map(|r| r.t).collect::<Vec<_>>());
            break;
        }
    }
}

#[test]
fn register_pieces() {
    let data = data_or_skip!();
    let pp = common::powerplays(&data);
    let res = common::resident(&data);
    for (name, main, _st, stream) in common::levels(&data).iter().filter(|l| l.0 == "downtown") {
        let a = LevelArchives { name, main, stream, powerplays: pp.iter().map(|x| x as &dyn ArkSource).collect(), resident: Some(&res) };
        let pack = anim::read(&a.file(&LevelFile::PowerplayBodies('a')).unwrap()).unwrap();
        for key in ["pp16_reversing_truck/debri_a", "pa03_heli_tunnel/pa03_heli_explode01_a", "pp13_footbridge/pp13_footbridger_a"] {
            let Some(s) = pack.systems.iter().find(|s| s.key().ends_with(key)) else { println!("{key}: no system"); continue };
            let Some(d) = load_model(&pp, &format!("{}.model", s.key())) else { println!("{key}: no model"); continue };
            let m = ss_assets::model::Model::parse(&d).unwrap();
            let Some(prefix) = &m.prefix else { println!("{key}: A"); continue };
            let st = &d[prefix.stream_start..];
            let sk = s.skeleton.as_ref().unwrap();
            let rest = ss_powerplay::pose::world(sk, &sk.reference);
            let mut acc = std::collections::BTreeMap::<usize, ([f64; 3], usize)>::new();
            for g in &prefix.groups { let aux = prefix.aux(st, g).unwrap(); for i in 0..aux.rows() {
                let idx = ss_assets::model::AuxStreams::f16_row::<4>(aux.indices, i);
                let w = ss_assets::model::AuxStreams::f16_row::<4>(aux.weights, i);
                let p = ss_assets::model::AuxStreams::f16_row::<4>(aux.pos_normal, i);
                let k = (0..4).max_by(|&x, &y| w[x].total_cmp(&w[y])).unwrap();
                if w[k] < 0.99 { continue }
                let e = acc.entry(idx[k] as usize).or_insert(([0.0; 3], 0)); for c in 0..3 { e.0[c] += p[c] as f64; } e.1 += 1;
            } }
            let cents: Vec<(usize, [f64; 3])> = acc.iter().filter(|(_, v)| v.1 >= 10).map(|(k, v)| (*k, [v.0[0] / v.1 as f64, v.0[1] / v.1 as f64, v.0[2] / v.1 as f64])).collect();
            let joints: Vec<[f64; 3]> = rest.iter().map(|r| [r.t[0] as f64, r.t[1] as f64, r.t[2] as f64]).collect();
            let mean = |v: &[[f64; 3]]| -> [f64; 3] { let n = v.len() as f64; [v.iter().map(|x| x[0]).sum::<f64>() / n, v.iter().map(|x| x[1]).sum::<f64>() / n, v.iter().map(|x| x[2]).sum::<f64>() / n] };
            let cm = mean(&cents.iter().map(|c| c.1).collect::<Vec<_>>());
            let mut x = {
                let jm = mean(&joints); [jm[0] - cm[0], jm[1] - cm[1], jm[2] - cm[2]]
            };
            let mut assign = vec![0usize; cents.len()];
            for _ in 0..30 {
                for (ci, c) in cents.iter().enumerate() {
                    assign[ci] = (0..joints.len()).min_by(|&a, &b| { let da: f64 = (0..3).map(|k| (c.1[k] + x[k] - joints[a][k]).powi(2)).sum(); let db: f64 = (0..3).map(|k| (c.1[k] + x[k] - joints[b][k]).powi(2)).sum(); da.total_cmp(&db) }).unwrap();
                }
                let off: Vec<[f64; 3]> = cents.iter().enumerate().map(|(ci, c)| [joints[assign[ci]][0] - c.1[0], joints[assign[ci]][1] - c.1[1], joints[assign[ci]][2] - c.1[2]]).collect();
                x = mean(&off);
            }
            let rms = (cents.iter().enumerate().map(|(ci, c)| (0..3).map(|k| (c.1[k] + x[k] - joints[assign[ci]][k]).powi(2)).sum::<f64>()).sum::<f64>() / cents.len() as f64).sqrt();
            let id = cents.iter().enumerate().filter(|(ci, c)| assign[*ci] == c.0).count();
            let mp = cents.iter().enumerate().filter(|(ci, c)| c.0 < s.bone_indices.len() && assign[*ci] == s.bone_indices[c.0] as usize).count();
            println!("{key}: pieces {} offset {:?} rms {:.3}; assignment equals identity for {id}, remap for {mp}", cents.len(), x, rms);
        }
    }
}

#[test]
fn area_links() {
    let data = data_or_skip!();
    let pp = common::powerplays(&data);
    let res = common::resident(&data);
    for (name, main, _st, stream) in common::levels(&data).iter().filter(|l| l.0 == "downtown") {
        let a = LevelArchives { name, main, stream, powerplays: pp.iter().map(|x| x as &dyn ArkSource).collect(), resident: Some(&res) };
        let d = LevelDescription::build(&a);
        for st in &d.subtracks {
            let parts = st.powerplay_parts.as_ref().unwrap();
            let (mut n9, mut hit) = (0, 0);
            let ids: std::collections::HashSet<String> = parts.areas.iter().filter_map(|x| x.event_name.split(',').nth(2).map(|s| s.to_owned())).collect();
            for (_, tl) in &st.timelines { for e in tl.effects.iter().filter(|e| e.kind == 9) { n9 += 1; hit += ids.contains(&e.event_id_string) as usize; } }
            println!("{} type9 entries {n9}, event id in an area name {hit}; areas {} e.g. {:?}", st.letter, parts.areas.len(), parts.areas.first().map(|x| (&x.event_name, x.center_impulse, x.boundary_impulse, x.delay, x.duration, x.looped)));
        }
    }
}

#[test]
fn dump_skin() {
    let Some(dir) = std::env::var_os("DUMP") else { return };
    let data = data_or_skip!();
    let pp = common::powerplays(&data);
    let res = common::resident(&data);
    let key = std::env::var("KEY").unwrap();
    let sub = std::env::var("SUB").unwrap().chars().next().unwrap();
    for (name, main, _st, stream) in common::levels(&data).iter().filter(|l| l.0 == "downtown") {
        let a = LevelArchives { name, main, stream, powerplays: pp.iter().map(|x| x as &dyn ArkSource).collect(), resident: Some(&res) };
        let pack = anim::read(&a.file(&LevelFile::PowerplayBodies(sub)).unwrap()).unwrap();
        let s = pack.systems.iter().find(|s| s.key().ends_with(&key) && !s.clips.is_empty()).unwrap();
        let d = load_model(&pp, &format!("{}.model", s.key())).unwrap();
        let m = ss_assets::model::Model::parse(&d).unwrap();
        let bufs = ss_powerplay::skin::prepare(&m, &d);
        let sk = s.skeleton.as_ref().unwrap();
        let spl = s.clips[0].decode().unwrap();
        let dur = s.clips[0].raw.duration;
        for (li, frac) in [0.0f32, 0.15, 0.3, 0.6, 1.0].iter().enumerate() {
            let tr = spl.sample(dur * frac);
            let bt = &s.clips[0].bone_of_track;
            let pal = ss_powerplay::pose::palette(sk, &tr, bt);
            let world_now = ss_powerplay::pose::world(sk, &ss_powerplay::pose::locals(sk, &tr, bt));
            for (mode, p) in [("h1", &pal), ("h2", &world_now)] {
                let mut out = String::new();
                for b in &bufs { for (i, v) in ss_powerplay::skin::skin(b, p).iter().enumerate().step_by(3) { out += &format!("{} {} {} {}\n", v[0], v[1], v[2], b.bones[i][0]); } }
                std::fs::write(std::path::Path::new(&dir).join(format!("{key}_{mode}_{li}.txt")), out).unwrap();
            }
        }
    }
}
