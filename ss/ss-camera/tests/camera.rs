use ss_camera::behaviors::*;
use ss_camera::director::build;
use ss_camera::layers::{Style, StyleChoice};
use ss_camera::math::{self, DEG2RAD, Quat};
use ss_camera::params_gen::*;
use ss_camera::{Camera, Curve, Value, blender, noise, params_text};

fn close(a: f32, b: f32, eps: f32) -> bool {
    (a - b).abs() <= eps
}
fn v_close(a: [f32; 3], b: [f32; 3], eps: f32) -> bool {
    (0..3).all(|i| close(a[i], b[i], eps))
}

#[test]
fn roll_quarter_turn_about_forward() {
    let mut cam = Camera::default();
    let mut r = Roll(RollBehaviorData { roll_angle: 90.0 });
    r.update(0.0, &mut cam);
    assert!(v_close(cam.basis[2], [0.0, 0.0, 1.0], 1e-5));
    assert!(v_close(cam.basis[0], [0.0, 1.0, 0.0], 1e-5), "{:?}", cam.basis);
    assert!(v_close(cam.basis[1], [-1.0, 0.0, 0.0], 1e-5));
}

#[test]
fn dolly_moves_along_forward_only() {
    let mut cam = Camera { fov: 1.0, ..Camera::default() };
    Dolly(ZoomBehaviorData { zoom_amount: 2.5 }).update(0.0, &mut cam);
    assert_eq!(cam.pos, [0.0, 0.0, 2.5]);
    assert_eq!(cam.fov, 1.0);
}

#[test]
fn fov_ramp_is_clamped_linear_with_075_ratio() {
    let data = ZoomLinearBehaviorData { start_time: 1.0, end_time: 3.0, fo_v_start: 45.0, fo_v_end: 25.0 };
    let mut z = ZoomLinear { data, elapsed: 0.0 };
    let mut cam = Camera::default();
    z.update(0.5, &mut cam);
    assert!(close(cam.fov, 45.0 * DEG2RAD, 1e-6));
    z.update(1.5, &mut cam); // t = 2.0, halfway
    assert!(close(cam.fov, 35.0 * DEG2RAD, 1e-6));
    assert!(close(cam.fov_4_3, 35.0 * DEG2RAD * 0.75, 1e-6));
    z.update(5.0, &mut cam);
    assert!(close(cam.fov, 25.0 * DEG2RAD, 1e-6));
}

#[test]
fn clip_plane_raises_near_to_point_two() {
    let mut cam = Camera::default();
    ClipPlane(ClipPlaneBehaviorData { near: 0.067, far: 1000.0 }).update(0.0, &mut cam);
    assert!(cam.clip_set && cam.near == 0.2 && cam.far == 1000.0);
    ClipPlane(ClipPlaneBehaviorData { near: 0.5, far: 10.0 }).update(0.0, &mut cam);
    assert_eq!(cam.near, 0.5);
}

#[test]
fn drift_caps_distance_and_follows_camera_axes() {
    let data = LinearMovementBehaviorData { relative: true, direction_z: 1.0, speed: 2.0, max_distance: 3.0, ..Default::default() };
    let mut d = Drift { data, time: 0.0 };
    let mut cam = Camera::default();
    d.update(1.0, &mut cam);
    assert!(v_close(cam.pos, [0.0, 0.0, 2.0], 1e-6));
    cam.pos = [0.0; 3];
    d.update(5.0, &mut cam); // 12 > cap
    assert!(v_close(cam.pos, [0.0, 0.0, 3.0], 1e-6));
    cam.pos = [0.0; 3];
    cam.basis = Quat::from_axis_angle([0.0, 1.0, 0.0], std::f32::consts::FRAC_PI_2).to_basis();
    d.update(0.0, &mut cam);
    assert!(cam.pos[2].abs() < 1e-5 && close(cam.pos[0].abs(), 3.0, 1e-5), "{:?}", cam.pos);
}

#[test]
fn spin_rotates_about_selected_axes() {
    let data = RotationMovementBehaviorData { speed: std::f32::consts::FRAC_PI_2, yaw: true, ..Default::default() };
    let mut s = Spin { data, time: 0.0 };
    let mut cam = Camera::default();
    s.update(1.0, &mut cam);
    assert!(v_close(cam.basis[2], [1.0, 0.0, 0.0], 1e-5) || v_close(cam.basis[2], [-1.0, 0.0, 0.0], 1e-5));
    assert!(v_close(cam.basis[1], [0.0, 1.0, 0.0], 1e-5));
}

#[test]
fn time_warp_matches_curve_integral() {
    // ordinate 0..1 linear over 2 s: the camera-time deltas sum to the curve value, then stop.
    let data = DeltaTimeBehaviorData {
        camera_time_multiplier: 2.0,
        game_time_duration: 2.0,
        game_vs_camera_time: vec![0.0, 1.0],
        game_vs_camera_time_abscissa_max: 1.0,
        game_vs_camera_time_ordinate_scale: 1.0,
        ..Default::default()
    };
    let mut w = TimeWarp::new(data);
    let mut cam = Camera::default();
    let mut total = 0.0;
    for _ in 0..4 {
        w.update(0.5, &mut cam);
        assert!(cam.time_scale_set);
        total += cam.time_scale;
    }
    assert!(close(total, 2.0, 1e-5), "{total}");
    w.update(0.5, &mut cam); // elapsed = 2.0 still <= duration: curve already saturated
    w.update(0.5, &mut cam);
    assert_eq!(cam.time_scale, 0.0);
}

#[test]
fn curve_is_piecewise_linear_with_clamped_ends() {
    let c = Curve::new(vec![0.0, 2.0, 1.0], 2.0, 10.0);
    assert_eq!(c.eval(-1.0), 0.0);
    assert!(close(c.eval(0.5), 10.0, 1e-5));
    assert!(close(c.eval(1.5), 15.0, 1e-5));
    assert_eq!(c.eval(2.0), 10.0);
    assert_eq!(c.eval(9.0), 10.0);
}

struct Line(f32);
impl Spline for Line {
    fn length(&self) -> f32 {
        self.0
    }
    fn position(&self, d: f32) -> [f32; 3] {
        [d.clamp(0.0, self.0), 0.0, 0.0]
    }
}

#[test]
fn rail_follows_clock_through_curve() {
    let data = FollowSplineBehaviorData {
        animate: true,
        time_to_traverse: 4.0,
        position_along_spline: vec![0.0, 1.0],
        position_along_spline_abscissa_max: 1.0,
        position_along_spline_ordinate_scale: 1.0,
        ..Default::default()
    };
    let mut f = FollowSpline::new(data, Box::new(Line(100.0)));
    let mut cam = Camera::default();
    f.update(1.0, &mut cam);
    assert!(close(cam.pos[0], 25.0, 1e-4) && close(cam.spline_progress, 0.25, 1e-6) && cam.spline_time == 4.0);
    f.update(10.0, &mut cam);
    assert!(close(cam.pos[0], 100.0, 1e-4) && cam.spline_progress == 1.0);
}

#[test]
fn rail_uses_pos_on_spline_when_set() {
    let data = FollowSplineBehaviorData {
        use_pos_on_spline: true,
        pos_on_spline: 0.5,
        time_to_traverse: 1.0,
        position_along_spline: vec![0.0, 1.0],
        position_along_spline_abscissa_max: 1.0,
        position_along_spline_ordinate_scale: 1.0,
        ..Default::default()
    };
    let mut f = FollowSpline::new(data, Box::new(Line(10.0)));
    let mut cam = Camera::default();
    f.update(1.0, &mut cam);
    assert!(close(cam.pos[0], 5.0, 1e-5));
}

#[test]
fn spring_converges_to_target() {
    let data = SpringToLocationBehaviorData { mass: 1.0, stiffness: 20.0, damping: 8.0, snap_to_subject_upon_activation: true, ..Default::default() };
    let mut s = SpringToLocation::new(data);
    s.pos_target = [10.0, 0.0, 0.0];
    s.look_target = [10.0, 0.0, 5.0];
    let mut cam = Camera::default();
    for _ in 0..1000 {
        s.update(0.01, &mut cam);
    }
    assert!(v_close(cam.pos, [10.0, 0.0, 0.0], 1e-3));
    assert!(v_close(cam.basis[2], [0.0, 0.0, 1.0], 1e-3));
}

#[test]
fn noise_properties() {
    assert_eq!(noise::fbm_seeded(3.3, 0.5, 1, 2.0, 7), 0.0, "octaves - 1 layers");
    assert_eq!(noise::fbm_seeded(3.3, 0.5, 2, 2.0, 7), noise::seeded(3.3, 7));
    assert_ne!(noise::seeded(3.3, 7), noise::seeded(3.3, 8));
    let mut max = 0.0f32;
    for i in 0..4000 {
        let v = noise::seeded(i as f32 * 0.037, 3);
        max = max.max(v.abs());
        let p = noise::plain(i as f32 * 0.037 - 50.0);
        assert!(p.abs() <= 1.0 + 1e-6, "{p}");
    }
    assert!(max > 0.2 && max < 1.0, "{max}");
    // continuity of the cosine blend at integers
    assert!(close(noise::plain(5.0 - 1e-4), noise::plain(5.0), 1e-2));
    // a layer's frequency is the integer part of lacunarity^i
    let a = noise::fbm_seeded(1.7, 1.0, 3, 2.6, 0);
    let manual = noise::seeded(1.7, 0) + noise::seeded(2.0 * 1.7, 1);
    assert!(close(a, manual, 1e-5));
}

#[test]
fn noise_position_adds_scaled_world_offsets() {
    let data = NoisePositionBehaviorData { frequency: 1.0, amplitude_x: 2.0, amplitude_z: 0.5, octaves: 3, lacunarity: 2.0, roughness: 0.5, seed: 4, ..Default::default() };
    let mut n = NoisePosition { data: data.clone(), time: 0.0 };
    let mut cam = Camera::default();
    n.update(0.25, &mut cam);
    let e = noise::fbm3(0.25, 0.5, 3, 2.0, 4);
    assert!(v_close(cam.pos, [2.0 * e[0], 0.0, 0.5 * e[2]], 1e-6));
}

#[test]
fn noise_rotation_keeps_orthonormal_basis() {
    let data = NoiseRotationBehaviorData { frequency: 3.0, amplitude_x: 5.0, amplitude_y: 5.0, amplitude_z: 5.0, octaves: 4, lacunarity: 2.0, roughness: 0.5, seed: 1, zoom_corrected: true, ..Default::default() };
    let mut n = NoiseRotation { data, time: 0.0 };
    let mut cam = Camera { fov: 1.0, ..Camera::default() };
    for _ in 0..50 {
        n.update(0.016, &mut cam);
    }
    for i in 0..3 {
        assert!(close(math::len(cam.basis[i]), 1.0, 1e-4));
        for j in i + 1..3 {
            assert!(math::dot(cam.basis[i], cam.basis[j]).abs() < 1e-4);
        }
    }
    assert!(cam.basis[2] != [0.0, 0.0, 1.0]);
}

#[test]
fn time_based_noise_is_silent_before_start() {
    let data = NoisePositionTimeBasedBehaviorData { start_time: 1.0, end_time: 2.0, start_scale: 1.0, end_scale: 0.0, amplitude_x: 3.0, frequency: 2.0, octaves: 3, lacunarity: 2.0, roughness: 0.5, ..Default::default() };
    let mut n = NoisePositionTimeBased { data, time: 0.0 };
    let mut cam = Camera::default();
    n.update(0.5, &mut cam);
    assert_eq!(cam.pos, [0.0; 3]);
    cam.pos = [0.0; 3];
    n.update(10.0, &mut cam); // past the end: scale = end_scale = 0
    assert_eq!(cam.pos, [0.0; 3]);
}

#[test]
fn shake_phase_ping_pongs() {
    let mut s = Shake::new(ShakeBehaviorData { frequency: 1000.0, amplitude: 0.0, persistence: 0.5, number_of_octaves: 3 });
    let mut cam = Camera::default();
    s.update(1.0, &mut cam); // +600 -> beyond 100
    assert_eq!(s.dir, -1.0);
    s.phase = -1.0;
    s.update(0.0, &mut cam);
    assert_eq!(s.dir, 1.0);
}

#[test]
fn shake_v2_envelopes() {
    use shake_v2::*;
    assert_eq!(time_envelope(0.5, 1.0, 3.0, true), 0.0);
    assert_eq!(time_envelope(2.0, 1.0, 3.0, false), 1.0);
    assert!(close(time_envelope(2.0, 1.0, 3.0, true), 0.25, 1e-6));
    assert_eq!(proximity_envelope(50.0, 40.0, 10.0), 0.0);
    assert!(close(proximity_envelope(25.0, 40.0, 10.0), 0.25, 1e-6));
}

#[test]
fn quaternion_roundtrip_and_slerp() {
    let q = Quat::from_axis_angle(math::normalize([1.0, 2.0, 3.0]), 1.1);
    let r = Quat::from_basis(&q.to_basis());
    assert!(close(q.dot(r).abs(), 1.0, 1e-5));
    let a = Quat::IDENTITY;
    let b = Quat::from_axis_angle([0.0, 1.0, 0.0], 1.0);
    let h = a.slerp(b, 0.5);
    let e = Quat::from_axis_angle([0.0, 1.0, 0.0], 0.5);
    assert!(close(h.dot(e).abs(), 1.0, 1e-5));
}

#[test]
fn blenders() {
    let a = Camera { pos: [0.0; 3], fov: 1.0, ..Camera::default() };
    let b = Camera { pos: [10.0, 0.0, 0.0], fov: 2.0, basis: Quat::from_axis_angle([0.0, 1.0, 0.0], 1.0).to_basis(), ..Camera::default() };
    let m = blender::linear(&a, &b, 0.25);
    assert!(v_close(m.pos, [2.5, 0.0, 0.0], 1e-6) && close(m.fov, 1.25, 1e-6));
    assert!(close(blender::ease(0.0), 0.0, 1e-6) && close(blender::ease(0.5), 0.5, 1e-6) && close(blender::ease(1.0), 1.0, 1e-6));
    assert!(blender::ease(0.25) < 0.25);
    let n = blender::non_linear(&a, &b, 0.25);
    assert!(n.pos[0] < 2.5);
    let o = blender::orbital(&Camera { pos: [0.0, 0.0, -5.0], ..Camera::default() }, &Camera { pos: [5.0, 0.0, 0.0], ..Camera::default() }, [0.0; 3], 0.5, false);
    assert!(close(math::len(o.pos), 5.0, 1e-4), "{:?}", o.pos);
}

const SAMPLE: &str = "!directory: /CameraDirector/CameraModes/CrashMode\r\n\r\n/CameraDirector/CameraModes/CrashMode/Head-on/Shot1/Cut_Criteria:\r\n\t'1a; Cut After Specified Time' = true;\r\n\t'1b; Time To Cut' = 0.3 (0.0, 30.0);\r\n\r\n/CameraDirector/CameraModes/CrashMode/Head-on/Shot1:\r\n\t'1a; Primary Camera Style' = 'Tumble Cam';\r\n\t'1b; Primary Camera String' = ;\r\n\t'3a; Chance Of Using Secondary Camera' = 0.5 (0.0, 1.0);\r\n\t'2a; Secondary Camera Style' = Powerplay Detonation;\r\n\t'4a; Enabled' = true;\r\n\r\n/CameraDirector/CameraModes/CrashMode/Emergency Overide:\r\n\t'5a; Max Time For Safter Cam' = 0.75 (0.0, 5.0);\r\n";

#[test]
fn director_grammar_from_text() {
    let d = build(&params_text::parse(SAMPLE));
    assert_eq!(d.scenarios.len(), 1);
    let sc = &d.scenarios[0];
    assert_eq!(sc.name, "Head-on");
    let sh = &sc.shots[0];
    assert!(sh.enabled && sh.cut_by_time(0.3) && !sh.cut_by_time(0.29));
    assert_eq!(sh.primary.style, StyleChoice::Other("Tumble Cam".into()));
    assert_eq!(sh.secondary.style, StyleChoice::Known(Style::Detonation));
    assert_eq!(sh.select(0.1).style, StyleChoice::Known(Style::Detonation));
    assert_eq!(sh.select(0.9).style, StyleChoice::Other("Tumble Cam".into()));
    assert_eq!(d.settings.len(), 1);
    assert_eq!(d.settings[0].get("Max Time For Safter Cam"), Some(&Value::Float(0.75)));
}

#[test]
fn generated_setter_and_registry() {
    let mut d = ClipPlaneBehaviorData::default();
    assert!(d.set("Near", &Value::Float(0.1)) && d.set("Far", &Value::Int(500)));
    assert!(!d.set("Bogus", &Value::Float(1.0)) && !d.set("Near", &Value::Bool(true)));
    assert_eq!((d.near, d.far), (0.1, 500.0));
    let roll = CLASSES.iter().find(|c| c.name == "cRollBehaviorData").unwrap();
    assert_eq!((roll.vtable, roll.params), (0xc5672c, &["RollAngle"][..]));
    assert_eq!(CLASSES.len(), 86);
}

fn crashmode() -> Option<String> {
    let p = concat!(env!("CARGO_MANIFEST_DIR"), "/../../out/resident/cameras/params/crashmode.params");
    std::fs::read_to_string(p).ok().or_else(|| std::fs::read(p).ok().map(|b| String::from_utf8_lossy(&b).into_owned()))
}

#[test]
fn crashmode_matches_measured_grammar() {
    let Some(text) = crashmode() else { return };
    let d = build(&params_text::parse(&text));
    assert_eq!(d.scenarios.len(), 28);
    assert!(d.scenarios.iter().all(|s| s.shots.len() == 4));
    let enabled: Vec<_> = d.scenarios.iter().flat_map(|s| &s.shots).filter(|s| s.enabled).collect();
    assert_eq!(enabled.len(), 64);
    let cuts: Vec<f32> = enabled.iter().filter(|s| s.cut.after_time).map(|s| s.cut.time_to_cut).collect();
    assert_eq!(cuts.len(), 64);
    assert!(cuts.iter().all(|&c| (0.1..=3.0).contains(&c)));
    assert_eq!(d.scenarios.iter().flat_map(|s| &s.shots).filter(|s| s.rewind.enabled).count(), 25);
    let tumble = enabled.iter().filter(|s| s.primary.style == StyleChoice::Other("Tumble Cam".into())).count();
    assert_eq!(tumble, 15);
}
