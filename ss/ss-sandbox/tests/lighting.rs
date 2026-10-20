//! Light rig, light combination and car cage against the game data (docs/40; skipped without the game folder).
mod common;
use ss_assets::ark::{find, ArkSource};
use ss_assets::model::Model;
use ss_sandbox::rig::{palette, surface_colours, Rig, SRGB_EXPONENT};
use ss_sandbox::Archives;

fn crc(s: &str) -> u32 {
    let mut c = 0xffff_ffffu32;
    for b in s.bytes() {
        c ^= u32::from(b);
        for _ in 0..8 {
            c = if c & 1 == 1 { (c >> 1) ^ 0xedb8_8320 } else { c >> 1 };
        }
    }
    c
}

fn half(h: u16) -> f32 {
    let (s, e, m) = ((h >> 15) as i32, ((h >> 10) & 31) as i32, f32::from(h & 1023));
    let v = if e == 0 { m / 1024.0 * 2f32.powi(-14) } else { (1.0 + m / 1024.0) * 2f32.powi(e - 15) };
    if s == 1 { -v } else { v }
}

#[test]
fn light_combination_names_are_crcs_of_the_feature_string() {
    let data = data_or_skip!();
    let resident = common::resident(&data);
    let c = ss_materials::cxf::Cxf::parse(resident.read(find(resident.entries(), 0x26f0_0709).unwrap()).unwrap()).unwrap();
    assert_eq!(c.blocks.len(), 294);
    let names: std::collections::HashSet<&str> = c.blocks.iter().map(|b| &b.name[2..]).collect();
    let feats = ["gl_light_scattering", "gl_msaa_edge", "gl_shadow", "gl_sun_light", "gl_sky", "gl_local_light"];
    let mut hit = 0;
    for base in ["GlobalLight OutputDepth", "GlobalLight OutputDepth SplitScreen"] {
        for m in 0..64u32 {
            let mut s = base.to_owned();
            for (i, f) in feats.iter().enumerate() {
                if m >> i & 1 == 1 {
                    s.push(' ');
                    s.push_str(f);
                }
            }
            if names.contains(format!("{:08x}", crc(&s)).as_str()) {
                hit += 1;
            }
        }
    }
    println!("FIG light.names_matched={hit}");
    assert!(hit >= 100);
    let sun_sky = format!("{:08x}", crc("GlobalLight OutputDepth gl_sun_light gl_sky"));
    assert_eq!(format!("0x{sun_sky}"), "0x6ad80284");
    assert!(c.blocks.iter().any(|b| b.name == "0x6ad80284"));
}

#[test]
fn the_downtown_rig_is_midday_with_a_unit_sun() {
    let data = data_or_skip!();
    let resident = common::resident(&data);
    let (_, main, statics, stream) = common::levels(&data).into_iter().find(|l| l.0 == "downtown").unwrap();
    let a = Archives { resident: &resident, main: &main, statics: &statics, stream: &stream };
    let r = Rig::load(&a, "downtown", 'A').unwrap();
    assert_eq!((r.name.as_str(), r.sky.as_str()), ("midday", "Skydome_Midday"));
    let n = r.light.travel.iter().map(|x| x * x).sum::<f32>().sqrt();
    assert!((n - 1.0).abs() < 1e-5);
    assert!(r.light.diffuse[0] == [0.0; 3] && r.light.diffuse[5][0] > r.light.diffuse[1][0]);
    assert!(palette(&a, "musclecar_12", 0).is_some());
}

/// The car shaders read paint, lacquer, flake, dirt, undercoat and base metal colours linearised by `pow(c, 2.2)` (`0xac2c40`, `0xac5070`): docs/40 section 24.
#[test]
fn the_car_colours_are_linearised_like_the_exe() {
    let data = data_or_skip!();
    let resident = common::resident(&data);
    let (_, main, statics, stream) = common::levels(&data).into_iter().find(|l| l.0 == "airport_test_03").unwrap();
    let a = Archives { resident: &resident, main: &main, statics: &statics, stream: &stream };
    assert_eq!(SRGB_EXPONENT, 2.2);
    let [paint, lacquer, flake] = palette(&a, "truck_03", 0).unwrap();
    let near = |x: [f32; 3], raw: [f32; 3]| x.iter().zip(raw).all(|(x, r)| (x.powf(1.0 / 2.2) - r).abs() < 2e-3);
    assert!(near(paint, [0.0840, 0.1270, 0.2900]), "{paint:?}");
    assert!(near(lacquer, [0.1080, 0.1300, 0.2900]) && near(flake, [0.2180, 0.4200, 0.6470]), "{lacquer:?} {flake:?}");
    let [dirt, undercoat, base_metal] = surface_colours(&a).unwrap();
    assert!(near(dirt, [0.1333329, 0.0735879, 0.04549]) && near(undercoat, [0.670588; 3]) && near(base_metal, [0.5; 3]), "{dirt:?} {undercoat:?} {base_metal:?}");
    let r = Rig::load(&a, "airport_test_03", 'A').unwrap();
    assert!(r.shadow.bias[0] > r.shadow.bias[1] && r.shadow.bias[1] > r.shadow.bias[2] && r.shadow.bias[2] < 0.0, "{:?}", r.shadow.bias);
    assert!(r.light.packing > 0.0);
}

/// Every vertex of the car body is `P_c + x (P_a - P_c) + y (P_b - P_c) + z n` in the frame of three cage points (the vertex shader of the
/// opaque pass); the reconstruction fills the node boxes of the model.
#[test]
fn the_cage_points_rebuild_the_body_inside_its_node_boxes() {
    let data = data_or_skip!();
    let resident = common::resident(&data);
    let rd = |p: &str| resident.read(find(resident.entries(), ss_level::names::hash(p)).unwrap()).unwrap();
    let d = rd("vehicles/bodies/musclecar_12/musclecar_12_high.model");
    let m = Model::parse(&d).unwrap();
    let st = &d[m.prefix.as_ref().unwrap().stream_start..];
    let pts = ss_assets::deform::points(&rd("vehicles/bodies/musclecar_12/musclecar_12.deform")).unwrap();
    assert_eq!(pts.len(), 291);
    let ib: Vec<u16> = st[..m.buffers.iter().map(|b| b.offset as usize).min().unwrap()].chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
    let (mut checked, mut worst) = (0, 0.0f32);
    for nd in &m.nodes {
        let (Some(di), Some(bi)) = (nd.draw, nd.buffer) else { continue };
        let (dr, b) = (m.draws[di], m.buffers[bi]);
        if b.stride < 24 {
            continue;
        }
        let (mut lo, mut hi) = ([1e9f32; 3], [-1e9f32; 3]);
        for &ix in &ib[dr.first_index()..dr.first_index() + dr.count as usize] {
            let v = &st[b.offset as usize + ix as usize * b.stride as usize..];
            let h = |k: usize| half(u16::from_le_bytes([v[2 * k], v[2 * k + 1]]));
            let p = |i: f32| pts[i as usize];
            let (a, bb, c) = (p(h(7)), p(h(8)), p(h(9)));
            let (r3, r0) = ([a[0] - c[0], a[1] - c[1], a[2] - c[2]], [bb[0] - c[0], bb[1] - c[1], bb[2] - c[2]]);
            let cr = [r3[1] * r0[2] - r3[2] * r0[1], r3[2] * r0[0] - r3[0] * r0[2], r3[0] * r0[1] - r3[1] * r0[0]];
            let l = (cr[0] * cr[0] + cr[1] * cr[1] + cr[2] * cr[2]).sqrt();
            for k in 0..3 {
                let x = c[k] + h(0) * r3[k] + h(1) * r0[k] + cr[k] / l * h(2);
                lo[k] = lo[k].min(x);
                hi[k] = hi[k].max(x);
            }
        }
        for k in 0..3 {
            worst = worst.max((lo[k] - nd.min[k]).abs()).max((hi[k] - nd.max[k]).abs());
        }
        checked += 1;
    }
    println!("FIG car.nodes_checked={checked} car.worst_box_error_m={worst:.4}");
    assert!(checked >= 15 && worst < 0.02, "worst {worst}");
}

/// `0x88ac50` stores the sun vector from the rig's turns and `0x8944a0` the scattering registers from `Lighting/ATV_LS` (docs/40 section 16).
#[test]
fn the_sun_vector_and_the_scattering_registers_follow_the_exe_formulas() {
    let data = data_or_skip!();
    let resident = common::resident(&data);
    let (_, main, statics, stream) = common::levels(&data).into_iter().find(|l| l.0 == "downtown").unwrap();
    let a = Archives { resident: &resident, main: &main, statics: &statics, stream: &stream };
    let r = Rig::load(&a, "downtown", 'A').unwrap();
    let (rot, el) = (-0.3612999f32 * std::f32::consts::TAU, 0.4022999f32 * std::f32::consts::FRAC_PI_2);
    let want = [rot.sin() * el.cos(), -el.sin(), rot.cos() * el.cos()];
    assert!(r.light.travel.iter().zip(want).all(|(x, y)| (x - y).abs() < 1e-4), "{:?} vs {want:?}", r.light.travel);
    let s = r.light.scatter;
    assert!((s[0][0] - (1.0 - (1.0 - 0.4784313) * 0.096 * 0.001)).abs() < 1e-7 && s[0][3] == 1.0);
    assert!(s[1].iter().zip([0.0035, 2.33, 0.08, 70.0]).all(|(x, y)| (x - y).abs() < 1e-6), "{:?}", s[1]);
    assert!((s[2][0] - 0.0944559).abs() < 1e-6 && (s[3][2] - 0.1098039).abs() < 1e-6);
}

#[test]
fn the_rig_is_picked_like_the_exe() {
    let lines: Vec<(char, String)> = [('A', "sunrise"), ('A', "midday"), ('B', "sunset"), ('B', "midday_02")].map(|(s, r)| (s, r.to_string())).to_vec();
    assert_eq!(Rig::pick(&lines, 'A', "default"), 0, "unknown name: first line of the subtrack");
    assert_eq!(Rig::pick(&lines, 'A', "midday"), 1, "an event's rig name selects its line");
    assert_eq!(Rig::pick(&lines, 'B', "midday"), 2, "the name must belong to the subtrack");
    assert_eq!(Rig::pick(&lines, 'B', "midday_02"), 3);
    assert_eq!(Rig::pick(&lines, 'C', "midday"), 0, "no line for the subtrack: line 0");
}

/// The rig names its colour-cube directory (`Lighting/ColorCube/Set Name`, field `+0x390` of the exe's rig) and feeds `Lighting/Emissive/Emissive Scale`
/// to `sslighting_constants1.z` of the material shaders: docs/40 section 28.
#[test]
fn the_rig_names_its_cube_set_and_emissive_scale() {
    let data = data_or_skip!();
    let resident = common::resident(&data);
    let (_, main, statics, stream) = common::levels(&data).into_iter().find(|l| l.0 == "downtown").unwrap();
    let a = Archives { resident: &resident, main: &main, statics: &statics, stream: &stream };
    for (rig, set, emissive, sky) in [("midday", "Midday", 4.0, 1.0), ("sunrise", "Sunrise", 4.0, 1.1), ("sunset_02", "Sunset", 3.32, 1.33)] {
        let r = Rig::load_requested(&a, "downtown", 'A', Some(rig)).filter(|r| r.name == rig).or_else(|| Rig::load_requested(&a, "downtown", 'C', Some(rig))).filter(|r| r.name == rig).unwrap();
        assert_eq!(r.cube_set, set, "{rig}");
        assert!((r.light.emissive_scale - emissive).abs() < 1e-5 && (r.light.unlit_scale - sky).abs() < 1e-5, "{rig}");
        assert_eq!(ss_scene::lighting::constants1(&r.light)[0][2..], [r.light.emissive_scale, r.light.unlit_scale]);
        assert!(ss_sandbox::archives::entry(a.main, &format!("colorcubes/{}/default.textures", set.to_ascii_lowercase())).is_some(), "{rig}");
    }
}
