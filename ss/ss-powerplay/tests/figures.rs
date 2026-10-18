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

use ss_game::{clock::TICK_RATE_MAX, DisplayHost, DisplayLoop, DisplayRate};
use ss_powerplay::library::Library;
use ss_powerplay::runner::{Event, Piece, Runner};
use std::sync::Arc;

fn fnv(h: &mut u64, f: f32) {
    for b in f.to_bits().to_le_bytes() {
        *h = (*h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3);
    }
}

fn digest(h: &mut u64, pieces: &[Piece]) {
    for p in pieces {
        for v in p.placement.t.iter().chain(p.palette.iter().flat_map(|m| m.t.iter().chain(m.rot.iter().flatten()))) {
            fnv(h, *v);
        }
    }
}

struct Host<'a> {
    runner: Runner,
    limit: u64,
    hash: u64,
    starts: usize,
    _p: std::marker::PhantomData<&'a ()>,
}

impl DisplayHost for Host<'_> {
    fn sleep_ms(&mut self, _: u32) {}
    fn pump(&mut self) {}
    fn update(&mut self, ticks: u32) {
        for _ in 0..ticks {
            if self.runner.ticks >= self.limit {
                return;
            }
            let (ev, pieces) = self.runner.tick();
            self.starts += ev.iter().filter(|e| matches!(e, Event::Start { .. })).count();
            digest(&mut self.hash, &pieces);
        }
    }
    fn render(&mut self, _: f32) {}
}

/// Powerplays of the three levels with the most animated models: counts, final state and the digest of every tick, at several display rates.
#[test]
fn timelines_are_deterministic_across_display_rates() {
    let data = data_or_skip!();
    let pp = common::powerplays(&data);
    let res = common::resident(&data);
    for (name, main, _st, stream) in common::levels(&data).iter().filter(|l| l.0 == "downtown") {
        let a = LevelArchives { name, main, stream, powerplays: pp.iter().map(|x| x as &dyn ArkSource).collect(), resident: Some(&res) };
        let lib = Arc::new(Library::build(&a, 'a').unwrap());
        for key in ["pa01_collapsing_building", "pp10_pier_explode", "pp18_timesquare"] {
            let def = lib.defs.iter().position(|d| d.name.to_lowercase().contains(key)).unwrap();
            let mut results = Vec::new();
            for (rate, hz) in [(DisplayRate::Hz30, 30.0f32), (DisplayRate::Hz60, 60.0), (DisplayRate::Hz60, 144.0), (DisplayRate::Hz240, 240.0), (DisplayRate::Uncapped, 1000.0)] {
                let mut r = Runner::new(lib.clone());
                r.start(def, &[]);
                let mut host = Host { runner: r, limit: 60 * 20, hash: 0xcbf2_9ce4_8422_2325, starts: 0, _p: Default::default() };
                let mut lp = DisplayLoop::new(rate);
                while host.runner.ticks < host.limit {
                    lp.frame(1.0 / hz, TICK_RATE_MAX, &mut host);
                }
                results.push((host.hash, host.starts));
            }
            assert!(results.windows(2).all(|w| w[0] == w[1]), "{key}: {results:?}");
            println!("FIG determinism.{key}.digest={:016x}", results[0].0);
            println!("FIG determinism.{key}.starts={}", results[0].1);
        }
    }
}

/// What a powerplay does when run for 20 s on the fixed step: entries started by kind, animated models, bones that move, the last tick with a
/// visible piece and the final transform of a reference bone.
#[test]
fn evaluation_figures() {
    use std::collections::BTreeMap;
    let data = data_or_skip!();
    let pp = common::powerplays(&data);
    let res = common::resident(&data);
    for (name, main, _st, stream) in common::levels(&data).iter().filter(|l| l.0 == "downtown") {
        let a = LevelArchives { name, main, stream, powerplays: pp.iter().map(|x| x as &dyn ArkSource).collect(), resident: Some(&res) };
        let lib = Arc::new(Library::build(&a, 'a').unwrap());
        println!("FIG library.a.definitions={}", lib.defs.len());
        println!("FIG library.a.timelines={}", lib.timelines.len());
        println!("FIG library.a.missing_timelines={}", lib.missing.len());
        println!("FIG library.a.triggers={}", lib.triggers.len());
        println!("FIG library.a.trigger_phantoms={}", lib.parts.triggers.len());
        println!("FIG library.a.areas={}", lib.parts.areas.len());
        for key in ["pa01_collapsing_building", "pp10_pier_explode", "pp18_timesquare"] {
            let def = lib.defs.iter().position(|d| d.name.to_lowercase().contains(key)).unwrap();
            let mut r = Runner::new(lib.clone());
            r.start(def, &[]);
            let mut kinds: BTreeMap<i32, usize> = BTreeMap::new();
            let (mut first, mut last_pose): (BTreeMap<String, Vec<ss_powerplay::pose::Affine>>, BTreeMap<String, Vec<ss_powerplay::pose::Affine>>) = Default::default();
            let mut last_visible = 0;
            for _ in 0..60 * 20 {
                let (ev, pieces) = r.tick();
                for e in &ev {
                    if let Event::Start { kind, .. } = e {
                        *kinds.entry(*kind).or_default() += 1;
                    }
                }
                if pieces.iter().any(|p| p.visible && !p.model.contains("/post/")) {
                    last_visible = r.ticks;
                }
                for p in pieces.iter().filter(|p| !p.palette.is_empty()) {
                    first.entry(p.model.clone()).or_insert_with(|| p.palette.clone());
                    last_pose.insert(p.model.clone(), p.palette.clone());
                }
            }
            let moving: usize = first.iter().map(|(m, f)| f.iter().zip(&last_pose[m]).filter(|(a, b)| (0..3).any(|i| (a.t[i] - b.t[i]).abs() > 1e-3)).count()).sum();
            let (m0, l0) = last_pose.iter().next().unwrap();
            println!("FIG eval.{key}.starts_by_kind={kinds:?}");
            println!("FIG eval.{key}.animated_models={}", first.len());
            println!("FIG eval.{key}.bones_moving={moving}");
            println!("FIG eval.{key}.last_pose_tick={last_visible}");
            println!("FIG eval.{key}.final_bone1.{m0}={:.3?}", l0[1.min(l0.len() - 1)].t);
        }
    }
}
