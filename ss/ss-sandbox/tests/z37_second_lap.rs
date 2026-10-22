//! Lap times of an AI-only race against an idle human, with the options of the race modes (docs/44 section 5d).
//!
//!     Z_LEVEL=downtown Z_LAPS=2 Z_WRECKS=1 Z_AIW=1 Z_PP=1 Z_EXE=1 cargo test --release -p ss-sandbox --test z37_second_lap -- --ignored --nocapture
//!
//! `Z_TRACE=1` prints a line per change of an AI car's rider state or crash state (`T car<i> t=<s after the go> rider= crash= respots= speed= pos= link= lap=`), `Z_EVERY=<ticks>` a
//! line per car every that many ticks (`S`, `Z_CAR=<i>` for one car), `Z_SECS` the time limit (420 s); `Z_DRIVE=1` lets the pilot drive the human's car too (`Z37HUMAN`: its respots and laps); `Z_WALLS=1` prints, per node of the lane, the distance from each lane edge and from the racing point to the first body hit by a ray along the node's lateral axis (`W`).
//! `Z_REST=1` stands the bodies that carry the open racing line (`all`: every powerplay, else a name part) before the AI is built. `Z_SEED=<n>` seeds the AI's shared generator (the planners' draws); `Z_CARS=1` gives the AI cars the vehicles of `ai_vehicles::roster` (`Z_CHAMP` rivals, `Z_MINSKILL` the episode's
//! minimum vehicle skill, 0.2, `Z_DCB` the race DCB, 0.55, `Z_VSEED` the pick's seed) and prints them (`Z37CARS`).
mod common;
use ss_assets::ark::ArkSource;
use ss_driving::car::Controls;
use ss_sandbox::ai::AiOptions;
use ss_sandbox::pp_race::PpRace;
use ss_sandbox::{Archives, Options, Sim};

fn flag(k: &str) -> bool {
    std::env::var_os(k).is_some_and(|v| v != "0")
}

#[test]
#[ignore]
fn lap_times() {
    let level = std::env::var("Z_LEVEL").unwrap_or("downtown".into());
    let laps: u32 = std::env::var("Z_LAPS").ok().and_then(|v| v.parse().ok()).unwrap_or(2);
    let secs: u32 = std::env::var("Z_SECS").ok().and_then(|v| v.parse().ok()).unwrap_or(420);
    let Some(data) = common::game_data() else { return eprintln!("game data absent: skipped") };
    let resident = common::resident(&data);
    let pps = common::powerplays(&data);
    let pps: Vec<&dyn ArkSource> = pps.iter().map(|p| p as &dyn ArkSource).collect();
    let (_, main, statics, stream) = common::levels(&data).into_iter().find(|l| l.0 == level).unwrap();
    let a = Archives { resident: &resident as &dyn ArkSource, main: &main, statics: &statics, stream: &stream };
    let num = |k: &str, d: f32| std::env::var(k).ok().and_then(|v| v.parse().ok()).unwrap_or(d);
    let cars = if flag("Z_CARS") {
        let (champ, seed) = (flag("Z_CHAMP"), num("Z_VSEED", ss_ai::drivers::GENERIC_SEED as f32) as u32);
        let cars = ss_sandbox::ai_vehicles::roster(&resident, champ, &Options::default().car, num("Z_MINSKILL", 0.2), num("Z_DCB", 0.55), 7, seed);
        println!("Z37CARS {}", cars.join(" "));
        cars
    } else {
        Vec::new()
    };
    let o = Options {
        level: level.clone(),
        subtrack: 'a',
        race: true,
        laps,
        ai: Some(AiOptions { file: std::env::var("Z_FILE").ok().and_then(|v| v.parse().ok()).unwrap_or(0), exe_target_speed: flag("Z_EXE"), drive_player: flag("Z_DRIVE"), rubber_band: std::env::var("Z_RB").map_or(true, |v| v != "0"), cars, ..AiOptions::default() }),
        wrecks: flag("Z_WRECKS"),
        ai_wrecks: flag("Z_AIW"),
        ..Options::default()
    };
    let mut sim = match std::env::var("Z_REST").ok().filter(|v| v != "0") {
        Some(v) => Sim::new_with_rest(&a, &o, &pps, (v != "1").then_some(if v == "all" { "" } else { v.as_str() })).unwrap(),
        None => Sim::new(&a, &o).unwrap(),
    };
    if let Some(seed) = std::env::var("Z_SEED").ok().and_then(|v| v.parse::<u32>().ok()) {
        sim.ai.as_mut().unwrap().shared.rng.state = seed;
    }
    if flag("Z_WALLS") {
        let lane = &sim.ai.as_ref().unwrap().shared.lane;
        let fi = sim.level.world.body(sim.car.body).filter_info;
        let (mut edge_tight, mut line_tight, mut line_blocked, mut n) = (0, 0, 0, 0);
        for (k, nd) in lane.nodes.iter().enumerate() {
            let r = ss_ai::lane::rotate(nd.quat, [1.0, 0.0, 0.0]);
            let rv = ss_physics::v3(r[0], r[1], r[2]);
            let rp = nd.racing_point();
            let ray = |from: [f32; 3], sgn: f32| {
                let c = ss_physics::v3(from[0], from[1] + 0.7, from[2]);
                sim.level.world.cast_ray(c, c + rv * (sgn * 60.0), fi, Some(sim.car.body)).map_or(f32::INFINITY, |h| h.fraction * 60.0)
            };
            let half = nd.width * 0.5;
            let (el, er) = (ray(nd.pos, -1.0) - half, ray(nd.pos, 1.0) - half);
            let (ll, lr) = (ray(rp, -1.0), ray(rp, 1.0));
            n += 1;
            edge_tight += (el < 1.0 || er < 1.0) as u32;
            line_tight += (ll.min(lr) < 1.0) as u32;
            line_blocked += (ll.min(lr) < 0.01) as u32;
            println!("W node{k} width={:.1} wall_beyond_edge_left={:.1} right={:.1} line_frac={:.2} wall_from_line_left={:.1} right={:.1}", nd.width, el, er, nd.frac.unwrap_or(0.5), ll, lr);
        }
        println!("W summary nodes={n} wall_within_1m_of_an_edge={edge_tight} wall_within_1m_of_the_racing_point={line_tight} racing_point_inside_a_wall={line_blocked}");
    }
    let mut pr = flag("Z_PP").then(|| PpRace::new(&sim, &a, &pps, &o, o.ai.as_ref().unwrap().file).unwrap());
    let trace = flag("Z_TRACE");
    let every: u64 = std::env::var("Z_EVERY").ok().and_then(|v| v.parse().ok()).unwrap_or(0);
    let mut last = [(0u32, false, 0u32); 8];
    for _ in 0..60 * secs + 180 {
        sim.tick(&Controls::default());
        if trace || every > 0 {
            let ai = sim.ai.as_ref().unwrap();
            for (i, c) in ai.cars.iter().enumerate() {
                let crash = ss_sandbox::wrecks::Wrecks::crashing(&c.car);
                if every > 0 && sim.ticks % every == 0 && std::env::var("Z_CAR").map_or(true, |v| v == i.to_string()) {
                    let o = c.car.origin(&sim.level.world);
                    let v = sim.level.world.body(c.car.body).lin_vel;
                    println!("S car{i} t={:.1} speed={:.1} pos=({:.0},{:.0},{:.0}) link={:?} lat={:.2} target_mph={:.0} desired_lat={:.2} look={:.2} skill={:.2} yaw_rate={:.2} wheel_angle={:.3} respawns={} lap={} state={} ctl=({:.2},{:.2},{:.2})", sim.ticks as f32 / 60.0 - 3.0, (v.x * v.x + v.z * v.z).sqrt(), o.x, o.y, o.z, c.pilot.route().1.map(|p| p.link), c.pilot.route().1.map_or(-1.0, |p| p.lateral), c.pilot.last.as_ref().map_or(-1.0, |l| l.0.speed), c.pilot.last.as_ref().map_or(-1.0, |l| l.1), c.pilot.last.as_ref().map_or(-1.0, |l| l.0.lookahead), c.pilot.skill, sim.level.world.body(c.car.body).ang_vel.y, c.car.sim.steering.angle, c.pilot.respawns, c.race.lap_ticks.len(), c.car.sim.f.state, c.car.sim.input.p38, c.car.sim.input.p18, c.car.sim.input.steer);
                }
                let Some(w) = c.wreck.as_ref() else { continue };
                let key = (w.rider.state, crash, w.respots);
                if last[i] != key {
                    let o = c.car.origin(&sim.level.world);
                    let v = sim.level.world.body(c.car.body).lin_vel;
                    let link = c.pilot.route().1.map(|p| p.link as i64).unwrap_or(-1);
                    let ct = &c.car.sim.contact;
                    let ev = ct.current.and_then(|k| c.car.sim.events.get(k));
                    println!("T car{i} t={:.2} rider={} crash={} (state {}) respots={} speed={:.1}m/s pos=({:.0},{:.0},{:.0}) link={link} lap={} lat={:.2} target_mph={:.0} steer={:.2} brake={:.2} world_hit={} car_hit={} event_kind={:?} hit_normal=({:.2},{:.2},{:.2})", sim.ticks as f32 / 60.0 - 3.0, w.rider.state, crash, c.car.sim.f.state, w.respots, (v.x * v.x + v.z * v.z).sqrt(), o.x, o.y, o.z, c.race.lap_ticks.len(), c.pilot.route().1.map_or(-1.0, |p| p.lateral), c.pilot.last.as_ref().map_or(-1.0, |l| l.0.speed), c.car.sim.input.steer, c.car.sim.input.p18, ct.world_hit, ct.car_hit, ev.map(|e| e.kind), ct.hit_normal[0], ct.hit_normal[1], ct.hit_normal[2]);
                    last[i] = key;
                }
            }
        }
        if let Some(pr) = pr.as_mut() {
            pr.tick(&mut sim);
        }
        if sim.ai.as_ref().unwrap().cars.iter().all(|c| c.finished_at.is_some()) {
            break;
        }
    }
    let ai = sim.ai.as_ref().unwrap();
    let laps_s: Vec<String> = ai.cars.iter().map(|c| c.race.lap_ticks.iter().map(|&t| format!("{:.1}", t as f32 / 60.0)).collect::<Vec<_>>().join("/")).collect();
    let fires = pr.as_ref().map_or(0, |p| p.drivers.fires.len());
    let wrecks: u32 = ai.cars.iter().map(|c| c.wreck.as_ref().map_or(0, |w| w.respots)).sum();
    println!("Z37 {level} wrecks={} pp={} exe={} fires={fires} respawns={} respots={wrecks} finished={}/{} laps={}", flag("Z_WRECKS"), flag("Z_PP"), flag("Z_EXE"), ai.cars.iter().map(|c| c.pilot.respawns).sum::<u32>(), ai.cars.iter().filter(|c| c.finished_at.is_some()).count(), ai.cars.len(), laps_s.join(","));
    if flag("Z_DRIVE") {
        let h = sim.wrecks.as_ref().map_or(0, |w| w.respots);
        println!("Z37HUMAN respots={h} finished_at={:?} laps={:?}", sim.finished_at, sim.race.as_ref().map(|r| r.lap_ticks.iter().map(|&t| t as f32 / 60.0).collect::<Vec<_>>()));
    }
    if let Some(p) = &pr {
        for f in &p.drivers.fires {
            println!("Z37FIRE racer {} {} at {:.1}s", f.racer, f.powerplay, f.tick as f32 / 60.0 - 3.0);
        }
    }
}
