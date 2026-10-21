//! A car hits a wall at speed: the chassis callback records the contact, the mode machine leaves normal driving and runs the crash motion,
//! then the respawn reset hands the car back (needs the game folder; skipped without it).
mod common;

use std::sync::Arc;

use ss_assets::ark::{find, ArkSource};
use ss_driving::car::{Car, CarSpec, Controls};
use ss_driving::crash_params::CrashText;
use ss_driving::params_text::TextParams;
use ss_level::names::hash;
use ss_physics::body::BodyDesc;
use ss_physics::filter::{info, LAYER_ENVIRONMENT};
use ss_physics::{v3, Quat, Shape, Tf, World, FIXED_DT};
use ss_vehicle::crash_ctx::Lcg;
use ss_vehicle::crash_state::CrashConfig;

const GENERIC: u32 = 0x59d7379a;

struct Data {
    spec: CarSpec,
    crash: String,
}

fn data() -> Option<Data> {
    let d = common::game_data()?;
    let r = common::resident(&d);
    let read = |h: u32| find(r.entries(), h).filter(|e| e.stored > 0).and_then(|e| r.read(e));
    let car = |ext: &str| read(hash(&format!("vehicles/handling/configs/musclecar_12.{ext}")));
    let t = TextParams::parse(&String::from_utf8_lossy(&car("params")?))?;
    Some(Data { spec: CarSpec::from_params(&t, car("rdata").as_deref()), crash: String::from_utf8_lossy(&read(GENERIC)?).into_owned() })
}

fn real_image() -> CrashConfig {
    let bytes: Vec<u8> = include_str!("../../../specs/data/vehicle-golden-crashowner.tsv")
        .lines()
        .flat_map(|l| (0..l.len() / 2).map(move |i| u8::from_str_radix(&l[2 * i..2 * i + 2], 16).unwrap()))
        .collect();
    CrashConfig::from_image(&bytes)
}

#[test]
fn parsed_generic_params_equal_the_loaded_original_object() {
    let Some(d) = data() else { return eprintln!("game data absent: skipped") };
    let (cfg, missing) = CrashText::parse(&d.crash).expect("crash-state dump").config();
    assert!(missing.is_empty(), "{missing:?}");
    assert_eq!(cfg, real_image(), "image of the parsed file vs the object the original's loader leaves");
}

fn world() -> World {
    let mut w = World::shipped();
    w.add_body(BodyDesc::fixed(Shape::cuboid(300.0, 1.0, 300.0), Tf::at(v3(0.0, -1.0, 0.0))).layer(info(LAYER_ENVIRONMENT, 0)));
    w.add_body(BodyDesc::fixed(Shape::cuboid(150.0, 3.0, 1.0), Tf::at(v3(0.0, 3.0, 80.0))).layer(info(LAYER_ENVIRONMENT, 0)));
    w
}

#[test]
fn a_car_hits_a_wall_the_crash_motion_runs_and_the_respawn_reset_returns_it() {
    let Some(d) = data() else { return eprintln!("game data absent: skipped") };
    let (cfg, _) = CrashText::parse(&d.crash).unwrap().config();
    let mut w = world();
    let mut car = Car::spawn(&mut w, d.spec, v3(0.0, 0.9, 0.0), Quat::IDENTITY);
    car.enable_crash(Arc::new(cfg));
    car.enable_contacts(&mut w, &Default::default());
    let mut rng = Lcg::AT_START;
    let (go, brake, idle) = (Controls { throttle: 1.0, ..Default::default() }, Controls { brake: 1.0, ..Default::default() }, Controls::default());
    let normal = ss_vehicle::sim::NORMAL_STATE;
    let (mut impact, mut speed_before, mut max_w, mut states) = (None, 0.0f32, 0.0f32, Vec::new());
    for step in 0..1500 {
        w.step();
        let c = if step < 120 { &idle } else if impact.is_none() { &go } else { &brake };
        let r = car.update_with_crash(&mut w, c, &(), FIXED_DT, &mut rng);
        let b = w.body(car.body);
        assert!(b.tf.pos.len2().is_finite() && b.lin_vel.len2().is_finite() && b.ang_vel.len2().is_finite(), "step {step}: not finite");
        match impact {
            None if car.sim.f.counter_1c > 0 => impact = Some(step),
            None => speed_before = speed_before.max(r.speed_mph),
            Some(i) => {
                max_w = max_w.max(b.ang_vel.len());
                if states.last() != Some(&car.sim.f.state) {
                    states.push(car.sim.f.state);
                }
                if step == i + 400 {
                    break;
                }
            }
        }
    }
    let impact = impact.expect("the wall was hit");
    let (state, speed_after) = (car.sim.f.state, ss_vehicle::kinematics::speed_mph_before({ let v = w.body(car.body).lin_vel; [v.x, v.y, v.z] }));
    println!("FIG crash.impact_step={impact} speed_before_mph={speed_before:.1} states={states:?} max_spin_rad_s={max_w:.1} speed_after_6s_mph={speed_after:.1}");
    assert!(speed_before > 45.0, "speed before the wall {speed_before}");
    assert_ne!(state, normal, "the mode machine left normal driving: {states:?}");
    assert!(max_w > 0.5 && max_w < 40.0, "the crash motion spins the car: {max_w}");
    // the original leaves the car in the crash state with the ground state forced to 5 (no drive, no brakes) until the respawn
    assert!(speed_after < speed_before, "the wall cost speed: {speed_after} vs {speed_before}");
    // nothing in the machine ends the motion; the respawn reset does
    car.reset_mode();
    assert_eq!(car.sim.f.state, normal);
    let mut last = Default::default();
    for _ in 0..120 {
        w.step();
        last = car.update_with_crash(&mut w, &idle, &(), FIXED_DT, &mut rng);
        assert!(w.body(car.body).tf.pos.len2().is_finite());
    }
    assert_eq!(car.sim.f.state, normal, "no new crash without a hit");
    println!("FIG crash.after_reset_wheels_on_ground={} ground_state={}", last.wheels_on_ground, last.ground_state);
}

#[test]
fn a_slow_touch_goes_through_the_filter_the_response_and_the_reaction() {
    let Some(d) = data() else { return eprintln!("game data absent: skipped") };
    let (cfg, _) = CrashText::parse(&d.crash).unwrap().config();
    let mut w = World::shipped();
    w.add_body(BodyDesc::fixed(Shape::cuboid(300.0, 1.0, 300.0), Tf::at(v3(0.0, -1.0, 0.0))).layer(info(LAYER_ENVIRONMENT, 0)));
    w.add_body(BodyDesc::fixed(Shape::cuboid(150.0, 3.0, 1.0), Tf::at(v3(0.0, 3.0, 12.0))).layer(info(LAYER_ENVIRONMENT, 0)));
    let mut car = Car::spawn(&mut w, d.spec, v3(0.0, 0.9, 0.0), Quat::IDENTITY);
    car.enable_crash(Arc::new(cfg));
    car.enable_contacts(&mut w, &Default::default());
    let mut rng = Lcg::AT_START;
    let (go, idle) = (Controls { throttle: 0.25, ..Default::default() }, Controls::default());
    let (mut touched, mut peak, mut after_touch_vz, mut max_counter) = (None, 0.0f32, f32::MAX, 0);
    for step in 0..900 {
        w.step();
        car.update_with_crash(&mut w, if step < 120 { &idle } else { &go }, &(), FIXED_DT, &mut rng);
        max_counter = max_counter.max(car.sim.f.counter_1c);
        let vz = w.body(car.body).lin_vel.z;
        if touched.is_none() {
            peak = peak.max(vz);
            if car.sim.f.counter_1c > 0 {
                touched = Some(step);
            }
        } else {
            after_touch_vz = after_touch_vz.min(vz);
        }
    }
    let t = touched.expect("the wall was touched");
    println!("FIG touch.step={t} approach_ms={peak:.2} min_vz_after={after_touch_vz:.2} max_counter={max_counter} final_counter={} state={:#x}", car.sim.f.counter_1c, car.sim.f.state);
    assert!(peak > 1.0 && peak < 12.0, "a slow approach {peak}");
    assert!(after_touch_vz > -0.3 * peak, "the response removes the bounce (restitution byte 0): {after_touch_vz} after {peak}");
    assert_eq!(car.sim.f.state, ss_vehicle::sim::NORMAL_STATE, "a slow touch is not a crash");
}

#[test]
fn cars_enabled_together_all_keep_their_contact_callbacks() {
    let Some(d) = data() else { return eprintln!("game data absent: skipped") };
    let (cfg, _) = CrashText::parse(&d.crash).unwrap().config();
    let cfg = Arc::new(cfg);
    let mut w = World::shipped();
    w.add_body(BodyDesc::fixed(Shape::cuboid(300.0, 1.0, 300.0), Tf::at(v3(0.0, -1.0, 0.0))).layer(info(LAYER_ENVIRONMENT, 0)));
    w.add_body(BodyDesc::fixed(Shape::cuboid(150.0, 3.0, 1.0), Tf::at(v3(0.0, 3.0, 12.0))).layer(info(LAYER_ENVIRONMENT, 0)));
    let mut cars: Vec<Car> = [-30.0, 0.0, 30.0].iter().map(|&x| Car::spawn(&mut w, d.spec.clone(), v3(x, 0.9, 0.0), Quat::IDENTITY)).collect();
    for c in cars.iter_mut() {
        c.enable_crash(cfg.clone());
    }
    Car::enable_contacts_for(&mut cars.iter_mut().collect::<Vec<_>>(), &mut w, &Default::default());
    let mut rng = Lcg::AT_START;
    let (go, idle) = (Controls { throttle: 0.25, ..Default::default() }, Controls::default());
    let mut touched = [false; 3];
    for step in 0..900 {
        w.step();
        for (k, c) in cars.iter_mut().enumerate() {
            c.update_with_crash(&mut w, if step < 120 { &idle } else { &go }, &(), FIXED_DT, &mut rng);
            touched[k] |= c.sim.f.counter_1c > 0;
        }
    }
    assert_eq!(touched, [true; 3], "each car's callback saw the touch of the wall");
}

#[test]
fn the_respawn_clears_the_crash_triggers_of_the_vehicle_reset() {
    let Some(d) = data() else { return eprintln!("game data absent: skipped") };
    let (cfg, _) = CrashText::parse(&d.crash).unwrap().config();
    let mut w = world();
    let mut car = Car::spawn(&mut w, d.spec, v3(0.0, 0.9, 0.0), Quat::IDENTITY);
    car.enable_crash(Arc::new(cfg));
    car.sim.f.mode.b1864 = true;
    car.sim.f.mode.b1878 = true;
    car.sim.f.flag_185c = true;
    car.sim.f.state = 3;
    car.respawn(&mut w, v3(0.0, 0.9, 0.0), Quat::IDENTITY);
    let (m, f) = (&car.sim.f.mode, &car.sim.f);
    assert!(!m.b1864 && !m.b1865 && !m.b1866 && !m.b1867 && !m.b1878 && !m.b186a && !m.other_vehicle && m.event.is_none() && !f.flag_185c);
    assert_eq!(f.state, ss_vehicle::sim::NORMAL_STATE);
}
