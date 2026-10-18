//! The 28 degree yaw of a car dropped from 0.9 m (docs/36, P3f observation) comes from two transcribed pieces, not from the wheel,
//! contact or inertia model: the drag of `0x8d3000` acts along the car's forward axis with the total speed (so a falling car is pushed
//! back along z), and the in-air stabilisation yaws towards the velocity direction (`atan2(v.col0, v.col2)`), which for a vertical
//! velocity is pi or 0 according to the sign of that z push.
mod common;

use ss_assets::ark::{find, ArkSource};
use ss_driving::car::{Car, CarSpec, Controls};
use ss_driving::params_text::TextParams;
use ss_level::names::hash;
use ss_physics::body::BodyDesc;
use ss_physics::filter::{info, LAYER_ENVIRONMENT};
use ss_physics::{v3, Quat, Shape, Tf, World, FIXED_DT};
use ss_vehicle::curve::Curve;

fn spec() -> Option<CarSpec> {
    let data = common::game_data()?;
    let r = common::resident(&data);
    let read = |ext: &str| find(r.entries(), hash(&format!("vehicles/handling/configs/musclecar_12.{ext}"))).filter(|e| e.stored > 0).and_then(|e| r.read(e));
    let t = TextParams::parse(&String::from_utf8_lossy(&read("params")?))?;
    Some(CarSpec::from_params(&t, read("rdata").as_deref()))
}

/// Heading change (degrees) and sideways drift (m) after a 0.9 m drop and 3 s of settling.
fn drop(edit: impl FnOnce(&mut Car)) -> Option<(f32, f32)> {
    let mut w = World::shipped();
    w.add_body(BodyDesc::fixed(Shape::cuboid(300.0, 1.0, 300.0), Tf::at(v3(0.0, -1.0, 0.0))).layer(info(LAYER_ENVIRONMENT, 0)));
    let mut car = Car::spawn(&mut w, spec()?, v3(0.0, 0.9, 0.0), Quat::IDENTITY);
    edit(&mut car);
    for _ in 0..180 {
        w.step();
        car.update(&mut w, &Controls::default(), &(), FIXED_DT);
    }
    let f = w.body(car.body).tf.rot.rotate(v3(0.0, 0.0, 1.0));
    Some((f.x.atan2(f.z).to_degrees(), car.origin(&w).x))
}

#[test]
fn the_drop_yaw_follows_the_drag_and_the_in_air_yaw_term() {
    let Some((yaw, _)) = drop(|_| {}) else { return eprintln!("game data absent: skipped") };
    let (no_yaw_term, x1) = drop(|c| c.sim.in_air.yaw_strength = 0.0).unwrap();
    let (no_drag, x2) = drop(|c| c.sim.cfg.aero_dynamics.speed_to_linear_drag_curve = Curve::new(vec![0.0, 0.0], 1.0, 1.0)).unwrap();
    println!("FIG dropyaw.default_deg={yaw:.2} dropyaw.no_yaw_term_deg={no_yaw_term:.3} dropyaw.no_drag_deg={no_drag:.3}");
    assert!((yaw - 28.8).abs() < 1.0, "pinned observation {yaw}");
    assert!(no_yaw_term.abs() < 0.5 && no_drag.abs() < 0.5, "symmetric landing keeps the heading: {no_yaw_term}, {no_drag}");
    assert!(x1.abs() < 0.05 && x2.abs() < 0.05, "no sideways drift: {x1}, {x2}");
}
