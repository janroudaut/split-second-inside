//! Shapes, GJK/EPA, SAT clipping, mesh BVH and the broadphase against closed forms and brute force.
mod common;
use common::*;
use ss_physics::broadphase::Broadphase;
use ss_physics::narrow::{collide, ContactPoint};
use ss_physics::poly::Poly;
use ss_physics::shape::Mesh;
use ss_physics::*;
use std::sync::Arc;

fn contacts(a: &Shape, ta: Tf, b: &Shape, tb: Tf, tol: f32) -> Vec<ContactPoint> {
    let mut out = Vec::new();
    collide(a, &ta, b, &tb, tol, &mut out);
    out
}

fn close(a: f32, b: f32, e: f32) -> bool {
    (a - b).abs() <= e
}

#[test]
fn sphere_sphere_distance_and_penetration() {
    let s = Shape::Sphere { radius: 0.5 };
    let c = contacts(&s, Tf::IDENTITY, &s, Tf::at(v3(1.2, 0.0, 0.0)), 0.5);
    assert_eq!(c.len(), 1);
    assert!(close(c[0].dist, 0.2, 1e-6) && c[0].normal == V3::X);
    let c = contacts(&s, Tf::IDENTITY, &s, Tf::at(v3(0.0, 0.9, 0.0)), 0.05);
    assert!(close(c[0].dist, -0.1, 1e-6) && c[0].normal == V3::Y && close(c[0].pos.y, 0.45, 1e-5));
    assert!(contacts(&s, Tf::IDENTITY, &s, Tf::at(v3(1.2, 0.0, 0.0)), 0.05).is_empty());
}

#[test]
fn sphere_box_gjk_and_epa() {
    let b = Shape::cuboid(1.0, 1.0, 1.0);
    let s = Shape::Sphere { radius: 0.5 };
    // separated: box A, sphere B 1.2 above the face -> gap 0.2 -> normal A to B = +Y
    let c = contacts(&b, Tf::IDENTITY, &s, Tf::at(v3(0.3, 1.7, -0.2)), 0.5);
    assert!(close(c[0].dist, 0.2, 1e-4) && close(c[0].normal.y, 1.0, 1e-4), "{:?}", c[0]);
    // centre 0.2 inside the top face: penetration 0.2 + 0.5
    let c = contacts(&b, Tf::IDENTITY, &s, Tf::at(v3(0.1, 0.8, 0.0)), 0.05);
    assert!(close(c[0].dist, -0.7, 1e-3) && close(c[0].normal.y, 1.0, 1e-3), "{:?}", c[0]);
    // reversed argument order flips the normal
    let c = contacts(&s, Tf::at(v3(0.1, 0.8, 0.0)), &b, Tf::IDENTITY, 0.05);
    assert!(close(c[0].dist, -0.7, 1e-3) && close(c[0].normal.y, -1.0, 1e-3));
}

#[test]
fn capsule_capsule_and_cylinder() {
    let cap = Shape::Capsule { a: v3(0.0, -1.0, 0.0), b: v3(0.0, 1.0, 0.0), radius: 0.25 };
    let c = contacts(&cap, Tf::IDENTITY, &cap, Tf::at(v3(0.8, 0.3, 0.0)), 0.5);
    assert!(close(c[0].dist, 0.3, 1e-3) && close(c[0].normal.x, 1.0, 1e-3), "{:?}", c[0]);
    let cyl = Shape::Cylinder { half_height: 1.0, radius: 0.5 };
    let sph = Shape::Sphere { radius: 0.25 };
    let c = contacts(&cyl, Tf::IDENTITY, &sph, Tf::at(v3(1.0, 0.2, 0.0)), 0.5);
    assert!(close(c[0].dist, 0.25, 1e-3), "{:?}", c[0]);
    let c = contacts(&cyl, Tf::IDENTITY, &sph, Tf::at(v3(0.0, 1.5, 0.0)), 0.5);
    assert!(close(c[0].dist, 0.25, 1e-3) && close(c[0].normal.y, 1.0, 1e-3));
}

#[test]
fn box_box_face_contact_gives_four_points() {
    let b = Shape::cuboid(0.5, 0.5, 0.5);
    let c = contacts(&b, Tf::IDENTITY, &b, Tf::at(v3(0.1, 0.99, 0.05)), 0.05);
    assert_eq!(c.len(), 4);
    for p in &c {
        assert!(close(p.dist, -0.01, 1e-5) && close(p.normal.y, 1.0, 1e-5), "{p:?}");
    }
    // points cover the overlap rectangle: x in [-0.4, 0.5], z in [-0.45, 0.5]
    let (minx, maxx) = c.iter().fold((9.0f32, -9.0f32), |m, p| (m.0.min(p.pos.x), m.1.max(p.pos.x)));
    assert!(close(minx, -0.4, 1e-4) && close(maxx, 0.5, 1e-4), "{minx} {maxx}");
    // separated by 0.03, inside the 0.05 tolerance: still reported, positive distance
    let c = contacts(&b, Tf::IDENTITY, &b, Tf::at(v3(0.0, 1.03, 0.0)), 0.05);
    assert_eq!(c.len(), 4);
    assert!(close(c[0].dist, 0.03, 1e-5));
    assert!(contacts(&b, Tf::IDENTITY, &b, Tf::at(v3(0.0, 1.06, 0.0)), 0.05).is_empty());
}

#[test]
fn box_box_edge_edge_contact() {
    // B rotated 45 degrees about X sits on its edge above A's top face rotated 45 degrees about Z: crossing edges
    let a = Shape::cuboid(1.0, 0.5, 1.0);
    let b = Shape::cuboid(0.5, 0.5, 0.5);
    let ra = Quat::from_axis_angle(V3::Z, 45f32.to_radians());
    let rb = Quat::from_axis_angle(V3::X, 45f32.to_radians());
    let top_a = ra.to_m3().abs().mul_v(v3(1.0, 0.5, 1.0)).y;
    let bot_b = rb.to_m3().abs().mul_v(v3(0.5, 0.5, 0.5)).y;
    let gap = 0.02;
    let c = contacts(&a, Tf { pos: V3::ZERO, rot: ra }, &b, Tf { pos: v3(0.0, top_a + bot_b + gap, 0.0), rot: rb }, 0.05);
    assert_eq!(c.len(), 1, "{c:?}");
    assert!(close(c[0].dist, gap, 1e-4) && close(c[0].normal.y, 1.0, 1e-3), "{:?}", c[0]);
    // A's top edge: local (1, 0.5) rotated 45 degrees about Z, x = cos45 - 0.5 sin45; B's lowest edge runs along X at z = 0
    let x = 45f32.to_radians().cos() * 0.5;
    assert!(close(c[0].pos.x, x, 2e-3) && c[0].pos.z.abs() < 1e-3, "{:?}", c[0].pos);
}

#[test]
fn hull_from_box_points_equals_the_box() {
    let pts: Vec<V3> = (0..8).map(|i| v3(if i & 1 == 0 { -0.5 } else { 0.5 }, if i & 2 == 0 { -0.5 } else { 0.5 }, if i & 4 == 0 { -0.5 } else { 0.5 })).collect();
    let p = Poly::hull(&pts).unwrap();
    assert_eq!((p.verts.len(), p.faces.len(), p.edges.len()), (8, 6, 12));
    let hull = Shape::hull(&pts).unwrap();
    let bx = Shape::cuboid(0.5, 0.5, 0.5);
    let t = Tf { pos: v3(0.1, 0.97, 0.0), rot: Quat::from_axis_angle(V3::Y, 0.3) };
    let (c1, c2) = (contacts(&bx, Tf::IDENTITY, &bx, t, 0.05), contacts(&hull, Tf::IDENTITY, &hull, t, 0.05));
    assert_eq!(c1.len(), c2.len());
    assert!(c1.iter().zip(&c2).all(|(a, b)| close(a.dist, b.dist, 1e-5)));
    // tetrahedron: 4 faces, 6 edges; coplanar points are refused
    let tet = Poly::hull(&[V3::ZERO, V3::X, V3::Y, V3::Z, v3(0.1, 0.1, 0.1)]).unwrap();
    assert_eq!((tet.verts.len(), tet.faces.len(), tet.edges.len()), (4, 4, 6));
    assert!(Poly::hull(&[V3::ZERO, V3::X, V3::Y, v3(1.0, 1.0, 0.0)]).is_none());
}

fn grid_mesh(n: usize, size: f32, y: f32) -> Mesh {
    let mut verts = Vec::new();
    let mut tris = Vec::new();
    for i in 0..=n {
        for j in 0..=n {
            verts.push(v3((i as f32 / n as f32 - 0.5) * size, y, (j as f32 / n as f32 - 0.5) * size));
        }
    }
    for i in 0..n {
        for j in 0..n {
            let a = (i * (n + 1) + j) as u32;
            let (b, c, d) = (a + 1, a + (n + 1) as u32, a + (n + 1) as u32 + 1);
            tris.push([a, b, c]);
            tris.push([b, d, c]);
        }
    }
    Mesh::new(verts, tris)
}

#[test]
fn bvh_query_matches_brute_force() {
    let m = grid_mesh(12, 24.0, 0.0);
    let mut seed = 12345u32;
    let mut rnd = || {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        (seed >> 8) as f32 / 16777216.0
    };
    for _ in 0..200 {
        let c = v3(rnd() * 26.0 - 13.0, rnd() * 2.0 - 1.0, rnd() * 26.0 - 13.0);
        let q = Aabb::new(c - V3::splat(rnd() * 3.0), c + V3::splat(rnd() * 3.0));
        let mut got = Vec::new();
        m.bvh.query(&q, &mut got);
        got.sort_unstable();
        let want: Vec<u32> = (0..m.tris.len() as u32)
            .filter(|&t| {
                let v = m.tri(t);
                Aabb::new(v[0].min(v[1]).min(v[2]), v[0].max(v[1]).max(v[2])).overlaps(&q)
            })
            .collect();
        assert_eq!(got, want);
    }
}

#[test]
fn bodies_rest_on_a_mesh_floor() {
    let mut w = World::shipped();
    let mesh = Arc::new(grid_mesh(8, 40.0, 0.0));
    w.add_body(BodyDesc::fixed(Shape::Mesh(mesh), Tf::IDENTITY).layer(filter::info(9, 0)));
    let s = w.add_body(BodyDesc::dynamic(Shape::Sphere { radius: 0.5 }, Tf::at(v3(1.3, 1.0, 0.7)), 1.0).layer(filter::info(2, 0)));
    // a box straddling several triangles and a triangle seam
    let b = w.add_body(BodyDesc::dynamic(Shape::cuboid(0.5, 0.5, 0.5), Tf::at(v3(-2.2, 1.0, 1.9)), 1.0).layer(filter::info(2, 0)));
    step_n(&mut w, 300);
    assert!(close(w.body(s).tf.pos.y, 0.5, 0.01), "sphere y = {}", w.body(s).tf.pos.y);
    assert!(close(w.body(b).tf.pos.y, 0.5, 0.01), "box y = {}", w.body(b).tf.pos.y);
    assert!(w.body(b).lin_vel.len() < 0.05 && w.body(b).ang_vel.len() < 0.05);
}

#[test]
fn compound_shape_reports_child_keys() {
    let comp = Shape::Compound(vec![
        shape::Child { tf: Tf::at(v3(-1.0, 0.0, 0.0)), shape: Shape::Sphere { radius: 0.5 } },
        shape::Child { tf: Tf::at(v3(1.0, 0.0, 0.0)), shape: Shape::Sphere { radius: 0.5 } },
    ]);
    let probe = Shape::Sphere { radius: 0.5 };
    let c = contacts(&comp, Tf::IDENTITY, &probe, Tf::at(v3(1.9, 0.0, 0.0)), 0.05);
    assert_eq!(c.len(), 1);
    assert_eq!((c[0].key_a, c[0].key_b), (1, 0));
    assert!(close(c[0].dist, -0.1, 1e-5));
}

#[test]
fn broadphase_matches_brute_force_while_boxes_move() {
    let mut seed = 99u32;
    let mut rnd = move || {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        (seed >> 8) as f32 / 16777216.0
    };
    let mut bp = Broadphase::new();
    let mut boxes: Vec<Aabb> = Vec::new();
    for i in 0..40 {
        let c = v3(rnd() * 20.0, rnd() * 20.0, rnd() * 20.0);
        let h = V3::splat(0.5 + rnd());
        boxes.push(Aabb::new(c - h, c + h));
        bp.add(i, boxes[i as usize]);
    }
    for step in 0..120 {
        for i in 0..40 {
            if rnd() < 0.5 {
                let d = v3(rnd() - 0.5, rnd() - 0.5, rnd() - 0.5) * if step % 20 == 0 { 15.0 } else { 1.5 };
                boxes[i] = Aabb::new(boxes[i].min + d, boxes[i].max + d);
                bp.update(i as u32, boxes[i]);
            }
        }
        let want: std::collections::BTreeSet<(u32, u32)> = (0..40u32).flat_map(|a| (a + 1..40).map(move |b| (a, b))).filter(|&(a, b)| boxes[a as usize].overlaps(&boxes[b as usize])).collect();
        assert_eq!(bp.pairs(), &want, "step {step}");
    }
    let (added, removed) = bp.take_changes();
    assert!(!added.is_empty() && !removed.is_empty());
}

#[test]
fn inertia_closed_forms() {
    let i = Shape::cuboid(1.0, 2.0, 3.0).inertia_diag(12.0);
    assert!(close(i.x, 12.0 / 3.0 * (4.0 + 9.0), 1e-4) && close(i.y, 12.0 / 3.0 * (1.0 + 9.0), 1e-4) && close(i.z, 12.0 / 3.0 * (1.0 + 4.0), 1e-4));
    let s = Shape::Sphere { radius: 2.0 }.inertia_diag(5.0);
    assert!(close(s.x, 0.4 * 5.0 * 4.0, 1e-5));
}
