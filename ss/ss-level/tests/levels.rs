//! The 11 levels end to end (docs/34 section 9). Prints `FIG key=value` lines for `check_level_crate.py`.
mod common;
use ss_assets::ark::{find, ArkSource};
use ss_level::description::{LevelArchives, LevelDescription};
use ss_level::moving::MovingNode;
use ss_level::names::{self, crc32};
use std::collections::{BTreeMap, BTreeSet};

fn count_nodes(roots: &[MovingNode]) -> (usize, usize) {
    let (mut n, mut inst) = (0, 0);
    for r in roots {
        r.walk(&mut |x| {
            n += 1;
            inst += x.instance.is_some() as usize;
        });
    }
    (n, inst)
}

#[test]
fn all_levels_describe_and_agree() {
    let data = data_or_skip!();
    let pp = common::powerplays(&data);
    let res = common::resident(&data);
    let mut fig: BTreeMap<String, u64> = BTreeMap::new();
    let mut add = |k: &str, v: u64| *fig.entry(k.to_string()).or_default() += v;
    let levels = common::levels(&data);
    assert_eq!(levels.len(), 11);
    let mut dangling = BTreeSet::new();
    for (name, main, _st, stream) in &levels {
        let a = LevelArchives { name, main, stream, powerplays: pp.iter().map(|x| x as &dyn ArkSource).collect(), resident: Some(&res) };
        let d = LevelDescription::build(&a);
        assert!(d.failed.is_empty(), "{name}: {:?}", d.failed);
        add("levels", 1);

        // streaming layout
        let sl = d.streaming.as_ref().expect("sector info");
        assert!(sl.info.consistent(), "{name}");
        assert_eq!((sl.info.version, sl.info.sector_size), (2.1, 300.0));
        add("sectors", sl.info.sectors.len() as u64);
        add("streamtex", sl.textures.len() as u64);
        add("sector_lists", sl.info.resource_lists.len() as u64);
        assert!(sl.textures.iter().all(|t| t.entry_size.is_some()), "{name}: a streamtex entry is missing");
        assert!(sl.textures.windows(2).all(|w| w[0].hash < w[1].hash), "{name}: hashes not ascending with the index");
        let extra = find(stream.entries(), names::hash(&names::stream_texture_path(name, sl.textures.len() as u32)));
        assert!(extra.is_none(), "{name}: streamtex has more entries than the sector info says");
        add("pool_multiple_of_4096", sl.textures.iter().filter(|t| t.pool_size % 4096 == 0).count() as u64);

        // world bounds from the collision mesh; sectors and start grids must lie inside
        let wm = d.world_mesh.as_ref().expect("world mesh");
        let (c, h) = (wm.aabb_center, wm.aabb_half_extents);
        let inside = |p: [f32; 3], m: f32| (p[0] - c[0]).abs() <= h[0] + m && (p[2] - c[2]).abs() <= h[2] + m;
        let sec_in = sl.info.sectors.iter().filter(|s| {
            let (lo, hi) = s.bounds_xz();
            inside([lo[0], 0.0, lo[1]], 300.0) && inside([hi[0], 0.0, hi[1]], 300.0)
        });
        add("sectors_inside_world", sec_in.count() as u64);
        add("world_triangles", wm.triangles);
        add("world_subparts", wm.subparts as u64);

        // subtracks
        add("subtracks", d.subtracks.len() as u64);
        for s in &d.subtracks {
            let e = s.entities.as_ref().expect("entities");
            let g = e.start_grid();
            assert_eq!(g.len(), 8, "{name} {}", s.letter);
            assert!(g.iter().enumerate().all(|(i, x)| x.slot == (i + 1) as f32));
            assert!(g.iter().all(|x| inside(x.position, 0.0)), "{name} {}: start outside world box", s.letter);
            add("start_positions", g.len() as u64);
            add("triggers", s.triggers.len() as u64);
            add("visibility_rows", s.visibility.len() as u64);
            add("visibility_entries", s.visibility.iter().map(|r| r.entries.len() as u64).sum());
            add("tl_instances", s.tl_instances.len() as u64);
            add("definitions", s.definitions.len() as u64);
            add("timelines", s.timelines.len() as u64);
            for m in &s.missing_timelines {
                dangling.insert(m.clone());
            }
            add("props_groups", s.props.len() as u64);
            add("props_bodies", s.props.iter().map(|p| p.bodies as u64).sum());
            if let Some(p) = &s.powerplay_parts {
                let ids: BTreeSet<&str> = s.triggers.iter().map(|t| t.id.as_str()).collect();
                let pp_ids: BTreeSet<&str> = s.definitions.iter().map(|d| d.id.as_str()).collect();
                let events: BTreeSet<&str> = s.definitions.iter().flat_map(|d| d.events.iter().map(|e| e.id_string.as_str())).collect();
                for t in &p.triggers {
                    add("pp_trigger_names_trigger_id", ids.contains(t.event_name.as_str()) as u64);
                    add("pp_trigger_names_powerplay_id", pp_ids.contains(t.event_name.as_str()) as u64);
                    add("pp_trigger_has_box", t.body.as_ref().is_some_and(|b| b.box_half_extents.is_some()) as u64);
                }
                for a in &p.areas {
                    add("pp_area_names_event", events.contains(a.event_name.as_str()) as u64);
                    let mut it = a.event_name.split(',');
                    let (pid, tid) = (it.next().unwrap_or(""), it.next().unwrap_or(""));
                    let tl_ids: BTreeSet<&str> = s.definitions.iter().flat_map(|d| d.timelines.iter().map(|t| t.id.as_str())).collect();
                    add("pp_area_names_powerplay", pp_ids.contains(pid) as u64);
                    add("pp_area_names_timeline", tl_ids.contains(tid) as u64);
                    add("pp_area_has_three_parts", (a.event_name.split(',').count() == 3) as u64);
                }
                add("pp_triggers", p.triggers.len() as u64);
                add("pp_areas", p.areas.len() as u64);
                add("pp_systems", p.systems.len() as u64);
                add("pp_animated_bodies", p.animated_bodies as u64);
            }
            add("track_collision_files", s.track_collision.is_some() as u64);
            add("tracks", s.track.is_some() as u64);

            // triggers: CRCs of the ids; a reference lands in the subtrack's own definitions or is counted as dangling
            for t in &s.triggers {
                assert_eq!(t.id_crc, crc32(t.id.as_bytes()), "{name} trigger {}", t.id);
                assert_eq!(t.powerplay_id_crc, crc32(t.powerplay_id.as_bytes()));
                let def = s.definitions.iter().find(|p| p.id_crc == t.powerplay_id_crc);
                let Some(def) = def else {
                    add("trigger_dangling_powerplay", 1);
                    add("trigger_dangling_powerplay_disabled", !t.enabled as u64);
                    add("trigger_dangling_timeline_refs", t.timelines.len() as u64);
                    continue;
                };
                add("trigger_resolved_powerplay", 1);
                for tl in &t.timelines {
                    assert_eq!(tl.id_crc, crc32(tl.id.as_bytes()));
                    let in_timelines = def.timelines.iter().any(|u| u.id_crc == tl.id_crc);
                    let in_events = def.events.iter().any(|e| e.id_string.split(',').any(|x| crc32(x.as_bytes()) == tl.id_crc));
                    add("trigger_timeline_in_timelines", in_timelines as u64);
                    add("trigger_timeline_in_events_only", (!in_timelines && in_events) as u64);
                    add("trigger_timeline_dangling", (!in_timelines && !in_events) as u64);
                }
            }
            for p in &s.definitions {
                assert_eq!(p.id_crc, crc32(p.id.as_bytes()));
                for t in &p.timelines {
                    assert_eq!(t.id_crc, crc32(t.id.as_bytes()));
                }
            }
            for (_n, t) in &s.timelines {
                for e in &t.effects {
                    add(&format!("effects_type_{}", e.kind), 1);
                    add("effects_other_kind", matches!(e.effect_kind(), ss_level::powerplay::EffectKind::Other(_)) as u64);
                }
                assert_eq!(t.effects.len() as u32, t.declared_effects);
                add("effects_start_after_end", t.effects.iter().filter(|e| e.start > e.end).count() as u64);
                add("effects_negative_start", t.effects.iter().filter(|e| e.start < 0.0).count() as u64);
                add("timeline_effects", t.effects.len() as u64);
            }
        }

        // respot boxes, placed models, tags, splines, assets
        add("respot_boxes", d.respot_boxes.len() as u64);
        assert!(d.respot_boxes.iter().all(|b| b.body.shape == "hkpBoxShape" && b.body.box_half_extents.is_some_and(|h| h.iter().all(|&x| x > 0.0))));
        add("respot_inside_world_xz", d.respot_boxes.iter().filter(|b| inside(b.body.position, 0.0)).count() as u64);
        add("respot_force_crash", d.respot_boxes.iter().filter(|b| b.force_crash).count() as u64);
        add("placed_models", d.placed_models.len() as u64);
        for m in &d.placed_models {
            assert_eq!(m.id, crc32(m.name.as_bytes()));
            add("placed_pre_matches_suffix", (m.pre == (m.stem().ends_with("_mpr") || m.stem().ends_with("_pre"))) as u64);
            add("placed_name_mpo_mpr", (m.name.ends_with("_mpo.cat") || m.name.ends_with("_mpr.cat")) as u64);
            assert!(m.subtrack_mask != 0, "{name} {}", m.name);
            add("placed_mask_below_256", (m.subtrack_mask < 256) as u64);
            add("placed_mask_within_subtracks", (m.subtrack_mask >> d.subtracks.len().min(31) == 0) as u64);
        }
        // model references: how many of each source name an entry of the powerplay archives
        let pp_has = |p: &str| a.exists(names::Mount::Powerplays, p);
        add("modelref_placed", d.placed_models.len() as u64);
        add("modelref_placed_resolved", d.placed_models.iter().filter(|m| m.candidate_paths(name).iter().any(|p| pp_has(p))).count() as u64);
        for (roots, tot, ok) in [(&d.moving_assets, "modelref_moving", "modelref_moving_resolved"), (&d.powerplay_moving_assets, "modelref_pp_moving", "modelref_pp_moving_resolved")] {
            for r in roots.iter() {
                r.walk(&mut |n| {
                    if let Some(stem) = n.model_stem() {
                        add(tot, 1);
                        add(ok, pp_has(&format!("{stem}.model")) as u64);
                    }
                });
            }
        }
        for s in &d.subtracks {
            for (_n, t) in &s.timelines {
                for e in t.effects.iter().filter_map(|e| e.model_path()) {
                    add("modelref_effect5", 1);
                    add("modelref_effect5_resolved", pp_has(&e) as u64);
                }
            }
        }
        add("highlight_tags", d.highlight_tags.len() as u64);
        for t in &d.highlight_tags {
            assert_eq!(t.id_crc, crc32(t.id.as_bytes()));
            let known = d.subtracks.iter().any(|s| s.definitions.iter().any(|p| p.id_crc == t.powerplay_id_crc));
            add("tag_powerplay_resolved", known as u64);
        }
        add("collision_timelines", d.collision_timelines.len() as u64);
        add("camera_splines", d.camera_splines.len() as u64);
        add("camera_spline_points", d.camera_splines.iter().map(|s| s.points.len() as u64).sum());
        for s in &d.camera_splines {
            let sum: f32 = s.points.iter().map(|p| p.segment_length).sum();
            if (sum - s.length).abs() <= 0.01 * s.length.max(1.0) {
                add("spline_length_is_segment_sum", 1);
            }
        }
        let (n, inst) = count_nodes(&d.moving_assets);
        add("moving_nodes", n as u64);
        add("moving_instances", inst as u64);
        let (n, inst) = count_nodes(&d.powerplay_moving_assets);
        add("pp_moving_nodes", n as u64);
        add("pp_moving_instances", inst as u64);
        add("light_rig_uses", d.light_rigs.len() as u64);
        add("light_rigs_present", d.light_rigs.iter().filter(|r| r.gbx_bytes.is_some()).count() as u64);
        add("absent_files", d.absent.len() as u64);
        if !d.absent.is_empty() {
            println!("absent in {name}: {:?}", d.absent);
        }
    }
    assert_eq!(dangling.len(), 1, "{dangling:?}");
    add("dangling_timeline_names", dangling.len() as u64);
    common::expect(
        &fig,
        &[
            ("levels", 11), ("sectors", 1268), ("streamtex", 5409), ("sector_lists", 38163), ("pool_multiple_of_4096", 5409), ("subtracks", 19), ("start_positions", 152),
            ("triggers", 424), ("trigger_resolved_powerplay", 409), ("trigger_dangling_powerplay", 15), ("trigger_timeline_in_timelines", 494), ("trigger_timeline_in_events_only", 7),
            ("trigger_timeline_dangling", 1), ("visibility_rows", 1324), ("visibility_entries", 207_338), ("tl_instances", 4353), ("definitions", 1663), ("timelines", 793),
            ("timeline_effects", 16_961), ("effects_start_after_end", 889), ("effects_other_kind", 0), ("sectors_inside_world", 1148), ("world_subparts", 129), ("respot_inside_world_xz", 117), ("tag_powerplay_resolved", 98), ("modelref_placed", 340), ("modelref_placed_resolved", 35), ("modelref_moving", 252), ("modelref_moving_resolved", 24), ("modelref_pp_moving", 156), ("modelref_pp_moving_resolved", 24), ("modelref_effect5", 1228), ("modelref_effect5_resolved", 620), ("effects_type_0", 8642), ("effects_type_1", 808), ("effects_type_3", 228), ("effects_type_4", 1797), ("effects_type_5", 1228), ("effects_type_7", 1229), ("effects_type_8", 2090), ("effects_type_9", 429), ("effects_type_11", 40), ("effects_type_12", 116), ("effects_type_13", 172), ("effects_type_14", 168), ("effects_type_15", 14), ("dangling_timeline_names", 1), ("props_groups", 372), ("props_bodies", 9065), ("respot_boxes", 118),
            ("respot_force_crash", 80), ("pp_triggers", 439), ("pp_trigger_names_trigger_id", 424), ("pp_trigger_has_box", 439), ("pp_areas", 1450), ("pp_area_names_powerplay", 1150), ("pp_area_names_timeline", 1150), ("pp_systems", 2742), ("pp_animated_bodies", 2570), ("placed_models", 340), ("placed_pre_matches_suffix", 340), ("highlight_tags", 107), ("tag_powerplay_resolved", 98), ("collision_timelines", 249),
            ("camera_splines", 183), ("camera_spline_points", 485), ("moving_nodes", 441), ("moving_instances", 252), ("pp_moving_nodes", 281), ("pp_moving_instances", 156),
            ("light_rig_uses", 28), ("light_rigs_present", 28), ("absent_files", 1), ("tracks", 18), ("world_triangles", 719_813),
        ],
    );
    for (k, v) in &fig {
        println!("FIG level.{k}={v}");
    }
}
