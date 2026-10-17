//! A car on the real collision of the 11 levels at its start slot (skipped without the game folder). Prints `FIG` lines for the check.
mod common;

use ss_assets::ark::{find, ArkSource};
use ss_driving::car::{frame_from_forward_up, Car, CarSpec, Controls};
use ss_driving::level::{build, LevelFiles};
use ss_driving::params_text::TextParams;
use ss_driving::wheels::StandIn;
use ss_level::entities::Entities;
use ss_level::names::{hash, LevelFile};
use ss_physics::filter::info;
use ss_physics::{v3, FIXED_DT};

fn entry(a: &dyn ArkSource, path: &str) -> Option<Vec<u8>> {
    find(a.entries(), hash(path)).filter(|e| e.stored > 0).and_then(|e| a.read(e))
}

#[test]
fn a_car_at_the_start_slot_does_not_fall_through_the_level() {
    let data = data_or_skip!();
    let resident = common::resident(&data);
    let cfg = entry(&resident, "vehicles/handling/configs/musclecar_12.params").unwrap();
    let spec = CarSpec::from_params(&TextParams::parse(&String::from_utf8_lossy(&cfg)).unwrap());
    let reach = spec.wheels[2].spring_length + spec.wheels[2].radius;
    let (mut ok, mut total) = (0, 0);
    for (name, main, _, _) in common::levels(&data) {
        let ents = entry(&main, &LevelFile::Entities('a').path(&name)).map(|b| Entities::parse(&b).unwrap());
        let Some(slot) = ents.as_ref().and_then(|e| e.start_grid().first().map(|s| (*s).clone())) else { continue };
        let world = entry(&main, &LevelFile::Collision.path(&name));
        let track = entry(&main, &LevelFile::TrackCollision('a').path(&name));
        let props = entry(&main, &LevelFile::RigidBodies('a').path(&name));
        let files = LevelFiles { world: world.as_deref(), track: track.iter().map(|v| v.as_slice()).collect(), props: props.iter().map(|v| v.as_slice()).collect() };
        let p = slot.position;
        let crop = ([p[0] - 150.0, p[1] - 150.0, p[2] - 150.0], [p[0] + 150.0, p[1] + 150.0, p[2] + 150.0]);
        let mut lv = build(&files, Some(crop)).unwrap();
        // ground under the slot as the wheels see it (layer CARWHEELS meets only layer 9 triangles)
        let from = v3(p[0], p[1] + 1.5, p[2]);
        let hit = lv.world.cast_ray(from, from - v3(0.0, 40.0, 0.0), info(8, 0), None);
        if hit.is_none() {
            let any = lv.world.cast_ray(from, from - v3(0.0, 400.0, 0.0), info(0, 0), None);
            println!("FIG level.{name}.layer0_probe_below={:?}", any.map(|h| h.position.y - p[1]));
        }
        total += 1;
        let Some(h) = hit else {
            println!("FIG level.{name}.ground=none");
            continue;
        };
        let ground = h.position.y;
        let rot = slot.rotation;
        let q = frame_from_forward_up(v3(rot[0][0], rot[0][1], rot[0][2]), v3(rot[1][0], rot[1][1], rot[1][2]));
        let origin = v3(p[0], ground + (reach - 0.808) + 0.3, p[2]);
        let mut car = Car::spawn(&mut lv.world, spec.clone(), origin, q);
        let mut m = StandIn::default();
        let mut last = Default::default();
        for _ in 0..240 {
            lv.world.step();
            last = car.update(&mut lv.world, &Controls::default(), &mut m, FIXED_DT);
        }
        let o = car.origin(&lv.world);
        let clearance = o.y - ground;
        let wheels = last.in_contact.iter().filter(|&&c| c).count();
        println!("FIG level.{name}.entity_above_ground_mm={:.0} level.{name}.origin_above_ground_mm={:.0} level.{name}.wheels_in_contact={wheels} level.{name}.triangles={} level.{name}.props={}", (p[1] - ground) * 1000.0, clearance * 1000.0, lv.stats.mesh_triangles, lv.stats.prop_bodies);
        // a slope under the slot moves the car; falling through would put it far under the sampled ground
        if clearance > -0.5 && clearance < 1.5 && wheels >= 2 {
            ok += 1;
        }
    }
    println!("FIG level.stayed_on_ground={ok} level.checked={total}");
    // nem_graveyard has no triangle below its slot in the files read here (unexplained, docs/36 section 8)
    assert!(ok >= total - 1, "levels where the car stayed on the road: {ok} of {total}");
}
