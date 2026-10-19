//! airport_test_03 A, the span after the start straight (skipped without the game folder): the main route runs level at about 8.4 m from the node
//! at z 302 to the node at z 225, while the collision world (and the sector models, docs/40 section 22) has a slope that falls to the ground
//! under that line. The road is the animated `RCA00_AT_road*` slabs of the terminal powerplay, which the race does not instantiate before its trigger.
//! The test pins the measured gap; when the slabs are placed in the race it must be inverted.
mod common;
use ss_assets::ark::{find, ArkSource};
use ss_assets::model::Model;
use ss_level::names::hash;
use ss_physics::v3;
use ss_sandbox::race::Track;
use ss_sandbox::{Archives, Options, Sim};

#[test]
fn the_main_route_crosses_a_span_with_no_deck_in_the_collision_world() {
    let Some(data) = common::game_data() else { return eprintln!("game data absent: skipped") };
    let resident = common::resident(&data);
    let Some((name, main, statics, stream)) = common::levels(&data).into_iter().find(|l| l.0 == "airport_test_03") else { return };
    let a = Archives { resident: &resident as &dyn ArkSource, main: &main, statics: &statics, stream: &stream };
    let track = Track::load(&a, &name, 'a').unwrap();
    let node = |x: f32, z: f32| track.nodes.iter().find(|n| (n.position[0] - x).abs() < 0.2 && (n.position[2] - z).abs() < 0.2).unwrap_or_else(|| panic!("no route node at ({x}, {z})")).position;
    let (from, to) = (node(-44.8, 302.4), node(-30.5, 224.7));
    assert!(from[1] > 8.0 && to[1] > 8.0 && (from[1] - to[1]).abs() < 0.5, "the link is level: {from:?} {to:?}");
    let sim = Sim::new(&a, &Options { level: name.clone(), car: "musclecar_01".into(), ..Default::default() }).unwrap();
    let (mut below, mut open) = (0, 0);
    for i in 1..16 {
        let t = i as f32 / 16.0;
        let p: Vec<f32> = (0..3).map(|k| from[k] + (to[k] - from[k]) * t).collect();
        match sim.level.world.cast_ray(v3(p[0], p[1] + 10.0, p[2]), v3(p[0], p[1] - 20.0, p[2]), 0, None) {
            Some(h) if p[1] + 10.0 - 30.0 * h.fraction >= p[1] - 3.0 => {}
            Some(_) => below += 1,
            None => open += 1,
        }
    }
    println!("FIG airport.route_samples_without_deck={}/15 (open {open})", below + open);
    assert!(below + open >= 4, "the collision world would now carry the route: {below} below, {open} open");
    let pp = common::FileArk::open(&data.join("airport_test_03powerplays.ark"));
    let slabs: f32 = ["first", "second", "third", "forth"]
        .iter()
        .map(|n| {
            let e = find(pp.entries(), hash(&format!("powerplays/animations/airport_test_03/rca00_airportterminal/rca00_at_road{n}_a.model"))).expect("slab model");
            let (lo, hi) = Model::parse(&pp.read(e).unwrap()).unwrap().header_box().unwrap();
            hi[2] - lo[2]
        })
        .sum();
    let span = ((from[0] - to[0]).powi(2) + (from[2] - to[2]).powi(2)).sqrt();
    println!("FIG airport.slab_length_m={slabs:.1} airport.route_link_m={span:.1}");
    assert!(slabs > span && slabs < span * 1.3, "the four road slabs are as long as the span: {slabs} against {span}");
}
