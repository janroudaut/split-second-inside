//! Standing powerplay proxies on the other levels (skipped without the game folder; docs/46 section 6.2, task Q27): which standing keyframed bodies close the
//! gaps of the open racing line, which ones stand on it, and a car that follows the route over a closed gap.
mod common;
use ss_assets::ark::ArkSource;
use ss_driving::car::Controls;
use ss_level::description::LevelArchives;
use ss_physics::v3;
use ss_powerplay::library::Library;
use ss_powerplay::rest::Rest;
use ss_sandbox::{Archives, Options, Sim};

/// Level, subtrack, then gap samples (3 m apart on the open racing line, nothing within 1.5 m under it): in the level alone, with every standing body, bodies standing
/// by the rule of `Rest`, bodies kept by `keep_carrying`, gap samples left. The nem_* levels have no powerplay definition.
const EXPECTED: [(&str, char, usize, usize, usize, usize, usize); 12] = [
    ("airport_test_03", 'a', 183, 128, 76, 3, 128),
    ("docks", 'a', 58, 2, 46, 3, 2),
    ("docks", 'b', 96, 96, 117, 0, 96),
    ("docks", 'c', 95, 95, 16, 0, 95),
    ("downtown", 'a', 117, 117, 53, 0, 117),
    ("downtown", 'b', 22, 22, 110, 0, 22),
    ("downtown", 'c', 25, 25, 94, 0, 25),
    ("end_sequence", 'a', 865, 864, 14, 1, 864),
    ("graveyard", 'a', 70, 5, 215, 2, 5),
    ("graveyard", 'b', 20, 20, 43, 0, 20),
    ("powerplant", 'a', 66, 12, 343, 3, 12),
    ("powerplant", 'b', 16, 16, 231, 0, 16),
];

/// Per subtrack: type-5 entries, pre, post, shown by an event, standing, standing pieces (distinct animated systems).
const CENSUS: [[usize; 6]; 12] = [
    [269, 19, 17, 100, 133, 69],
    [210, 25, 21, 74, 90, 44],
    [182, 22, 21, 55, 84, 43],
    [80, 10, 9, 17, 44, 22],
    [302, 29, 28, 127, 118, 52],
    [343, 23, 22, 125, 173, 84],
    [148, 16, 16, 45, 71, 42],
    [152, 0, 0, 0, 152, 91],
    [204, 28, 27, 57, 92, 62],
    [189, 22, 21, 48, 98, 60],
    [272, 21, 18, 94, 139, 67],
    [265, 18, 19, 97, 131, 68],
];

fn with_level<R>(level: &str, f: impl FnOnce(&Archives, &[common::FileArk], &common::FileArk, &common::FileArk) -> R) -> Option<R> {
    let data = common::game_data()?;
    let resident = common::resident(&data);
    let pps = common::powerplays(&data);
    let (_, main, statics, stream) = common::levels(&data).into_iter().find(|l| l.0 == level)?;
    let a = Archives { resident: &resident as &dyn ArkSource, main: &main, statics: &statics, stream: &stream };
    Some(f(&a, &pps, &main, &stream))
}

fn pps_of<'a>(p: &'a [common::FileArk]) -> Vec<&'a dyn ArkSource> {
    p.iter().map(|x| x as &dyn ArkSource).collect()
}


/// The open racing line as a chain of segments around segment `k`: back about `back` metres and forward about `fwd` metres while the segments join.
fn chain(line: &[([f32; 3], [f32; 3])], k: usize, back: f32, fwd: f32) -> Vec<[f32; 3]> {
    let d = |a: &[f32; 3], b: &[f32; 3]| ((a[0] - b[0]).powi(2) + (a[2] - b[2]).powi(2)).sqrt();
    let (mut lo, mut hi, mut m) = (k, k, 0.0);
    while lo > 0 && m < back && d(&line[lo - 1].1, &line[lo].0) < 0.5 {
        lo -= 1;
        m += d(&line[lo].0, &line[lo].1);
    }
    m = 0.0;
    while hi + 1 < line.len() && m < fwd && d(&line[hi].1, &line[hi + 1].0) < 0.5 {
        hi += 1;
        m += d(&line[hi].0, &line[hi].1);
    }
    let mut out: Vec<[f32; 3]> = line[lo..=hi].iter().map(|s| s.0).collect();
    out.push(line[hi].1);
    out
}

/// Pure pursuit along `path` from its first point at a steady 11 m/s: returns the lowest height above the path reached by the car and how far along (metres) it got.
fn follow(sim: &mut Sim, path: &[[f32; 3]]) -> (f32, f32) {
    use ss_physics::V3;
    let d2 = |a: V3, b: &[f32; 3]| ((a.x - b[0]).powi(2) + (a.z - b[2]).powi(2)).sqrt();
    let p0 = path[0];
    let to = v3(path[1][0] - p0[0], 0.0, path[1][2] - p0[2]);
    sim.car.respawn(&mut sim.level.world, v3(p0[0], p0[1] + 0.8, p0[2]), ss_driving::car::frame_from_forward_up(to, v3(0.0, 1.0, 0.0)));
    sim.rewind.manager.restart();
    let mut cum = vec![0.0f32];
    for w in path.windows(2) {
        cum.push(cum.last().unwrap() + ((w[1][0] - w[0][0]).powi(2) + (w[1][2] - w[0][2]).powi(2)).sqrt());
    }
    let (mut low, mut best) = (f32::MAX, 0.0f32);
    for _ in 0..1800 {
        let o = sim.car.origin(&sim.level.world);
        let (i, _) = (0..path.len()).map(|i| (i, d2(o, &path[i]))).fold((0, f32::MAX), |a, b| if b.1 < a.1 { b } else { a });
        let along = cum[i];
        best = best.max(along);
        let j = (i..path.len()).find(|&j| cum[j] - along > 9.0).unwrap_or(path.len() - 1);
        let b = sim.level.world.body(sim.car.body);
        let fwd = b.tf.rot.rotate(v3(0.0, 0.0, 1.0));
        let (tx, tz) = (path[j][0] - o.x, path[j][2] - o.z);
        let err = (fwd.x * tz - fwd.z * tx).atan2(fwd.x * tx + fwd.z * tz);
        let speed = b.lin_vel.len();
        let c = Controls { steer: (1.5 * err).clamp(-1.0, 1.0), throttle: if speed < 11.0 { 0.7 } else { 0.0 }, ..Controls::default() };
        sim.tick(&c);
            let o = sim.car.origin(&sim.level.world);
        low = low.min(o.y - path[i][1]);
        if best > cum[path.len() - 1] - 8.0 {
            break;
        }
    }
    (low, best)
}

/// A car steered along the open racing line over the gaps that the carriers close: it stays on the road with them and falls without.
#[test]
fn a_car_following_the_route_crosses_a_closed_gap_and_falls_without_the_carriers() {
    for (level, sub) in [("docks", 'a'), ("graveyard", 'a'), ("powerplant", 'a'), ("airport_test_03", 'a')] {
        let Some(()) = with_level(level, |a, pps, _, _| {
            let o = Options { level: level.into(), subtrack: sub, car: "musclecar_01".into(), ..Default::default() };
            let line = ss_sandbox::sim::open_racing_line(a, level, sub).unwrap();
            let mut with = Sim::new_with_rest(a, &o, &pps_of(pps), None).unwrap();
            let mut bare = Sim::new(a, &o).unwrap();
            let before = ss_sandbox::sim::racing_line_gaps(&bare.level.world, &line);
            let after = ss_sandbox::sim::racing_line_gaps(&with.level.world, &line);
            let closed: Vec<_> = before.iter().filter(|p| !after.iter().any(|q| q == *p)).collect();
            assert!(!closed.is_empty(), "{level}: the carriers close nothing");
            let mid = closed[closed.len() / 2];
            let k = (0..line.len()).min_by(|&i, &j| {
                let dist = |s: &([f32; 3], [f32; 3])| ((s.0[0] + s.1[0]) / 2.0 - mid[0]).powi(2) + ((s.0[2] + s.1[2]) / 2.0 - mid[2]).powi(2);
                dist(&line[i]).total_cmp(&dist(&line[j]))
            }).unwrap();
            let path = chain(&line, k, 70.0, 90.0);
            let (low_with, along_with) = follow(&mut with, &path);
            let (low_bare, along_bare) = follow(&mut bare, &path);
            println!("FIG q27.drive.{level}.closed_samples={} q27.drive.{level}.low_with={low_with:.1} q27.drive.{level}.along_with={along_with:.0} q27.drive.{level}.low_bare={low_bare:.1} q27.drive.{level}.along_bare={along_bare:.0}", closed.len());
            assert!(low_with > -2.5, "{level}: the car falls with the carriers: {low_with}");
            assert!(low_bare < -3.5, "{level}: the car does not fall without them: {low_bare}");
        }) else { return eprintln!("game data absent: skipped") };
    }
}

/// Type-5 entries of the timelines of a subtrack by what the exe's pose instances show before the powerplay starts: all, pre models, post models, models a `Show` event reveals
/// (hidden at rest), standing (docs/46 section 6.2).
fn census(lib: &Library) -> [usize; 5] {
    let mut c = [0; 5];
    for tl in lib.timelines.values() {
        let shown = ss_powerplay::rest::hidden_at_rest(tl);
        for e in tl.effects.iter().filter(|e| e.kind == 5) {
            let n = e.name.to_ascii_lowercase().replace('\\', "/");
            c[0] += 1;
            c[if n.contains("/pre/") { 1 } else if n.contains("/post/") { 2 } else if shown.contains(e.event_id_string.as_str()) { 3 } else { 4 }] += 1;
        }
    }
    c
}

#[test]
fn only_the_bodies_that_carry_the_open_racing_line_over_a_gap_are_kept() {
    let mut kept_names = Vec::new();
    for (row, (level, sub, base, every, standing, kept, after)) in EXPECTED.into_iter().enumerate() {
        let Some(()) = with_level(level, |a, pps, main, stream| {
            let o = Options { level: level.into(), subtrack: sub, race: true, ..Options::default() };
            let mut sim = Sim::new(a, &o).unwrap();
            let line = ss_sandbox::sim::open_racing_line(a, level, sub).unwrap();
            let b = ss_sandbox::sim::racing_line_gaps(&sim.level.world, &line);
            let la = LevelArchives { name: level, main, stream, powerplays: pps_of(pps), resident: Some(a.resident) };
            let lib = Library::build(&la, sub).unwrap();
            let mut rest = Rest::bind(&mut sim.level.world, &lib, 0..lib.defs.len());
            let cen = census(&lib);
            let avoided_carriers = |rest: &Rest| rest.names.values().filter(|n| { let leaf = n.split('/').nth(1).unwrap_or(""); lib.pack.bodies.iter().any(|b| b.name == leaf && b.avoided_by_ai) }).count();
            let pieces = rest.pieces.len();
            assert_eq!([cen[0], cen[1], cen[2], cen[3], cen[4], pieces], CENSUS[row], "{level} {sub}");
            let (n_standing, e) = (rest.bodies(), ss_sandbox::sim::racing_line_gaps(&sim.level.world, &line).len());
            rest.keep_carrying(&mut sim.level.world, &b, ss_sandbox::sim::GAP_DEPTH_M);
            let c = ss_sandbox::sim::racing_line_gaps(&sim.level.world, &line).len();
            let mut names: Vec<String> = rest.names.values().cloned().collect();
            names.sort();
            println!("FIG q27.{level}{sub}.type5={} q27.{level}{sub}.pre={} q27.{level}{sub}.post={} q27.{level}{sub}.shown={} q27.{level}{sub}.standing_entries={} q27.{level}{sub}.pieces={pieces} q27.{level}{sub}.avoided_by_ai_carriers={}", cen[0], cen[1], cen[2], cen[3], cen[4], avoided_carriers(&rest));
            println!("FIG q27.{level}{sub}.gap_samples={} q27.{level}{sub}.gap_samples_every={e} q27.{level}{sub}.standing_bodies={n_standing} q27.{level}{sub}.kept={} q27.{level}{sub}.gap_samples_kept={c} q27.{level}{sub}.carriers={names:?}", b.len(), names.len());
            assert_eq!((b.len(), e, n_standing, rest.bodies(), c), (base, every, standing, kept, after), "{level} {sub}: {names:?}");
            kept_names.extend(names);
        }) else { return eprintln!("game data absent: skipped") };
    }
    let has = |k: &str| kept_names.iter().filter(|n| n.to_ascii_lowercase().contains(k)).count();
    println!("FIG q27.carriers_rdswp={} q27.carriers_grill={} q27.carriers_stage={}", has("rdswp"), has("grill"), has("stage"));
    assert_eq!((has("rdswp"), has("grill"), has("stage")), (6, 2, 3), "{kept_names:?}");
}

/// The nem_* levels have no powerplay definition and no timeline: no animated system can stand there.
#[test]
fn the_nem_levels_have_no_powerplay_definition() {
    for (level, subs) in [("nem_downtown", "a"), ("nem_graveyard", "ab"), ("nem_storm", "a"), ("nem_training", "a"), ("nem_warehouse", "a")] {
        let Some(()) = with_level(level, |a, pps, main, stream| {
            for sub in subs.chars() {
                let la = LevelArchives { name: level, main, stream, powerplays: pps_of(pps), resident: Some(a.resident) };
                let lib = Library::build(&la, sub).unwrap();
                assert_eq!((lib.defs.len(), lib.timelines.len()), (0, 0), "{level} {sub}");
            }
        }) else { return eprintln!("game data absent: skipped") };
    }
    println!("FIG q27.nem_subtracks_without_powerplay=6");
}

/// A level whose rule keeps no body behaves exactly as the level alone: same car and AI positions after a race start (bodies added then removed leave the ids of the later ones shifted).
#[test]
fn a_level_without_carriers_runs_identically_with_the_rule() {
    for (level, sub) in [("downtown", 'a'), ("docks", 'b')] {
        let Some(()) = with_level(level, |a, pps, _, _| {
            let o = Options { level: level.into(), subtrack: sub, race: true, ai: Some(Default::default()), ..Options::default() };
            let (mut bare, mut with) = (Sim::new(a, &o).unwrap(), Sim::new_with_rest(a, &o, &pps_of(pps), None).unwrap());
            assert_eq!(with.rest.as_ref().unwrap().bodies(), 0);
            for _ in 0..600 {
                bare.tick(&Controls::default());
                with.tick(&Controls::default());
            }
            let at = |s: &Sim| {
                let w = &s.level.world;
                std::iter::once(s.car.origin(w)).chain(s.ai.as_ref().unwrap().cars.iter().map(|c| c.car.origin(w))).map(|p| [p.x.to_bits(), p.y.to_bits(), p.z.to_bits()]).collect::<Vec<_>>()
            };
            assert_eq!(at(&bare), at(&with), "{level} {sub}");
        }) else { return eprintln!("game data absent: skipped") };
    }
    println!("FIG q27.zero_carrier_identical=2");
}
