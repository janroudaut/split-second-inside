//! Exports an AI-only race of a real level as JSON for the documentation (docs/44): the racing line, then the position, speed and distance of
//! the eight racers every few ticks. Skipped without the game folder; run with `cargo test -p ss-sandbox --test ai_trace -- --ignored --nocapture`
//! (`SS_TRACE_LEVEL`, `SS_TRACE_SECONDS`).
mod common;
use ss_assets::ark::ArkSource;
use ss_driving::car::Controls;
use ss_sandbox::ai::AiOptions;
use ss_sandbox::{Archives, Options, Sim};

const HZ: f32 = 60.0;
const STEP: u64 = 12;

#[test]
#[ignore]
fn export_an_ai_race_trace() {
    let level = std::env::var("SS_TRACE_LEVEL").unwrap_or_else(|_| "downtown".into());
    let seconds: u64 = std::env::var("SS_TRACE_SECONDS").ok().and_then(|v| v.parse().ok()).unwrap_or(100);
    let Some(data) = common::game_data() else { return eprintln!("game data absent: skipped") };
    let resident = common::resident(&data);
    let Some((_, main, statics, stream)) = common::levels(&data).into_iter().find(|l| l.0 == level) else { return eprintln!("no level {level}") };
    let a = Archives { resident: &resident as &dyn ArkSource, main: &main, statics: &statics, stream: &stream };
    let o = Options {
        level: level.clone(),
        subtrack: 'a',
        race: true,
        laps: 2,
        ai: Some(AiOptions { count: 7, file: 0, skill: 0.8, drive_player: true, rubber_band: true, close_groundless: true, ..Default::default() }),
        ..Options::default()
    };
    let mut s = Sim::new(&a, &o).unwrap();
    let line = ss_sandbox::sim::open_racing_line(&a, &level, 'a').unwrap();
    let r1 = |v: f32| (v * 10.0).round() / 10.0;
    let mut frames: Vec<String> = Vec::new();
    for k in 0..seconds * HZ as u64 {
        let t = s.tick(&Controls::default());
        if k % STEP != 0 {
            continue;
        }
        let track = s.track.as_ref().unwrap();
        let ai = s.ai.as_ref().unwrap();
        let mut row = vec![format!("[{},{},{:.0},{:.0}]", r1(t.origin.x), r1(t.origin.z), t.report.forward_mph.abs(), s.race.as_ref().unwrap().distance(track))];
        for c in &ai.cars {
            let p = c.car.origin(&s.level.world);
            let v = s.level.world.body(c.car.body).lin_vel;
            row.push(format!("[{},{},{:.0},{:.0}]", r1(p.x), r1(p.z), (v.x * v.x + v.y * v.y + v.z * v.z).sqrt() * 2.23694, c.race.distance(track)));
        }
        frames.push(format!("[{}]", row.join(",")));
    }
    let segs: Vec<String> = line.iter().map(|(p, q)| format!("[{},{},{},{}]", r1(p[0]), r1(p[2]), r1(q[0]), r1(q[2]))).collect();
    let json = format!("{{\"level\":\"{level}\",\"hz\":{HZ},\"step\":{STEP},\"racers\":8,\"line\":[{}],\"frames\":[{}]}}", segs.join(","), frames.join(","));
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../out/ai-trace");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join(format!("{level}.json")), &json).unwrap();
    println!("FIG ai_trace.{level}.frames={} bytes={}", frames.len(), json.len());
}
