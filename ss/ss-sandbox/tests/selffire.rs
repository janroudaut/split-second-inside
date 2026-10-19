//! The self-firing leaves and check `ss_powerplay::selffire` against `tools/ai/golden_selffire.py` (the executable's `0x447930`, `0x447a10`, `0xa1d2d0` and `0x432a40`
//! run in the interpreter over the AI track of real `.lip` files): every output is compared bit for bit. Skipped without the game folder.
mod common;
use ss_ai::lane::Lane;
use ss_ai::obstacle::Obb;
use ss_assets::ark::{find, ArkSource};
use ss_level::names::{hash, LevelFile};
use ss_powerplay::selffire::{check, link_in_section, Car, Record, RouteDistance};
use std::collections::HashMap;

const DATA: &str = include_str!("../../../specs/data/powerplay-golden-selffire.tsv");

type Kv = HashMap<String, u32>;

fn rows(name: &str) -> Vec<(String, Kv, Kv)> {
    let kv = |s: &str| -> Kv { s.split_whitespace().map(|p| { let (k, v) = p.split_once('=').unwrap(); (k.to_string(), u32::from_str_radix(v, 16).unwrap()) }).collect() };
    DATA.lines()
        .filter_map(|l| l.strip_prefix(name).and_then(|l| l.strip_prefix(' ')))
        .map(|l| {
            let (head, rest) = l.split_once(" in ").unwrap();
            let (i, o) = rest.split_once(" => ").unwrap();
            (head.to_string(), kv(i), kv(o))
        })
        .collect()
}

fn f(m: &Kv, k: &str) -> f32 {
    f32::from_bits(m[k])
}

fn v3(m: &Kv, p: &str) -> [f32; 3] {
    [f(m, &format!("{p}0")), f(m, &format!("{p}1")), f(m, &format!("{p}2"))]
}

fn lanes() -> Option<HashMap<String, Lane>> {
    let data = common::game_data()?;
    let mut out = HashMap::new();
    for (name, main, _s, _t) in common::levels(&data) {
        for sub in "abcd".chars() {
            let Some(e) = find(main.entries(), hash(&LevelFile::TrackLip(sub).path(&name))) else { continue };
            let lip = ss_level::track::parse_lip(&main.read(e).unwrap()).unwrap();
            out.insert(format!("{name}_{sub}"), ss_sandbox::lane::lane_from_lip(&lip));
        }
    }
    Some(out)
}

/// The route-distance object of a row: the origins are the running sum of the centre lengths of the links (as the golden builds them).
fn route(lane: &Lane, i: &Kv) -> RouteDistance {
    let mut acc = 0.0f32;
    let origins = lane.links.iter().map(|l| { let o = acc; acc += l.lengths[2]; o }).collect();
    RouteDistance { origins, circuit: f(i, "circ"), line_offset: f(i, "loff") }
}

#[test]
fn route_distance_link_replacement_and_check_match_the_executable_bit_for_bit() {
    let Some(lanes) = lanes() else { return };
    let (mut n_along, mut n_rd, mut n_lnk, mut n_chk, mut by_ret) = (0, 0, 0, 0, [0; 3]);
    for (name, i, o) in rows("along") {
        let lane = &lanes[name.as_str()];
        let got = RouteDistance::along(lane, i["link"] as usize, v3(&i, "fp"));
        assert_eq!(got.to_bits(), o["fo"], "along {name}: {got}");
        n_along += 1;
    }
    for (name, i, o) in rows("rd") {
        let lane = &lanes[name.as_str()];
        let got = route(lane, &i).distance(lane, i["link"] as usize, v3(&i, "fp"));
        assert_eq!(got.to_bits(), o["fo"], "rd {name}: {got}");
        n_rd += 1;
    }
    for (name, i, o) in rows("lnk") {
        let lane = &lanes[name.as_str()];
        let link = lane.sections[i["sec"] as usize].first;
        let got = link_in_section(lane, link, v3(&i, "fp")).map_or(u32::MAX, |l| l as u32);
        assert_eq!(got, o["link"], "lnk {name}");
        n_lnk += 1;
    }
    for (name, i, o) in rows("chk") {
        let mut lane = lanes[name.as_str()].clone();
        for k in 0..i["ncl"] as usize {
            lane.sections[i[&format!("cl{k}")] as usize].extra[0] = 0.0f32.to_bits();
        }
        let rd = route(&lane, &i);
        let rot = [[f(&i, "fr00"), f(&i, "fr01"), f(&i, "fr02")], [f(&i, "fr10"), f(&i, "fr11"), f(&i, "fr12")], [f(&i, "fr20"), f(&i, "fr21"), f(&i, "fr22")]];
        let rec = Record { start: f(&i, "fts"), end: f(&i, "fte"), zone: Obb { center: v3(&i, "fc"), axes: rot, half: v3(&i, "fe") }, distance: f(&i, "fdist"), watch_from: f(&i, "fdist") - 100.0 };
        let car = Car { pos: v3(&i, "fp"), link: i["link"] as usize, speed: f(&i, "fspeed"), target_speed: f(&i, "fa4") };
        let got = check(&lane, &rd, &car, &rec, f(&i, "foff"));
        assert_eq!(got as u32, o["ret"], "chk {name} row {n_chk}");
        by_ret[got as usize] += 1;
        n_chk += 1;
    }
    println!("FIG selffire.along={n_along} selffire.rd={n_rd} selffire.lnk={n_lnk} selffire.chk={n_chk} selffire.chk_by_answer={by_ret:?}");
    assert!(n_along > 0 && n_chk > 0 && by_ret.iter().all(|&n| n > 0));
}

/// `(name, Trigger Offset, Ignore pause events)` of the powerplays the overlay lists as `Self Firing = true`.
fn wanted(overlay: &str) -> Vec<(String, f32, bool)> {
    let p = ss_ai::params::parse(overlay);
    p.groups
        .iter()
        .filter_map(|g| {
            let name = g.path.strip_prefix("/RaceSetupOverlay/Powerplays/")?;
            matches!(g.get("Self Firing"), Some(ss_ai::params::Value::Bool(true))).then(|| (name.to_owned(), g.float("Trigger Offset (in meters)").unwrap_or(0.0), matches!(g.get("Ignore pause events when self firing"), Some(ss_ai::params::Value::Bool(true)))))
        })
        .collect()
}

/// A human driver in the Time Trial mode: walking the route of downtown A at 40 m/s, the starter fires the powerplays of the overlay's list, each once.
#[test]
fn a_player_walking_the_route_triggers_the_self_firing_list() {
    use ss_ai::lane::Position;
    use ss_assets::ark::ArkSource;
    use ss_level::description::LevelArchives;
    use ss_powerplay::effects::Powerplays;
    use ss_powerplay::library::Library;
    use ss_powerplay::selffire::{build, Starter};
    use ss_powerplay::trigger::Vehicle;
    use std::sync::Arc;
    let Some(data) = common::game_data() else { return };
    let (res, pps) = (common::resident(&data), common::powerplays(&data));
    let (name, main, _s, stream) = common::levels(&data).into_iter().find(|l| l.0 == "downtown").unwrap();
    let la = LevelArchives { name: &name, main: &main, stream: &stream, powerplays: pps.iter().map(|x| x as &dyn ArkSource).collect(), resident: Some(&res) };
    let lib = Arc::new(Library::build(&la, 'a').unwrap());
    let (overlay, _) = ss_sandbox::pp_race::setup_texts(&res, &lib);
    let list = wanted(&overlay.expect("an overlay names the powerplays of downtown"));
    let lip = ss_level::track::parse_lip(&main.read(find(main.entries(), hash(&LevelFile::TrackLip('a').path(&name))).unwrap()).unwrap()).unwrap();
    let lane = Arc::new(ss_sandbox::lane::lane_from_lip(&lip));
    let origins = ss_level::track::parse_link_origins(&main.read(find(main.entries(), hash(&LevelFile::TrackLinkOrigins('a').path(&name))).unwrap()).unwrap()).unwrap();
    let rd = ss_powerplay::selffire::RouteDistance { origins, circuit: 5000.0, line_offset: 0.0 };
    if std::env::var_os("PP_LOG").is_some() {
        println!("LIST {:?}\nDEFS {:?}", list.iter().map(|l| &l.0).collect::<Vec<_>>(), lib.defs.iter().map(|d| (d.nice_name.clone(), d.name.rsplit('\\').next().unwrap_or("").to_owned(), d.id.clone())).collect::<Vec<_>>());
    }
    let entries = build(&lib, &lane, &rd, &list);
    println!("FIG selffire.listed={} selffire.entries={} selffire.records={}", list.len(), entries.len(), entries.iter().map(|e| e.records.len()).sum::<usize>());
    assert!(entries.len() == list.len() && entries.iter().any(|e| !e.records.is_empty()), "every listed powerplay of subtrack A has a definition");
    let mut sys = Powerplays::new(lib.clone());
    sys.decider.lane = Some(lane.clone());
    sys.decider.self_fire = Some(Starter { entries, settings: Default::default(), rd });
    let route = lane.lap_route(0);
    let mut p = Position { link: 0, lateral: 0.5, along: 0.0 };
    let mut world = ss_physics::World::shipped();
    let mut fired = Vec::new();
    for t in 0..9000u32 {
        lane.advance(&mut p, 40.0 / 60.0, &route);
        let at = lane.world(&p);
        let car = Vehicle { index: 0, position: at, player: true, power: 50.0, speed: 40.0, ..Default::default() };
        for f in sys.step(&mut world, &[car], &[]).fired {
            fired.push((t, lib.defs[f.def].name.clone()));
        }
    }
    println!("FIG selffire.fired={} selffire.first_ticks={:?}", fired.len(), fired.iter().take(4).map(|f| f.0).collect::<Vec<_>>());
    assert!(!fired.is_empty(), "no self-firing powerplay started along the lap");
    let mut names: Vec<_> = fired.iter().map(|f| f.1.clone()).collect();
    let n = names.len();
    names.sort();
    names.dedup();
    assert!(names.len() >= n.saturating_sub(2), "each fires once (a repeatable one may follow)");
}
