//! AI track files against the text dumps stored next to them in the level archives (`Track\r\n=====` and `Total Links`).
mod common;
use ss_assets::ark::ArkSource;
use ss_level::description::{LevelArchives, LevelDescription};
use ss_level::names::crc32;
use ss_level::powerplay::ParamValue;
use std::collections::{BTreeMap, HashSet};

struct Dump {
    nodes: Vec<[i32; 3]>,
    links: BTreeMap<u32, (u32, u32)>,
    sections: u32,
    sideways: Vec<Vec<u32>>,
}

fn parse_dump(t: &str, side: &str) -> Dump {
    let t = t.replace('\r', "");
    let l: Vec<&str> = t.lines().collect();
    let (mut nodes, mut links, mut sections) = (Vec::new(), BTreeMap::new(), 0);
    let num = |s: &str| s.trim().trim_matches(|c| c == '[' || c == ']').parse::<i32>().unwrap();
    let mut i = 0;
    while i < l.len() {
        if let Some(r) = l[i].strip_prefix("Pos (") {
            let v: Vec<i32> = r.trim_end_matches(')').split(", ").map(|x| x.parse().unwrap()).collect();
            nodes.push([v[0], v[1], v[2]]);
        } else if l[i].starts_with("SECTION") && l[i].ends_with("END") {
            sections += 1;
        } else if let Some(r) = l[i].strip_prefix("Link [") {
            let id = num(r.trim_end_matches(']')) as u32;
            let n = l[i + 1].replace("Node A [", "").replace("] Node B [", " ").replace(']', "");
            let mut it = n.split(' ').map(|x| x.parse::<u32>().unwrap());
            links.insert(id, (it.next().unwrap(), it.next().unwrap()));
        }
        i += 1;
    }
    let sideways = side
        .replace('\r', "")
        .lines()
        .filter(|x| x.starts_with("link ["))
        .map(|x| x.split("to (").nth(1).unwrap().trim_end_matches(')').split('[').skip(1).map(|y| y.trim_end_matches(']').parse().unwrap()).collect())
        .collect();
    Dump { nodes, links, sections, sideways }
}

#[test]
fn ai_tracks_agree_with_their_dumps() {
    let data = data_or_skip!();
    let pp = common::powerplays(&data);
    let res = common::resident(&data);
    let mut fig: BTreeMap<String, u64> = BTreeMap::new();
    let mut add = |k: &'static str, v: u64| *fig.entry(k.to_string()).or_default() += v;
    for (name, main, _st, stream) in common::levels(&data) {
        let a = LevelArchives { name: &name, main: &main, stream: &stream, powerplays: pp.iter().map(|x| x as &dyn ArkSource).collect(), resident: Some(&res) };
        let d = LevelDescription::build(&a);
        assert!(d.failed.is_empty(), "{name}: {:?}", d.failed);
        // text dumps of this level archive
        let mut tracks = Vec::new();
        let mut sides = Vec::new();
        for e in main.entries().iter().filter(|e| e.stored > 0) {
            let Some(h) = main.head(e, 14) else { continue };
            if h.starts_with(b"Track\r\n=====") {
                tracks.push(String::from_utf8_lossy(&main.read(e).unwrap()).into_owned());
            } else if h.starts_with(b"Total Links") {
                sides.push(String::from_utf8_lossy(&main.read(e).unwrap()).into_owned());
            }
        }
        let with_track: Vec<_> = d.subtracks.iter().filter(|s| s.track.is_some()).collect();
        assert_eq!(tracks.len(), with_track.len(), "{name}: dumps vs tracks");
        add("track_dumps", tracks.len() as u64);
        let mut used = HashSet::new();
        for s in with_track {
            let t = s.track.as_ref().unwrap();
            add("tracks", 1);
            // pair the track with the dump of the same shape
            let i = (0..tracks.len())
                .find(|&i| !used.contains(&i) && {
                    let dm = parse_dump(&tracks[i], &sides[i.min(sides.len() - 1)]);
                    dm.nodes.len() == t.lip.nodes.len() && dm.links.len() == t.lip.links.len() && dm.nodes.iter().zip(&t.lip.nodes).all(|(a, b)| (0..3).all(|k| a[k] == b.position[k] as i32))
                })
                .unwrap_or_else(|| panic!("{name} {}: no dump matches the lip", s.letter));
            used.insert(i);
            add("dump_pairs", 1);
            let side = sides.iter().find(|x| x.starts_with(&format!("Total Links = {}", t.lip.links.len()))).cloned().unwrap_or_default();
            let dm = parse_dump(&tracks[i], &side);
            add("nodes", t.lip.nodes.len() as u64);
            add("links", t.lip.links.len() as u64);
            add("nodes_position_match_dump", dm.nodes.len() as u64);
            assert_eq!(dm.sections, t.lip.section_count, "{name}");
            add("sections", t.lip.section_count as u64);
            let starts = t.lip.start_nodes();
            for (id, (na, nb)) in &dm.links {
                let l = &t.lip.links[*id as usize];
                add("link_end_match_dump", (l.end_node == *nb) as u64);
                add("link_start_match_dump", (starts[*id as usize] == Some(*na)) as u64);
            }
            add("links_in_dump", dm.links.len() as u64);
            if !dm.sideways.is_empty() {
                add("sideways_dump_links", dm.sideways.len() as u64);
            }
            // topology sanity
            for (i, n) in t.lip.nodes.iter().enumerate() {
                assert_eq!(n.index as usize, i);
                assert!(n.in_links.iter().chain(&n.out_links).all(|&l| (l as usize) < t.lip.links.len()));
                add("node_topology_ok", 1);
            }
            assert!(t.lip.links.iter().all(|l| (l.end_node as usize) < t.lip.nodes.len()));
            assert_eq!(t.lip.link_table.len(), t.lip.links.len());
            add("lip_tail_bytes", t.lip.tail_bytes as u64);
            // link origins and logic info
            assert_eq!(t.link_origins.len(), t.lip.links.len());
            let lg = &t.logic;
            assert!((lg.starting_offset - t.link_origins[lg.first_link as usize]).abs() < 1e-3, "{name}");
            add("starting_offset_is_origin_of_first_link", 1);
            assert!((lg.first_lap_length - (lg.circuit_length - lg.starting_offset + lg.lap_link_to_cp_length)).abs() < 0.2, "{name} {}: {lg:?}", s.letter);
            add("first_lap_identity", 1);
            assert!((lg.second_lap_length - lg.circuit_length).abs() < 0.01);
            assert_eq!((lg.first_link, lg.first_checkpoint, lg.lap_checkpoint, lg.start_positions), (0, 0, 0, 0));
            // checkpoint
            let cp = &t.checkpoints[0];
            assert!((cp.link as usize) < t.lip.links.len() && (0.0..=1.0).contains(&cp.hit_fraction), "{name}");
            let dot = |a: [f32; 3], b: [f32; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
            assert!((0..3).all(|i| (dot(cp.rows[i], cp.rows[i]) - 1.0).abs() < 1e-3) && dot(cp.rows[0], cp.rows[1]).abs() < 1e-3);
            add("checkpoint_ok", 1);
            // routes: CRCs against the Route parameters of this subtrack's powerplays
            let crcs: HashSet<u32> = t.routes.iter().map(|r| r.crc()).collect();
            for def in &s.definitions {
                for e in &def.events {
                    for p in e.params.iter().filter(|p| p.name == "Route") {
                        add("route_params", 1);
                        if let ParamValue::Hash(h) = p.value {
                            add("route_params_resolved", crcs.contains(&h) as u64);
                        }
                    }
                }
            }
            add("routes", t.routes.len() as u64);
            let _ = crc32(b"");
        }
        assert_eq!(used.len(), tracks.len());
    }
    common::expect(
        &fig,
        &[
            ("tracks", 18), ("track_dumps", 18), ("dump_pairs", 18), ("nodes", 3954), ("links", 4084), ("sections", 344), ("nodes_position_match_dump", 3954), ("link_end_match_dump", 4084),
            ("link_start_match_dump", 4084), ("links_in_dump", 4084), ("starting_offset_is_origin_of_first_link", 18), ("first_lap_identity", 18), ("checkpoint_ok", 18),
            ("route_params", 243), ("route_params_resolved", 217), ("routes", 175),
        ],
    );
    for (k, v) in &fig {
        println!("FIG track.{k}={v}");
    }
}
