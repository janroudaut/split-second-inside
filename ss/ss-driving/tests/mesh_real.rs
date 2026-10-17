//! The collision packfiles of the 11 levels as triangles (skipped without the game folder). Prints `FIG` lines for the check.
mod common;

use ss_assets::ark::{find, ArkSource};
use ss_driving::mesh;
use ss_level::names::{hash, LevelFile};
use std::collections::BTreeMap;

fn entry(a: &dyn ArkSource, path: &str) -> Option<Vec<u8>> {
    find(a.entries(), hash(path)).filter(|e| e.stored > 0).and_then(|e| a.read(e))
}

#[test]
fn every_collision_file_is_triangles_matching_its_declared_counts() {
    let data = data_or_skip!();
    let mut empty = 0;
    let (mut files, mut tris, mut verts, mut subs, mut flips) = (0u64, 0u64, 0u64, 0u64, 0u64);
    let mut filters: BTreeMap<u32, u64> = BTreeMap::new();
    let mut types: BTreeMap<u32, u64> = BTreeMap::new();
    for (name, main, _, _) in common::levels(&data) {
        let mut paths = vec![LevelFile::Collision.path(&name)];
        paths.extend("abcd".chars().map(|s| LevelFile::TrackCollision(s).path(&name)));
        for p in paths {
            let Some(bytes) = entry(&main, &p) else { continue };
            let pack = mesh::parse(&bytes).unwrap_or_else(|e| panic!("{name} {p}: {e:?}"));
            let Some(pack) = pack else { empty += 1; continue };
            files += 1;
            let mut offset = 0u32;
            for s in &pack.subparts {
                assert_eq!(s.declared.3, offset, "{name} {p} subpart {} triangleOffset is the running triangle count", s.index);
                offset += s.declared.0;
                assert_eq!(s.tris.len() as u32, s.declared.0, "{name} {p} subpart {} triangles", s.index);
                assert_eq!(s.verts.len() as u32, s.declared.1, "{name} {p} subpart {} vertices", s.index);
                flips += u64::from(s.declared.2);
                *filters.entry(s.filter_info).or_default() += s.tris.len() as u64;
                if s.filter_info & 0x1f == 9 {
                    *types.entry(s.material_type).or_default() += s.tris.len() as u64;
                }
                tris += s.tris.len() as u64;
                verts += s.verts.len() as u64;
                subs += 1;
            }
        }
    }
    println!("FIG mesh.files={files} mesh.subparts={subs} mesh.triangles={tris} mesh.vertices={verts} mesh.flipped_subparts={flips} mesh.empty_files={empty}");
    for (f, n) in &filters {
        println!("FIG mesh.filter.{f}={n}");
    }
    let drivable: u64 = types.iter().filter(|(t, _)| ss_vehicle::suspension::SURFACE_OF_MATERIAL.get(**t as usize).is_some_and(|s| *s != 11)).map(|(_, n)| n).sum();
    println!("FIG mesh.layer9_types={} mesh.layer9_triangles={} mesh.layer9_not_driveable={}", types.len(), types.values().sum::<u64>(), types.values().sum::<u64>() - drivable);
    for (t, n) in &types {
        println!("FIG mesh.layer9_type.{t}={n}");
    }
    assert!(types.keys().all(|t| (1..=25).contains(t)), "material types stay inside the 26-entry surface table: {types:?}");
    assert!(files >= 11);
}

#[test]
fn prop_bodies_of_the_rigid_body_files_convert_to_shapes() {
    let data = data_or_skip!();
    let (mut bodies, mut dynamic, mut converted) = (0u64, 0u64, 0u64);
    let mut skipped: BTreeMap<String, u64> = BTreeMap::new();
    for (name, main, _, _) in common::levels(&data) {
        for s in "abcd".chars() {
            let Some(bytes) = entry(&main, &LevelFile::RigidBodies(s).path(&name)) else { continue };
            for p in ss_driving::props::parse_bodies(&bytes).unwrap_or_else(|e| panic!("{name} {s}: {e:?}")) {
                bodies += 1;
                dynamic += u64::from(p.dynamic);
                if p.shape.is_some() {
                    converted += 1;
                    assert!(!p.dynamic || p.mass > 0.0, "{name}: dynamic prop {} without mass", p.name);
                } else {
                    *skipped.entry(p.skipped_shape.unwrap_or_default()).or_default() += 1;
                }
            }
        }
    }
    println!("FIG props.bodies={bodies} props.dynamic={dynamic} props.converted={converted}");
    for (c, n) in &skipped {
        println!("FIG props.skipped.{c}={n}");
    }
    assert!(converted * 10 > bodies * 8, "most bodies convert");
}
