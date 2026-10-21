//! The crash machine and the respot of the human outside Survival (docs/51 section 6.18). Skipped without the game folder.
mod common;
use ss_assets::ark::ArkSource;
use ss_sandbox::ai::AiOptions;
use ss_sandbox::{Archives, Options, Sim};

fn with<R>(level: &str, f: impl FnOnce(&Archives) -> R) -> Option<R> {
    let data = common::game_data()?;
    let resident = common::resident(&data);
    let (_, main, statics, stream) = common::levels(&data).into_iter().find(|l| l.0 == level)?;
    let a = Archives { resident: &resident as &dyn ArkSource, main: &main, statics: &statics, stream: &stream };
    Some(f(&a))
}

fn race(level: &str, wrecks: bool) -> Options {
    Options { level: level.into(), subtrack: 'a', race: true, ai: Some(AiOptions { count: 7, drive_player: true, ..AiOptions::default() }), wrecks, ai_wrecks: wrecks, ..Options::default() }
}

#[test]
fn a_human_wreck_on_a_race_track_is_held_then_respotted_on_the_lane_at_the_rolling_start_speed() {
    use ss_modes::wreck::{camera, rider};
    for (level, sub) in [("downtown", 'a'), ("docks", 'b')] {
        let Some(()) = with(level, |a| {
            let mut o = race(level, true);
            o.subtrack = sub;
            o.ai = None;
            let mut sim = Sim::new(a, &o).unwrap();
            assert!(sim.wrecks.is_some());
            let drive = ss_driving::car::Controls { throttle: 1.0, ..Default::default() };
            let (mut crash_t, mut perform_t, mut back_t) = (0u32, 0u32, 0u32);
            let (mut crash_d, mut back_d) = (ss_physics::V3::ZERO, ss_physics::V3::ZERO);
            let mut after = None;
            for t in 1..60 * 90u32 {
                let tick = sim.tick(&drive);
                let wr = sim.wrecks.as_ref().unwrap();
                let st = wr.wreck.rider.state;
                if st == rider::CRASHING && crash_t == 0 {
                    crash_t = t;
                    crash_d = tick.origin;
                }
                if st == rider::PERFORM_RESPOT && perform_t == 0 {
                    perform_t = t;
                }
                if perform_t > 0 && st == rider::ON_TRACK && back_t == 0 {
                    back_t = t;
                    back_d = tick.origin;
                    let lane = &wr.lane;
                    let p = [tick.origin.x, tick.origin.y, tick.origin.z];
                    let (near, _) = lane.search(p, 10.0, 1.5, true);
                    after = Some((tick.report.speed_mph, near, wr.respots, wr.wreck.camera.mode));
                }
                if back_t > 0 && t > back_t + 120 {
                    break;
                }
            }
            let (mph, near, respots, cam) = after.unwrap_or_else(|| panic!("{level}: no respot: crash {crash_t}, perform {perform_t}"));
            eprintln!("FIG g35.{level}.crash_tick={crash_t} perform_tick={perform_t} back_tick={back_t} mph={mph:.1} link={near:?} respots={respots} camera={cam} from_the_crash_m={:.1}", (crash_d - back_d).len());
            assert!(crash_t > 0 && perform_t > crash_t && back_t > perform_t);
            assert!(near.is_some(), "the car is back on the lane");
            assert!((mph - 70.0).abs() < 8.0, "rolling start speed {mph}");
            assert_eq!(respots, 1);
            assert_eq!(cam, camera::PLAYER);
        }) else {
            return eprintln!("game data absent: skipped");
        };
    }
}

/// The human drives alone: with the 7 AI cars the two runs differ in the AI cars from the first ticks (their callback is on in one run, docs/44 section 5f), and the human's pose then
/// differs from tick 1563 on downtown with no contact of its own (the nearest AI car 38 m away); alone it stays identical up to its first wall contact (2452).
#[test]
fn the_crash_machine_changes_nothing_until_a_car_is_wrecked() {
    for level in ["downtown", "docks", "graveyard"] {
        let Some((n, wreck_at)) = with(level, |a| {
            let alone = |wrecks| Options { ai: Some(AiOptions { count: 0, drive_player: true, ..AiOptions::default() }), ..race(level, wrecks) };
            let (mut off, mut on) = (Sim::new(a, &alone(false)).unwrap(), Sim::new(a, &alone(true)).unwrap());
            let c = ss_driving::car::Controls::default();
            let mut wreck_at = None;
            let mut n = 0u32;
            let mut touched = false;
            for t in 0..60 * 45u32 {
                let (x, y) = (off.tick(&c), on.tick(&c));
                if on.car.sim.f.state != ss_vehicle::sim::NORMAL_STATE {
                    wreck_at = Some(t);
                    break;
                }
                if (x.origin, x.rot) != (y.origin, y.rot) {
                    eprintln!("DIVERGE {level} tick {t}: world_hit={} car_hit={} touched_before={}", on.car.sim.f.world_hit, on.car.sim.f.car_hit, touched);
                    break;
                }
                touched |= on.car.sim.f.world_hit || on.car.sim.f.car_hit;
                n += 1;
            }
            (n, wreck_at)
        }) else {
            return eprintln!("game data absent: skipped");
        };
        eprintln!("FIG g35.{level}.identical_ticks={n} first_wreck={wreck_at:?}");
        assert!(n >= 1800, "{level}: only {n} ticks compared");
    }
}

/// The AI cars of a race with the crash machine on: a wreck holds the car for the AI wreck time (2 s), then 0.5 s in the respot state, and the car comes back on the lane at the
/// speed of the AI rule of `0x439400` (docs/51 section 6.19: at most the car's top speed, 100 mph, and what the curvature of the lane allows). The stuck test of docs/44 fires
/// less often than without the machine.
#[test]
fn ai_cars_that_wreck_are_respotted_on_the_lane() {
    use ss_modes::wreck::rider;
    let (mut respots, mut crashes, mut stucks, mut speeds) = (0u32, Vec::new(), [0u32; 2], Vec::new());
    for level in ["downtown", "docks", "graveyard", "powerplant"] {
        let Some(()) = with(level, |a| {
            let mut stuck = [0u32; 2];
            for (k, wrecks) in [false, true].into_iter().enumerate() {
                let mut sim = Sim::new(a, &race(level, wrecks)).unwrap();
                let c = ss_driving::car::Controls::default();
                let mut since = [(rider::ON_TRACK, 0u32); 7];
                for t in 0..60 * 120u32 {
                    sim.tick(&c);
                    if !wrecks {
                        continue;
                    }
                    let (wr, ai) = (sim.wrecks.as_ref().unwrap(), sim.ai.as_ref().unwrap());
                    for (i, car) in ai.cars.iter().enumerate() {
                        let w = car.wreck.as_ref().unwrap();
                        if w.rider.state != since[i].0 {
                            if since[i].0 == rider::CRASHING {
                                crashes.push((t - since[i].1) as f32 / 60.0);
                            }
                            if since[i].0 == rider::PERFORM_RESPOT {
                                let o = car.car.origin(&sim.level.world);
                                let mph = sim.level.world.body(car.car.body).lin_vel.len() * 2.236_936_3;
                                let on_lane = wr.lane.search([o.x, o.y, o.z], 10.0, 1.5, true);
                                assert!(on_lane.0.or(on_lane.1).is_some(), "{level}: car {i} is off the lane after its respot");
                                assert!(mph < 105.0, "{level}: car {i} respotted at {mph:.0} mph");
                                speeds.push(mph);
                                respots += 1;
                            }
                            since[i] = (w.rider.state, t);
                        }
                    }
                }
                stuck[k] = sim.ai.as_ref().unwrap().cars.iter().map(|c| c.pilot.respawns).sum();
            }
            stucks[0] += stuck[0];
            stucks[1] += stuck[1];
            eprintln!("FIG g35.ai.{level}.stuck_respawns_without={} with={}", stuck[0], stuck[1]);
        }) else {
            return eprintln!("game data absent: skipped");
        };
    }
    let mean = crashes.iter().sum::<f32>() / crashes.len().max(1) as f32;
    eprintln!("FIG g35.ai.respots={respots} wrecks={} mean_wreck_s={mean:.2} stuck_total_without={} with={} respot_mph_min={:.0} max={:.0}", crashes.len(), stucks[0], stucks[1], speeds.iter().cloned().fold(f32::MAX, f32::min), speeds.iter().cloned().fold(0.0, f32::max));
    assert!(stucks[1] < stucks[0], "the crash machine takes over some of the stuck cases: {stucks:?}");
    assert!(respots >= 5, "{respots} AI respots in four races");
    assert!(speeds.iter().any(|&v| (v - 70.0).abs() > 12.0), "the curvature of the lane lowers some respots below the human's 70 mph: {speeds:?}");
    assert!((mean - 2.0).abs() < 0.15, "the AI wreck time is 2 s: {mean}");
}

#[test]
fn the_human_wreck_and_respot_are_drawn_offscreen_on_a_race_track() {
    let Some(data) = common::game_data() else { return eprintln!("game data absent: skipped") };
    let instance = wgpu::Instance::default();
    let Ok(adapter) = pollster::block_on(instance.request_adapter(&Default::default())) else { return eprintln!("no adapter: skipped") };
    let required_features = adapter.features() & (wgpu::Features::TEXTURE_COMPRESSION_BC | wgpu::Features::FLOAT32_FILTERABLE);
    let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor { required_features, ..Default::default() })).unwrap();
    let resident = common::resident(&data);
    let (_, main, statics, stream) = common::levels(&data).into_iter().find(|l| l.0 == "downtown").unwrap();
    let a = Archives { resident: &resident as &dyn ArkSource, main: &main, statics: &statics, stream: &stream };
    let o = Options { level: "downtown".into(), subtrack: 'a', race: true, wrecks: true, ..Options::default() };
    let script = ss_sandbox::replay::Script::parse("0:0,1,0").unwrap();
    let cfg = ss_sandbox::offscreen::Config { size: (1280, 720), frames: 1900, from: 1540, every: 40, hud: true, ..Default::default() };
    let out = pollster::block_on(ss_sandbox::offscreen::run(&device, &queue, &a, &o, &script, &cfg)).unwrap();
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../out/g35-wreck");
    std::fs::create_dir_all(&dir).unwrap();
    for s in &out.shots {
        std::fs::write(dir.join(format!("frame_{:04}.png", s.frame)), &s.png).unwrap();
    }
    println!("FIG g35.frames.shots={} frames={:?} lit_min={:.2}", out.shots.len(), out.shots.iter().map(|s| s.frame).collect::<Vec<_>>(), out.shots.iter().map(|s| s.lit).fold(1.0, f32::min));
    assert!(out.shots.len() >= 8 && out.shots.iter().all(|s| s.lit > 0.2));
}

/// The same wreck and respot in an Elimination event (the human is not the first eliminated: it drives the whole time) and a Time Trial: the files that carry the mode
/// (`gamelogic/gamemodes/<mode>.params`) give the same 3 s wreck time and 70 mph.
#[test]
fn the_wreck_and_respot_work_in_an_elimination_and_a_time_trial() {
    use ss_modes::wreck::rider;
    for (mode, ai) in [("Elimination", Some(AiOptions { count: 7, ..AiOptions::default() })), ("TimeTrial", None)] {
        let Some(()) = with("downtown", |a| {
            let o = Options { level: "downtown".into(), subtrack: 'a', race: true, ai, game_mode: Some(mode.into()), time_trial: (mode == "TimeTrial").then_some([0.0, 60.0, 70.0, 80.0, 90.0, 100.0, 110.0, 120.0]), wrecks: true, ai_wrecks: true, ..Options::default() };
            let mut sim = Sim::new(a, &o).unwrap();
            let drive = ss_driving::car::Controls { throttle: 1.0, ..Default::default() };
            let (mut crash_t, mut back_t, mut mph) = (0u32, 0u32, 0.0f32);
            for t in 1..60 * 60u32 {
                let tick = sim.tick(&drive);
                let st = sim.wrecks.as_ref().unwrap().wreck.rider.state;
                if st == rider::CRASHING && crash_t == 0 {
                    crash_t = t;
                }
                if back_t > 0 {
                    mph = tick.report.speed_mph;
                    break;
                }
                if crash_t > 0 && sim.wrecks.as_ref().unwrap().respots == 1 {
                    back_t = t;
                }
            }
            eprintln!("FIG g35.{mode}.crash_tick={crash_t} back_tick={back_t} mph={mph:.1} wreck_time_s={}", sim.wrecks.as_ref().unwrap().wreck.times.human);
            assert!(crash_t > 0 && back_t > crash_t + 180, "{mode}: crash {crash_t} back {back_t}");
            assert!((mph - 70.0).abs() < 8.0, "{mode}: {mph}");
        }) else {
            return eprintln!("game data absent: skipped");
        };
    }
}
