#![allow(dead_code)]
use ss_physics::*;

pub fn ground(w: &mut World) -> BodyId {
    w.add_body(BodyDesc::fixed(Shape::cuboid(100.0, 1.0, 100.0), Tf::at(v3(0.0, -1.0, 0.0))).layer(filter::info(9, 0)))
}

pub fn drop_world() -> World {
    let mut w = World::shipped();
    ground(&mut w);
    w
}

pub fn unit_box(w: &mut World, pos: V3) -> BodyId {
    w.add_body(BodyDesc::dynamic(Shape::cuboid(0.5, 0.5, 0.5), Tf::at(pos), 1.0).layer(filter::info(2, 0)))
}

pub fn step_n(w: &mut World, n: usize) {
    for _ in 0..n {
        w.step();
    }
}
