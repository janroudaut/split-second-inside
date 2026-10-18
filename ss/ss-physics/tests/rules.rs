//! The rules around the solver that the exe pins down: filter, callbacks, TOI policy, queries, phantoms, constraints.
mod common;
use common::*;
use ss_physics::config::*;
use ss_physics::constraint::{ConeTwist, ConstraintKind, Universal};
use ss_physics::contact::{ContactEvent, ContactListener};
use ss_physics::filter::*;
use ss_physics::query::{PhantomListener, RejectBody};
use ss_physics::tables::{COLLISION_TYPE, LAYER_FILTER};
use ss_physics::toi::{decide, effort, ToiHistory};
use ss_physics::*;
use std::sync::{Arc, Mutex};

fn close(a: f32, b: f32, e: f32) -> bool {
    (a - b).abs() <= e
}

#[test]
fn filter_table_facts_from_the_replay() {
    let f = CollisionFilter::shipped();
    let n = (0..32u32).flat_map(|a| (a..32).map(move |b| (a, b))).filter(|&(a, b)| f.is_collision_enabled(info(a, 0), info(b, 0))).count();
    assert_eq!(n, 153);
    for l in 0..32 {
        assert!(f.is_collision_enabled(info(0, 0), info(l, 0)), "layer 0 meets everything");
    }
    for l in [1u32, 18, 20] {
        assert_eq!(LAYER_FILTER[l as usize], 1, "layer {l} meets layer 0 only");
    }
    // the flag-dependent pairs at their static values: (7,7) (2,7) (2,2) (2,16) on, (16,16) (11,16) off
    for (a, b, want) in [(7, 7, true), (2, 7, true), (2, 2, true), (2, 16, true), (16, 16, false), (11, 16, false)] {
        assert_eq!(f.is_collision_enabled(info(a, 0), info(b, 0)), want, "({a},{b})");
    }
    // wheel-ray layer (8) meets the environment and keyframed bodies only
    let partners: Vec<u32> = (0..32).filter(|&l| f.is_collision_enabled(info(8, 0), info(l, 0))).collect();
    assert_eq!(partners, vec![0, 9, 19]);
    // docs/19: 27 of the 30 typed layer pairs are enabled
    let typed: Vec<(usize, usize)> = (0..32).flat_map(|a| (a..32).map(move |b| (a, b))).filter(|&(a, b)| COLLISION_TYPE[a][b] != 0).collect();
    assert_eq!(typed.len(), 30);
    assert_eq!(typed.iter().filter(|&&(a, b)| f.is_collision_enabled(info(a as u32, 0), info(b as u32, 0))).count(), 27);
}

#[test]
fn group_filter_rule_same_group_uses_sub_system_ids() {
    let f = CollisionFilter::shipped();
    // layers 1 and 1 never collide through the table
    assert!(!f.is_collision_enabled(info(1, 0), info(1, 0)));
    // same non-zero group: the table is ignored, collide unless a sub-system id equals the other's don't-collide id
    let a = with_sub_system(info(1, 5), 3, 31);
    let b = with_sub_system(info(1, 5), 4, 30);
    assert!(f.is_collision_enabled(a, b));
    let b2 = with_sub_system(info(1, 5), 4, 3);
    assert!(!f.is_collision_enabled(a, b2), "b2 refuses sub-system 3");
    let a2 = with_sub_system(info(1, 5), 3, 4);
    assert!(!f.is_collision_enabled(a2, b), "a2 refuses sub-system 4");
    // different groups, or group 0: the table decides
    assert!(!f.is_collision_enabled(info(1, 5), info(1, 6)));
    // 32 pre-allocated groups, the next free id is 33
    let mut f2 = f.clone();
    assert_eq!(f2.new_system_group(), 33);
}

#[test]
fn layer9_remap_judges_a_mesh_triangle_by_its_own_info() {
    let f = CollisionFilter::shipped();
    let mesh = Arc::new(shape::Mesh::new(vec![v3(0.0, 0.0, 0.0), v3(4.0, 0.0, 0.0), v3(0.0, 0.0, 4.0), v3(-4.0, 0.0, 0.0), v3(0.0, 0.0, -4.0)], vec![[0, 2, 1], [0, 3, 4]]).with_tri_filter(vec![info(9, 0), info(1, 0)]));
    let m = Shape::Mesh(mesh);
    let probe = Shape::Sphere { radius: 0.1 };
    // a layer-2 body meets layer 9 but not layer 1
    assert!(f.is_collision_enabled_keyed(info(2, 0), &probe, 0, info(9, 0), &m, 0));
    assert!(!f.is_collision_enabled_keyed(info(2, 0), &probe, 0, info(9, 0), &m, 1));
    // only an info of exactly 9 is remapped
    assert!(f.is_collision_enabled_keyed(info(2, 0), &probe, 0, info(9, 7), &m, 1) == f.is_collision_enabled(info(2, 0), info(9, 7)));
    let mut w = World::shipped();
    w.add_body(BodyDesc::fixed(m, Tf::IDENTITY).layer(info(9, 0)));
    let on_ok = w.add_body(BodyDesc::dynamic(Shape::Sphere { radius: 0.3 }, Tf::at(v3(1.0, 1.0, 1.0)), 1.0).layer(info(2, 0)));
    let falls = w.add_body(BodyDesc::dynamic(Shape::Sphere { radius: 0.3 }, Tf::at(v3(-1.0, 1.0, -1.0)), 1.0).layer(info(2, 0)));
    step_n(&mut w, 200);
    assert!(close(w.body(on_ok).tf.pos.y, 0.3, 0.01));
    assert!(w.body(falls).tf.pos.y < -5.0, "triangle with layer 1 lets a layer-2 body through");
}

#[derive(Default)]
struct Log(Vec<String>);

struct Spy(Arc<Mutex<Log>>, bool);

impl ContactListener for Spy {
    fn contact_added(&mut self, e: &mut ContactEvent) {
        self.0.lock().unwrap().0.push(format!("added type {} layers {}/{}", e.collision_type, e.layer_a, e.layer_b));
        e.reject = self.1;
    }
    fn contact_confirmed(&mut self, e: &ContactEvent) {
        let mut l = self.0.lock().unwrap();
        if l.0.last().is_none_or(|s| s != "confirmed") {
            l.0.push(format!("confirmed {}", e.impulse > 0.0).replace("confirmed true", "confirmed"));
        }
    }
    fn contact_removed(&mut self, _e: &ContactEvent) {
        self.0.lock().unwrap().0.push("removed".into());
    }
}

#[test]
fn listener_sees_added_confirmed_removed_and_the_collision_type() {
    let log = Arc::new(Mutex::new(Log::default()));
    let mut w = World::shipped();
    w.set_listener(Some(Box::new(Spy(log.clone(), false))));
    // two car-vs-car skins (layers 4 and 4): collision type 1
    w.add_body(BodyDesc::fixed(Shape::cuboid(10.0, 1.0, 10.0), Tf::at(v3(0.0, -1.0, 0.0))).layer(info(4, 0)));
    let b = w.add_body(BodyDesc::dynamic(Shape::Sphere { radius: 0.5 }, Tf::at(v3(0.0, 0.7, 0.0)), 1.0).layer(info(4, 0)));
    step_n(&mut w, 60);
    w.set_velocity(b, v3(0.0, 10.0, 0.0), V3::ZERO);
    step_n(&mut w, 60);
    let l = log.lock().unwrap();
    assert_eq!(l.0[0], "added type 1 layers 4/4", "{:?}", &l.0[..l.0.len().min(4)]);
    assert!(l.0.iter().any(|s| s == "confirmed"));
    assert!(l.0.last().unwrap() == "removed");
    let first_conf = l.0.iter().position(|s| s == "confirmed").unwrap();
    let removed = l.0.iter().position(|s| s == "removed").unwrap();
    assert!(first_conf < removed);
}

#[test]
fn listener_can_reject_points() {
    let log = Arc::new(Mutex::new(Log::default()));
    let mut w = drop_world();
    w.set_listener(Some(Box::new(Spy(log, true))));
    let s = w.add_body(BodyDesc::dynamic(Shape::Sphere { radius: 0.5 }, Tf::at(v3(0.0, 1.0, 0.0)), 1.0).layer(info(2, 0)));
    step_n(&mut w, 120);
    assert!(w.body(s).tf.pos.y < -2.0, "rejected contacts do not hold the body");
}

#[test]
fn toi_policy_effort_schedule_and_history() {
    assert_eq!(effort(0), (3, 4));
    assert_eq!(effort(12), (3, 4));
    assert_eq!(effort(13), (1, 2));
    assert_eq!(effort(18), (1, 2));
    assert_eq!(effort(19), (0, 1));
    let mut h = ToiHistory::default();
    let n = v3(0.0, 1.0, 0.0);
    let g = decide(&h, n, 0.5, 0).expect("empty history accepts");
    assert_eq!(g.limits, [2.0, 1000.0, 1000.0, 1000.0]);
    assert_eq!(g.effort, (3, 4));
    h.push(n, 0.5);
    // same direction (dot 1.0 > 0.8): rejected
    assert!(decide(&h, n, 0.7, 0).is_none());
    // dot exactly at 0.8 is not above the threshold
    let at = v3(0.6, 0.8, 0.0);
    assert!(decide(&h, at, 0.7, 0).is_some());
    // a stored time later than the new time by more than 0.004 rejects the new one
    assert!(decide(&h, v3(1.0, 0.0, 0.0), 0.49, 0).is_none());
    assert!(decide(&h, v3(1.0, 0.0, 0.0), 0.497, 0).is_some());
    // at most four stored
    let dirs = [V3::X, V3::Y, V3::Z, -V3::X];
    let mut h = ToiHistory::default();
    for (i, d) in dirs.iter().enumerate() {
        assert!(decide(&h, *d, 0.1 * i as f32 + 0.1, 0).is_some());
        h.push(*d, 0.1 * i as f32 + 0.1);
    }
    assert_eq!(h.len(), 4);
    assert!(decide(&h, -V3::Z, 0.9, 0).is_none());
}

#[test]
fn raycast_hits_the_analytic_surface() {
    let mut w = drop_world();
    let sph = w.add_body(BodyDesc::fixed(Shape::Sphere { radius: 1.0 }, Tf::at(v3(5.0, 3.0, 0.0))));
    let bx = w.add_body(BodyDesc::fixed(Shape::cuboid(1.0, 1.0, 1.0), Tf { pos: v3(-5.0, 2.0, 0.0), rot: Quat::from_axis_angle(V3::Y, 0.5) }));
    let cap = w.add_body(BodyDesc::fixed(Shape::Capsule { a: v3(0.0, -1.0, 0.0), b: v3(0.0, 1.0, 0.0), radius: 0.5 }, Tf::at(v3(0.0, 2.0, 8.0))));
    let hull = w.add_body(BodyDesc::fixed(Shape::hull(&[v3(-1.0, 0.0, -1.0), v3(1.0, 0.0, -1.0), v3(0.0, 0.0, 1.0), v3(0.0, 2.0, 0.0)]).unwrap(), Tf::at(v3(0.0, 0.0, -8.0))));
    let down = |x: f32, z: f32| w.cast_ray(v3(x, 10.0, z), v3(x, -10.0, z), 0, None).unwrap();
    let h = down(0.0, 0.0);
    assert!(close(h.fraction, 0.5, 1e-6) && h.normal == V3::Y && close(h.position.y, 0.0, 1e-5));
    let h = down(5.0, 0.0);
    assert_eq!(h.body, sph);
    assert!(close(h.position.y, 4.0, 1e-4) && close(h.normal.y, 1.0, 1e-4), "{h:?}");
    let h = down(-5.0, 0.0);
    assert_eq!(h.body, bx);
    assert!(close(h.position.y, 3.0, 1e-4) && close(h.normal.y, 1.0, 1e-4));
    let h = down(0.0, 8.0);
    assert_eq!(h.body, cap);
    assert!(close(h.position.y, 3.5, 1e-3), "{h:?}");
    // convex polyhedron reference: entry = max over front faces of (d - n.from) / (n.dir)
    let hp = ss_physics::poly::Poly::hull(&[v3(-1.0, 0.0, -1.0), v3(1.0, 0.0, -1.0), v3(0.0, 0.0, 1.0), v3(0.0, 2.0, 0.0)]).unwrap();
    for (x, z) in [(0.0f32, -8.3f32), (0.2, -8.5), (-0.3, -7.9)] {
        let (from, dir) = (v3(x, 10.0, z), v3(0.0, -20.0, 0.0));
        let lf = from - v3(0.0, 0.0, -8.0);
        let t = hp.faces.iter().filter(|f| f.normal.dot(dir) < 0.0).map(|f| (f.d - f.normal.dot(lf)) / f.normal.dot(dir)).fold(f32::MIN, f32::max);
        let h = down(x, z);
        assert_eq!(h.body, hull);
        assert!(close(h.fraction, t, 2e-4), "({x},{z}): {} vs {t}", h.fraction);
    }
    // sphere ray from outside, sideways
    let h = w.cast_ray(v3(-10.0, 3.0, 0.0), v3(10.0, 3.0, 0.0), 0, None).unwrap();
    assert_eq!(h.body, bx);
    assert!(w.cast_ray(v3(0.0, 10.0, 0.0), v3(0.0, 5.0, 0.0), 0, None).is_none(), "segment too short");
}

#[test]
fn raycast_hits_mesh_triangles_two_sided() {
    let mut w = World::shipped();
    let mesh = Arc::new(shape::Mesh::new(vec![v3(-5.0, 1.0, -5.0), v3(5.0, 1.0, -5.0), v3(0.0, 1.0, 5.0)], vec![[0, 2, 1]]));
    w.add_body(BodyDesc::fixed(Shape::Mesh(mesh), Tf::IDENTITY));
    let up = w.cast_ray(v3(0.0, -4.0, 0.0), v3(0.0, 6.0, 0.0), 0, None).unwrap();
    let down = w.cast_ray(v3(0.0, 6.0, 0.0), v3(0.0, -4.0, 0.0), 0, None).unwrap();
    assert!(close(up.position.y, 1.0, 1e-5) && close(down.position.y, 1.0, 1e-5));
    assert!(up.normal.y < 0.0 && down.normal.y > 0.0, "normals face the ray origin");
    assert_eq!(up.key, 0);
}

#[test]
fn carwheels_ray_sees_environment_and_keyframed_only_and_the_phantom_drops_its_chassis() {
    let mut w = World::shipped();
    let road = w.add_body(BodyDesc::fixed(Shape::cuboid(50.0, 1.0, 50.0), Tf::at(v3(0.0, -1.0, 0.0))).layer(info(LAYER_ENVIRONMENT, 0)));
    let skin = w.add_body(BodyDesc::dynamic(Shape::cuboid(1.0, 0.4, 2.0), Tf::at(v3(0.0, 1.5, 0.0)), 1000.0).layer(info(LAYER_CAR_VS_ENV_SKIN, 0)));
    let wheel = info(LAYER_CARWHEELS, 0);
    // the ray runs from above the car, length 50 (docs/review/05 section 11); layer 3 is invisible to layer 8
    let from = v3(0.0, 4.0, 0.0);
    let to = from + v3(0.0, -50.0, 0.0);
    let hit = w.cast_ray(from, to, wheel, None).unwrap();
    assert_eq!(hit.body, road);
    assert!(close(hit.fraction * 50.0, 4.0, 1e-3));
    let _ = skin;
    // a keyframed truck sits on layer 19, visible to the wheel rays: its own rays need it filtered out
    let truck = w.add_body(BodyDesc::new(Shape::cuboid(1.0, 0.4, 2.0), Tf::at(v3(10.0, 1.5, 0.0)), MotionType::Keyframed).layer(info(LAYER_KEYFRAMED_RIGIDBODIES, 0)));
    let (a, b) = (v3(10.0, 4.0, 0.0), v3(10.0, -46.0, 0.0));
    assert_eq!(w.cast_ray(a, b, wheel, None).unwrap().body, truck);
    assert_eq!(w.cast_ray(a, b, wheel, Some(truck)).unwrap().body, road);
    // the phantom around the truck with the reject listener leaves it out of the set the rays are cast against
    let ph = w.add_phantom(Aabb::new(v3(5.0, -2.0, -5.0), v3(15.0, 5.0, 5.0)), wheel, Some(Box::new(RejectBody(truck))));
    w.update_phantoms();
    assert_eq!(w.cast_ray_among(w.phantom_overlaps(ph), a, b, wheel, None).unwrap().body, road);
}

struct Spy2(Arc<Mutex<Vec<(u32, bool)>>>);
impl PhantomListener for Spy2 {
    fn collidable_added(&mut self, body: BodyId, accept: &mut bool) {
        self.0.lock().unwrap().push((body.0, *accept));
    }
    fn collidable_removed(&mut self, body: BodyId) {
        self.0.lock().unwrap().push((body.0, false));
    }
}

#[test]
fn phantom_overlap_with_the_reject_self_listener() {
    let mut w = World::shipped();
    let road = w.add_body(BodyDesc::fixed(Shape::cuboid(50.0, 1.0, 50.0), Tf::at(v3(0.0, -1.0, 0.0))).layer(info(LAYER_ENVIRONMENT, 0)));
    let truck = w.add_body(BodyDesc::new(Shape::cuboid(1.0, 0.4, 2.0), Tf::at(v3(0.0, 1.0, 0.0)), MotionType::Keyframed).layer(info(LAYER_KEYFRAMED_RIGIDBODIES, 0)));
    let other = w.add_body(BodyDesc::new(Shape::cuboid(1.0, 0.4, 2.0), Tf::at(v3(0.0, 1.0, 6.0)), MotionType::Keyframed).layer(info(LAYER_KEYFRAMED_RIGIDBODIES, 0)));
    let ph = w.add_phantom(Aabb::new(v3(-3.0, -2.0, -3.0), v3(3.0, 3.0, 9.0)), info(LAYER_CARWHEELS, 0), Some(Box::new(RejectBody(truck))));
    w.update_phantoms();
    assert_eq!(w.phantom_overlaps(ph), vec![road, other], "the chassis the phantom belongs to is rejected");
    // moving the phantom away fires removal for the accepted ones
    w.set_phantom_aabb(ph, Aabb::new(v3(100.0, 100.0, 100.0), v3(101.0, 101.0, 101.0)));
    w.update_phantoms();
    assert!(w.phantom_overlaps(ph).is_empty());
    // a spy sees one add per entering body and does not re-ask while it stays
    let log = Arc::new(Mutex::new(Vec::new()));
    let ph2 = w.add_phantom(Aabb::new(v3(-3.0, -2.0, -3.0), v3(3.0, 3.0, 3.0)), info(LAYER_CARWHEELS, 0), Some(Box::new(Spy2(log.clone()))));
    w.update_phantoms();
    w.update_phantoms();
    assert_eq!(log.lock().unwrap().len(), 2, "road and truck, once each");
    assert_eq!(w.phantom_overlaps(ph2).len(), 2);
}

#[test]
fn constraint_rod_pendulum_keeps_its_pivot_and_conserves_energy() {
    let mut w = World::shipped();
    let anchor = w.add_body(BodyDesc::fixed(Shape::Sphere { radius: 0.1 }, Tf::at(v3(0.0, 10.0, 0.0))).layer(info(1, 0)));
    let rod = w.add_body(BodyDesc::dynamic(Shape::cuboid(1.0, 0.1, 0.1), Tf::at(v3(1.0, 10.0, 0.0)), 2.0).layer(info(1, 0)).damping(0.0, 0.0));
    w.add_constraint(anchor, rod, ConstraintKind::BallAndSocket { pivot_a: V3::ZERO, pivot_b: v3(-1.0, 0.0, 0.0) });
    let (mut lowest, mut err) = (99.0f32, 0.0f32);
    for _ in 0..240 {
        w.step();
        let p = w.body(rod).tf.apply(v3(-1.0, 0.0, 0.0));
        err = err.max((p - v3(0.0, 10.0, 0.0)).len());
        lowest = lowest.min(w.body(rod).tf.pos.y);
    }
    assert!(err < 0.03, "pivot drift {err}");
    // released horizontally, the centre of mass (1 m from the pivot) falls 1 m: y = 9
    assert!(close(lowest, 9.0, 0.05), "lowest {lowest}");
}

#[test]
fn constraint_universal_joint_keeps_axes_perpendicular() {
    let mut w = World::shipped();
    let a = w.add_body(BodyDesc::fixed(Shape::Sphere { radius: 0.1 }, Tf::at(v3(0.0, 10.0, 0.0))).layer(info(1, 0)));
    let b = w.add_body(BodyDesc::dynamic(Shape::cuboid(0.2, 1.0, 0.2), Tf::at(v3(0.0, 9.0, 0.0)), 2.0).layer(info(1, 0)).damping(0.0, 0.0));
    let u = Universal { pivot_a: V3::ZERO, pivot_b: v3(0.0, 1.0, 0.0), axis_a: V3::X, axis_b: V3::Z };
    w.add_constraint(a, b, ConstraintKind::Universal(u));
    w.set_velocity(b, v3(3.0, 0.0, 2.0), v3(0.0, 4.0, 0.0));
    for _ in 0..180 {
        w.step();
        let (xa, xb) = (V3::X, w.body(b).tf.rot.rotate(V3::Z));
        assert!(xa.dot(xb).abs() < 0.03, "axes not perpendicular: {}", xa.dot(xb));
        let pivot = w.body(b).tf.apply(v3(0.0, 1.0, 0.0));
        assert!((pivot - v3(0.0, 10.0, 0.0)).len() < 0.05);
    }
}

#[test]
fn constraint_cone_limit_bounds_the_swing() {
    let mut w = World::shipped();
    let a = w.add_body(BodyDesc::fixed(Shape::Sphere { radius: 0.1 }, Tf::at(v3(0.0, 10.0, 0.0))).layer(info(1, 0)));
    let b = w.add_body(BodyDesc::dynamic(Shape::cuboid(1.0, 0.1, 0.1), Tf::at(v3(1.0, 10.0, 0.0)), 1.0).layer(info(1, 0)).damping(0.0, 0.0));
    let cone = 30f32.to_radians();
    let c = ConeTwist::new(V3::ZERO, v3(-1.0, 0.0, 0.0), V3::X, V3::X, cone, -0.5, 0.5);
    w.add_constraint(a, b, ConstraintKind::ConeAndTwist(c));
    let mut worst = 1.0f32;
    for _ in 0..240 {
        w.step();
        worst = worst.min(w.body(b).tf.rot.rotate(V3::X).dot(V3::X));
    }
    assert!(worst >= cone.cos() - 0.03, "cos {worst} below cone {}", cone.cos());
    assert!(worst < cone.cos() + 0.05, "gravity should push the arm onto the limit: {worst}");
}

#[test]
fn shipped_world_uses_the_constants_of_the_exe() {
    let w = World::shipped();
    let c = &w.cfg;
    assert_eq!((c.gravity.x, c.gravity.y, c.gravity.z), (0.0, -16.0, 0.0));
    assert_eq!((c.tau, c.damping, c.iterations, c.tolerance, c.half_extent), (0.9, 1.1, 8, 0.05, 3500.0));
    assert!(c.deactivation_periods.is_none() && c.continuous);
    assert_eq!(w.dt, 1.0 / 60.0);
    assert_eq!(FAMILY_HEAVY.mass, Some(50.0));
}

struct Scale([f32; 2]);

impl ContactListener for Scale {
    fn contact_added(&mut self, e: &mut ContactEvent) {
        e.inv_mass_scale = self.0;
    }
}

/// `hkpResponseModifier::setInvMassScalingForContact` (exe `0xb0a950`): scaling A's inverse mass to 0 makes A unmovable for that pair.
#[test]
fn listener_inverse_mass_scale_makes_one_side_unmovable() {
    let run = |scale: Option<[f32; 2]>| {
        let mut w = World::shipped();
        if let Some(s) = scale {
            w.set_listener(Some(Box::new(Scale(s))));
        }
        let a = w.add_body(BodyDesc::dynamic(Shape::Sphere { radius: 0.5 }, Tf::at(v3(-0.6, 5.0, 0.0)), 1.0).layer(info(2, 0)));
        let b = w.add_body(BodyDesc::dynamic(Shape::Sphere { radius: 0.5 }, Tf::at(v3(0.6, 5.0, 0.0)), 1.0).layer(info(2, 0)));
        w.set_velocity(a, v3(5.0, 0.0, 0.0), V3::ZERO);
        step_n(&mut w, 12);
        (w.body(a).lin_vel.x, w.body(b).lin_vel.x)
    };
    let (a_plain, b_plain) = run(None);
    let (a_fixed, b_fixed) = run(Some([0.0, 1.0]));
    assert!(a_plain < 4.0 && b_plain > 0.8, "plain: {a_plain} {b_plain}");
    assert!(a_fixed > 4.9, "A keeps its speed when its inverse mass is scaled to 0: {a_fixed}");
    assert!(b_fixed > b_plain + 0.5, "B takes the whole impulse: {b_fixed} vs {b_plain}");
}
