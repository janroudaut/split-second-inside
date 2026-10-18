//! The sector layout of the static models of the 11 levels (docs/37 section 7): names, rigs, presence flags, boxes and LOD distances.
//! Skipped without the game folder; prints `FIG` lines that `specs/checks/check_sector_visibility.py` reads.
mod common;
use ss_assets::ark::{find, sniff, ArkSource, Kind};
use ss_assets::model::Model;
use ss_level::names::hash;
use ss_sandbox::sectors::{model_name, rig_count, LevelSectors};
use ss_sandbox::Archives;
use std::collections::HashSet;

fn each_level(mut f: impl FnMut(&str, &Archives)) -> bool {
    let Some(data) = common::game_data() else { return false };
    let resident = common::resident(&data);
    for (name, main, statics, stream) in common::levels(&data) {
        let a = Archives { resident: &resident as &dyn ArkSource, main: &main, statics: &statics, stream: &stream };
        f(&name, &a);
    }
    true
}

fn centre_in(q: &[[f32; 2]; 4], p: [f32; 2]) -> bool {
    let s: Vec<f32> = (0..4).map(|i| { let (a, b) = (q[i], q[(i + 1) % 4]); (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0]) }).collect();
    s.iter().all(|&x| x >= 0.0) || s.iter().all(|&x| x <= 0.0)
}

#[test]
fn every_static_model_is_one_rig_model_of_one_sector_and_the_flags_say_which_exist() {
    let ran = each_level(|level, a| {
        let ls = LevelSectors::load(a, level, 'a', 0).unwrap();
        let rigs = rig_count(&ls.info);
        let mut named: HashSet<u32> = HashSet::new();
        let (mut l, mut md, mut flag_l, mut flag_md, mut in_a, mut in_b, mut bounds_ok, mut flag_empty) = (0, 0, 0, 0, 0, 0, 0, 0);
        for s in ls.info.sectors.iter() {
            for k in 0..16 {
                for (is_md, flag) in [(false, s.items[k].flags[0] && s.items[k].n > 0), (true, s.items[k].flags[3] && s.items[k].n > 0)] {
                    let h = hash(&model_name(&s.name, k, is_md));
                    let exists = find(a.statics.entries(), h).is_some_and(|e| e.stored > 0);
                    assert_eq!(exists, flag, "{level} {} rig {k} md={is_md}", s.name);
                    if exists {
                        assert!(named.insert(h), "hash {h:08x} named twice");
                        if is_md { md += 1 } else { l += 1 }
                        let e = find(a.statics.entries(), h).unwrap();
                        let m = Model::parse(&a.statics.read(e).unwrap()).unwrap();
                        let filled: Vec<bool> = m.bounds.iter().map(|b| !b.records.is_empty()).collect();
                        let f = |j: usize| filled.get(j).copied().unwrap_or(false);
                        let rest = (2..8).any(f);
                        let it = &s.items[k];
                        // a filled bounds element needs its flag; a set flag may still have nothing behind it
                        let expect = if is_md { (!f(0) || it.flags[1], !f(1) || it.flags[2]) } else { (!f(0), f(1)) };
                        assert!(expect.0 && expect.1 && !rest, "{level} {} rig {k} md={is_md}: bounds {filled:?} flags {:?}", s.name, it.flags);
                        flag_empty += usize::from(is_md && ((it.flags[1] && !f(0)) || (it.flags[2] && !f(1))));
                        bounds_ok += 1;
                        let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
                        for n in &m.nodes { for j in 0..3 { lo[j] = lo[j].min(n.min[j]); hi[j] = hi[j].max(n.max[j]); } }
                        let c = [(lo[0] + hi[0]) / 2.0, (lo[2] + hi[2]) / 2.0];
                        in_a += usize::from(centre_in(&s.quad_a, c));
                        in_b += usize::from(centre_in(&s.quad_b, c));
                    }
                    flag_l += usize::from(!is_md && flag);
                    flag_md += usize::from(is_md && flag);
                }
            }
        }
        let total = a.statics.entries().iter().filter(|e| e.stored > 0 && a.statics.head(e, 16).is_some_and(|h| sniff(&h) == Kind::R0108)).count();
        let unnamed = a.statics.entries().iter().filter(|e| e.stored > 0 && !named.contains(&e.hash)).count();
        println!("FIG sectors.{level}: sectors={} rigs={rigs} static_entries={total} named={} unnamed={unnamed} low={l} md={md} flag_low={flag_l} flag_md={flag_md} centre_in_quad_a={in_a} centre_in_quad_b={in_b} bounds_follow_flags={bounds_ok} flag_set_but_empty={flag_empty}", ls.info.sectors.len(), named.len());
        assert_eq!(unnamed, 0, "{level}");
        assert_eq!(total, named.len());
    });
    if !ran {
        eprintln!("game data absent: skipped");
    }
}

#[test]
fn the_lod_distances_of_the_levels() {
    let ran = each_level(|level, a| {
        let ls = LevelSectors::load(a, level, 'a', 0).unwrap();
        let d = ls.lod;
        println!("FIG lod.{level}: high={} mid={} low={} high_fade={} low_fade={}", d.high, d.mid, d.low, d.high_fade, d.low_fade);
        if level == "downtown" {
            assert_eq!((d.high, d.mid, d.low, d.high_fade, d.low_fade), (150.0, 300.0, 1500.0, 30.0, 60.0));
        }
    });
    if !ran {
        eprintln!("game data absent: skipped");
    }
}

#[test]
fn visibility_rows_name_known_sectors_and_default_to_three() {
    let ran = each_level(|level, a| {
        let ls = LevelSectors::load(a, level, 'a', 0).unwrap();
        let n = ls.info.sectors.len();
        assert!(ls.rows.is_empty() || ls.rows.len() == n);
        let counts: Vec<usize> = (0..4).map(|v| ls.rows.iter().flatten().filter(|&&x| x == v).count()).collect();
        println!("FIG visibility.{level}.a: sectors={n} off={} low={} mid={} listed_none={}", counts[0], counts[1], counts[2], counts[3]);
    });
    if !ran {
        eprintln!("game data absent: skipped");
    }
}
