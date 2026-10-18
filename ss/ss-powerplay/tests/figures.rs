//! Prints `FIG key=value` lines for `specs/checks/check_powerplays.py` and asserts the invariants of the decoder.
mod common;
use ss_assets::ark::ArkSource;
use ss_level::description::LevelArchives;
use ss_level::names::LevelFile;
use ss_powerplay::anim;
use std::collections::BTreeMap;

#[test]
fn clip_figures() {
    let data = data_or_skip!();
    let pp = common::powerplays(&data);
    let res = common::resident(&data);
    let mut fig: BTreeMap<&str, u64> = BTreeMap::new();
    for (name, main, _st, stream) in &common::levels(&data) {
        let a = LevelArchives { name, main, stream, powerplays: pp.iter().map(|x| x as &dyn ArkSource).collect(), resident: Some(&res) };
        for s in "abcdefgh".chars() {
            let Some(b) = a.file(&LevelFile::PowerplayBodies(s)) else { continue };
            let pack = anim::read(&b).unwrap();
            *fig.entry("hkpps_files").or_default() += 1;
            *fig.entry("systems").or_default() += pack.systems.len() as u64;
            *fig.entry("animated_bodies").or_default() += pack.bodies.len() as u64;
            for sys in &pack.systems {
                for c in &sys.clips {
                    *fig.entry("clips").or_default() += 1;
                    if c.raw.data.is_empty() {
                        *fig.entry("clips_without_data").or_default() += 1;
                        continue;
                    }
                    let sp = c.decode().unwrap_or_else(|e| panic!("{name} {s} {}: {e}", sys.event_name));
                    *fig.entry("clips_decoded").or_default() += 1;
                    *fig.entry("tracks_decoded").or_default() += sp.tracks() as u64;
                    let dur = (c.raw.num_frames as f32 - 1.0) * c.raw.frame_duration;
                    assert!((dur - c.raw.duration).abs() < 0.01, "{name} {s} {}: duration {} frames {}", sys.event_name, c.raw.duration, c.raw.num_frames);
                    let q = sp.sample(c.raw.duration * 0.5);
                    for (i, t) in q.iter().enumerate() {
                        assert!((t.q.iter().map(|x| x * x).sum::<f32>() - 1.0).abs() < 1e-2 && t.t.iter().all(|x| x.is_finite()), "{name} {s} {} track {i}: {t:?}", sys.event_name);
                    }
                }
            }
        }
    }
    for (k, v) in &fig {
        println!("FIG {k}={v}");
    }
}
