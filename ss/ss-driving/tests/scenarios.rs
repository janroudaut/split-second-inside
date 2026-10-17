//! Headless driving scenarios on a flat plane (needs the car configuration from the game folder; skipped without it).
mod common;

use ss_assets::ark::{find, ArkSource};
use ss_driving::car::{frame_from_forward_up, Car, CarSpec, Controls};
use ss_driving::params_text::TextParams;
use ss_driving::wheels::StandIn;
use ss_level::names::hash;
use ss_physics::body::BodyDesc;
use ss_physics::filter::{info, LAYER_ENVIRONMENT};
use ss_physics::{v3, Quat, Shape, Tf, World, V3, FIXED_DT};

fn settings(car: &str) -> Option<CarSpec> {
    let data = common::game_data()?;
    let r = common::resident(&data);
    let e = find(r.entries(), hash(&format!("vehicles/handling/configs/{car}.params"))).filter(|e| e.stored > 0)?;
    let t = TextParams::parse(&String::from_utf8_lossy(&r.read(e)?))?;
    Some(CarSpec::from_params(&t))
}

fn plane() -> World {
    let mut w = World::shipped();
    w.add_body(BodyDesc::fixed(Shape::cuboid(300.0, 1.0, 300.0), Tf::at(v3(0.0, -1.0, 0.0))).layer(info(LAYER_ENVIRONMENT, 0)));
    w
}

fn rest(spec: &CarSpec) -> f32 {
    StandIn::rest_origin_height(spec)
}

fn run(w: &mut World, car: &mut Car, m: &mut StandIn, c: Controls, steps: usize) -> ss_driving::car::Report {
    let mut r = Default::default();
    for _ in 0..steps {
        w.step();
        r = car.update(w, &c, m, FIXED_DT);
    }
    r
}

fn heading_deg(w: &World, car: &Car) -> f32 {
    let f = w.body(car.body).tf.rot.rotate(v3(0.0, 0.0, 1.0));
    f.x.atan2(f.z).to_degrees()
}

macro_rules! physics_or_skip {
    () => {
        if !common::physics_rotated_inertia_is_correct() {
            eprintln!("SKIPPED: ss-physics M3::tmul_v bug (docs/36 section 8)");
            return;
        }
    };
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
    let mut car = Car::spawn(&mut w, spec.clone(), v3(0.0, rest(&spec) + 0.4, 0.0), Quat::IDENTITY);
    let mut m = StandIn::default();
    let mut ys = Vec::new();
    let mut last = Default::default();
    for _ in 0..170 {
        w.step();
        last = car.update(&mut w, &Controls::default(), &mut m, FIXED_DT);
        ys.push(car.origin(&w).y);
    }
    // sampled right after the Havok step, before the wheel forces of the next update (the gravity of the step cancels the spring impulse)
    w.step();
    let b = w.body(car.body);
    assert!(b.lin_vel.len() < 0.05 && b.ang_vel.len() < 0.05, "rest: v {:?} w {:?}", b.lin_vel, b.ang_vel);
    assert!(!car.rest.frozen, "still in the suspension, not yet parked");
    let tail = &ys[ys.len() - 60..];
    assert!(tail.iter().all(|y| (y - tail[0]).abs() < 2e-3), "height still moving");
    assert!(last.in_contact.iter().all(|&c| c), "all four wheels carry the car");
    let up = b.tf.rot.rotate(v3(0.0, 1.0, 0.0));
    assert!(up.y > 0.995, "upright {up:?}");
    for (k, r) in last.rays.iter().enumerate() {
        let wheel = &spec.wheels[k];
        let len = r.unwrap().fraction * 50.0 - wheel.radius;
        assert!(len > wheel.min_length && len < StandIn::max_length(wheel), "wheel {k}: suspension length {len} outside [{}, {}]", wheel.min_length, StandIn::max_length(wheel));
        println!("FIG settle.wheel{k}_length_mm={:.0}", len * 1000.0);
    }
    println!("FIG settle.origin_height_mm={:.0}", tail[0] * 1000.0);
}

#[test]
fn throttle_grows_speed_within_the_curve_bound() {
    let spec = spec_or_skip!("musclecar_12");
    let curve = spec.settings.engine.acceleration_vs_speed.clone();
    let sweep: Vec<(f32, f32)> = (0..4000).map(|i| (i as f32 * 0.1, curve.eval(i as f32 * 0.1))).collect();
    let peak = sweep.iter().map(|s| s.1).fold(0.0, f32::max);
    let top = sweep.iter().filter(|s| s.1 > 1e-6).map(|s| s.0).fold(0.0, f32::max);
    for scale in [1.0f32, 60.0] {
        let mut w = plane();
        let mut car = Car::spawn(&mut w, spec.clone(), v3(0.0, rest(&spec), 0.0), Quat::IDENTITY);
        let mut m = StandIn { accel_scale: scale, ..Default::default() };
        run(&mut w, &mut car, &mut m, Controls::default(), 120);
        let mut peak_rate = 0.0f32;
        let mut prev = 0.0;
        let mut r = Default::default();
        for _ in 0..300 {
            w.step();
            r = car.update(&mut w, &Controls { steer: 0.0, throttle: 1.0 }, &mut m, FIXED_DT);
            peak_rate = peak_rate.max((r.forward_mph - prev) / FIXED_DT);
            prev = r.forward_mph;
        }
        // the drive acceleration is curve(speed) * scale mph/s, so the speed gain cannot exceed 5 s of the curve's maximum
        let bound = peak * scale * 5.0;
        println!("FIG drive.scale{scale}_mph_after_5s={:.2} drive.scale{scale}_peak_mph_per_s={peak_rate:.2}", r.forward_mph);
        assert!(r.forward_mph > 0.0, "speed grows");
        assert!(r.forward_mph <= bound * 1.05 + 0.5, "{} > bound {bound}", r.forward_mph);
        assert!(r.forward_mph <= top + 1.0, "above the speed where the curve reaches 0 ({top} mph)");
        assert!(peak_rate <= peak * scale * 1.1 + 0.1, "acceleration {peak_rate} mph/s above the curve peak {}", peak * scale);
        let p = car.origin(&w);
        assert!(p.x.abs() < 0.5, "straight line, drifted {}", p.x);
    }
}

#[test]
fn steering_input_turns_the_car_in_the_input_direction() {
    let spec = spec_or_skip!("musclecar_12");
    physics_or_skip!();
    let mut turned = Vec::new();
    for steer in [1.0f32, -1.0] {
        let mut w = plane();
        let mut car = Car::spawn(&mut w, spec.clone(), v3(0.0, rest(&spec), 0.0), Quat::IDENTITY);
        let mut m = StandIn { accel_scale: 60.0, ..Default::default() };
        run(&mut w, &mut car, &mut m, Controls { steer: 0.0, throttle: 1.0 }, 240);
        let h0 = heading_deg(&w, &car);
        let r = run(&mut w, &mut car, &mut m, Controls { steer, throttle: 1.0 }, 180);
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
fn wheel_rays_ignore_the_own_chassis_and_reject_steep_surfaces() {
    let spec = spec_or_skip!("musclecar_12");
    let mut w = plane();
    // a wall under the front left wheel only: a vertical face the cos limit rejects
    let car = Car::spawn(&mut w, spec.clone(), v3(0.0, 1.5, 0.0), Quat::IDENTITY);
    let rays = car.cast_rays(&mut w);
    assert!(rays.iter().all(|r| r.is_some_and(|r| r.normal[1] > 0.99)), "ground under all four wheels, the chassis box between them is not hit");
    assert!(!w.phantom_overlaps(car.phantom).contains(&car.body), "the listener rejects the chassis collidable");
    // tilt the car on its side: the ground normal is 90 degrees from the car's up axis, below the 0.35 cos limit
    let mut w = plane();
    let car = Car::spawn(&mut w, spec.clone(), v3(0.0, 3.0, 0.0), Quat::from_axis_angle(v3(0.0, 0.0, 1.0), std::f32::consts::FRAC_PI_2));
    assert!(car.cast_rays(&mut w).iter().all(|r| r.is_none()), "hits are dropped when the surface is not under the car");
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
