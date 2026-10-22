//! AI cars on a real level (skipped without the game folder): the pilot loop, the steering sign and a race of AI cars alone.
mod common;
use ss_assets::ark::ArkSource;
use ss_driving::car::Controls;
use ss_sandbox::ai::{Ai, AiOptions};
use ss_level::entities::Entities;
use ss_level::names::LevelFile;
use ss_sandbox::archives::entry;
use ss_physics::v3;
use ss_sandbox::{Archives, Options, Sim};

fn with_archives<R>(level: &str, f: impl FnOnce(&Archives) -> R) -> Option<R> {
    let data = common::game_data()?;
    let resident = common::resident(&data);
    let (_, main, statics, stream) = common::levels(&data).into_iter().find(|l| l.0 == level)?;
    let a = Archives { resident: &resident as &dyn ArkSource, main: &main, statics: &statics, stream: &stream };
    Some(f(&a))
}

const LEVELS: [(&str, &str); 11] = [
    ("airport_test_03", "a"), ("docks", "abc"), ("downtown", "abc"), ("end_sequence", "a"), ("graveyard", "ab"), ("nem_downtown", "a"),
    ("nem_graveyard", "ab"), ("nem_storm", "a"), ("nem_training", "a"), ("nem_warehouse", "a"), ("powerplant", "ab"),
];

#[test]
fn every_track_has_a_lane_and_every_grid_has_eight_slots() {
    let (mut lanes, mut grids, mut slots) = (0, 0, 0);
    for (level, subs) in LEVELS {
        with_archives(level, |a| {
            for sub in subs.chars() {
                let lane = Ai::load_lane(a, level, sub).unwrap();
                assert!(lane.links.len() > 50 && !lane.sections.is_empty(), "{level} {sub}");
                let g = Entities::parse(&entry(a.main, &LevelFile::Entities(sub).path(level)).unwrap()).unwrap().start_grid().len();
                lanes += 1;
                grids += 1;
                slots += g;
                assert_eq!(g, 8);
            }
        });
    }
    if lanes > 0 {
        println!("FIG ai.lanes={lanes} ai.grids={grids} ai.slots={slots}");
    }
}

#[test]
fn positive_ai_steering_is_a_turn_to_the_right_like_the_cars_input() {
    with_archives("downtown", |a| {
        let mut s = Sim::new(a, &Options { race: true, ..Options::default() }).unwrap();
        for t in 0..400 {
            s.tick(&Controls { throttle: 1.0, steer: if t < 300 { 0.0 } else { 0.5 }, ..Default::default() });
        }
        let yaw = s.level.world.body(s.car.body).ang_vel.y;
        assert!(yaw < -0.05, "steer +0.5 gave yaw {yaw}");
        assert_eq!(ss_sandbox::ai::STEER_SIGN, 1.0);
    });
}

#[test]
fn ai_off_adds_no_car_and_no_ai_state() {
    with_archives("downtown", |a| {
        let s = Sim::new(a, &Options { race: true, ..Options::default() }).unwrap();
        assert!(s.ai.is_none() && Options::default().ai.is_none());
        assert_eq!(s.hud().unwrap().racers, 1);
    });
}

#[test]
fn the_applied_controls_are_the_pilots_not_the_keyboards() {
    with_archives("downtown", |a| {
        let o = Options { race: true, ai: Some(AiOptions { count: 1, drive_player: true, ..AiOptions::default() }), ..Options::default() };
        let mut s = Sim::new(a, &o).unwrap();
        let mut best = 0.0f32;
        for _ in 0..60 * 12 {
            s.tick_with(&Controls::default(), Default::default());
            best = best.max(s.last_drive.throttle);
        }
        assert!(best > 0.5, "a driven player's tick records the pilot's throttle ({best}), whatever the keyboard held");
    });
}

#[test]
fn eight_cars_are_on_the_eight_slots_and_the_hud_counts_them() {
    with_archives("graveyard", |a| {
        let o = Options { level: "graveyard".into(), ai: Some(AiOptions::default()), ..Options::default() };
        let s = Sim::new(a, &o).unwrap();
        let ai = s.ai.as_ref().unwrap();
        let slots: Vec<usize> = ai.cars.iter().map(|c| c.slot).collect();
        assert_eq!(slots, [2, 3, 4, 5, 6, 7, 8]);
        let h = s.hud().unwrap();
        assert_eq!((h.racers, h.position), (8, 1 + ai.standings(s.track.as_ref().unwrap(), (None, s.race.as_ref().unwrap().distance(s.track.as_ref().unwrap()))).iter().position(|x| x.racer == 0).unwrap() as u32));
    });
}

#[test]
fn the_two_points_of_a_link_are_a_box_around_its_end_nodes() {
    let (mut links, mut inside) = (0, 0);
    for (level, subs) in LEVELS {
        with_archives(level, |a| {
            for sub in subs.chars() {
                let lip = ss_level::track::parse_lip(&entry(a.main, &LevelFile::TrackLip(sub).path(level)).unwrap()).unwrap();
                for n in &lip.nodes {
                    for &l in &n.out_links {
                        let link = &lip.links[l as usize];
                        let b = &lip.nodes[link.end_node as usize];
                        links += 1;
                        let (lo, hi) = (link.points[0], link.points[1]);
                        inside += [n.position, b.position].iter().all(|p| (0..3).all(|k| lo[k] <= p[k] + 1e-3 && p[k] <= hi[k] + 1e-3)) as usize;
                    }
                }
            }
        });
    }
    if links > 0 {
        println!("FIG ai.links={links} ai.links_in_box={inside}");
        assert_eq!(links, inside);
    }
}

/// `AI_REST=1` (every powerplay reduced to the bodies that carry the open racing line), `all` (every powerplay as authored) or `<name>`: the animated systems stand in the world before the AI is built.
fn sim(a: &Archives, o: &Options) -> Sim {
    match std::env::var("AI_REST") {
        Ok(v) if !v.is_empty() => {
            let pps = common::powerplays(&common::game_data().unwrap());
            let pps: Vec<&dyn ArkSource> = pps.iter().map(|p| p as &dyn ArkSource).collect();
            Sim::new_with_rest(a, o, &pps, (v != "1").then_some(if v == "all" { "" } else { v.as_str() })).unwrap()
        }
        _ => Sim::new(a, o).unwrap(),
    }
}

struct Result {
    /// Finish time of each racer in seconds from the go (`None` = not finished); racer 0 is the car of slot 1.
    finish: Vec<Option<f32>>,
    laps: Vec<Vec<f32>>,
    respawns: Vec<u32>,
    order: Vec<usize>,
    /// Laps completed by each racer when the run stopped.
    done: Vec<u32>,
    circuit: f32,
}

#[allow(clippy::too_many_arguments)]
fn race(a: &Archives, level: &str, sub: char, file: usize, skill: f32, rubber_band: bool, laps: u32, max_s: u32) -> Result {
    let idle = std::env::var_os("AI_IDLE");
    let count: usize = std::env::var("AI_COUNT").ok().and_then(|v| v.parse().ok()).unwrap_or(7);
    let o = Options {
        level: level.into(),
        subtrack: sub,
        race: true,
        laps,
        ai: Some(AiOptions { count, file, skill, drive_player: idle.is_none(), rubber_band, close_groundless: true, keep_lane_m: std::env::var("AI_KEEP").ok().and_then(|v| v.parse().ok()).unwrap_or(200.0), exe_target_speed: std::env::var_os("AI_EXE_TARGET").is_some(), cars: Vec::new() }),
        ..Options::default()
    };
    let mut s = sim(a, &o);
    let all = |s: &Sim| (idle.is_some() || s.finished_at.is_some()) && s.ai.as_ref().unwrap().cars.iter().all(|c| c.finished_at.is_some());
    // AI_TRACE=step,from,to in ticks (default every 120 ticks)
    let trace_range: Option<(u32, u32, u32)> = std::env::var("AI_TRACE").ok().map(|v| {
        let p: Vec<u32> = v.split(',').filter_map(|x| x.parse().ok()).collect();
        (p.first().copied().unwrap_or(120), p.get(1).copied().unwrap_or(0), p.get(2).copied().unwrap_or(u32::MAX))
    });
    let mut seen = vec![0u32; 8];
    for t in 0..60 * max_s + 180 {
        s.tick(&Controls::default());
        if std::env::var_os("AI_RESPAWNS").is_some() {
            let ai = s.ai.as_ref().unwrap();
            for (k, (c, p)) in std::iter::once((&s.car, ai.player.as_ref().unwrap())).chain(ai.cars.iter().map(|c| (&c.car, &c.pilot))).enumerate() {
                if p.respawns != seen[k] {
                    seen[k] = p.respawns;
                    let o = c.origin(&s.level.world);
                    println!("RESPAWN t={:.1}s racer {k} #{} at ({:.0},{:.1},{:.0})", t as f32 / 60.0, p.respawns, o.x, o.y, o.z);
                }
            }
        }
        if trace_range.is_some_and(|(step, from, to)| t % step == 0 && t >= from && t < to) {
            let ai = s.ai.as_ref().unwrap();
            let w = &s.level.world;
            let line: Vec<String> = std::iter::once((&s.car, ai.player.as_ref().unwrap())).chain(ai.cars.iter().map(|c| (&c.car, &c.pilot))).map(|(c, p)| {
                let o = c.origin(w);
                let (rt, pos) = p.route();
                let tg = p.last.map_or(String::new(), |(t, d)| format!("aim=({:.0},{:.0}) v={:.0} d={:.1} la={:.1}", t.aim[0], t.aim[2], t.speed, d, t.lookahead));
                let fo = p.follower();
                format!("({:.0},{:.0},{:.0}) {:.0}mph r{} idle{:.1} {:?} {} {} ob={:.1} nl={} full={} ctl=({:.2},{:.2},{:.2}) yaw={:.2}", o.x, o.y, o.z, w.body(c.body).lin_vel.len() * 2.2369, p.respawns, p.idle().0, rt, pos.map_or(String::new(), |q| format!("l{} {:.2}/{:.2}", q.link, q.lateral, q.along)), tg, fo.obstacle_offset(), fo.listed.len(), fo.grid.is_full(), p.controls().steer, p.controls().throttle, p.controls().brake, w.body(c.body).tf.rot.rotate(v3(0.0, 0.0, 1.0)).x.atan2(w.body(c.body).tf.rot.rotate(v3(0.0, 0.0, 1.0)).z))
            }).collect();
            eprintln!("t={:>4}s {}", t / 60, line.join(" | "));
        }
        if all(&s) {
            break;
        }
    }
    let ai = s.ai.as_ref().unwrap();
    let secs = |t: Option<u64>| t.map(|t| (t - ss_sandbox::race::COUNTDOWN_TICKS as u64) as f32 / 60.0);
    let lap = |r: &ss_sandbox::race::Race| r.lap_ticks.iter().map(|&t| t as f32 / 60.0).collect::<Vec<_>>();
    let track = s.track.as_ref().unwrap();
    let order = ai.standings(track, (s.finished_at, s.race.as_ref().unwrap().distance(track))).iter().map(|x| x.racer).collect();
    Result {
        finish: std::iter::once(s.finished_at).chain(ai.cars.iter().map(|c| c.finished_at)).map(secs).collect(),
        laps: std::iter::once(lap(s.race.as_ref().unwrap())).chain(ai.cars.iter().map(|c| lap(&c.race))).collect(),
        respawns: std::iter::once(ai.player.as_ref().map_or(0, |p| p.respawns)).chain(ai.cars.iter().map(|c| c.pilot.respawns)).collect(),
        order,
        done: std::iter::once(s.race.as_ref().unwrap().laps_done).chain(ai.cars.iter().map(|c| c.race.laps_done)).collect(),
        circuit: track.circuit,
    }
}

fn figures(key: &str, r: &Result) {
    let done: Vec<f32> = r.finish.iter().flatten().copied().collect();
    let all_laps: Vec<f32> = r.laps.iter().flatten().copied().collect();
    let best = all_laps.iter().cloned().fold(f32::MAX, f32::min);
    let mean = all_laps.iter().sum::<f32>() / all_laps.len().max(1) as f32;
    println!(
        "FIG ai.{key}.circuit_m={:.0} ai.{key}.finishers={} ai.{key}.first_s={:.1} ai.{key}.last_s={:.1} ai.{key}.best_lap_s={best:.1} ai.{key}.mean_lap_s={mean:.1} ai.{key}.laps_done={} ai.{key}.respawns={} ai.{key}.order={} ai.{key}.finish={} ai.{key}.lapsdone={:?} ai.{key}.laps={}",
        r.circuit,
        done.len(),
        done.iter().cloned().fold(f32::MAX, f32::min),
        done.iter().cloned().fold(0.0, f32::max),
        r.done.iter().sum::<u32>(),
        r.respawns.iter().sum::<u32>(),
        r.order.iter().map(|x| x.to_string()).collect::<Vec<_>>().join(","),
        r.finish.iter().map(|x| x.map_or("-".into(), |v| format!("{v:.1}"))).collect::<Vec<_>>().join(","),
        r.done,
        r.laps.iter().map(|l| l.iter().map(|v| format!("{v:.1}")).collect::<Vec<_>>().join("/")).collect::<Vec<_>>().join(",")
    );
}

/// AI cars alone (the player's car is driven by the same pilot) on graveyard A: the five difficulty files at skill 0.8, the default file at
/// skills 0.55 / 1.0 and two laps for the default file. About ten minutes in release: `cargo test --release -p ss-sandbox --test ai -- --ignored`.
#[test]
#[ignore]
fn ai_only_races_on_graveyard() {
    let runs: Vec<(usize, f32, u32)> = vec![(0, 0.8, 2), (1, 0.8, 1), (2, 0.8, 1), (3, 0.8, 1), (4, 0.8, 1), (0, 0.55, 1), (0, 1.0, 1)];
    for (file, skill, laps) in runs {
        let Some(r) = with_archives("graveyard", |a| race(a, "graveyard", 'a', file, skill, true, laps, 420)) else { return eprintln!("game data absent: skipped") };
        figures(&format!("f{file}.s{}.l{laps}", (skill * 100.0) as u32), &r);
        assert_eq!(r.finish.iter().flatten().count(), 8, "every racer finishes");
    }
}

/// One lap of an AI-only race on one subtrack, a quick look: `AI_LEVEL=graveyard AI_SUB=a cargo test --release -p ss-sandbox --test ai probe -- --ignored --nocapture`.
#[test]
#[ignore]
fn probe() {
    let (level, sub) = (std::env::var("AI_LEVEL").unwrap_or("graveyard".into()), std::env::var("AI_SUB").unwrap_or("a".into()).chars().next().unwrap());
    let max_s: u32 = std::env::var("AI_SECS").ok().and_then(|v| v.parse().ok()).unwrap_or(300);
    let rb = std::env::var("AI_RB").map_or(true, |v| v != "0");
    let laps: u32 = std::env::var("AI_LAPS").ok().and_then(|v| v.parse().ok()).unwrap_or(1);
    let Some(r) = with_archives(&level, |a| race(a, &level, sub, 0, 0.8, rb, laps, max_s)) else { return eprintln!("game data absent: skipped") };
    figures(&format!("probe.{level}.{sub}"), &r);
}

/// Where the physics world has no ground under the lane (nodes whose downward ray from 6 m above finds nothing within 12 m), by section.
#[test]
#[ignore]
fn ground_under_the_lane() {
    for (level, subs) in LEVELS {
      for sub in subs.chars() {
        let level = level.to_string();
        with_archives(&level, |a| {
        let o = Options { level: level.clone(), subtrack: sub, race: true, ..Options::default() };
        let mut s = sim(a, &o);
        let lane = Ai::load_lane(a, &level, sub).unwrap();
        let mut added = 0;
        if std::env::var("AI_PP").is_ok() {
            if let Some(b) = entry(a.main, &LevelFile::PowerplayBodies(sub).path(&level)) {
                for pb in ss_driving::props::parse_bodies(&b).unwrap() {
                    if let Some(shape) = pb.shape.clone() {
                        let mut d = ss_physics::BodyDesc::new(shape, pb.tf, ss_physics::MotionType::Keyframed).material(pb.friction, pb.restitution);
                        d.mass = 0.0;
                        s.level.world.add_body(d);
                        added += 1;
                    }
                }
            }
        }
        let mut bad = std::collections::BTreeMap::<usize, Vec<usize>>::new();
        for (i, l) in lane.links.iter().enumerate() {
            let n = &lane.nodes[l.start];
            let from = ss_physics::v3(n.pos[0], n.pos[1] + 6.0, n.pos[2]);
            let to = ss_physics::v3(n.pos[0], n.pos[1] - 12.0, n.pos[2]);
            let hit = s.level.world.cast_ray(from, to, ss_physics::filter::info(ss_physics::filter::LAYER_CARWHEELS, 0), None);
            if hit.is_none() {
                bad.entry(l.section).or_default().push(i);
            }
        }
        if std::env::var_os("AI_SHOW").is_some() {
            for (sec, ls) in &bad {
                let p = |i: usize| lane.nodes[lane.links[i].start].pos;
                println!("  section {sec}: first ({:.0},{:.0},{:.0}) last ({:.0},{:.0},{:.0})", p(ls[0])[0], p(ls[0])[1], p(ls[0])[2], p(ls[ls.len() - 1])[0], p(ls[ls.len() - 1])[1], p(ls[ls.len() - 1])[2]);
            }
        }
        println!("{level} {sub}: +{added} bodies, no ground under {} of {} links; by section: {:?}", bad.values().map(Vec::len).sum::<usize>(), lane.links.len(), bad);
        });
      }
    }
}

/// Powerplay bodies of a subtrack near a point: `AI_LEVEL AI_SUB AI_AT=x,y,z`.
#[test]
#[ignore]
fn bodies_near() {
    let (level, sub) = (std::env::var("AI_LEVEL").unwrap_or("graveyard".into()), std::env::var("AI_SUB").unwrap_or("a".into()).chars().next().unwrap());
    let at: Vec<f32> = std::env::var("AI_AT").unwrap_or("790,150,-640".into()).split(',').map(|v| v.parse().unwrap()).collect();
    with_archives(&level, |a| {
        let b = entry(a.main, &LevelFile::PowerplayBodies(sub).path(&level)).unwrap();
        let mut w = ss_physics::World::shipped();
        for pb in ss_driving::props::parse_bodies(&b).unwrap() {
            let name = pb.name.clone();
            let Some(shape) = pb.shape.clone() else { println!("{name}: no shape at {:?}", pb.tf.pos); continue };
            let mut d = ss_physics::BodyDesc::new(shape, pb.tf, ss_physics::MotionType::Keyframed);
            d.mass = 0.0;
            let id = w.add_body(d);
            let bb = w.aabb_of(id);
            let c = |lo: f32, hi: f32, p: f32| p >= lo - 40.0 && p <= hi + 40.0;
            if c(bb.min.x, bb.max.x, at[0]) && c(bb.min.y, bb.max.y, at[1]) && c(bb.min.z, bb.max.z, at[2]) {
                println!("{name}: {:?} .. {:?}", bb.min, bb.max);
            }
        }
    });
}

/// One lap of an AI-only race with 8 cars on the first subtrack of each of the 11 levels (rubber banding on, skill 0.8, default difficulty file).
/// About ten minutes in release: `cargo test --release -p ss-sandbox --test ai all_levels -- --ignored --nocapture`.
#[test]
#[ignore]
fn all_levels() {
    for (level, subs) in LEVELS {
        let sub = subs.chars().next().unwrap();
        let Some(r) = with_archives(level, |a| race(a, level, sub, 0, 0.8, true, 1, 600)) else { return eprintln!("game data absent: skipped") };
        figures(&format!("{level}.{sub}"), &r);
    }
}

/// A car at rest on the grid steps 60 ticks (a degenerate hull-cylinder EPA once multiplied its faces without end).
#[test]
fn rest_ticks_return() {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let r = with_archives("airport_test_03", |a| {
            let o = Options { level: "airport_test_03".into(), subtrack: 'a', race: true, ..Options::default() };
            let mut s = Sim::new(a, &o).unwrap();
            for _ in 0..60 {
                s.tick(&Controls::default());
            }
        });
        let _ = tx.send(r.is_some());
    });
    rx.recv_timeout(std::time::Duration::from_secs(300)).expect("60 ticks at rest did not return");
}

#[test]
#[ignore]
fn ticks_without_ai() {
    let (level, sub) = (std::env::var("AI_LEVEL").unwrap_or("graveyard".into()), std::env::var("AI_SUB").unwrap_or("a".into()).chars().next().unwrap());
    with_archives(&level, |a| {
        let o = Options { level: level.clone(), subtrack: sub, race: true, ..Options::default() };
        let mut s = Sim::new(a, &o).unwrap();
        let t0 = std::time::Instant::now();
        for t in 0..400 {
            if std::env::var("AI_SPLIT").is_ok() {
                s.level.world.step();
                eprintln!("tick {t} world step done {:?}", t0.elapsed());
                let _ = s.car.update(&mut s.level.world, &Controls::default(), &s.level.materials, ss_physics::FIXED_DT);
                eprintln!("tick {t} car update done {:?}", t0.elapsed());
            } else {
                s.tick(&Controls::default());
            }
            if t % 20 == 0 {
                eprintln!("tick {t} {:?}", t0.elapsed());
            }
        }
    });
}

/// Lane links whose centre line (0.8 m above the road) meets a body of the standing powerplay systems: `AI_LEVEL AI_SUB AI_REST`.
#[test]
#[ignore]
fn blocked_links() {
    let (level, sub) = (std::env::var("AI_LEVEL").unwrap_or("airport_test_03".into()), std::env::var("AI_SUB").unwrap_or("a".into()).chars().next().unwrap());
    with_archives(&level, |a| {
        let o = Options { level: level.clone(), subtrack: sub, race: true, ..Options::default() };
        let s = sim(a, &o);
        let lane = Ai::load_lane(a, &level, sub).unwrap();
        let rest = s.rest.as_ref().expect("AI_REST");
        println!("rest pieces {} bodies {}", rest.pieces.len(), rest.bodies());
        if std::env::var_os("AI_BOXES").is_some() {
            for (id, n) in &rest.names {
                let b = s.level.world.aabb_of(*id);
                println!("BODY {n}: ({:.1},{:.1},{:.1})..({:.1},{:.1},{:.1})", b.min.x, b.min.y, b.min.z, b.max.x, b.max.y, b.max.z);
                let body = s.level.world.body(*id);
                match &body.shape {
                    ss_physics::Shape::Hull(h) if n.contains("stage2") => println!("HULL {n}: {:?}", h.verts.iter().map(|v| { let w = body.tf.apply(*v); (w.x as i32, (w.y * 10.0) as i32, w.z as i32) }).collect::<Vec<_>>()),
                    ss_physics::Shape::Box { half } if n.contains("stage") => println!("BOXSHAPE {n}: half {:?}", half),
                    _ => {}
                }
            }
        }
        let mut n = 0;
        for (i, l) in lane.links.iter().enumerate() {
            let (p, q) = (lane.nodes[l.start].pos, lane.nodes[l.end].pos);
            if let Some(h) = s.level.world.cast_ray(v3(p[0], p[1] + 0.8, p[2]), v3(q[0], q[1] + 0.8, q[2]), 0, None)
                && !s.level.statics.contains(&h.body)
            {
                n += 1;
                println!("link {i} section {} at ({:.1},{:.1},{:.1}) frac {:.2} body {:?}", l.section, h.position.x, h.position.y, h.position.z, h.fraction, rest.names.get(&h.body));
            }
        }
        println!("{n} links blocked");
    });
}
