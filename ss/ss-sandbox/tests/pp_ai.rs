//! Powerplays fired by the AI drivers of a race of AI cars alone (docs/46 section 5.12): the same decision chain as the exe's `0x4360f0` and AI action,
//! the bars filled by the scoring sources, the timelines acting on the physics world.
//!
//!     PP_LEVEL=downtown PP_SUB=a PP_SECONDS=120 cargo test --release -p ss-sandbox --test pp_ai probe -- --ignored --nocapture
//!
//! `PP_REST=<name part>` stands the animated systems before the AI is built (the airport terminal: `rca00`), `PP_FULL=1` fills the bars at the go.
mod common;
use ss_assets::ark::ArkSource;
use ss_driving::car::Controls;
use ss_sandbox::ai::AiOptions;
use ss_sandbox::pp_race::PpRace;
use ss_sandbox::{Archives, Options, Sim};

fn with_archives<R>(level: &str, f: impl FnOnce(&Archives, &[&dyn ArkSource]) -> R) -> Option<R> {
    let data = common::game_data()?;
    let resident = common::resident(&data);
    let pps = common::powerplays(&data);
    let pps: Vec<&dyn ArkSource> = pps.iter().map(|p| p as &dyn ArkSource).collect();
    let (_, main, statics, stream) = common::levels(&data).into_iter().find(|l| l.0 == level)?;
    let a = Archives { resident: &resident as &dyn ArkSource, main: &main, statics: &statics, stream: &stream };
    Some(f(&a, &pps))
}

fn env<T: std::str::FromStr>(k: &str, d: T) -> T {
    std::env::var(k).ok().and_then(|v| v.parse().ok()).unwrap_or(d)
}

struct Run {
    fires: Vec<ss_sandbox::pp_race::Fire>,
    peak_bar: Vec<f32>,
    draws: usize,
    respawns: Vec<u32>,
    /// Per fire: racers whose speed fell below half of what it was at the fire within 10 s, and the lowest ratio.
    slowed: Vec<(usize, Vec<usize>)>,
    finished: usize,
    /// Entries of the chance table found for the level and whether the terminal's is among them.
    table: (usize, bool),
    /// Per fire: for racer 0 (the reference) and the firing racer, (speed m/s, distance to the site m) at the fire and 3, 6, 10 s later.
    trace: Vec<[[(f32, f32); 4]; 2]>,
}

fn run(level: &str, sub: char, seconds: u32, rest: Option<&str>, full: bool, seed_rng: Option<(u32, u32)>) -> Option<Run> {
    with_archives(level, |a, pps| {
        let o = Options { level: level.into(), subtrack: sub, race: true, laps: 1, ai: Some(AiOptions { drive_player: true, ..AiOptions::default() }), ..Options::default() };
        let mut sim = Sim::new(a, &o).unwrap();
        if let Some(r) = rest {
            sim.attach_rest(a, pps, &o, Some(r)).unwrap();
        }
        let mut pr = PpRace::new(&sim, a, pps, &o, 0).unwrap();
        if std::env::var_os("PP_DEFS").is_some() {
            for d in &pr.pp.lib.defs {
                println!("DEF nice={:?} name={:?} id={:?} ai_can={} repeatable={} level={}", d.nice_name, d.name.rsplit('\\').next().unwrap_or(""), d.id, d.ai_can_trigger, d.repeatable, d.power_level);
            }
        }
        if std::env::var_os("PP_NOAI").is_some() {
            pr.pp.decider.ai = None;
        }
        if let Some(ai) = pr.pp.decider.ai.as_mut() {
            ai.trace = std::env::var_os("PP_LOG").is_some();
        }
        if let (Some((s, m)), Some(ai)) = (seed_rng, sim.ai.as_mut()) {
            ai.shared.rng.state = s;
            ai.shared.rng.mult = m;
        }
        let mut speeds: Vec<Vec<f32>> = Vec::new();
        let mut places: Vec<Vec<[f32; 3]>> = Vec::new();
        let mut peak = vec![0.0f32; 8];
        for t in 0..60 * seconds + 180 {
            sim.tick(&Controls::default());
            if full && t == 180 {
                pr.drivers.bars.iter_mut().for_each(|b| b.power = 100.0);
            }
            pr.tick(&mut sim);
            for (i, b) in pr.drivers.bars.iter().enumerate() {
                peak[i] = peak[i].max(b.power);
            }
            let ai = sim.ai.as_ref().unwrap();
            let sp = |c: &ss_driving::car::Car| {
                let v = sim.level.world.body(c.body).lin_vel;
                (v.x * v.x + v.y * v.y + v.z * v.z).sqrt()
            };
            places.push(std::iter::once(&sim.car).chain(ai.cars.iter().map(|c| &c.car)).map(|c| { let o = c.origin(&sim.level.world); [o.x, o.y, o.z] }).collect());
            speeds.push(std::iter::once(sp(&sim.car)).chain(ai.cars.iter().map(|c| sp(&c.car))).collect());
            if sim.finished_at.is_some() && ai.cars.iter().all(|c| c.finished_at.is_some()) {
                break;
            }
        }
        let ai = sim.ai.as_ref().unwrap();
        let slowed = pr.drivers
            .fires
            .iter()
            .map(|f| {
                let t0 = f.tick as usize;
                let hit: Vec<usize> = (0..8)
                    .filter(|&r| {
                        let before = speeds.get(t0.saturating_sub(1)).map_or(0.0, |s| s[r]);
                        before > 5.0 && (t0..(t0 + 600).min(speeds.len())).any(|k| speeds[k][r] < 0.5 * before)
                    })
                    .collect();
                (t0, hit)
            })
            .collect();
        let trace = pr.drivers
            .fires
            .iter()
            .map(|f| {
                let at = |r: usize, dt: usize| {
                    let k = (f.tick as usize + dt).min(speeds.len() - 1);
                    let p = places[k][r];
                    (speeds[k][r], ((p[0] - f.site[0]).powi(2) + (p[2] - f.site[2]).powi(2)).sqrt())
                };
                [[0, 180, 360, 600].map(|d| at(0, d)), [0, 180, 360, 600].map(|d| at(f.racer, d))]
            })
            .collect();
        if std::env::var_os("PP_LOG").is_some() {
            for e in &pr.pp.decider.ai.as_ref().unwrap().events {
                println!("EVENT {e:?}");
            }
        }
        let table = pr.pp.decider.ai.as_ref().map_or((0, false), |a| (a.chances.per.len(), a.chances.entry("RCA00_AirportTerminal_P").is_some()));
        Run {
            table,
            trace,
            draws: pr.pp.decider.ai.as_ref().map_or(0, |a| a.events.iter().filter(|e| matches!(e, ss_powerplay::ai::Event::Drew { .. })).count()),
            fires: pr.drivers.fires.clone(),
            peak_bar: peak,
            respawns: std::iter::once(ai.player.as_ref().unwrap().respawns).chain(ai.cars.iter().map(|c| c.pilot.respawns)).collect(),
            slowed,
            finished: ai.cars.iter().filter(|c| c.finished_at.is_some()).count() + sim.finished_at.is_some() as usize,
        }
    })
}

fn report(key: &str, r: &Run) {
    println!(
        "FIG pp_ai.{key}.chance_entries={} pp_ai.{key}.terminal_entry={} pp_ai.{key}.fires={} pp_ai.{key}.draws={} pp_ai.{key}.finishers={} pp_ai.{key}.respawns={} pp_ai.{key}.peak_bar={:?}",
        r.table.0,
        r.table.1,
        r.fires.len(),
        r.draws,
        r.finished,
        r.respawns.iter().sum::<u32>(),
        r.peak_bar.iter().map(|p| *p as u32).collect::<Vec<_>>()
    );
    for (f, (t, hit)) in r.fires.iter().zip(&r.slowed) {
        println!("TRACE ref(speed m/s, dist to site m) at +0,3,6,10 s: {:.0?}   firing racer: {:.0?}", r.trace[r.fires.iter().position(|x| x == f).unwrap()][0], r.trace[r.fires.iter().position(|x| x == f).unwrap()][1]);
        println!("FIRE {key} t={:.1}s racer {} fires {} (level {}): racers slowed below half within 10 s: {hit:?}", *t as f32 / 60.0 - 3.0, f.racer, f.powerplay, f.level);
    }
}

#[test]
#[ignore]
fn probe() {
    let level = std::env::var("PP_LEVEL").unwrap_or_else(|_| "downtown".into());
    let sub = env("PP_SUB", 'a');
    let rest = std::env::var("PP_REST").ok();
    let seed = std::env::var("PP_SEED").ok().and_then(|v| v.split_once(',').map(|(a, b)| (a.parse().unwrap(), b.parse().unwrap())));
    if let Some(r) = run(&level, sub, env("PP_SECONDS", 140), rest.as_deref(), std::env::var_os("PP_FULL").is_some(), seed) {
        report(&format!("{level}_{sub}"), &r);
    }
}

/// Release builds only (a lap of eight cars takes about 25 s there). The runs are deterministic: the figures are pinned.
#[test]
fn ai_drivers_fire_powerplays_in_a_race_of_ai_cars_alone() {
    if cfg!(debug_assertions) {
        return;
    }
    if let Some(r) = run("downtown", 'a', 170, None, false, None) {
        report("downtown_a", &r);
        let names: Vec<&str> = r.fires.iter().map(|f| f.powerplay.as_str()).collect();
        assert_eq!(names, ["PG05_MultiBus_2_P", "PG07_Taxis_Long_P"], "downtown A, default generator");
        assert!(r.table.0 >= 30 && !r.table.1, "the overlay of downtown holds its powerplays");
        assert!(r.fires.iter().all(|f| f.racer >= 1), "the fires are the AI drivers'");
        assert_eq!(r.finished, 8);
    }
    if let Some(r) = run("downtown", 'a', 170, None, false, Some((1000, 1_103_515_245))) {
        report("downtown_a_seed1000", &r);
        let fires: Vec<(&str, usize)> = r.fires.iter().map(|f| (f.powerplay.as_str(), f.racer)).collect();
        assert_eq!(fires, [("PG07_Taxis_Long_P", 7), ("PG07_Taxis_Long_P", 7)], "downtown A, generator seeded (1000, 1103515245)");
        assert!(r.slowed[0].1.contains(&0), "the first Taxis start slows the reference car below half its speed");
    }
    if let Some(r) = run("airport_test_03", 'a', 170, Some("rca00"), false, Some((1, 1_103_515_245))) {
        report("airport_test_03_a_seed1", &r);
        assert_eq!(r.fires.iter().map(|f| (f.powerplay.as_str(), f.racer)).collect::<Vec<_>>(), [("PG05_MultiBus_1_P", 6)], "airport A, generator seeded (1, 1103515245)");
        assert!(!r.slowed[0].1.is_empty(), "the bus start slows a racer below half its speed");
    }
    if let Some(r) = run("airport_test_03", 'a', 170, Some("rca00"), false, None) {
        report("airport_test_03_a", &r);
        assert_eq!(r.fires.iter().map(|f| f.powerplay.as_str()).collect::<Vec<_>>(), ["PG07_Cars_P"], "airport A with the standing terminal deck (rule B2)");
        assert!(r.table.1, "the overlay of the airport holds the terminal");
        assert_eq!(r.finished, 8);
    }
}
