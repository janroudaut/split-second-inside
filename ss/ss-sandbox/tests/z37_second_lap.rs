//! Lap times of an AI-only race against an idle human, with the options of the race modes (docs/44 section 5d).
//!
//!     Z_LEVEL=downtown Z_LAPS=2 Z_WRECKS=1 Z_PP=1 Z_EXE=1 cargo test --release -p ss-sandbox --test z37_second_lap -- --ignored --nocapture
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
    let o = Options {
        level: level.clone(),
        subtrack: 'a',
        race: true,
        laps,
        ai: Some(AiOptions { file: std::env::var("Z_FILE").ok().and_then(|v| v.parse().ok()).unwrap_or(0), exe_target_speed: flag("Z_EXE"), drive_player: false, rubber_band: std::env::var("Z_RB").map_or(true, |v| v != "0"), ..AiOptions::default() }),
        wrecks: flag("Z_WRECKS"),
        ..Options::default()
    };
    let mut sim = Sim::new(&a, &o).unwrap();
    let mut pr = flag("Z_PP").then(|| PpRace::new(&sim, &a, &pps, &o, o.ai.as_ref().unwrap().file).unwrap());
    for _ in 0..60 * secs + 180 {
        sim.tick(&Controls::default());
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
    println!("Z37 {level} wrecks={} pp={} exe={} fires={fires} respawns={} respots={wrecks} laps={}", flag("Z_WRECKS"), flag("Z_PP"), flag("Z_EXE"), ai.cars.iter().map(|c| c.pilot.respawns).sum::<u32>(), laps_s.join(","));
    if let Some(p) = &pr {
        for f in &p.drivers.fires {
            println!("Z37FIRE racer {} {} at {:.1}s", f.racer, f.powerplay, f.tick as f32 / 60.0 - 3.0);
        }
    }
}
