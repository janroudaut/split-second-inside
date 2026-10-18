//! Lane geometry of the `.lip` files (docs/34 section 5, docs/44): the figures that `specs/checks/check_ai_lane.py` recomputes in Python.
mod common;
use ss_assets::ark::{find, ArkSource};
use ss_level::names::{hash, LevelFile};
use ss_level::track::{parse_lip, rotate, Lip};
use std::collections::BTreeMap;

const LEVELS: [(&str, &str); 11] = [
    ("airport_test_03", "a"), ("docks", "abc"), ("downtown", "abc"), ("end_sequence", "a"), ("graveyard", "ab"), ("nem_downtown", "a"),
    ("nem_graveyard", "ab"), ("nem_storm", "a"), ("nem_training", "a"), ("nem_warehouse", "a"), ("powerplant", "ab"),
];

fn dist(a: [f32; 3], b: [f32; 3]) -> f32 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

fn norm(a: [f32; 3]) -> f32 {
    dist(a, [0.0; 3])
}

fn all_lips() -> Option<Vec<(String, char, Lip)>> {
    let data = common::game_data()?;
    let mut v = Vec::new();
    for (name, main, _st, _stream) in common::levels(&data) {
        let subs = LEVELS.iter().find(|l| l.0 == name)?.1;
        for s in subs.chars() {
            let e = main.read(find(main.entries(), hash(&LevelFile::TrackLip(s).path(&name)))?)?;
            v.push((name.clone(), s, parse_lip(&e).unwrap()));
        }
    }
    Some(v)
}

#[test]
fn lane_figures() {
    let Some(all) = all_lips() else { return eprintln!("game data absent: skipped") };
    let mut f: BTreeMap<&str, u64> = BTreeMap::new();
    let mut widths = (f32::MAX, 0f32);
    for (_, _, lip) in &all {
        *f.entry("lane.files").or_default() += 1;
        *f.entry("lane.nodes").or_default() += lip.nodes.len() as u64;
        *f.entry("lane.links").or_default() += lip.links.len() as u64;
        *f.entry("lane.sections").or_default() += lip.sections.len() as u64;
        for n in &lip.nodes {
            widths = (widths.0.min(n.width), widths.1.max(n.width));
            let len = n.quat.iter().map(|x| x * x).sum::<f32>().sqrt();
            *f.entry("lane.node_quat_unit").or_default() += ((len - 1.0).abs() < 0.02) as u64;
            *f.entry("lane.node_pitched").or_default() += (n.quat[0].abs() >= 0.002) as u64;
            *f.entry("lane.racing_fraction_centre").or_default() += (n.extra.racing_fraction() == 0.5) as u64;
            *f.entry("lane.drop_zone_nodes").or_default() += n.extra.drop_zone() as u64;
            *f.entry("lane.respot_speed_nodes").or_default() += (n.extra.respot_speed() > 0.0) as u64;
        }
        for l in &lip.links {
            let (a, b) = (&lip.nodes[l.start_node as usize], &lip.nodes[l.end_node as usize]);
            let pts = [a.edge(-1.0), a.edge(1.0), b.edge(-1.0), b.edge(1.0)];
            let inside = pts.iter().all(|p| (0..3).all(|k| l.points[0][k] - 1e-3 <= p[k] && p[k] <= l.points[1][k] + 1e-3));
            *f.entry("lane.link_box").or_default() += inside as u64;
            let len = [dist(pts[0], pts[2]), dist(pts[1], pts[3]), dist(a.position, b.position)];
            *f.entry("lane.link_lengths").or_default() += (0..3).all(|k| (len[k] - l.lengths[k]).abs() < 0.05) as u64;
            let fwd = rotate(a.quat, [0.0, 0.0, 1.0]);
            *f.entry("lane.link_start_plane").or_default() += (dist(l.start_plane, fwd) < 0.01) as u64;
            let bck = rotate(b.quat, [0.0, 0.0, -1.0]);
            *f.entry("lane.link_end_plane").or_default() += (dist(l.end_plane, bck) < 0.01) as u64;
            *f.entry("lane.link_unit_planes").or_default() += [l.start_plane, l.end_plane, l.left_plane, l.right_plane].iter().all(|p| (norm(*p) - 1.0).abs() < 0.01) as u64;
        }
    }
    f.insert("lane.node_width_min", widths.0 as u64);
    f.insert("lane.node_width_max", widths.1 as u64);
    let line: Vec<String> = f.iter().map(|(k, v)| format!("{k}={v}")).collect();
    println!("FIG {}", line.join(" "));
}
