//! Race state and rewind on a real level (skipped without the game folder): countdown, lap line, respawn, replay of the last seconds.
mod common;
use ss_assets::ark::ArkSource;
use ss_driving::car::Controls;
use ss_game::DisplayRate;
use ss_sandbox::race::{Phase, COUNTDOWN_TICKS};
use ss_sandbox::replay::{run_race, Script, Segment};
use ss_sandbox::rewind::capture;
use ss_sandbox::{Archives, Buttons, Options, Sim};

fn sim() -> Option<Sim> {
    let opt = Options { race: true, ..Options::default() };
    let data = common::game_data()?;
    let resident = common::resident(&data);
    let (_, main, statics, stream) = common::levels(&data).into_iter().find(|l| l.0 == opt.level)?;
    let a = Archives { resident: &resident as &dyn ArkSource, main: &main, statics: &statics, stream: &stream };
    Some(Sim::new(&a, &opt).unwrap())
}

const GAS: Controls = Controls { steer: 0.0, throttle: 1.0, brake: 0.0, handbrake: false };

macro_rules! sim_or_skip {
    () => {
        match sim() {
            Some(s) => s,
            None => return eprintln!("game data absent: skipped"),
        }
    };
}

#[test]
fn the_countdown_holds_the_car_then_the_go_releases_it() {
    let mut s = sim_or_skip!();
    let mut counts = Vec::new();
    for k in 0..COUNTDOWN_TICKS + 120 {
        let t = s.tick(&GAS);
        let speed = t.report.forward_mph;
        if k % 60 == 0 && k < COUNTDOWN_TICKS as u64 as u32 {
            counts.push(s.hud().unwrap().countdown);
        }
        if k < COUNTDOWN_TICKS {
            assert!(speed.abs() < 2.0, "tick {k}: {speed} mph during the countdown");
        }
    }
    assert_eq!(counts, [Some(3), Some(2), Some(1)]);
    let h = s.hud().unwrap();
    println!("FIG race.mph_two_seconds_after_go={:.1}", s.tick(&GAS).report.forward_mph);
    assert_eq!((s.race.as_ref().unwrap().phase, h.go, h.countdown), (Phase::Racing, false, None));
    assert!(s.tick(&GAS).report.forward_mph > 10.0, "released at the go");
}

/// Idle driver on the rolling start of the original (docs/38): returns (mph at tick 149, mph at the go, seconds from the go to a stop,
/// metres travelled along the road from the grid to the stop).
fn rolling_start(slot: usize) -> Option<(f32, f32, f32, f32)> {
    let opt = Options { race: true, flying_start: true, slot, ..Options::default() };
    let data = common::game_data()?;
    let resident = common::resident(&data);
    let (_, main, statics, stream) = common::levels(&data).into_iter().find(|l| l.0 == opt.level)?;
    let a = Archives { resident: &resident as &dyn ArkSource, main: &main, statics: &statics, stream: &stream };
    let mut s = Sim::new(&a, &opt).unwrap();
    let (start, mut before, mut at_go, mut stop) = (s.car.origin(&s.level.world), 0.0, 0.0, None);
    let (held, neutral) = (Controls { steer: -1.0, throttle: 0.0, brake: 1.0, handbrake: true }, Controls::default());
    for k in 0..1500u32 {
        let t = s.tick(if k < 300 { &held } else { &neutral });
        let mph = t.report.forward_mph;
        match k {
            149 => before = mph,
            299 => {
                at_go = mph;
                assert!(t.report.steer_angle.abs() < 1e-6, "steering held before the go must be ignored");
            }
            _ => {}
        }
        if k > 300 && mph.abs() < 0.5 && stop.is_none() {
            stop = Some(k);
        }
    }
    let end = s.car.origin(&s.level.world);
    let d = ((end.x - start.x).powi(2) + (end.z - start.z).powi(2)).sqrt();
    Some((before, at_go, (stop.expect("the car stops") - 300) as f32 / 60.0, d))
}

#[test]
fn the_rolling_start_ignores_the_driver_until_the_go_and_the_cars_roll_into_it() {
    let Some((before, at_go, stop_s, travelled)) = rolling_start(1) else { return eprintln!("game data absent: skipped") };
    let (_, _, _, from_8) = rolling_start(8).unwrap();
    println!("FIG flying.mph_before_launch={before:.2} flying.mph_at_go={at_go:.1} flying.stop_s_after_go={stop_s:.1} flying.travel_slot1_m={travelled:.1} flying.travel_slot8_m={from_8:.1}");
    assert!(before.abs() < 2.0, "{before}");
    assert!(at_go > 20.0, "{at_go}");
}

#[test]
fn the_start_line_is_crossed_ahead_of_the_grid_and_the_checkpoint_faces_the_travel_direction() {
    let mut s = sim_or_skip!();
    let t = s.track.as_ref().unwrap();
    let r = s.race.as_ref().unwrap();
    assert!(r.checkpoint == 0 && !r.crossed_start && t.nodes.len() > 100);
    for _ in 0..COUNTDOWN_TICKS + 300 {
        s.tick(&GAS);
    }
    let r = s.race.as_ref().unwrap();
    let t = s.track.as_ref().unwrap();
    println!("FIG race.progress_after_5s_m={:.0} race.circuit_m={:.0} race.nodes={}", r.progress, t.circuit, t.nodes.len());
    assert!(r.crossed_start && r.laps_done == 0, "the first crossing starts lap 1");
    assert!(r.progress > 0.0 && r.progress < 400.0, "progress {}", r.progress);
    let n = &t.nodes[r.checkpoint];
    let f = s.car.origin(&s.level.world);
    let fwd = s.level.world.body(s.car.body).tf.rot.rotate(ss_physics::v3(0.0, 0.0, 1.0));
    let d = fwd.x * n.forward[0] + fwd.y * n.forward[1] + fwd.z * n.forward[2];
    println!("FIG race.heading_dot_node_forward={d:.3} race.metres_to_checkpoint={:.1}", ((f.x - n.position[0]).powi(2) + (f.z - n.position[2]).powi(2)).sqrt());
    assert!(d > 0.8, "the node forward is the direction of travel: {d}");
}

#[test]
fn respawn_stands_the_car_still_on_the_last_checkpoint() {
    let mut s = sim_or_skip!();
    for _ in 0..COUNTDOWN_TICKS + 400 {
        s.tick(&GAS);
    }
    let (node, forward) = {
        let r = s.race.as_ref().unwrap();
        let n = &s.track.as_ref().unwrap().nodes[r.checkpoint];
        (n.position, n.forward)
    };
    let jump = s.tick_with(&GAS, Buttons { respawn: true, ..Buttons::default() });
    let at = ((jump.origin.x - node[0]).powi(2) + (jump.origin.z - node[2]).powi(2)).sqrt();
    assert!(at < 0.1 && jump.teleported, "the car stands on the node right after the respawn: {at} m");
    let mut last = None;
    for _ in 0..240 {
        last = Some(s.tick(&Controls::default()));
    }
    let t = last.unwrap();
    let d = ((t.origin.x - node[0]).powi(2) + (t.origin.z - node[2]).powi(2)).sqrt();
    let fwd = s.level.world.body(s.car.body).tf.rot.rotate(ss_physics::v3(0.0, 0.0, 1.0));
    let align = fwd.x * forward[0] + fwd.y * forward[1] + fwd.z * forward[2];
    println!("FIG race.respawn_metres={d:.2} race.respawn_mph={:.2} race.respawn_wheels={} race.respawn_heading_dot={align:.3}", t.report.speed_mph, t.report.wheels_on_ground);
    assert!(d < 6.0 && t.report.speed_mph < 2.0 && t.report.wheels_on_ground == 4 && align > 0.9);
}

fn bits(f: &ss_rewind::vehicle::VehicleFrame) -> String {
    format!("{f:?}")
}

#[test]
fn the_replay_restores_the_recorded_car_state_bit_for_bit() {
    let mut s = sim_or_skip!();
    for _ in 0..COUNTDOWN_TICKS + 240 {
        s.tick(&GAS);
    }
    let recorded = s.rewind.manager.recorded_frames();
    let history: Vec<_> = (0..recorded).map(|i| s.rewind.frame(i).unwrap()).collect();
    let present = capture(&s.level.world, &s.car);
    assert_eq!(bits(history.last().unwrap()), bits(&present), "the last recorded frame is the present state");
    let last_before = s.rewind.manager.last_frame();
    let laps_before = s.race.as_ref().unwrap().race_ticks;
    let mut restored = Vec::new();
    let mut replaying = 0;
    let mut t = s.tick_with(&GAS, Buttons { rewind: true, ..Buttons::default() });
    let mut n = 0;
    while t.replaying {
        let (i, f) = s.rewind.restored.expect("a restore on every replayed tick");
        assert_eq!(bits(&f), bits(&history[i as usize]), "frame {i} after the restore equals the recorded one");
        restored.push(i);
        replaying += 1;
        assert_eq!(s.rewind.manager.last_frame(), last_before, "the frame counter stands still while replaying");
        n += 1;
        t = s.tick(&GAS);
        assert!(n < 400);
    }
    println!("FIG rewind.replayed_ticks={replaying} rewind.first_frame={} rewind.last_frame={}", restored[0], restored[restored.len() - 1]);
    assert_eq!(replaying, 180, "3 s at 60 Hz, the clamp of an event sequence");
    assert_eq!(restored, (restored[0]..restored[0] + 180).collect::<Vec<_>>());
    assert_eq!(bits(&history[*restored.last().unwrap() as usize]), bits(&present), "the replay ends on the state it was asked at");
    assert_eq!(s.race.as_ref().unwrap().race_ticks, laps_before + 1, "the race clock stands still during the replay (+1 for the first tick after it)");
    assert!(s.rewind.hand_back_left > 0.0 && s.rewind.hand_back_left <= 0.5, "AI control for 0.5 s after the replay: {}", s.rewind.hand_back_left);
    let mut handed = 0;
    while s.rewind.hand_back_left > 0.0 {
        s.tick(&GAS);
        handed += 1;
    }
    assert!((29..=31).contains(&handed), "{handed} ticks of hand-back");
    s.tick(&GAS);
    assert!(!s.rewind.replaying());
}

#[test]
fn the_takedown_hand_back_is_two_seconds_and_the_offsets_follow_the_rule() {
    let mut r = ss_sandbox::rewind::CarRewind::default();
    r.camera_mode = 5;
    assert_eq!(r.hand_back.timer(r.camera_mode), 2.0);
    assert_eq!(r.hand_back.timer(0), 0.5);
    assert_eq!(r.request(), 0, "nothing recorded: nothing to replay");
}

#[test]
fn race_replay_with_buttons_is_identical_at_every_display_rate() {
    let Some(_) = sim() else { return eprintln!("game data absent: skipped") };
    let script = Script(vec![Segment { from: 0, controls: GAS }, Segment { from: 330, controls: Controls { steer: 0.3, ..GAS } }]);
    let press = |rewind, respawn| Buttons { rewind, respawn };
    let presses = [(330, press(true, false)), (331, press(false, false)), (580, press(false, true)), (581, press(false, false))];
    let go = |rate, hz| run_race(&mut sim().unwrap(), &script, &presses, 700, rate, hz);
    let base = go(DisplayRate::Hz60, 60.0);
    assert_eq!(base.lines().count(), 701);
    for (rate, hz) in [(DisplayRate::Hz30, 30.0), (DisplayRate::Hz60, 144.0), (DisplayRate::Hz240, 240.0), (DisplayRate::Uncapped, 1000.0)] {
        assert_eq!(base, go(rate, hz), "{rate:?} at {hz} Hz differs");
    }
    let col = |l: &str, i: usize| l.split('\t').nth(i).unwrap().parse::<f32>().unwrap();
    let rows: Vec<&str> = base.lines().skip(1).collect();
    assert_eq!(rows.iter().filter(|r| col(r, 18) == 1.0).count(), 180, "180 replayed ticks");
    assert!(rows.iter().take(179).all(|r| col(r, 15) == 0.0) && col(rows[200], 15) == 1.0, "countdown then racing");
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../out/first-lap");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("race-replay.tsv"), &base).unwrap();
}

#[test]
fn every_shipped_track_loads_with_the_start_grid_just_behind_the_lap_line() {
    use ss_level::entities::Entities;
    use ss_level::names::LevelFile;
    use ss_sandbox::archives::entry;
    use ss_level::track::parse_link_origins;
    use ss_sandbox::race::Track;
    let Some(data) = common::game_data() else { return eprintln!("game data absent: skipped") };
    let (mut tracks, mut nodes, mut z_flipped, mut as_stored, mut worst_line) = (0, 0, 0, 0, 0.0f32);
    for (name, main, statics, stream) in common::levels(&data) {
        let resident = common::resident(&data);
        let a = Archives { resident: &resident as &dyn ArkSource, main: &main, statics: &statics, stream: &stream };
        for sub in ['a', 'b', 'c', 'd'] {
            let Ok(t) = Track::load(&a, &name, sub) else { continue };
            tracks += 1;
            assert!(t.nodes.iter().all(|n| (n.forward.iter().map(|v| v * v).sum::<f32>() - 1.0).abs() < 1e-3 && (0.0..t.circuit).contains(&n.distance)), "{name}/{sub}");
            let lip = ss_level::track::parse_lip(&entry(&main, &LevelFile::TrackLip(sub).path(&name)).unwrap()).unwrap();
            for n in lip.nodes.iter().filter(|n| !n.out_links.is_empty()) {
                let end = &lip.nodes[lip.links[n.out_links[0] as usize].end_node as usize];
                let d: Vec<f32> = (0..3).map(|k| end.position[k] - n.position[k]).collect();
                let len = d.iter().map(|v| v * v).sum::<f32>().sqrt();
                if len < 1.0 {
                    continue;
                }
                let f = n.forward();
                let dot = (d[0] * f[0] + d[1] * f[1] + d[2] * f[2]) / len;
                nodes += 1;
                z_flipped += usize::from(dot < -0.5);
                as_stored += usize::from(dot > 0.5);
            }
            let at_line = t.nodes.iter().map(|n| n.distance.min(t.circuit - n.distance)).zip(&t.nodes).min_by(|a, b| {
                let d = |n: &ss_sandbox::race::TrackNode| (0..3).map(|k| (n.position[k] - t.line.position[k]).powi(2)).sum::<f32>();
                d(a.1).total_cmp(&d(b.1))
            });
            let near = at_line.unwrap().0;
            worst_line = worst_line.max(near);
            if name == "downtown" && sub == 'a' {
                let o = parse_link_origins(&entry(&main, &LevelFile::TrackLinkOrigins(sub).path(&name)).unwrap()).unwrap();
                assert_eq!(o[t.line.link as usize], 0.0, "origin 0 is the link of the lap line");
            }
            let ents = Entities::parse(&entry(&main, &LevelFile::Entities(sub).path(&name)).unwrap()).unwrap();
            let g = ents.start_grid()[0];
            let slot = g.position;
            if name != "end_sequence" {
                let fwd = g.rotation[0];
                let dot: f32 = (0..3).map(|k| fwd[k] * t.line.rows[0][k]).sum();
                assert!(dot > 0.98, "{name}/{sub}: grid forward against Row0 of the line: {dot}");
            }
            let (ahead, _) = t.line_side(slot);
            if name != "end_sequence" {
                assert!((-25.0..0.0).contains(&ahead), "{name}/{sub}: slot 1 is {ahead} m ahead of the line");
            }
        }
    }
    println!("FIG track.line_node_worst_m={worst_line:.0} track.loaded={tracks} track.nodes_checked={nodes} track.frame_forward_opposes={z_flipped} track.frame_forward_agrees={as_stored}");
    assert!(tracks >= 14 && nodes > 3000);
    assert!(worst_line < 80.0, "the node nearest to the lap line is {worst_line} m from distance 0");
}

#[test]
fn an_idle_race_session_keeps_stepping_and_posing_on_downtown() {
    let Some(data) = common::game_data() else { return eprintln!("game data absent: skipped") };
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let resident = common::resident(&data);
        let (_, main, statics, stream) = common::levels(&data).into_iter().find(|l| l.0 == "downtown").unwrap();
        let a = Archives { resident: &resident as &dyn ArkSource, main: &main, statics: &statics, stream: &stream };
        let mut s = ss_sandbox::Session::new(&a, &Options { race: true, ..Options::default() }).unwrap();
        let idle = Controls { steer: 0.0, throttle: 0.0, brake: 0.0, handbrake: false };
        for k in 0..600u32 {
            s.tick(&idle);
            if k % 60 == 0 {
                let _ = s.frame(0.5);
            }
        }
        let _ = tx.send(s.sim.ticks);
    });
    let ticks = rx.recv_timeout(std::time::Duration::from_secs(240)).expect("the idle session did not finish in 240 s: World::step or the frame pose hangs");
    assert_eq!(ticks, 600);
}
