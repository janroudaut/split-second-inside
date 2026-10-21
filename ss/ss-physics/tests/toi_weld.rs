//! `WorldConfig::toi_weld_rejection` (docs/25 section 10): a box sliding flush along a wall must not be stopped by the shared edge of two coplanar triangles, and keeps its impact at a free edge.
use ss_physics::filter::{self, CollisionFilter};
use ss_physics::shape::Mesh;
use ss_physics::*;
use std::sync::Arc;

/// The wall of the plane z = 0 from x = `x0` to `x1`, as two triangles per unit of length: one vertical edge at x = 0 when `x0 < 0`.
fn wall(x0: f32, x1: f32) -> Arc<Mesh> {
    let xs: Vec<f32> = if x0 < 0.0 { vec![x0, 0.0, x1] } else { vec![x0, x1] };
    let mut verts = Vec::new();
    let mut tris = Vec::new();
    for pair in xs.windows(2) {
        let k = verts.len() as u32;
        verts.extend([v3(pair[0], -2.0, 0.0), v3(pair[1], -2.0, 0.0), v3(pair[1], 2.0, 0.0), v3(pair[0], 2.0, 0.0)]);
        tris.extend([[k, k + 1, k + 2], [k, k + 2, k + 3]]);
    }
    Arc::new(Mesh::new(verts, tris))
}

fn tois_of_a_flush_pass(mesh: Arc<Mesh>, weld: bool) -> usize {
    let cfg = WorldConfig { gravity: V3::ZERO, toi_weld_rejection: weld, ..WorldConfig::default() };
    let mut w = World::new(cfg, CollisionFilter::shipped());
    w.add_body(BodyDesc::fixed(Shape::Mesh(mesh), Tf::IDENTITY).layer(filter::info(9, 0)));
    let car = w.add_body(BodyDesc::dynamic(Shape::cuboid(1.0, 0.5, 0.5), Tf::at(v3(-6.0, 0.0, -0.503)), 1000.0).material(0.0, 0.0).layer(filter::info(2, 0)).continuous());
    w.set_velocity(car, v3(100.0, 0.0, 0.0), V3::ZERO);
    let mut n = 0;
    for _ in 0..8 {
        w.step();
        n += w.toi_events().len();
    }
    n
}

#[test]
fn the_shared_edge_of_two_coplanar_triangles_gives_no_impact() {
    assert!(tois_of_a_flush_pass(wall(-10.0, 10.0), false) > 0, "without the rejection the vertical edge stops the box");
    assert_eq!(tois_of_a_flush_pass(wall(-10.0, 10.0), true), 0);
}

#[test]
fn a_free_edge_keeps_its_impact() {
    assert!(tois_of_a_flush_pass(wall(0.0, 10.0), true) > 0);
}
