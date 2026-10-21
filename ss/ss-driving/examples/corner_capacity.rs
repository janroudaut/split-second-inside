//! Steady-state cornering of a car at full lock on a flat ground (docs/44 section 5f): for each target speed the throttle holds the speed on a straight for 7 s, then the steering goes to 1.0;
//! the last 2 s give the speed, the yaw rate, the radius and the lateral acceleration. `cargo run --release -p ss-driving --example corner_capacity -- musclecar_12 supercar_01`.
#[path = "../tests/common/mod.rs"]
mod common;
use ss_assets::ark::{find, ArkSource};
use ss_driving::car::{Car, CarSpec, Controls};
use ss_driving::params_text::TextParams;
use ss_level::names::hash;
use ss_physics::body::BodyDesc;
use ss_physics::filter::{info, LAYER_ENVIRONMENT};
use ss_physics::{v3, Quat, Shape, Tf, World, FIXED_DT};

fn main() {
    let d = common::game_data().expect("game data");
    let r = common::resident(&d);
    let read = |h: u32| find(r.entries(), h).filter(|e| e.stored > 0).and_then(|e| r.read(e));
    for name in std::env::args().skip(1) {
        let car = |ext: &str| read(hash(&format!("vehicles/handling/configs/{name}.{ext}")));
        let t = TextParams::parse(&String::from_utf8_lossy(&car("params").expect("params"))).expect("parse");
        let spec = CarSpec::from_params(&t, car("rdata").as_deref());
        for target in [30.0f32, 45.0, 60.0, 80.0, 100.0] {
            let mut w = World::shipped();
            w.add_body(BodyDesc::fixed(Shape::cuboid(2000.0, 1.0, 2000.0), Tf::at(v3(0.0, -1.0, 0.0))).layer(info(LAYER_ENVIRONMENT, 0)));
            let mut c = Car::spawn(&mut w, spec.clone(), v3(0.0, 0.9, 0.0), Quat::IDENTITY);
            let mut out = (0.0f32, 0.0f32, 0.0f32);
            for step in 0..60 * 14 {
                w.step();
                let v = w.body(c.body).lin_vel;
                let sp = (v.x * v.x + v.z * v.z).sqrt() * 2.2369;
                let steer = if step < 60 * 7 { 0.0 } else { 1.0 };
                let e = target - sp;
                let ctl = Controls { throttle: (e / 8.0).clamp(0.0, 1.0), brake: if e < -4.0 { 0.5 } else { 0.0 }, steer, handbrake: false };
                c.update(&mut w, &ctl, &(), FIXED_DT);
                if step >= 60 * 12 {
                    let b = w.body(c.body);
                    out.0 += sp / 120.0;
                    out.1 += b.ang_vel.y.abs() / 120.0;
                }
            }
            let (mph, yaw) = (out.0, out.1);
            let ms = mph / 2.2369;
            println!("{name} target={target:.0} steady_mph={mph:.1} yaw_rate={yaw:.2} radius_m={:.1} a_lat_g={:.2}", ms / yaw.max(1e-3), ms * yaw / 9.81);
        }
    }
}
