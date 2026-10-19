//! airport_test_03 A, the span after the start straight (skipped without the game folder): the main route runs level at about 8.4 m from the node
//! at z 302 to the node at z 225, while the collision world of the level has a slope that falls to the ground under that line. The road is the
//! animated `RCA00_AT_roadanim2_A` model of the terminal powerplay (docs/46 section 9), which the original keeps standing at the first pose of its
//! clip before the powerplay starts; `Sim::attach_rest` stands it, with its collision bodies, in the world.
mod common;
use ss_assets::ark::{find, ArkSource};
use ss_assets::model::{Model, StreamLoc};
use ss_driving::car::Controls;
use ss_level::description::LevelArchives;
use ss_level::names::hash;
use ss_physics::v3;
use ss_powerplay::library::Library;
use ss_powerplay::pose;
use ss_sandbox::race::Track;
use ss_sandbox::{Archives, Options, Sim};

const SLAB: &str = "powerplays/animations/airport_test_03/rca00_airportterminal/rca00_at_";

fn f16(h: u16) -> f32 {
    let (e, m) = (i32::from((h >> 10) & 31), f32::from(h & 1023));
    let v = if e == 0 { m / 1024.0 * 2f32.powi(-14) } else { (1.0 + m / 1024.0) * 2f32.powi(e - 15) };
    if h >> 15 == 1 { -v } else { v }
}

/// Runs `f` on the airport archives, its powerplay archive and the two ends of the main link (`None` without the game folder).
fn with_airport<R>(f: impl FnOnce(&Archives, &common::FileArk, [f32; 3], [f32; 3], &Options) -> R) -> Option<R> {
    let data = common::game_data()?;
    let resident = common::resident(&data);
    let (name, main, statics, stream) = common::levels(&data).into_iter().find(|l| l.0 == "airport_test_03")?;
    let a = Archives { resident: &resident as &dyn ArkSource, main: &main, statics: &statics, stream: &stream };
    let track = Track::load(&a, &name, 'a').unwrap();
    let node = |x: f32, z: f32| track.nodes.iter().find(|n| (n.position[0] - x).abs() < 0.2 && (n.position[2] - z).abs() < 0.2).unwrap_or_else(|| panic!("no route node at ({x}, {z})")).position;
    let (from, to) = (node(-44.8, 302.4), node(-30.5, 224.7));
    assert!(from[1] > 8.0 && to[1] > 8.0 && (from[1] - to[1]).abs() < 0.5, "the link is level: {from:?} {to:?}");
    let pp = common::FileArk::open(&data.join("airport_test_03powerplays.ark"));
    let opts = Options { level: name.clone(), car: "musclecar_01".into(), ..Default::default() };
    Some(f(&a, &pp, from, to, &opts))
}

/// Samples of the main link (below the route by 1.5 m or more, or not hit at all), the ray taken from 10 m above.
fn samples_without_deck(sim: &Sim, from: [f32; 3], to: [f32; 3]) -> usize {
    (1..16)
        .filter(|i| {
            let t = *i as f32 / 16.0;
            let p: Vec<f32> = (0..3).map(|k| from[k] + (to[k] - from[k]) * t).collect();
            sim.level.world.cast_ray(v3(p[0], p[1] + 10.0, p[2]), v3(p[0], p[1] - 20.0, p[2]), 0, None).is_none_or(|h| p[1] + 10.0 - 30.0 * h.fraction < p[1] - 1.5)
        })
        .count()
}

#[test]
fn the_level_world_alone_has_no_deck_under_the_main_route() {
    let Some(()) = with_airport(|a, _, from, to, opts| {
        let sim = Sim::new(a, opts).unwrap();
        let n = samples_without_deck(&sim, from, to);
        println!("FIG airport.route_samples_without_deck={n}/15 (open 0)");
        assert!(n >= 4, "the level collision would already carry the route: {n}");
        let span = ((from[0] - to[0]).powi(2) + (from[2] - to[2]).powi(2)).sqrt();
        println!("FIG airport.route_link_m={span:.1}");
    }) else { return eprintln!("game data absent: skipped") };
}

#[test]
fn the_standing_systems_carry_the_main_route() {
    let Some(()) = with_airport(|a, pp, from, to, opts| {
        let mut sim = Sim::new(a, opts).unwrap();
        sim.attach_rest(a, &[pp as &dyn ArkSource], opts, Some("rca00")).unwrap();
        let rest = sim.rest.as_ref().unwrap();
        let (pieces, bodies) = (rest.pieces.len(), rest.bodies());
        let n = samples_without_deck(&sim, from, to);
        println!("FIG airport.rest_pieces={pieces} airport.rest_bodies={bodies} airport.route_samples_without_deck_with_rest={n}/15");
        assert_eq!(n, 0, "every sample of the link lies on a body");
    }) else { return eprintln!("game data absent: skipped") };
}

/// Full throttle from slot 1 with no steering: the car falls through the span at tick 360 in the level world alone and stays on the deck with the systems standing.
#[test]
fn a_car_driven_over_the_span_falls_without_the_deck_and_stays_with_it() {
    let Some(()) = with_airport(|a, pp, _, _, opts| {
        let run = |sim: &mut Sim| {
            let mut low = f32::MAX;
            for t in 0..620 {
                sim.tick(&Controls { throttle: 1.0, ..Controls::default() });
                if t > 300 {
                    low = low.min(sim.car.origin(&sim.level.world).y);
                }
            }
            (low, sim.car.origin(&sim.level.world).z)
        };
        let (bare_low, _) = run(&mut Sim::new(a, opts).unwrap());
        let mut with = Sim::new(a, opts).unwrap();
        with.attach_rest(a, &[pp as &dyn ArkSource], opts, Some("rca00")).unwrap();
        let (low, z) = run(&mut with);
        println!("FIG airport.drive_low_y_bare={bare_low:.1} airport.drive_low_y_with_rest={low:.1} airport.drive_z_with_rest={z:.0}");
        assert!(bare_low < 5.0, "the bare world drops the car: {bare_low}");
        assert!(low > 7.5 && z < 240.0, "the car crosses the span on the deck: lowest {low}, z {z}");
    }) else { return eprintln!("game data absent: skipped") };
}

/// The skinned vertices of the models at the first pose of their clips: `roadanim2` covers the span, the four slabs `roadFirst` to `roadForth`
/// (93.7 m in all) lie beyond it, towards the terminal.
#[test]
fn roadanim2_covers_the_span_and_the_four_slabs_lie_beyond_it() {
    let Some(()) = with_airport(|a, pp, _, _, opts| {
        let la = LevelArchives { name: &opts.level, main: a.main, stream: a.stream, powerplays: vec![pp as &dyn ArkSource], resident: Some(a.resident) };
        let lib = Library::build(&la, 'a').unwrap();
        let tl = &lib.timelines["powerplays/timelines/airport_test_03/rca00_airportterminala03_t.xml"];
        let extent = |key: &str| {
            let path = format!("{SLAB}{key}.model");
            let e = tl.effects.iter().find(|e| e.kind == 5 && ss_level::names::model_path(&e.name) == path).unwrap();
            let si = lib.system_for_model(&path).unwrap();
            let (sys, sp) = (&lib.pack.systems[si], lib.splines[si].as_ref().unwrap());
            let sk = sys.skeleton.as_ref().unwrap();
            let skin = pose::skin(sk, &pose::palette(sk, &sp.sample(0.0), &sys.clips[0].bone_of_track), ss_powerplay::runner::model_offset(e));
            let entry = find(pp.entries(), hash(&path)).unwrap();
            let d = pp.read(entry).unwrap();
            let m = Model::parse(&d).unwrap();
            let StreamLoc::Internal(s) = m.stream_loc(&d) else { panic!("no stream") };
            let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
            for mesh in m.meshes(&d[s..]) {
                let decl = &m.decls[mesh.decl];
                let pos = mesh.positions(decl).unwrap();
                let t = decl.elements.iter().find(|x| x.usage == 5 && x.index == 0).unwrap().offset as usize;
                for &i in &mesh.indices {
                    let v = mesh.vertex(i as usize);
                    let b = f16(u16::from_le_bytes([v[t], v[t + 1]])).round() as usize;
                    let q = skin[b].apply(pos[i as usize]);
                    for k in 0..3 {
                        lo[k] = lo[k].min(q[k]);
                        hi[k] = hi[k].max(q[k]);
                    }
                }
            }
            (lo, hi)
        };
        let (lo, hi) = extent("roadanim2_a");
        println!("FIG airport.roadanim2_z={:.0}..{:.0} airport.roadanim2_y={:.1}..{:.1}", lo[2], hi[2], lo[1], hi[1]);
        assert!(lo[2] < 226.0 && hi[2] > 300.0 && lo[1] > 4.0 && hi[1] < 10.5, "{lo:?} {hi:?}");
        let mut total = 0.0;
        for k in ["first", "second", "third", "forth"] {
            let (l, h) = extent(&format!("road{k}_a"));
            total += h[2] - l[2];
            assert!(h[2] < 230.0, "slab {k} ends at z {}", h[2]);
        }
        println!("FIG airport.slab_total_m={total:.1}");
    }) else { return eprintln!("game data absent: skipped") };
}
