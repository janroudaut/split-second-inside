//! The shipped collision, scrape and landing events of `resident.ark` played by the director (docs/42 section 7), rendered offline to
//! `out/audio-events/*.wav` for numerical analysis (`specs/checks/check_audio_events.py`). Nothing is played on a speaker.
mod common;
use ss_audio::feed::{Feed, Impact, ImpactKind};
use ss_audio::game::{GameAudio, Sfx, SoundSet};
use ss_audio::music::Music;
use ss_audio::wav::wav_bytes;
use ss_sandbox::audio::{event_bank, EVENT_PROJECTS};
use std::path::PathBuf;

const RATE: u32 = 44100;

fn render(g: &mut GameAudio, f: &Feed, ticks: usize, out: &mut Vec<f32>) {
    let mut buf = vec![0.0f32; 2 * (RATE as usize / 60)];
    for _ in 0..ticks {
        g.update(f);
        g.mixer.lock().unwrap().render(&mut buf);
        out.extend_from_slice(&buf);
    }
}

fn hit(kind: ImpactKind, strength: f32, slip: f32) -> Feed {
    Feed { impacts: vec![Impact { kind, strength, slip, pan: 0.0 }], ..Feed::default() }
}

fn save(name: &str, samples: &[f32]) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../out/audio-events");
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join(format!("{name}.wav"));
    std::fs::write(&p, wav_bytes(samples, 2, RATE)).unwrap();
    p
}

/// Writes the log of the director as `FIG events.log.<name>=<json lines>` and the clips it used as raw `f32` files, for the offline check.
fn dump(name: &str, g: &GameAudio, bank: &mut ss_audio::events::EventBank) {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../out/audio-events/src");
    std::fs::create_dir_all(&dir).unwrap();
    let log = g.event_log.as_ref().unwrap();
    let mut used = std::collections::BTreeSet::new();
    let mut lines = Vec::new();
    for e in log {
        let shots: Vec<String> = e.shots.iter().map(|(b, i, f, g, p, pan)| format!(r#"["{b}",{i},"{f}",{g},{p},{pan}]"#)).collect();
        used.extend(e.shots.iter().map(|s| (s.0.clone(), s.1, s.2.clone())));
        lines.push(format!(r#"{{"tick":{},"path":"{}","size":{},"shots":[{}]}}"#, e.tick, e.path, e.size, shots.join(",")));
    }
    println!("FIG events.log.{name}=[{}]", lines.join(",\n"));
    for (b, i, f) in used {
        let w = ss_audio::fevplay::WaveRef { weight: 1, bank: b.clone(), index: i, file: f };
        let c = bank.clip(&w).unwrap();
        let bytes: Vec<u8> = c.data.iter().flat_map(|x| x.to_le_bytes()).collect();
        std::fs::write(dir.join(format!("{b}_{i}.f32")), bytes).unwrap();
        println!("FIG events.clip.{b}_{i}=rate {} channels {} frames {} loop {:?}", c.rate, c.channels, c.frames(), c.loop_frames);
    }
}

fn director() -> Option<GameAudio> {
    let data = common::game_data()?;
    let resident = common::resident(&data);
    let (bank, notes) = event_bank(&resident);
    assert!(notes.is_empty(), "{notes:?}");
    assert_eq!(bank.projects().len(), EVENT_PROJECTS.len());
    let mut sounds = SoundSet::stand_ins(RATE);
    for k in [Sfx::Engine, Sfx::Wind, Sfx::Skid, Sfx::Ambience] {
        sounds.sounds.remove(&k);
    }
    let mut g = GameAudio::new(RATE, sounds, Music::default());
    g.use_event_bank(bank);
    g.event_log = Some(Vec::new());
    Some(g)
}

#[test]
fn collision_events_play_the_collision_bank_by_size() {
    let Some(mut g) = director() else { return eprintln!("game data absent: skipped") };
    let mut out = Vec::new();
    // closing speeds in m/s: sizes 0.056 x v for the environment (3.0 x 0.018645), 0.065 x v for cars, 0.0075 x v for objects
    let speeds = [1.5f32, 2.5, 4.0, 6.0, 9.0, 13.0, 18.0, 30.0];
    for (k, v) in speeds.iter().enumerate() {
        render(&mut g, &hit(ImpactKind::Hit, *v, 0.0), 1, &mut out);
        render(&mut g, &Feed::default(), 89, &mut out);
        println!("FIG events.env_hit_{k}={v}");
    }
    save("collision_env_sweep", &out);
    println!("FIG events.sweep_start.car={}", g.stats.updates);
    let mut cars = Vec::new();
    for v in [1.0f32, 3.0, 8.0, 20.0] {
        render(&mut g, &hit(ImpactKind::CarHit, v, 0.0), 1, &mut cars);
        render(&mut g, &Feed::default(), 89, &mut cars);
    }
    save("collision_car_sweep", &cars);
    println!("FIG events.sweep_start.object={}", g.stats.updates);
    let mut objs = Vec::new();
    for v in [5.0f32, 14.0, 25.0, 40.0] {
        render(&mut g, &hit(ImpactKind::ObjectHit, v, 0.0), 1, &mut objs);
        render(&mut g, &Feed::default(), 89, &mut objs);
    }
    save("collision_object_sweep", &objs);
    let mut fresh = event_bank(&common::resident(&common::game_data().unwrap())).0;
    dump("collision", &g, &mut fresh);
    println!("FIG events.collision_played={:?}", g.stats.played);
    let p = &g.stats.played;
    // 1.5 m/s is under the 1.79 m/s threshold; the others each start one `Generic` event (90 ticks apart: the recordings end before the next hit)
    assert_eq!(p["event_generic"], 7);
    assert_eq!(p["event_carhit"], 3, "1.0 m/s is under the 1.53 m/s threshold");
    assert_eq!(p["event_objecthit"], 3, "objects need 13.4 m/s: 14, 25 and 40 pass, 5 does not");
    assert!(g.event_bank().unwrap().misses.is_empty(), "{:?}", g.event_bank().unwrap().misses);
}

#[test]
fn scrape_loop_follows_the_slip_and_fades_out() {
    let Some(mut g) = director() else { return eprintln!("game data absent: skipped") };
    let mut out = Vec::new();
    render(&mut g, &Feed::default(), 30, &mut out);
    // constant tangential speed of 14 m/s for 2 s (a closing speed under the collision threshold), then free air for 1.5 s
    render(&mut g, &hit(ImpactKind::Hit, 0.5, 14.0), 120, &mut out);
    let during = out.len();
    render(&mut g, &Feed::default(), 90, &mut out);
    save("scrape", &out);
    let mut fresh = event_bank(&common::resident(&common::game_data().unwrap())).0;
    dump("scrape", &g, &mut fresh);
    println!("FIG events.scrape_split={during} total={}", out.len());
    assert!(g.stats.played.get("event_generic").is_none(), "no collision event under the threshold");
}

#[test]
fn landing_events_follow_air_time_and_fall_height() {
    let Some(mut g) = director() else { return eprintln!("game data absent: skipped") };
    let mut out = Vec::new();
    for (k, (secs, drop)) in [(0.4f32, 1.0f32), (1.0, 5.0), (1.6, 12.0)].into_iter().enumerate() {
        let n = (secs * 60.0) as usize;
        for i in 0..n {
            let f = Feed { wheels_down: 0, car_pos: [0.0, 20.0 - drop * i as f32 / n as f32, 0.0], ..Feed::default() };
            render(&mut g, &f, 1, &mut out);
        }
        render(&mut g, &Feed { car_pos: [0.0, 20.0 - drop, 0.0], ..Feed::default() }, 150, &mut out);
        println!("FIG events.landing_{k}=air {secs} s fall {drop} m");
    }
    save("landing", &out);
    let mut fresh = event_bank(&common::resident(&common::game_data().unwrap())).0;
    dump("landing", &g, &mut fresh);
    println!("FIG events.landing_played={:?}", g.stats.played);
    assert_eq!(g.stats.played["event_landimpact"], 3);
    assert_eq!(g.stats.played["event_player_land"], 2, "the LFE event needs size above 0.75");
}

#[test]
fn events_pick_the_recordings_the_data_names() {
    let Some(data) = common::game_data() else { return eprintln!("game data absent: skipped") };
    let resident = common::resident(&data);
    let (mut bank, notes) = event_bank(&resident);
    assert!(notes.is_empty(), "{notes:?}");
    for (path, param, sizes) in [
        ("Collision/Generic/Generic", "size", vec![0.05f32, 0.2, 0.4, 0.6, 0.8, 1.0]),
        ("Collision/Generic/CarHit", "size", vec![0.1, 0.4, 0.8]),
        ("Collision/Generic/ObjectHit", "size", vec![0.1, 0.5, 1.0]),
        ("Surface/Landing/LandImpact", "size", vec![0.2, 0.6, 1.0]),
        ("Scrapes/Looping/Sparks", "Scrape", vec![0.1, 0.5, 1.0]),
    ] {
        for v in sizes {
            let shots: Vec<String> = bank.start(path, &[(param, v)]).iter().map(|(s, c)| format!("{}:{:.3}:{:.3}", s.wave.file, s.gain, c.data.iter().fold(0.0f32, |a, x| a.max(x.abs())))).collect();
            println!("FIG events.shots.{path}.{v}={shots:?}");
        }
    }
    assert!(bank.misses.is_empty(), "{:?}", bank.misses);
}
