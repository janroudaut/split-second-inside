//! The world's sounds on real data (skipped without the game folder): the swoosh boxes of the nine level files, their events started by a
//! car passing, the 37 menu events, and a car-car contact against an opponent. Renders go to `out/audio-events/` for `check_c2_world.py`.
mod common;
use ss_assets::ark::ArkSource;
use ss_audio::feed::{Feed, ImpactKind};
use ss_audio::game::{GameAudio, SoundSet};
use ss_audio::music::Music;
use ss_audio::world::{parse_swooshes, SwooshTracker, MENU_EVENTS, SWOOSH_EVENTS};
use ss_driving::car::Controls;
use ss_sandbox::ai::AiOptions;
use ss_sandbox::audio::{event_bank, Feeder};
use ss_sandbox::{Archives, Options, Session};

const LEVELS: [&str; 9] = ["docks", "downtown", "graveyard", "nem_downtown", "nem_graveyard", "nem_storm", "nem_training", "nem_warehouse", "powerplant"];

fn out_dir() -> std::path::PathBuf {
    let d = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../out/audio-events");
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn write_log(name: &str, g: &GameAudio) {
    let mut s = String::from("tick\tpath\tparam\tgain\tpan\tfile\n");
    for e in g.event_log.iter().flatten() {
        for (_, _, file, gain, _, pan) in &e.shots {
            s += &format!("{}\t{}\t{:.4}\t{:.4}\t{:.3}\t{}\n", e.tick, e.path, e.size, gain, pan, file);
        }
        if e.shots.is_empty() {
            s += &format!("{}\t{}\t{:.4}\t0\t0\t-\n", e.tick, e.path, e.size);
        }
    }
    std::fs::write(out_dir().join(format!("{name}.tsv")), s).unwrap();
}

fn render(g: &mut GameAudio, f: &Feed, ticks: usize, pcm: &mut Vec<f32>) {
    let mut out = vec![0.0f32; 2 * 735];
    for _ in 0..ticks {
        g.update(f);
        g.mixer.lock().unwrap().render(&mut out);
        pcm.extend_from_slice(&out);
    }
}

#[test]
fn the_swoosh_boxes_of_the_nine_level_files_and_a_car_passing_them() {
    let Some(data) = common::game_data() else { return eprintln!("game data absent: skipped") };
    let resident = common::resident(&data);
    let (mut total, mut named) = (0, std::collections::BTreeMap::<String, usize>::new());
    let mut first = Vec::new();
    for l in LEVELS {
        let xml = ss_sandbox::archives::entry(&resident as &dyn ArkSource, &format!("audio/locales/{l}/{l}_audio_swooshes.xml")).unwrap_or_else(|| panic!("{l}"));
        let xml: String = xml.iter().map(|&c| c as char).collect();
        let boxes = parse_swooshes(&xml);
        assert_eq!(boxes.len(), xml.matches("<AudioSwoosh ").count(), "{l}");
        total += boxes.len();
        for b in &boxes {
            *named.entry(b.event.clone()).or_default() += 1;
        }
        if l == "downtown" {
            first = boxes;
        }
    }
    println!("FIG swoosh.boxes={total} events={named:?}");
    assert_eq!(total, 407);
    for (e, n) in [("OVERHEAD_LIGHT", 152), ("OVERHEAD_MEDIUM", 104), ("OVERHEAD_HEAVY", 66), ("OVERHEAD_SIGN", 58), ("OVERHEAD_GANTRY", 24)] {
        assert_eq!(named[&format!("Swooshes/Swooshes/{e}")], n, "{e}");
    }
    assert_eq!(SWOOSH_EVENTS.iter().map(|e| named[*e]).sum::<usize>(), 404);

    let (bank, _) = event_bank(&resident as &dyn ArkSource);
    let mut g = GameAudio::new(44100, SoundSet::stand_ins(44100), Music::default());
    g.use_event_bank(bank);
    g.stop_loops();
    g.event_log = Some(Vec::new());
    let mut tracker = SwooshTracker::new(first.iter().filter(|b| b.event.ends_with("OVERHEAD_LIGHT")).take(1).cloned().collect());
    let targets: Vec<_> = tracker.boxes.iter().map(|b| (b.origin, b.event.clone(), b.volume)).collect();
    let mut pcm = Vec::new();
    let mut fired = Vec::new();
    for (k, (o, ev, vol)) in targets.iter().enumerate() {
        for speed in [15.0f32, 30.0, 45.0] {
            // a car arriving from 40 m away along x, then leaving
            for step in 0..120 {
                let x = -40.0 + step as f32 * speed / 60.0;
                let pos = [o[0] + x, o[1] - 3.0, o[2]];
                let cues = tracker.update(pos, speed);
                let f = Feed { listener: ss_audio::spatial::Listener { pos, right: [1.0, 0.0, 0.0], vel: [0.0; 3] }, car_pos: pos, speed_mph: speed / 0.44704, events: cues.clone(), ..Feed::default() };
                if !cues.is_empty() {
                    fired.push((k, ev.clone(), speed, cues[0].param, *vol, step));
                }
                render(&mut g, &f, 1, &mut pcm);
            }
            render(&mut g, &Feed::default(), 60, &mut pcm);
        }
    }
    println!("FIG swoosh.fired={fired:?}");
    assert_eq!(fired.len(), targets.len() * 3, "one start per approach: {fired:?}");
    let params: Vec<f32> = fired.iter().map(|f| f.3).collect();
    assert!(params.iter().step_by(3).all(|&p| p == 0.0) && params.iter().skip(2).step_by(3).all(|&p| p > 0.9), "{params:?}");
    // at velocity 0 the event's volume envelope is silent: no recording starts
    assert_eq!(g.stats.played.get("event_overhead_light").copied().unwrap_or(0), 2, "{:?}", g.stats.played);
    assert!(pcm.iter().any(|x| x.abs() > 0.01) && pcm.iter().all(|x| x.is_finite()));
    std::fs::write(out_dir().join("swooshes.wav"), ss_audio::wav::wav_bytes(&pcm, 2, 44100)).unwrap();
    write_log("swooshes", &g);
}

#[test]
fn the_37_menu_events_play_from_the_menu_project() {
    let Some(data) = common::game_data() else { return eprintln!("game data absent: skipped") };
    let resident = common::resident(&data);
    let (bank, _) = event_bank(&resident as &dyn ArkSource);
    assert!(MENU_EVENTS.iter().all(|e| bank.has_event(e)), "{:?}", MENU_EVENTS.iter().filter(|e| !bank.has_event(e)).collect::<Vec<_>>());
    let mut g = GameAudio::new(44100, SoundSet::stand_ins(44100), Music::default());
    g.use_event_bank(bank);
    g.stop_loops();
    g.event_log = Some(Vec::new());
    let mut pcm = Vec::new();
    let mut started = 0;
    let mut silent = Vec::new();
    for e in MENU_EVENTS {
        let n = g.play_event(&Feed::default(), e, 0.5, 1.0, [0.0; 3], None);
        started += (n > 0) as usize;
        if n == 0 {
            silent.push(e);
        }
        let before = pcm.len();
        render(&mut g, &Feed::default(), 20, &mut pcm);
        if pcm[before..].iter().all(|x| x.abs() < 1e-6) && n > 0 {
            silent.push(e);
        }
    }
    println!("FIG menu.events={} started={started} silent={silent:?}", MENU_EVENTS.len());
    assert_eq!(MENU_EVENTS.len(), 37);
    assert!(started >= 36, "{silent:?}");
    std::fs::write(out_dir().join("menu.wav"), ss_audio::wav::wav_bytes(&pcm, 2, 44100)).unwrap();
    write_log("menu", &g);
}

#[test]
fn a_car_driven_into_an_opponent_makes_a_car_hit_event() {
    let Some(data) = common::game_data() else { return eprintln!("game data absent: skipped") };
    let resident = common::resident(&data);
    let (_, main, statics, stream) = common::levels(&data).into_iter().find(|l| l.0 == "downtown").unwrap();
    let a = Archives { resident: &resident as &dyn ArkSource, main: &main, statics: &statics, stream: &stream };
    let o = Options { race: true, flying_start: true, ai: Some(AiOptions { count: 3, ..AiOptions::default() }), ..Options::default() };
    let mut s = Session::new(&a, &o).unwrap();
    let mut feeder = Feeder::new(&a, &o.car);
    let (bank, _) = event_bank(&resident as &dyn ArkSource);
    let mut g = GameAudio::new(44100, SoundSet::stand_ins(44100), Music::default());
    g.use_event_bank(bank);
    g.stop_loops();
    g.event_log = Some(Vec::new());
    let c = Controls { steer: 0.0, throttle: 0.0, brake: 0.0, handbrake: false };
    for _ in 0..400 {
        s.tick(&c);
    }
    let target = s.sim.ai.as_ref().unwrap().cars[0].car.body;
    let (at, av) = {
        let b = s.sim.level.world.body(target);
        (b.tf.pos, b.lin_vel)
    };
    let heading = av * (1.0 / av.len().max(1e-3));
    {
        let w = &mut s.sim.level.world;
        let b = w.body_mut(s.sim.car.body);
        b.tf.pos = at - heading * 9.0;
        b.lin_vel = av + heading * 22.0;
    }
    let (mut kinds, mut pcm) = (Vec::new(), Vec::new());
    for k in 0..120 {
        s.tick(&c);
        let Some(f) = feeder.feed(&s, 0.0, Vec::new()) else { continue };
        kinds.extend(f.impacts.iter().map(|i| (k, i.kind, i.strength)));
        render(&mut g, &f, 1, &mut pcm);
    }
    let after = s.sim.level.world.body(s.sim.car.body);
    println!("FIG carhit.player_end={:?} v={:?} target_end={:?}", after.tf.pos, after.lin_vel, s.sim.level.world.body(target).tf.pos);
    println!("FIG carhit.impacts={kinds:?} played={:?}", g.stats.played);
    assert!(kinds.iter().any(|k| k.1 == ImpactKind::CarHit), "{kinds:?}");
    assert!(g.event_log.iter().flatten().any(|e| e.path.contains("CarHit")), "{:?}", g.stats.played);
    std::fs::write(out_dir().join("carhit.wav"), ss_audio::wav::wav_bytes(&pcm, 2, 44100)).unwrap();
    write_log("carhit", &g);
}

#[test]
fn the_tyre_events_follow_the_wheels_of_a_slalom() {
    let Some(data) = common::game_data() else { return eprintln!("game data absent: skipped") };
    let resident = common::resident(&data);
    let (_, main, statics, stream) = common::levels(&data).into_iter().find(|l| l.0 == "downtown").unwrap();
    let a = Archives { resident: &resident as &dyn ArkSource, main: &main, statics: &statics, stream: &stream };
    let o = Options { race: true, flying_start: true, ..Options::default() };
    let mut s = Session::new(&a, &o).unwrap();
    let mut feeder = Feeder::new(&a, &o.car);
    let (bank, _) = event_bank(&resident as &dyn ArkSource);
    let mut g = GameAudio::new(44100, SoundSet::stand_ins(44100), Music::default());
    g.use_event_bank(bank);
    g.stop_loops();
    g.event_log = Some(Vec::new());
    let mut pcm = Vec::new();
    let mut tsv = String::from("tick\tspeed\tsurface0\tpeel0\tskid0\twheelspin0\tlockup0\tsurface1\tpeel1\tskid1\twheelspin1\tlockup1\n");
    for k in 0..60 * 24 {
        let steer = if k > 60 * 8 { if (k / 50) % 2 == 0 { 1.0 } else { -1.0 } } else { 0.0 };
        let c = Controls { steer, throttle: 1.0, brake: 0.0, handbrake: (k / 150) % 5 == 4 };
        s.tick(&c);
        let Some(f) = feeder.feed(&s, c.throttle, Vec::new()) else { continue };
        let (t0, t1) = (f.tyres[0], f.tyres[1]);
        tsv += &format!("{k}\t{:.2}\t{}\t{:.4}\t{:.4}\t{:.4}\t{:.0}\t{}\t{:.4}\t{:.4}\t{:.4}\t{:.0}\n", f.speed_mph, t0.surface, t0.peel, t0.skid, t0.wheelspin, t0.lockup, t1.surface, t1.peel, t1.skid, t1.wheelspin, t1.lockup);
        render(&mut g, &f, 1, &mut pcm);
    }
    std::fs::write(out_dir().join("tyres.tsv"), tsv).unwrap();
    std::fs::write(out_dir().join("tyres.wav"), ss_audio::wav::wav_bytes(&pcm, 2, 44100)).unwrap();
    println!("FIG tyres.ticks_logged={}", g.event_log.as_ref().map_or(0, |l| l.len()));
    assert!(g.event_log.iter().flatten().any(|e| e.path.starts_with("Surface/Tarmac/Tyre_Left#tick") && !e.shots.is_empty()));
    write_log("tyre_events", &g);
}

#[test]
fn an_opponent_that_rolls_over_plays_the_ai_car_crash_and_roll_events() {
    use ss_physics::{v3, Quat};
    let Some(data) = common::game_data() else { return eprintln!("game data absent: skipped") };
    let resident = common::resident(&data);
    let (_, main, statics, stream) = common::levels(&data).into_iter().find(|l| l.0 == "downtown").unwrap();
    let a = Archives { resident: &resident as &dyn ArkSource, main: &main, statics: &statics, stream: &stream };
    let o = Options { race: true, flying_start: true, ai: Some(AiOptions { count: 2, ..AiOptions::default() }), ..Options::default() };
    let mut s = Session::new(&a, &o).unwrap();
    let mut feeder = Feeder::new(&a, &o.car);
    let (bank, _) = event_bank(&resident as &dyn ArkSource);
    let mut g = GameAudio::new(44100, SoundSet::stand_ins(44100), Music::default());
    g.use_event_bank(bank);
    g.stop_loops();
    g.event_log = Some(Vec::new());
    let c = Controls { steer: 0.0, throttle: 0.0, brake: 0.0, handbrake: false };
    let (mut pcm, mut flags) = (Vec::new(), Vec::new());
    let target = s.sim.ai.as_ref().unwrap().cars[0].car.body;
    for k in 0..240 {
        if k == 60 {
            let b = s.sim.level.world.body_mut(target);
            b.tf.rot = Quat::from_axis_angle(v3(0.0, 0.0, 1.0), std::f32::consts::PI * 0.9).mul(b.tf.rot);
        }
        s.tick(&c);
        let Some(f) = feeder.feed(&s, 0.0, Vec::new()) else { continue };
        flags.push(f.ai_cars.first().is_some_and(|c| c.rolling));
        render(&mut g, &f, 1, &mut pcm);
    }
    let first = flags.iter().position(|&r| r);
    println!("FIG aicar.rolling_from={first:?} frames={} played={:?}", flags.iter().filter(|&&r| r).count(), g.stats.played);
    assert!(first.is_some(), "the overturned car is not seen as rolling");
    assert!(g.stats.played.get("event_crash").copied().unwrap_or(0) >= 1, "{:?}", g.stats.played);
    assert!(g.event_log.iter().flatten().any(|e| e.path.starts_with("GenericPowerPlays/AI_CAR/ROLL#tick") && !e.shots.is_empty()), "{:?}", g.stats.played);
    std::fs::write(out_dir().join("aicar.wav"), ss_audio::wav::wav_bytes(&pcm, 2, 44100)).unwrap();
    write_log("aicar", &g);
}
