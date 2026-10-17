//! Headless driving scenarios on a flat plane (needs the car configuration from the game folder; skipped without it).
mod common;

use ss_assets::ark::{find, ArkSource};
use ss_driving::car::{frame_from_forward_up, Car, CarSpec, Controls, Report};
use ss_driving::params_text::TextParams;
use ss_level::names::hash;
use ss_physics::body::BodyDesc;
use ss_physics::filter::{info, LAYER_ENVIRONMENT};
use ss_physics::{v3, Quat, Shape, Tf, World, V3, FIXED_DT};

fn settings(car: &str) -> Option<CarSpec> {
    let data = common::game_data()?;
    let r = common::resident(&data);
    let read = |ext: &str| find(r.entries(), hash(&format!("vehicles/handling/configs/{car}.{ext}"))).filter(|e| e.stored > 0).and_then(|e| r.read(e));
    let t = TextParams::parse(&String::from_utf8_lossy(&read("params")?))?;
    Some(CarSpec::from_params(&t, read("rdata").as_deref()))
}

fn plane() -> World {
    let mut w = World::shipped();
    w.add_body(BodyDesc::fixed(Shape::cuboid(300.0, 1.0, 300.0), Tf::at(v3(0.0, -1.0, 0.0))).layer(info(LAYER_ENVIRONMENT, 0)));
    w
}

fn run(w: &mut World, car: &mut Car, c: Controls, steps: usize) -> Report {
    let mut r = Default::default();
    for _ in 0..steps {
        w.step();
        r = car.update(w, &c, &(), FIXED_DT);
    }
    r
}

fn heading_deg(w: &World, car: &Car) -> f32 {
    let f = w.body(car.body).tf.rot.rotate(v3(0.0, 0.0, 1.0));
    f.x.atan2(f.z).to_degrees()
}

macro_rules! spec_or_skip {
    ($car:expr) => {
        match settings($car) {
            Some(s) => s,
            None => {
                eprintln!("game data absent: skipped");
                return;
            }
        }
    };
}

#[test]
fn dropped_car_settles_on_its_suspension() {
    let spec = spec_or_skip!("musclecar_12");
    let mut w = plane();
    let mut car = Car::spawn(&mut w, spec.clone(), v3(0.0, 0.9, 0.0), Quat::IDENTITY);
    let mut ys = Vec::new();
    let mut last = Default::default();
    for _ in 0..150 {
        w.step();
        last = car.update(&mut w, &Controls::default(), &(), FIXED_DT);
        ys.push(car.origin(&w).y);
    }
    let b = w.body(car.body);
    assert!(!car.sim.rest.frozen, "still in the suspension, not yet parked");
    // right after the Havok step the velocity holds one step of gravity that the spring impulse of the update cancels
    assert!(b.lin_vel.y.abs() < 0.2 && b.ang_vel.len() < 0.05, "rest: v {:?} w {:?}", b.lin_vel, b.ang_vel);
    let tail = &ys[ys.len() - 40..];
    assert!(tail.iter().all(|y| (y - tail[0]).abs() < 2e-3), "height still moving: {tail:?}");
    assert_eq!(last.wheels_on_ground, 4, "all four wheels carry the car");
    let up = b.tf.rot.rotate(v3(0.0, 1.0, 0.0));
    assert!(up.y > 0.995, "upright {up:?}");
    let su = &spec.settings.suspension;
    for (k, len) in last.lengths.iter().enumerate() {
        let (lo, hi) = if k < 2 { (su.front_axle_min_suspension_length, su.front_axle_max_suspension_length) } else { (su.rear_axle_min_suspension_length, su.rear_axle_max_suspension_length) };
        assert!(*len > lo && *len < hi, "wheel {k}: suspension length {len} outside ({lo}, {hi})");
        println!("FIG settle.wheel{k}_length_mm={:.0}", len * 1000.0);
    }
    println!("FIG settle.origin_height_mm={:.0}", tail[0] * 1000.0);
    // parked after three seconds without input
    run(&mut w, &mut car, Controls::default(), 150);
    assert!(car.sim.rest.frozen, "the rest freeze takes the still car after 3 s");
}

#[test]
fn a_car_without_rdata_stands_on_the_constructor_wheel_centres() {
    let spec = spec_or_skip!("aimusclecar_05");
    assert!(spec.hubs.is_none(), "this car has no .rdata in the archives");
    let mut w = plane();
    let mut car = Car::spawn(&mut w, spec, v3(0.0, 0.5, 0.0), Quat::IDENTITY);
    let r = run(&mut w, &mut car, Controls::default(), 150);
    let up = w.body(car.body).tf.rot.rotate(v3(0.0, 1.0, 0.0));
    println!("FIG nordata.origin_height_mm={:.0} nordata.wheelbase_mm={:.0}", car.origin(&w).y * 1000.0, car.sim.susp.wheelbase * 1000.0);
    assert_eq!(r.wheels_on_ground, 4);
    assert!(up.y > 0.995 && car.origin(&w).y > -0.2 && car.origin(&w).y < 0.4, "{:?}", car.origin(&w));
}

#[test]
fn throttle_accelerates_within_tyre_grip() {
    let spec = spec_or_skip!("musclecar_12");
    let mut w = plane();
    let mut car = Car::spawn(&mut w, spec.clone(), v3(0.0, 0.1, 0.0), Quat::IDENTITY);
    run(&mut w, &mut car, Controls::default(), 60);
    let mut prev = 0.0;
    let mut peak_rate = 0.0f32;
    let mut r = Default::default();
    let mut per_second = Vec::new();
    for sec in 1..=5 {
        for _ in 0..60 {
            w.step();
            r = car.update(&mut w, &Controls { throttle: 1.0, ..Default::default() }, &(), FIXED_DT);
            peak_rate = peak_rate.max((r.forward_mph - prev) * 60.0);
            prev = r.forward_mph;
        }
        println!("FIG drive.mph_after_{sec}s={:.1}", r.forward_mph);
        per_second.push(r.forward_mph);
    }
    println!("FIG drive.peak_mph_per_s={peak_rate:.2}");
    assert!(per_second.windows(2).all(|p| p[1] > p[0] + 3.0), "the speed grows every second: {per_second:?}");
    // 1.2 g of tyre grip is 26 mph/s: anything above that would be the engine ignoring the friction circle
    assert!(peak_rate < 30.0 && r.forward_mph > 20.0, "peak {peak_rate} mph/s, {} mph after 5 s", r.forward_mph);
    let p = car.origin(&w);
    assert!(p.x.abs() < 1.0 && p.z > 10.0, "straight line: {p:?}");
}

#[test]
fn steering_input_turns_the_car_in_the_input_direction() {
    let spec = spec_or_skip!("musclecar_12");
    let mut turned = Vec::new();
    for steer in [1.0f32, -1.0] {
        let mut w = plane();
        let mut car = Car::spawn(&mut w, spec.clone(), v3(0.0, 0.1, 0.0), Quat::IDENTITY);
        run(&mut w, &mut car, Controls { throttle: 1.0, ..Default::default() }, 240);
        let h0 = heading_deg(&w, &car);
        let r = run(&mut w, &mut car, Controls { steer, throttle: 1.0, ..Default::default() }, 120);
        let dh = heading_deg(&w, &car) - h0;
        println!("FIG steer.input{steer}_heading_change_deg={dh:.1} steer.input{steer}_wheel_angle_deg={:.1} steer.speed_mph={:.1}", r.steer_angle.to_degrees(), r.speed_mph);
        turned.push(dh);
    }
    assert!(turned[0].abs() > 5.0 && turned[1].abs() > 5.0, "{turned:?}");
    assert!(turned[0] * turned[1] < 0.0, "opposite inputs turn opposite ways: {turned:?}");
    assert!((turned[0].abs() / turned[1].abs() - 1.0).abs() < 0.15, "mirror symmetry {turned:?}");
}

#[test]
fn origin_and_centre_of_mass_differ_by_the_rotated_chassis_com() {
    let spec = spec_or_skip!("musclecar_12");
    let mut w = plane();
    let q = Quat::from_axis_angle(v3(0.0, 1.0, 0.0), 0.7);
    let origin = v3(3.0, 5.0, -2.0);
    let car = Car::spawn(&mut w, spec.clone(), origin, q);
    assert!((car.origin(&w) - origin).len() < 1e-5);
    assert!((w.body(car.body).tf.pos - (origin + q.rotate(spec.com))).len() < 1e-5);
}

#[test]
fn commands_have_the_motion_slot_semantics() {
    use ss_vehicle::interface::{Command, SimpleMotion};
    let spec = spec_or_skip!("musclecar_12");
    let mut w = World::shipped();
    let car = Car::spawn(&mut w, spec.clone(), v3(0.0, 50.0, 0.0), Quat::IDENTITY);
    let mut m = SimpleMotion { inverse_mass: 1.0 / spec.mass, ..Default::default() };
    let cmds = [Command::LinearVelocity([1.0, 0.0, 2.0, 0.0]), Command::Force { dt: 0.5, force: [0.0, spec.mass, 0.0, 0.0] }];
    let mut ad = ss_driving::car::BodyAdapter { world: &mut w, id: car.body, com_local: spec.com };
    for c in &cmds {
        c.apply(&mut m);
        c.apply(&mut ad);
    }
    let v = w.body(car.body).lin_vel;
    assert!((v.x - m.velocity[0]).abs() < 1e-6 && (v.y - m.velocity[1]).abs() < 1e-6 && (v.z - m.velocity[2]).abs() < 1e-6, "{v:?} vs {:?}", m.velocity);
    assert!((v.y - 0.5).abs() < 1e-6, "v += F dt / m applies at once, not at the next step");
}

#[test]
fn point_force_off_the_centre_of_mass_spins_the_body() {
    let spec = spec_or_skip!("musclecar_12");
    let mut w = World::shipped();
    let car = Car::spawn(&mut w, spec.clone(), v3(0.0, 50.0, 0.0), Quat::IDENTITY);
    let com = w.body(car.body).tf.pos;
    use ss_vehicle::interface::RigidBodyCommands;
    let mut ad = ss_driving::car::BodyAdapter { world: &mut w, id: car.body, com_local: spec.com };
    ad.apply_force_at_point(1.0, [0.0, 1000.0, 0.0, 0.0], [com.x + 1.0, com.y, com.z, 0.0]);
    let b = w.body(car.body);
    // r = +x, F = +y: torque about +z
    assert!(b.ang_vel.z > 0.0 && b.ang_vel.x.abs() < 1e-6 && b.ang_vel.y.abs() < 1e-6, "{:?}", b.ang_vel);
}

#[test]
fn wheel_rays_ignore_the_own_chassis_and_see_the_ground_only_under_the_car() {
    let spec = spec_or_skip!("musclecar_12");
    let mut w = plane();
    let car = Car::spawn(&mut w, spec.clone(), v3(0.0, 0.1, 0.0), Quat::IDENTITY);
    let hits = car.cast_suspension_rays(&w, &());
    assert!(hits.iter().all(|h| h.is_some_and(|h| h.normal[1] > 0.99 && h.fraction < 1.0)), "ground under all four wheels, the chassis box between them is not hit");
    assert!(!w.phantom_overlaps(car.phantom).contains(&car.body), "the listener rejects the chassis collidable");
    // on its side the rays point along the ground: nothing to hit
    let mut w = plane();
    let car = Car::spawn(&mut w, spec.clone(), v3(0.0, 0.9, 0.0), Quat::from_axis_angle(v3(0.0, 0.0, 1.0), std::f32::consts::FRAC_PI_2));
    w.step();
    assert!(car.cast_suspension_rays(&w, &()).iter().all(|h| h.is_none()));
}

#[test]
fn rewind_frame_holds_origin_and_orientation() {
    let spec = spec_or_skip!("musclecar_12");
    let mut w = plane();
    let q = Quat::from_axis_angle(v3(0.0, 1.0, 0.0), 0.4);
    let car = Car::spawn(&mut w, spec, v3(1.0, 2.0, 3.0), q);
    let mut f = ss_rewind::vehicle::VehicleFrame::default();
    car.capture(&w, 5, &mut f);
    assert!((f.pos[5][0] - 1.0).abs() < 1e-5 && (f.pos[5][1] - 2.0).abs() < 1e-5 && (f.pos[5][2] - 3.0).abs() < 1e-5);
    assert!((f.quat[5][1] - q.y).abs() < 1e-6 && (f.quat[5][3] - q.w).abs() < 1e-6);
}

#[test]
fn frame_from_forward_is_right_handed() {
    let q = frame_from_forward_up(v3(0.0, 0.0, -1.0), v3(0.0, 1.0, 0.0));
    assert!((q.rotate(v3(0.0, 0.0, 1.0)) - v3(0.0, 0.0, -1.0)).len() < 1e-5);
    assert!((q.rotate(v3(0.0, 1.0, 0.0)) - v3(0.0, 1.0, 0.0)).len() < 1e-5);
    let _: V3 = q.rotate(v3(1.0, 0.0, 0.0));
}
