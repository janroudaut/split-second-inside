//! Analytic scenarios. Gravity is the shipped 16.0 (artificialgravity.params), the step 1/60; expected values come from the
//! equations of the integrator (semi-implicit Euler), of Coulomb friction and of the restitution mixing read from the exe.
mod common;
use common::*;
use ss_physics::config::*;
use ss_physics::contact::{mix_friction, mix_restitution};
use ss_physics::*;

const G: f32 = SHIPPED_GRAVITY;
const FRICTION_AT_HALF: f32 = ss_physics::tables::FRICTION_DECODE[37];

#[test]
fn free_fall_matches_semi_implicit_euler() {
    let mut w = World::shipped();
    let id = w.add_body(BodyDesc::dynamic(Shape::Sphere { radius: 0.5 }, Tf::at(v3(1.0, 500.0, -2.0)), 3.0));
    let n = 90;
    step_n(&mut w, n);
    let dt = FIXED_DT as f64;
    let nf = n as f64;
    let v = -(G as f64) * nf * dt;
    let y = 500.0 - (G as f64) * dt * dt * nf * (nf + 1.0) / 2.0;
    let b = w.body(id);
    assert!((b.lin_vel.y as f64 - v).abs() < 1e-3, "{} vs {}", b.lin_vel.y, v);
    assert!((b.tf.pos.y as f64 - y).abs() < 1e-3, "{} vs {}", b.tf.pos.y, y);
    assert!(b.tf.pos.x == 1.0 && b.tf.pos.z == -2.0);
}

#[test]
fn vehicle_gravity_compensation_feels_nominal_gravity() {
    let mut w = World::shipped();
    let car = w.add_body(BodyDesc::dynamic(Shape::cuboid(1.0, 0.5, 2.0), Tf::at(v3(0.0, 500.0, 0.0)), 1200.0));
    let barrel = w.add_body(BodyDesc::dynamic(Shape::cuboid(0.3, 0.3, 0.3), Tf::at(v3(5.0, 500.0, 0.0)), 10.0));
    w.set_undo_gravity(car, Some(NOMINAL_GRAVITY));
    step_n(&mut w, 60);
    assert!((w.body(car).lin_vel.y + NOMINAL_GRAVITY).abs() < 2e-3, "{}", w.body(car).lin_vel.y);
    assert!((w.body(barrel).lin_vel.y + G).abs() < 2e-3);
}

#[test]
fn sphere_rests_on_plane() {
    let mut w = drop_world();
    let s = w.add_body(BodyDesc::dynamic(Shape::Sphere { radius: 0.5 }, Tf::at(v3(0.0, 0.8, 0.0)), 2.0).layer(filter::info(2, 0)));
    step_n(&mut w, 300);
    let b = w.body(s);
    assert!((b.tf.pos.y - 0.5).abs() < 0.003, "y = {}", b.tf.pos.y);
    assert!(b.lin_vel.len() < 0.02, "v = {}", b.lin_vel.len());
}

#[test]
fn restitution_returns_e_times_the_approach_speed() {
    let mut w = World::shipped();
    w.add_body(BodyDesc::fixed(Shape::cuboid(50.0, 1.0, 50.0), Tf::at(v3(0.0, -1.0, 0.0))).material(0.5, 0.5));
    let s = w.add_body(BodyDesc::dynamic(Shape::Sphere { radius: 0.5 }, Tf::at(v3(0.0, 3.0, 0.0)), 1.0).material(0.5, 0.5));
    let (mut prev, mut up) = (0.0f32, None);
    for _ in 0..200 {
        w.step();
        let v = w.body(s).lin_vel.y;
        if v > 0.0 && prev < 0.0 {
            up = Some((v, prev));
            break;
        }
        prev = v;
    }
    let (v_up, v_prev) = up.expect("no bounce");
    // the solver sees the velocity after this step's gravity: |v_prev| + g dt
    let approach = -v_prev + G * FIXED_DT;
    let e = mix_restitution(0.5, 0.5);
    assert_eq!(e, 0.5);
    assert!((v_up - e * approach).abs() < 0.03 * approach, "{v_up} vs {}", e * approach);
}

#[test]
fn material_mixing_matches_the_exe_formulas() {
    assert_eq!(mix_restitution(0.5, 0.5), 0.5);
    assert_eq!(mix_restitution(1.2, 0.5), 99.0 / 128.0);
    assert_eq!(mix_restitution(0.0, 1.0), 0.0);
    // 0.5 sits between the table entries 0.481 and 0.514: stored rounded up
    assert_eq!(mix_friction(0.5, 0.5), FRICTION_AT_HALF);
    // quantised upward to the table entry, never below the exact geometric mean
    for (a, b) in [(0.3, 0.6), (0.12, 0.5), (1.0, 1.0)] {
        let exact = (a * b as f32).sqrt();
        let m = mix_friction(a, b);
        // table steps are 0.01 below 0.07 and about 7 % above
        assert!(m >= exact - 1e-6 && m <= exact * 1.075 + 0.011, "{a} {b} {m} {exact}");
    }
}

fn stack(n: usize, steps: usize) -> (World, Vec<BodyId>) {
    let mut w = drop_world();
    let ids: Vec<BodyId> = (0..n).map(|i| unit_box(&mut w, v3(0.0, 0.5 + i as f32, 0.0))).collect();
    step_n(&mut w, steps);
    (w, ids)
}

#[test]
fn box_stack_is_stable() {
    // measured with the shipped 8 iterations: 4 boxes sag 9 mm and move at 3e-4 m/s, 6 boxes sag 2 cm (docs/25 section 6)
    for (n, tol, vmax) in [(2usize, 0.01f32, 0.01f32), (3, 0.01, 0.01), (4, 0.02, 0.02), (6, 0.04, 0.05)] {
        let (w, ids) = stack(n, 500);
        for (i, id) in ids.iter().enumerate() {
            let b = w.body(*id);
            let want = 0.5 + i as f32;
            assert!((b.tf.pos.y - want).abs() < tol, "stack {n}, box {i}: y = {}", b.tf.pos.y);
            assert!(b.tf.pos.x.abs() < tol && b.tf.pos.z.abs() < tol, "stack {n}, box {i} drifted: {:?}", b.tf.pos);
            assert!(b.lin_vel.len() < vmax && b.ang_vel.len() < vmax, "stack {n}, box {i} moving: {:?} {:?}", b.lin_vel, b.ang_vel);
        }
    }
}

fn slope_world(theta: f32, mu: f32) -> (World, BodyId, V3) {
    let mut w = World::shipped();
    let rot = Quat::from_axis_angle(V3::Z, theta);
    w.add_body(BodyDesc::fixed(Shape::cuboid(30.0, 0.5, 30.0), Tf { pos: V3::ZERO, rot }).material(mu, 0.0));
    let n = rot.rotate(V3::Y);
    let b = w.add_body(BodyDesc::dynamic(Shape::cuboid(0.5, 0.5, 0.5), Tf { pos: n * 1.0, rot }, 1.0).material(mu, 0.0).layer(filter::info(2, 0)));
    // down-slope direction
    let down = rot.rotate(-V3::X);
    (w, b, down)
}

#[test]
fn friction_slope_sticks_below_the_friction_angle() {
    let (mut w, b, _) = slope_world(20f32.to_radians(), 0.5);
    let start = w.body(b).tf.pos;
    step_n(&mut w, 240);
    let d = (w.body(b).tf.pos - start).len();
    assert!(d < 0.05, "slid {d}");
}

#[test]
fn friction_slope_slides_with_the_coulomb_acceleration() {
    let theta = 35f32.to_radians();
    let mu = mix_friction(0.5, 0.5);
    let (mut w, b, down) = slope_world(theta, 0.5);
    step_n(&mut w, 30); // settle into contact
    let (p0, t0) = (w.body(b).tf.pos, w.steps());
    step_n(&mut w, 60);
    let _ = t0;
    let v = w.body(b).lin_vel.dot(down);
    let a = G * (theta.sin() - mu * theta.cos());
    let v_expected_gain = a * 1.0;
    let v_start = {
        let (mut w2, b2, d2) = slope_world(theta, 0.5);
        step_n(&mut w2, 30);
        w2.body(b2).lin_vel.dot(d2)
    };
    assert!(((v - v_start) - v_expected_gain).abs() < 0.12 * v_expected_gain, "gain {} vs {}", v - v_start, v_expected_gain);
    assert!((w.body(b).tf.pos - p0).dot(down) > 0.5 * a * 0.8);
}

#[test]
fn filter_rejects_non_collidable_layers() {
    let mut w = drop_world();
    let ghost = w.add_body(BodyDesc::dynamic(Shape::Sphere { radius: 0.5 }, Tf::at(v3(0.0, 2.0, 0.0)), 1.0).layer(filter::info(1, 0)));
    let solid = w.add_body(BodyDesc::dynamic(Shape::Sphere { radius: 0.5 }, Tf::at(v3(5.0, 2.0, 0.0)), 1.0).layer(filter::info(2, 0)));
    step_n(&mut w, 200);
    assert!(w.body(ghost).tf.pos.y < -2.0, "layer 1 must fall through layer 9: y = {}", w.body(ghost).tf.pos.y);
    assert!(w.body(solid).tf.pos.y > 0.4);
}

#[test]
fn tunnelling_is_stopped_by_continuous_collision_only() {
    let run = |continuous: bool| {
        let mut w = World::shipped();
        w.add_body(BodyDesc::fixed(Shape::cuboid(20.0, 0.1, 20.0), Tf::IDENTITY));
        let mut d = BodyDesc::dynamic(Shape::Sphere { radius: 0.1 }, Tf::at(v3(0.0, 10.0, 0.0)), 1.0).material(0.5, 0.0);
        d.continuous = continuous;
        let s = w.add_body(d);
        w.set_velocity(s, v3(0.0, -150.0, 0.0), V3::ZERO);
        step_n(&mut w, 20);
        (w.body(s).tf.pos.y, w.toi_events().len(), w)
    };
    let (y_discrete, _, _) = run(false);
    assert!(y_discrete < -5.0, "the discrete body should pass through: {y_discrete}");
    let (y_ccd, _, w) = run(true);
    assert!(y_ccd > 0.15, "continuous body must stay on top: {y_ccd}");
    let _ = w;
}

#[test]
fn determinism_two_runs_are_bit_identical() {
    let run = || {
        let mut w = drop_world();
        for i in 0..6 {
            unit_box(&mut w, v3(0.1 * i as f32, 0.5 + 1.1 * i as f32, 0.05 * i as f32));
        }
        w.add_body(BodyDesc::dynamic(Shape::Sphere { radius: 0.4 }, Tf::at(v3(0.3, 9.0, 0.1)), 1.0));
        step_n(&mut w, 300);
        w.body_ids().flat_map(|id| {
            let b = w.body(id);
            [b.tf.pos.x, b.tf.pos.y, b.tf.pos.z, b.tf.rot.w, b.lin_vel.x, b.lin_vel.y].map(f32::to_bits)
        }).collect::<Vec<u32>>()
    };
    assert_eq!(run(), run());
}

#[test]
fn deactivation_is_off_by_default_and_works_when_given_periods() {
    let mut w = drop_world();
    let b = unit_box(&mut w, v3(0.0, 0.5, 0.0));
    step_n(&mut w, 600);
    assert!(w.body(b).active, "the exe leaves the deactivation periods unset: bodies must stay active by default");
    let cfg = WorldConfig { deactivation_periods: Some((0.2, 10.0)), ..WorldConfig::default() };
    let mut w = World::new(cfg, CollisionFilter::shipped());
    ground(&mut w);
    let b = unit_box(&mut w, v3(0.0, 0.5, 0.0));
    step_n(&mut w, 120);
    assert!(!w.body(b).active, "a resting box falls asleep");
    w.apply_impulse(b, v3(0.0, 5.0, 0.0), w.body(b).tf.pos);
    assert!(w.body(b).active);
    step_n(&mut w, 10);
    assert!(w.body(b).tf.pos.y > 0.6);
}

#[test]
fn deactivated_island_wakes_when_hit() {
    let cfg = WorldConfig { deactivation_periods: Some((0.2, 10.0)), ..WorldConfig::default() };
    let mut w = World::new(cfg, CollisionFilter::shipped());
    ground(&mut w);
    let a = unit_box(&mut w, v3(0.0, 0.5, 0.0));
    step_n(&mut w, 120);
    assert!(!w.body(a).active);
    let bullet = w.add_body(BodyDesc::dynamic(Shape::cuboid(0.3, 0.3, 0.3), Tf::at(v3(3.0, 0.3, 0.0)), 1.0).material(0.0, 0.0).layer(filter::info(2, 0)));
    w.set_velocity(bullet, v3(-6.0, 0.0, 0.0), V3::ZERO);
    step_n(&mut w, 60);
    assert!(w.body(a).tf.pos.x < -0.05, "the sleeping box must have been woken and pushed: {}", w.body(a).tf.pos.x);
}

#[test]
fn border_fixes_a_body_that_leaves_the_world() {
    let mut w = World::shipped();
    let s = w.add_body(BodyDesc::dynamic(Shape::Sphere { radius: 0.5 }, Tf::at(v3(0.0, 3490.0, 0.0)), 1.0));
    w.set_velocity(s, v3(0.0, 2000.0, 0.0), V3::ZERO);
    step_n(&mut w, 10);
    assert_eq!(w.body(s).motion, MotionType::Fixed);
    assert!(w.body(s).lin_vel.len() == 0.0);
}

fn rolling(shape: Shape, r: f32, axis_rot: Quat) -> (f32, f32) {
    let mut w = World::shipped();
    w.add_body(BodyDesc::fixed(Shape::cuboid(1000.0, 1.0, 1000.0), Tf::at(v3(0.0, -1.0, 0.0))).layer(filter::info(9, 0)));
    let b = w.add_body(BodyDesc::dynamic(shape, Tf { pos: v3(0.0, r, 0.0), rot: axis_rot }, 2.0).damping(0.0, 0.0).layer(filter::info(2, 0)));
    w.set_velocity(b, v3(0.0, 0.0, 1.0), v3(1.0 / r, 0.0, 0.0));
    let mut peak = 0.0f32;
    for _ in 0..300 {
        w.step();
        peak = peak.max(w.body(b).lin_vel.len());
    }
    (peak, w.body(b).lin_vel.len())
}

#[test]
fn rolling_bodies_never_gain_speed() {
    // a pure rolling start (v = w r) on flat ground: speed may only decay slowly
    for (name, shape, r, rot) in [
        ("sphere", Shape::Sphere { radius: 0.4 }, 0.4, Quat::IDENTITY),
        ("capsule", Shape::Capsule { a: v3(-1.0, 0.0, 0.0), b: v3(1.0, 0.0, 0.0), radius: 0.3 }, 0.3, Quat::IDENTITY),
        ("cylinder", Shape::Cylinder { half_height: 0.5, radius: 0.4 }, 0.4, Quat::from_axis_angle(V3::Z, std::f32::consts::FRAC_PI_2)),
    ] {
        let (peak, last) = rolling(shape, r, rot);
        assert!(peak < 1.03, "{name} gained speed: {peak}");
        assert!(last > 0.8, "{name} lost too much speed: {last}");
    }
}

#[test]
fn capsule_lying_on_the_ground_comes_to_rest() {
    let mut w = drop_world();
    let c = w.add_body(BodyDesc::dynamic(Shape::Capsule { a: v3(-1.0, 0.0, 0.0), b: v3(1.0, 0.0, 0.0), radius: 0.3 }, Tf { pos: v3(0.0, 0.8, 0.0), rot: Quat::from_axis_angle(V3::Z, 0.1) }, 2.0).material(0.5, 0.0).layer(filter::info(2, 0)));
    step_n(&mut w, 400);
    let b = w.body(c);
    assert!((b.tf.pos.y - 0.3).abs() < 0.01 && b.lin_vel.len() < 0.1, "y {} v {}", b.tf.pos.y, b.lin_vel.len());
    assert!(w.manifold(BodyId(0), c).unwrap().points.len() >= 2, "a line contact needs at least two points");
}

#[test]
fn keyframed_platform_carries_a_box_by_friction() {
    let mut w = World::shipped();
    let plat = w.add_body(BodyDesc::new(Shape::cuboid(20.0, 0.5, 5.0), Tf::at(v3(0.0, -0.5, 0.0)), MotionType::Keyframed).material(1.0, 0.0).layer(filter::info(19, 0)));
    w.set_velocity(plat, v3(2.0, 0.0, 0.0), V3::ZERO);
    let b = w.add_body(BodyDesc::dynamic(Shape::cuboid(0.5, 0.5, 0.5), Tf::at(v3(0.0, 0.5, 0.0)), 1.0).material(1.0, 0.0).layer(filter::info(2, 0)));
    step_n(&mut w, 120);
    assert!((w.body(b).lin_vel.x - 2.0).abs() < 0.05, "box speed {}", w.body(b).lin_vel.x);
    assert!((w.body(plat).tf.pos.x - 4.0).abs() < 1e-3, "platform moved {}", w.body(plat).tf.pos.x);
    assert!((w.body(b).tf.pos.y - 0.5).abs() < 0.01);
}

#[test]
fn continuous_collision_stops_a_fast_box_on_a_mesh_wall() {
    let mesh = std::sync::Arc::new(ss_physics::shape::Mesh::new(
        vec![v3(0.0, -5.0, -5.0), v3(0.0, 5.0, -5.0), v3(0.0, 5.0, 5.0), v3(0.0, -5.0, 5.0)],
        vec![[0, 1, 2], [0, 2, 3]],
    ));
    let mut w = World::new(WorldConfig { gravity: V3::ZERO, ..WorldConfig::default() }, CollisionFilter::shipped());
    w.add_body(BodyDesc::fixed(Shape::Mesh(mesh), Tf::IDENTITY).layer(filter::info(9, 0)));
    let b = w.add_body(BodyDesc::dynamic(Shape::cuboid(0.2, 0.2, 0.2), Tf::at(v3(20.0, 0.0, 0.0)), 1.0).material(0.5, 0.0).layer(filter::info(2, 0)).continuous());
    w.set_velocity(b, v3(-180.0, 0.0, 0.0), V3::ZERO);
    step_n(&mut w, 30);
    // box centre must be on the near side of the zero-thickness wall, resting against it
    assert!(w.body(b).tf.pos.x > 0.1, "tunnelled: x = {}", w.body(b).tf.pos.x);
    assert!(w.body(b).lin_vel.x.abs() < 1.0, "the wall must have absorbed the speed: {}", w.body(b).lin_vel.x);
}

#[test]
fn pile_of_mixed_bodies_stays_finite_and_above_ground() {
    let mut w = drop_world();
    let mut seed = 7u32;
    let mut rnd = move || {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        (seed >> 8) as f32 / 16777216.0
    };
    for i in 0..40 {
        let p = v3(rnd() * 4.0 - 2.0, 1.0 + i as f32 * 0.9, rnd() * 4.0 - 2.0);
        let rot = Quat::from_axis_angle(v3(rnd(), rnd(), rnd()), rnd() * 3.0);
        let shape = match i % 4 {
            0 => Shape::cuboid(0.4, 0.3, 0.5),
            1 => Shape::Sphere { radius: 0.35 },
            2 => Shape::Capsule { a: v3(0.0, -0.3, 0.0), b: v3(0.0, 0.3, 0.0), radius: 0.2 },
            _ => Shape::Cylinder { half_height: 0.3, radius: 0.3 },
        };
        w.add_body(BodyDesc::dynamic(shape, Tf { pos: p, rot }, 1.0 + rnd()).layer(filter::info(2, 0)));
    }
    step_n(&mut w, 400);
    for id in w.body_ids() {
        let b = w.body(id);
        assert!(b.tf.pos.x.is_finite() && b.tf.pos.y.is_finite() && b.lin_vel.len().is_finite());
        if b.is_dynamic() {
            assert!(b.tf.pos.y > 0.1, "body {id:?} below the floor: {}", b.tf.pos.y);
            // spheres, capsules and cylinders roll away freely (no rolling resistance), so only a sanity bound
            assert!(b.tf.pos.x.abs() < 100.0 && b.tf.pos.z.abs() < 100.0 && b.lin_vel.len() < 60.0);
        }
    }
}
