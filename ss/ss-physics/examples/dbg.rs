use ss_physics::*;
fn run(n: usize, omega: f32, iters: u32, tau: f32, fr: f32, rest: f32) -> (f32, f32, f32) {
    let cfg = WorldConfig { damping: omega, iterations: iters, tau, ..WorldConfig::default() };
    let mut w = World::new(cfg, CollisionFilter::shipped());
    w.add_body(BodyDesc::fixed(Shape::cuboid(100.0, 1.0, 100.0), Tf::at(v3(0.0, -1.0, 0.0))).material(fr, rest).layer(filter::info(9, 0)));
    let ids: Vec<BodyId> = (0..n).map(|i| w.add_body(BodyDesc::dynamic(Shape::cuboid(0.5, 0.5, 0.5), Tf::at(v3(0.0, 0.5 + i as f32, 0.0)), 1.0).material(fr, rest).layer(filter::info(2, 0)))).collect();
    let (mut mv, mut mw, mut md) = (0.0f32, 0.0f32, 0.0f32);
    for s in 0..500 {
        w.step();
        if s > 150 { for (i, id) in ids.iter().enumerate() { let b = w.body(*id); mv = mv.max(b.lin_vel.len()); mw = mw.max(b.ang_vel.len()); md = md.max((b.tf.pos - v3(0.0, 0.5 + i as f32, 0.0)).len()); } }
    }
    (mv, mw, md)
}
fn main() {
    println!("default           {:?}", run(3, 1.1, 8, 0.9, 0.5, 0.4));
    println!("omega 1.0         {:?}", run(3, 1.0, 8, 0.9, 0.5, 0.4));
    println!("tau 0.3           {:?}", run(3, 1.1, 8, 0.3, 0.5, 0.4));
    println!("tau 0.3 omega 1   {:?}", run(3, 1.0, 8, 0.3, 0.5, 0.4));
    println!("friction 0        {:?}", run(3, 1.1, 8, 0.9, 0.0, 0.4));
    println!("restitution 0     {:?}", run(3, 1.1, 8, 0.9, 0.5, 0.0));
    println!("iters 16          {:?}", run(3, 1.1, 16, 0.9, 0.5, 0.4));
}
