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

/// Subtracks whose slot 1 has no ground below it in the files read (checked by hand, docs/36 section 6).
const NO_GROUND: &[(&str, char)] = &[("nem_graveyard", 'a')];

#[test]
fn a_car_spawned_at_each_start_slot_does_not_fall_through_the_level() {
    let data = data_or_skip!();
    if !common::physics_rotated_inertia_is_correct() {
        eprintln!("SKIPPED: ss-physics M3::tmul_v bug (docs/36 section 8)");
        return;
    }
    let resident = common::resident(&data);
    let cfg = entry(&resident, "vehicles/handling/configs/musclecar_12.params").unwrap();
    let spec = CarSpec::from_params(&TextParams::parse(&String::from_utf8_lossy(&cfg)).unwrap());
    let (mut stayed, mut failed, mut no_ground) = (0, Vec::new(), Vec::new());
    for (name, main, _, _) in common::levels(&data) {
        let world = entry(&main, &LevelFile::Collision.path(&name));
        for sub in "abcd".chars() {
            let Some(slot) = entry(&main, &LevelFile::Entities(sub).path(&name)).and_then(|b| Entities::parse(&b).unwrap().start_grid().first().map(|s| (*s).clone())) else { continue };
            let track = entry(&main, &LevelFile::TrackCollision(sub).path(&name));
            let props = entry(&main, &LevelFile::RigidBodies(sub).path(&name));
            let files = LevelFiles { world: world.as_deref(), track: track.iter().map(|v| v.as_slice()).collect(), props: props.iter().map(|v| v.as_slice()).collect() };
            let p = slot.position;
            let crop = ([p[0] - 150.0, p[1] - 150.0, p[2] - 150.0], [p[0] + 150.0, p[1] + 150.0, p[2] + 150.0]);
            let mut lv = build(&files, Some(crop)).unwrap();
            // ground under the slot as the wheels see it (layer CARWHEELS meets only layer 9)
            let from = v3(p[0], p[1] + 1.5, p[2]);
            let Some(ground) = lv.world.cast_ray(from, from - v3(0.0, 40.0, 0.0), info(8, 0), None).map(|h| h.position.y) else {
                println!("FIG level.{name}.{sub}.ground=none");
                no_ground.push((name.clone(), sub));
                continue;
            };
            let rot = slot.rotation;
            let q = frame_from_forward_up(v3(rot[0][0], rot[0][1], rot[0][2]), v3(rot[1][0], rot[1][1], rot[1][2]));
            // the authored position itself: the car falls onto its suspension from where the game puts it
            let mut car = Car::spawn(&mut lv.world, spec.clone(), v3(p[0], p[1], p[2]), q);
            let mut m = StandIn::default();
            let mut last = Default::default();
            for _ in 0..240 {
                lv.world.step();
                last = car.update(&mut lv.world, &Controls::default(), &mut m, FIXED_DT);
            }
            let clearance = car.origin(&lv.world).y - ground;
            let wheels = last.in_contact.iter().filter(|&&c| c).count();
            println!("FIG level.{name}.{sub}.slot_above_ground_mm={:.0} level.{name}.{sub}.origin_above_ground_mm={:.0} level.{name}.{sub}.wheels_in_contact={wheels} level.{name}.{sub}.triangles={} level.{name}.{sub}.props={}", (p[1] - ground) * 1000.0, clearance * 1000.0, lv.stats.mesh_triangles, lv.stats.prop_bodies);
            if clearance > -0.5 && clearance < 1.5 && wheels >= 2 {
                stayed += 1;
            } else {
                failed.push((name.clone(), sub));
            }
        }
    }
    println!("FIG level.slots_on_ground={stayed} level.slots_without_ground={} level.slots_failed={}", no_ground.len(), failed.len());
    println!("failed {failed:?} no ground {no_ground:?}");
    let expected: Vec<(String, char)> = NO_GROUND.iter().map(|(l, s)| (l.to_string(), *s)).collect();
    assert_eq!(no_ground, expected, "slots without ground under them");
    assert!(failed.is_empty(), "slots where the spawned car ended off the ground or on fewer than two wheels: {failed:?}");
}
