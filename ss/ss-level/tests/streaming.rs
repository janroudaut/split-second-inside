//! Sector info against the asset manifest of `ss-assets`: streamed textures, pool sizes and the sector footprints.
mod common;
use ss_assets::ark::{find, ArkSource};
use ss_assets::level::{LevelSources, Manifest};
use ss_assets::texture::streamed_bin;
use ss_level::names;
use ss_level::sectors::SectorInfo;
use std::collections::BTreeMap;

#[test]
fn streaming_layout_matches_the_manifest() {
    let data = data_or_skip!();
    let mut fig: BTreeMap<String, u64> = BTreeMap::new();
    let mut add = |k: &'static str, v: u64| *fig.entry(k.to_string()).or_default() += v;
    for (name, main, statics, stream) in common::levels(&data) {
        let sid = find(main.entries(), names::hash(&format!("sectors/{name}.sectorinfo"))).expect("sector info");
        let info = SectorInfo::parse(&main.read(sid).unwrap()).unwrap();
        let mf = Manifest::build(&LevelSources { main: &main, statics: &statics, stream: &stream });

        // The k-th streaming half of the SXET containers is `<level>.streamtex.k` (hash order = index order).
        let streamed: Vec<u32> = mf.textures.iter().filter_map(|t| t.streamed).collect();
        assert_eq!(streamed.len(), info.resource_sizes.len(), "{name}");
        for (k, bin) in streamed.iter().enumerate() {
            assert_eq!(*bin, names::hash(&names::stream_texture_path(&name, k as u32)), "{name} texture {k}");
            add("pairs_named_by_index", 1);
        }

        // pool size against the DDS payload of the streamed texture
        for (k, bin) in streamed.iter().enumerate() {
            let e = find(stream.entries(), *bin).unwrap();
            let b = stream.read(e).unwrap();
            let dds = streamed_bin(&b).unwrap();
            let pool = info.resource_sizes[k] as usize;
            add("pool_ge_payload", (pool >= dds.payload_len()) as u64);
            add("pool_ge_total", (pool >= dds.total_len()) as u64);
            add("pool_multiple_of_4096", pool.is_multiple_of(4096) as u64);
            add("textures", 1);
        }

        // sector footprints against the static models: a model box centre inside a sector quad
        let inside = |q: &[[f32; 2]; 4], p: [f32; 2]| {
            let mut sign = 0i32;
            for i in 0..4 {
                let (a, b) = (q[i], q[(i + 1) % 4]);
                let cr = (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0]);
                let s = if cr > 0.0 { 1 } else if cr < 0.0 { -1 } else { 0 };
                if s != 0 {
                    if sign != 0 && sign != s {
                        return false;
                    }
                    sign = s;
                }
            }
            true
        };
        for m in &mf.models {
            let (Some(lo), Some(hi)) = (m.bounds_min, m.bounds_max) else { continue };
            let c = [(lo[0] + hi[0]) / 2.0, (lo[2] + hi[2]) / 2.0];
            let (mut in_a, mut in_b) = (false, false);
            for s in &info.sectors {
                in_a |= inside(&s.quad_a, c);
                in_b |= inside(&s.quad_b, c);
            }
            add("static_models", 1);
            add("model_centre_in_a_quad_a", in_a as u64);
            add("model_centre_in_a_quad_b", in_b as u64);
        }
        // does one quad contain the other?
        for s in &info.sectors {
            add("b_inside_a", s.quad_b.iter().all(|p| inside(&s.quad_a, *p)) as u64);
            add("a_inside_b", s.quad_a.iter().all(|p| inside(&s.quad_b, *p)) as u64);
            let edge = |q: &[[f32; 2]; 4]| (0..4).map(|i| ((q[i][0] - q[(i + 1) % 4][0]).powi(2) + (q[i][1] - q[(i + 1) % 4][1]).powi(2)).sqrt()).fold(0f32, f32::max);
            add("edge_max_a_le_sector_size", (edge(&s.quad_a) <= info.sector_size) as u64);
            add("edge_max_b_le_sector_size", (edge(&s.quad_b) <= info.sector_size) as u64);
        }
        // quad shape: convex, counter-clockwise or clockwise consistently, positive area
        for s in &info.sectors {
            for q in [&s.quad_a, &s.quad_b] {
                let area: f32 = (0..4).map(|i| q[i][0] * q[(i + 1) % 4][1] - q[(i + 1) % 4][0] * q[i][1]).sum::<f32>() / 2.0;
                add("quad_area_nonzero", (area.abs() > 1.0) as u64);
                add("quads", 1);
            }
            let (lo, hi) = s.bounds_xz();
            add("sector_extent_le_2x_size", ((hi[0] - lo[0]) <= 2.0 * info.sector_size && (hi[1] - lo[1]) <= 2.0 * info.sector_size) as u64);
        }
    }
    common::expect(
        &fig,
        &[
            ("pairs_named_by_index", 5409), ("textures", 5409), ("pool_ge_payload", 5409), ("pool_ge_total", 5409), ("pool_multiple_of_4096", 5409), ("static_models", 8424),
            ("a_inside_b", 742), ("b_inside_a", 10), ("edge_max_a_le_sector_size", 1116), ("edge_max_b_le_sector_size", 1008), ("quads", 2536), ("quad_area_nonzero", 2536),
        ],
    );
    for (k, v) in &fig {
        println!("FIG streaming.{k}={v}");
    }
}
