//! The wreck and respot of a Survival event on the real sim (docs/51 section 6.16): the crash machine of the car is what wrecks it, the crash camera holds it, the
//! respot puts it 80 m behind the truck the pass rule expects next, moving at the post-crash rolling start speed. Skipped without the game folder or a GPU adapter.
mod common;
use ss_assets::ark::ArkSource;
use ss_driving::car::Controls;
use ss_modes::wreck::{camera, rider};
use ss_sandbox::{Archives, Options, Sim};

fn options(level: &str) -> Options {
    Options {
        level: level.into(),
        subtrack: 'a',
        race: true,
        laps: 42,
        game_mode: Some("Nemesis".into()),
        survival: Some([0.0, 90_000.0, 80_000.0, 70_000.0, 60_000.0, 50_000.0, 40_000.0, 30_000.0]),
        ..Options::default()
    }
}

#[derive(Debug, Default, Clone, Copy)]
struct Chain {
    crash: u32,
    camera_hold: u32,
    camera_wait: u32,
    started: u32,
    perform: u32,
    back: u32,
}

#[test]
fn a_wreck_is_held_by_the_crash_camera_and_respotted_behind_the_next_truck_at_the_rolling_start_speed() {
    let data = data_or_skip!();
    let resident = common::resident(&data);
    let (_, main, statics, stream) = common::levels(&data).into_iter().find(|l| l.0 == "nem_storm").unwrap();
    let a = Archives { resident: &resident as &dyn ArkSource, main: &main, statics: &statics, stream: &stream };
    let mut sim = Sim::new(&a, &options("nem_storm")).unwrap();
    let drive = Controls { throttle: 1.0, ..Controls::default() };
    let (mut c, mut last) = (Chain::default(), (rider::ON_TRACK, camera::PLAYER));
    let (mut target, mut at_back, mut crash_state) = (None, None, 0);
    for t in 1..60 * 60u32 {
        let tick = sim.tick(&drive);
        let sv = sim.survival.as_ref().unwrap();
        let cur = (sv.state(), sv.camera_mode());
        if cur != last {
            match cur {
                (rider::CRASHING, camera::PLAYER) | (rider::CRASHING, camera::NEW_CRASH) if c.crash == 0 => {
                    c.crash = t;
                    crash_state = sim.car.sim.f.state;
                }
                (_, camera::WAIT_FOR_RESPOT) if c.camera_wait == 0 => c.camera_wait = t,
                (rider::CRASHED_RACING, _) if c.started == 0 => {
                    c.started = t;
                    target = sv.target();
                }
                (rider::PERFORM_RESPOT, _) if c.perform == 0 => c.perform = t,
                (rider::ON_TRACK, _) if c.perform != 0 && c.back == 0 => {
                    c.back = t;
                    let (race, track, run) = (sim.race.as_ref().unwrap(), sim.track.as_ref().unwrap(), sv.run.as_ref().unwrap());
                    let n = run.convoy.trucks.len() as i32;
                    let next = run.convoy.trucks[((run.convoy.last + 1).rem_euclid(n)) as usize].s;
                    at_back = Some((tick.report.speed_mph, race.distance(track).rem_euclid(track.circuit), next));
                }
                _ => {}
            }
            if cur.1 == camera::NEW_CRASH && c.camera_hold == 0 {
                c.camera_hold = t;
            }
            last = cur;
        }
        if c.back != 0 {
            break;
        }
    }
    assert!(c.crash > 0 && c.perform > 0 && c.back > c.perform, "{c:?}");
    assert_ne!(crash_state, ss_vehicle::sim::NORMAL_STATE, "a crash state of the machine begins the wreck");
    let secs = |a: u32, b: u32| (b - a) as f32 / 60.0;
    let held = secs(c.camera_hold, c.camera_wait);
    assert!((held - ss_modes::wreck::CRASH_CAMERA_MAX_S).abs() < 0.1, "the crash camera runs its 3 s: {held}");
    assert_eq!(c.started, c.camera_wait + 1, "the respot starts on the update after the camera hands over");
    assert!((secs(c.started, c.perform) - 0.5).abs() < 0.04, "state 2 lasts 0.5 s: {}", secs(c.started, c.perform));
    assert_eq!(c.back, c.perform + 1, "PERFORM_RESPOT lasts one update");
    let (mph, s, next) = at_back.unwrap();
    let (target_s, speed) = target.unwrap();
    assert!((mph - 70.0).abs() < 1.5, "the post-crash rolling start speed: {mph}");
    assert!((speed - 70.0 * ss_modes::wreck::MPH).abs() < 1e-3);
    let gap = (next - target_s).rem_euclid(sim.track.as_ref().unwrap().circuit);
    let node_spacing = sim.track.as_ref().unwrap().circuit / sim.track.as_ref().unwrap().nodes.len() as f32;
    assert!((target_s - s).abs() < node_spacing, "the car stands at the target of the respot (progress is read at the track nodes): {s} vs {target_s}");
    assert!((75.0..110.0).contains(&gap), "about 80 m behind the next truck: {gap}");
    println!(
        "FIG wreck.crash_state={crash_state} wreck.crash_tick={} wreck.camera_hold_s={held:.2} wreck.respot_after_s={:.2} wreck.perform_after_s={:.2} wreck.mph={mph:.1} wreck.gap_to_truck_m={gap:.1}",
        c.crash,
        secs(c.crash, c.started),
        secs(c.started, c.perform)
    );
}

#[test]
fn the_wreck_chain_is_drawn_offscreen_with_the_hud() {
    let data = data_or_skip!();
    let instance = wgpu::Instance::default();
    let Ok(adapter) = pollster::block_on(instance.request_adapter(&Default::default())) else { return eprintln!("no adapter: skipped") };
    let required_features = adapter.features() & (wgpu::Features::TEXTURE_COMPRESSION_BC | wgpu::Features::FLOAT32_FILTERABLE);
    let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor { required_features, ..Default::default() })).unwrap();
    let resident = common::resident(&data);
    let (_, main, statics, stream) = common::levels(&data).into_iter().find(|l| l.0 == "nem_storm").unwrap();
    let a = Archives { resident: &resident as &dyn ArkSource, main: &main, statics: &statics, stream: &stream };
    let script = ss_sandbox::replay::Script::parse("0:0,1,0").unwrap();
    let cfg = ss_sandbox::offscreen::Config { size: (1280, 720), frames: 1700, from: 1380, every: 55, hud: true, ..Default::default() };
    let out = pollster::block_on(ss_sandbox::offscreen::run(&device, &queue, &a, &options("nem_storm"), &script, &cfg)).unwrap();
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../out/survival-wreck");
    std::fs::create_dir_all(&dir).unwrap();
    for s in &out.shots {
        std::fs::write(dir.join(format!("frame_{:04}.png", s.frame)), &s.png).unwrap();
    }
    println!("FIG wreck_frames.shots={} wreck_frames.frames={:?}", out.shots.len(), out.shots.iter().map(|s| s.frame).collect::<Vec<_>>());
    assert!(out.shots.len() >= 5 && out.shots.iter().all(|s| s.lit > 0.2));
}

/// How often the autopilot wrecks on its own (barrels off: they wreck it, see tests/barrels.rs) once the crash machine runs: the crash flag, the causes by crash state, the time of each respot.
#[test]
fn the_autopilot_wrecks_on_its_own_only_now_and_then() {
    let data = data_or_skip!();
    let resident = common::resident(&data);
    for level in ["nem_downtown", "nem_storm"] {
        let (_, main, statics, stream) = common::levels(&data).into_iter().find(|l| l.0 == level).unwrap();
        let a = Archives { resident: &resident as &dyn ArkSource, main: &main, statics: &statics, stream: &stream };
        let o = Options { ai: Some(ss_sandbox::ai::AiOptions { count: 0, drive_player: true, ..Default::default() }), ..options(level) };
        let mut sim = Sim::new(&a, &o).unwrap();
        sim.survival.as_mut().unwrap().barrels_enabled = false;
        let (mut wrecks, mut last, mut states) = (0u32, rider::ON_TRACK, Vec::new());
        let mut first_at = None;
        for t in 0..60 * 120u32 {
            sim.tick(&Controls::default());
            let sv = sim.survival.as_ref().unwrap();
            if sv.state() == rider::CRASHING && last != rider::CRASHING {
                wrecks += 1;
                states.push(sim.car.sim.f.state);
                first_at.get_or_insert(t);
            }
            last = sv.state();
        }
        println!("FIG autopilot_wrecks.{level}={wrecks} autopilot_wrecks.{level}_first_tick={first_at:?} autopilot_wrecks.{level}_states={states:?}");
        assert!(wrecks <= 2, "{level}: {wrecks}");
    }
}
