//! Wheel poses of the car state (skipped without the game folder): the spin angle grows when the car rolls forward, the front pair steers, the hubs sit on the rest positions.
mod common;
use ss_assets::ark::ArkSource;
use ss_driving::car::Controls;
use ss_sandbox::visual::wheel_poses;
use ss_sandbox::{Archives, Options, Sim};

#[test]
fn wheel_poses_follow_the_car_state() {
    let Some(data) = common::game_data() else { return eprintln!("game data absent: skipped") };
    let resident = common::resident(&data);
    let o = Options::default();
    let Some((_, main, statics, stream)) = common::levels(&data).into_iter().find(|l| l.0 == o.level) else { return };
    let a = Archives { resident: &resident as &dyn ArkSource, main: &main, statics: &statics, stream: &stream };
    let mut sim = Sim::new(&a, &o).unwrap();
    let go = |steer| Controls { steer, throttle: 1.0, brake: 0.0, handbrake: false };
    let mut t = sim.tick(&go(0.0));
    for _ in 0..239 {
        t = sim.tick(&go(0.0));
    }
    let straight = wheel_poses(&sim.car, &t.report);
    println!("FIG wheels.forward_mph={:.1} wheels.spin_rad={:.1?} vel={:?} pos={:?}", t.report.forward_mph, straight.map(|w| w.spin), sim.car.sim.wheels.map(|w| w.spin), t.origin);
    println!("FIG centres={:?} lengths={:?} hubs={:?}", straight.map(|w| w.centre), t.report.lengths, sim.car.spec.hubs);
    assert!(t.report.forward_mph > 10.0);
    assert!(straight.iter().all(|w| w.spin > 0.0), "the spin angle must grow while driving forward: {straight:?}");
    for _ in 0..30 {
        t = sim.tick(&go(1.0));
    }
    let turned = wheel_poses(&sim.car, &t.report);
    assert!(turned[0].steer.abs() > 0.05 && turned[0].steer == turned[1].steer && turned[2].steer == 0.0, "{turned:?}");
    for (k, w) in turned.iter().enumerate() {
        let rest = sim.car.spec.hubs.unwrap()[k];
        assert!((w.centre[0] - rest[0]).abs() < 1e-3 && (w.centre[1] - rest[1]).abs() < 0.2 && (w.centre[2] - rest[2]).abs() < 1e-3, "wheel {k}: {w:?} rest {rest:?}");
    }
}
