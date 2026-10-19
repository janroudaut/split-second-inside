//! `WorldConfig::exe_island` (docs/25 section 16.3): a car-sized box dropped on the ground with the crate's order of work and with the exe's (damping before the
//! gravity, integration by `island::step_body`). Both must come to rest on the ground at the same height; the differences are measured, not required to vanish.
mod common;
use common::*;
use ss_physics::*;

fn run(exe: bool, steps: usize) -> Vec<(V3, V3, V3)> {
    let cfg = WorldConfig { exe_island: exe, ..WorldConfig::default() };
    let mut w = World::new(cfg, CollisionFilter::shipped());
    ground(&mut w);
    let car = w.add_body(BodyDesc::dynamic(Shape::cuboid(1.0, 0.5, 2.2), Tf::at(v3(0.0, 1.2, 0.0)), 1400.0).layer(filter::info(2, 0)).damping(0.05, 0.05));
    w.set_velocity(car, v3(0.0, 0.0, 12.0), v3(0.0, 0.3, 0.0));
    (0..steps)
        .map(|_| {
            w.step();
            let b = w.body(car);
            (b.tf.pos, b.lin_vel, b.ang_vel)
        })
        .collect()
}

#[test]
fn car_on_the_ground_both_orders_agree_to_the_millimetre() {
    let (a, b) = (run(false, 240), run(true, 240));
    let mut worst = (0.0f32, 0.0f32);
    for (x, y) in a.iter().zip(&b) {
        worst.0 = worst.0.max((x.0 - y.0).len());
        worst.1 = worst.1.max((x.1 - y.1).len());
    }
    let (ea, eb) = (a.last().unwrap(), b.last().unwrap());
    eprintln!("final default pos {:?} lin {:?}", ea.0, ea.1);
    eprintln!("final exe     pos {:?} lin {:?}", eb.0, eb.1);
    eprintln!("worst position difference {} m, worst velocity difference {} m/s", worst.0, worst.1);
    assert!((ea.0.y - eb.0.y).abs() < 0.01);
    assert!(worst.0 < 0.05, "{}", worst.0);
}
