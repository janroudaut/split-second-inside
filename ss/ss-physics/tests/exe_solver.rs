//! `WorldConfig::exe_solver` (docs/25 section 17): a car-sized box on the shipped ground, solved by the crate's rows and by the exe's chain (accumulators, `0x6dbee0`,
//! `0x6bf460`, `0x656de0`). The figures are printed and bounded loosely; the differences are the subject of the doc, not a requirement.
mod common;
use common::*;
use ss_physics::*;

struct Trace {
    y: Vec<f32>,
    speed: Vec<f32>,
    pos: V3,
    lin: V3,
}

fn run(exe: bool, y0: f32, vel: V3, yaw: f32, steps: usize) -> Trace {
    let cfg = WorldConfig { exe_solver: exe, ..WorldConfig::default() };
    let mut w = World::new(cfg, CollisionFilter::shipped());
    ground(&mut w);
    let car = w.add_body(BodyDesc::dynamic(Shape::cuboid(1.0, 0.5, 2.2), Tf::at(v3(0.0, y0, 0.0)), 1400.0).layer(filter::info(2, 0)).damping(0.05, 0.05));
    w.set_velocity(car, vel, v3(0.0, yaw, 0.0));
    let (mut y, mut speed) = (Vec::new(), Vec::new());
    for _ in 0..steps {
        w.step();
        let b = w.body(car);
        y.push(b.tf.pos.y);
        speed.push(v3(b.lin_vel.x, 0.0, b.lin_vel.z).len());
    }
    let b = w.body(car);
    Trace { y, speed, pos: b.tf.pos, lin: b.lin_vel }
}

fn report(name: &str, a: &Trace, b: &Trace) {
    let low = |t: &Trace| t.y.iter().cloned().fold(f32::MAX, f32::min);
    let stop = |t: &Trace| t.speed.iter().position(|&s| s < 0.05).map_or(-1, |p| p as i32);
    eprintln!(
        "{name}: rest y {:.4} / {:.4}, lowest y {:.4} / {:.4}, slide stops at step {} / {}, final z {:.3} / {:.3}, final speed {:.4} / {:.4} (crate / exe)",
        a.y.last().unwrap(),
        b.y.last().unwrap(),
        low(a),
        low(b),
        stop(a),
        stop(b),
        a.pos.z,
        b.pos.z,
        a.lin.len(),
        b.lin.len()
    );
}

#[test]
fn rest_height_slide_and_landing() {
    let (a, b) = (run(false, 0.52, V3::ZERO, 0.0, 240), run(true, 0.52, V3::ZERO, 0.0, 240));
    report("rest from 2 cm above", &a, &b);
    assert!(b.y.iter().all(|y| y.is_finite()));
    let (a, b) = (run(false, 0.7, v3(0.0, 0.0, 12.0), 0.3, 240), run(true, 0.7, v3(0.0, 0.0, 12.0), 0.3, 240));
    report("slide at 12 m/s", &a, &b);
    let (a, b) = (run(false, 2.5, V3::ZERO, 0.0, 240), run(true, 2.5, V3::ZERO, 0.0, 240));
    report("landing from 2 m", &a, &b);
    assert!(b.y.iter().all(|y| y.is_finite() && *y > 0.0));
}

#[test]
fn the_unmeasured_inputs_move_the_figures() {
    use ss_physics::exe_solve::ExeParams;
    let go = |p: ExeParams| {
        let cfg = WorldConfig { exe_solver: true, exe_params: p, ..WorldConfig::default() };
        let mut w = World::new(cfg, CollisionFilter::shipped());
        ground(&mut w);
        let car = w.add_body(BodyDesc::dynamic(Shape::cuboid(1.0, 0.5, 2.2), Tf::at(v3(0.0, 0.7, 0.0)), 1400.0).layer(filter::info(2, 0)).damping(0.05, 0.05));
        w.set_velocity(car, v3(0.0, 0.0, 12.0), v3(0.0, 0.3, 0.0));
        let mut stop = -1;
        for i in 0..240 {
            w.step();
            let v = w.body(car).lin_vel;
            if stop < 0 && v3(v.x, 0.0, v.z).len() < 0.05 {
                stop = i;
            }
        }
        (w.body(car).tf.pos.y, stop, w.body(car).tf.pos.z)
    };
    let base = ExeParams::default();
    let weight = 1400.0 * 9.81 / 60.0 / 8.0 / 4.0;
    for (name, p) in [
        ("default", base.clone()),
        ("rhs scale x0.5", ExeParams { rhs_scale: Some(0.5 * 0.9 * 60.0), ..base.clone() }),
        ("rhs scale x2", ExeParams { rhs_scale: Some(2.0 * 0.9 * 60.0), ..base.clone() }),
        ("friction impulse x0.5", ExeParams { friction_scale: Some(0.5 * weight), ..base.clone() }),
        ("friction impulse x2", ExeParams { friction_scale: Some(2.0 * weight), ..base.clone() }),
        ("mass numerator x0.5", ExeParams { mass_numerator: 0.5, ..base.clone() }),
        ("mass numerator x2", ExeParams { mass_numerator: 2.0, ..base.clone() }),
    ] {
        let (y, stop, z) = go(p);
        eprintln!("{name}: rest y {y:.4}, slide stops at step {stop}, final z {z:.3}");
        assert!(y.is_finite());
    }
}
