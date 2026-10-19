//! Vertical rays against a thin convex hull (the road slab `RCA00_Stage2Col_I|coll_7` of the airport, docs/46 section 6.1): every ray that falls inside the top face
//! must hit. The ray cast advances to the hull by its GJK distance; stopping exactly on the surface made the next GJK call answer "not separated" and drop the hit
//! (119 of 361 rays of this grid missed before the step was shortened by 2 percent).
use ss_physics::*;

const TOP: [[f32; 2]; 4] = [[-17.066488, 37.627544], [1.442023, 40.54339], [17.066488, -35.70784], [-5.23596, -40.54339]];

#[test]
fn every_ray_inside_the_top_face_of_a_thin_slab_hits() {
    let v = |x: f32, y: f32, z: f32| v3(x, y, z);
    let pts = [
        v(-17.066488, -0.266866, 37.627544), v(-17.066488, 0.523134, 37.627544), v(-5.23596, -0.142694, -40.54339), v(-5.23596, 0.526866, -40.54339),
        v(1.442023, -0.526866, 40.54339), v(1.442023, 0.523134, 40.54339), v(17.066488, -0.142694, -35.70784), v(17.066488, 0.526866, -35.70784),
    ];
    let mut w = World::shipped();
    let id = w.add_body(BodyDesc::fixed(Shape::hull(&pts).expect("hull"), Tf::at(v3(-36.5, 7.8, 262.1))));
    let (mut hit, mut miss) = (0, 0);
    for i in 1..20 {
        for j in 1..20 {
            let (s, t) = (i as f32 / 20.0, j as f32 / 20.0);
            let edge = |a: usize, b: usize| [TOP[a][0] + (TOP[b][0] - TOP[a][0]) * s, TOP[a][1] + (TOP[b][1] - TOP[a][1]) * s];
            let (p, q) = (edge(0, 1), edge(3, 2));
            let (x, z) = (p[0] + (q[0] - p[0]) * t, p[1] + (q[1] - p[1]) * t);
            match w.cast_ray_among([id], v3(-36.5 + x, 20.0, 262.1 + z), v3(-36.5 + x, -5.0, 262.1 + z), 0, None) {
                Some(h) => {
                    hit += 1;
                    assert!((20.0 - 25.0 * h.fraction - 8.33).abs() < 0.05, "top face height {}", 20.0 - 25.0 * h.fraction);
                }
                None => miss += 1,
            }
        }
    }
    println!("FIG ray_hull.slab_rays_hit={hit} ray_hull.slab_rays_missed={miss}");
    assert_eq!(miss, 0, "{miss} of {} rays missed the slab", hit + miss);
}
