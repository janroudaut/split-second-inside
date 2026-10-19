//! Skinning around the `ModelOffset` and the standing systems (docs/46 section 6.1, task B2).
#[macro_use]
mod common;
use ss_assets::ark::{find, ArkSource};
use ss_assets::model::{Model, StreamLoc};
use ss_level::description::LevelArchives;
use ss_level::names::{hash, model_path, LevelFile};
use ss_powerplay::library::Library;
use ss_powerplay::pose;
use ss_powerplay::runner::model_offset;

fn f16(h: u16) -> f32 {
    let (e, m) = (i32::from((h >> 10) & 31), f32::from(h & 1023));
    let v = if e == 0 { m / 1024.0 * 2f32.powi(-14) } else { (1.0 + m / 1024.0) * 2f32.powi(e - 15) };
    if h >> 15 == 1 { -v } else { v }
}

/// At the first pose of a clip the skinned vertices keep the size of the stored model when they are skinned as `pose * inverse(reference) * (p + offset)`; the model-space reading
/// (`pose * p`, the first reading of this crate) inflates the box of most models.
#[test]
fn the_skin_keeps_the_stored_size_at_the_first_pose() {
    let data = data_or_skip!();
    let pp = common::powerplays(&data);
    let res = common::resident(&data);
    let (mut n, mut kept_skin, mut kept_model_space) = (0, 0, 0);
    for (name, main, _st, stream) in common::levels(&data).iter().filter(|l| l.0 == "downtown" || l.0 == "airport_test_03") {
        let a = LevelArchives { name, main, stream, powerplays: pp.iter().map(|x| x as &dyn ArkSource).collect(), resident: Some(&res) };
        let lib = Library::build(&a, 'a').unwrap();
        let mut seen = std::collections::BTreeSet::new();
        for tl in lib.timelines.values() {
            for e in tl.effects.iter().filter(|e| e.kind == 5 && e.extra.iter().any(|c| c.name == "ModelOffset")) {
                let Some(si) = lib.system_for(&e.name) else { continue };
                let sys = &lib.pack.systems[si];
                let (Some(sk), Some(sp), Some(clip)) = (&sys.skeleton, lib.splines[si].as_ref(), sys.clips.first()) else { continue };
                if sk.bones.len() < 3 || !seen.insert(si) {
                    continue;
                }
                let path = model_path(&e.name);
                let Some((arc, en)) = pp.iter().find_map(|x| find(x.entries(), hash(&path)).filter(|en| en.stored > 0).map(|en| (x, en))) else { continue };
                let d = arc.read(en).unwrap();
                let Ok(m) = Model::parse(&d) else { continue };
                let StreamLoc::Internal(s) = m.stream_loc(&d) else { continue };
                let pal = pose::palette(sk, &sp.sample(0.0), &clip.bone_of_track);
                let skin = pose::skin(sk, &pal, model_offset(e));
                let (mut raw, mut a1, mut a3) = (([f32::MAX; 3], [f32::MIN; 3]), ([f32::MAX; 3], [f32::MIN; 3]), ([f32::MAX; 3], [f32::MIN; 3]));
                let grow = |b: &mut ([f32; 3], [f32; 3]), p: [f32; 3]| (0..3).for_each(|k| { b.0[k] = b.0[k].min(p[k]); b.1[k] = b.1[k].max(p[k]); });
                for mesh in m.meshes(&d[s..]) {
                    let decl = &m.decls[mesh.decl];
                    let Ok(pos) = mesh.positions(decl) else { continue };
                    let Some(t) = decl.elements.iter().find(|x| x.usage == 5 && x.index == 0).map(|x| x.offset as usize) else { continue };
                    for &i in &mesh.indices {
                        let v = mesh.vertex(i as usize);
                        let b = f16(u16::from_le_bytes([v[t], v[t + 1]])).round() as usize;
                        if b >= pal.len() {
                            continue;
                        }
                        let p = pos[i as usize];
                        grow(&mut raw, p);
                        grow(&mut a1, pal[b].apply(p));
                        grow(&mut a3, skin[b].apply(p));
                    }
                }
                let size = |b: &([f32; 3], [f32; 3])| (0..3).map(|k| b.1[k] - b.0[k]).collect::<Vec<_>>();
                let (r, s1, s3) = (size(&raw), size(&a1), size(&a3));
                let close = |x: &[f32]| (0..3).all(|k| (x[k] - r[k]).abs() <= 0.05 * r[k] + 0.5);
                n += 1;
                kept_skin += usize::from(close(&s3));
                kept_model_space += usize::from(close(&s1));
            }
        }
    }
    println!("FIG skin.models={n} skin.size_kept={kept_skin} skin.size_kept_model_space={kept_model_space}");
    assert!(n >= 30 && kept_skin * 100 >= n * 80, "{kept_skin} of {n}");
    assert!(kept_model_space * 5 < kept_skin, "the model-space reading keeps {kept_model_space}");
}

/// The MOPP-wrapped storage meshes of the powerplay packfile become shapes (8 of the airport A file, none before).
#[test]
fn the_mopp_storage_meshes_of_the_powerplay_file_are_read() {
    let data = data_or_skip!();
    let pp = common::powerplays(&data);
    let res = common::resident(&data);
    for (name, main, _st, stream) in common::levels(&data).iter().filter(|l| l.0 == "airport_test_03") {
        let a = LevelArchives { name, main, stream, powerplays: pp.iter().map(|x| x as &dyn ArkSource).collect(), resident: Some(&res) };
        let b = a.file(&LevelFile::PowerplayBodies('a')).unwrap();
        let skipped = |v: &[ss_driving::props::PropBody]| v.iter().filter(|p| p.skipped_shape.as_deref() == Some("hkpMoppBvTreeShape")).count();
        let (before, after) = (ss_driving::props::parse_bodies(&b).unwrap(), ss_driving::props::parse_bodies_meshes(&b).unwrap());
        let meshes = after.iter().filter(|p| matches!(p.shape, Some(ss_physics::Shape::Mesh(_)))).count();
        println!("FIG mopp.skipped_before={} mopp.skipped_after={} mopp.meshes={meshes}", skipped(&before), skipped(&after));
        assert_eq!((skipped(&before), skipped(&after), meshes), (8, 0, 8));
    }
}
