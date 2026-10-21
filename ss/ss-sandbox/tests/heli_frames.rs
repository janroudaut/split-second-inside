//! The helicopter on the offscreen path (docs/51 section 6.16): the Bell 206B over the road ahead of the autopilot, with the mode's HUD, in Air Strike and Air Revenge. Frames go
//! to `out/air-strike` and `out/air-revenge`. Skipped without the game folder or a GPU adapter.
mod common;
use ss_assets::ark::ArkSource;
use ss_sandbox::ai::AiOptions;
use ss_sandbox::{Archives, Options};

fn frames(mode: &str, results: [f32; 8], dir: &str, from: u32, every: u32, count: u32) {
    let data = data_or_skip!();
    let instance = wgpu::Instance::default();
    let Ok(adapter) = pollster::block_on(instance.request_adapter(&Default::default())) else { return eprintln!("no adapter: skipped") };
    let required_features = adapter.features() & (wgpu::Features::TEXTURE_COMPRESSION_BC | wgpu::Features::FLOAT32_FILTERABLE);
    let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor { required_features, ..Default::default() })).unwrap();
    let resident = common::resident(&data);
    let (_, main, statics, stream) = common::levels(&data).into_iter().find(|l| l.0 == "downtown").unwrap();
    let a = Archives { resident: &resident as &dyn ArkSource, main: &main, statics: &statics, stream: &stream };
    let o = Options {
        level: "downtown".into(),
        subtrack: 'a',
        race: true,
        game_mode: Some(mode.into()),
        heli: Some(results),
        ai: Some(AiOptions { count: 0, drive_player: true, ..AiOptions::default() }),
        ..Options::default()
    };
    let cfg = ss_sandbox::offscreen::Config { size: (1280, 720), frames: from + every * (count - 1) + 1, every, from, hud: true, ..Default::default() };
    let t = std::time::Instant::now();
    let out = pollster::block_on(ss_sandbox::offscreen::run(&device, &queue, &a, &o, &ss_sandbox::replay::Script::first_lap(), &cfg)).unwrap();
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../out").join(dir);
    std::fs::create_dir_all(&dir).unwrap();
    for s in &out.shots {
        std::fs::write(dir.join(format!("frame_{:04}.png", s.frame)), &s.png).unwrap();
    }
    println!("FIG heli_frames.{mode}.shots={} frames={:?} draws={} elapsed_s={:.0}", out.shots.len(), out.shots.iter().map(|s| s.frame).collect::<Vec<_>>(), out.stats.draws, t.elapsed().as_secs_f32());
    assert_eq!(out.shots.len() as u32, count);
}

#[test]
fn the_helicopter_is_drawn_ahead_of_the_player_in_air_strike() {
    frames("HelicopterSurvival", [0.0, 35_240.0, 25_270.0, 18_460.0, 12_490.0, 8_250.0, 5_220.0, 2_360.0], "air-strike", 700, 40, 4);
}

#[test]
fn the_helicopter_is_drawn_ahead_of_the_player_in_air_revenge() {
    frames("HelicopterRevenge", [-1.0, 130.0, 146.0, 157.0, 168.0, 178.0, 189.0, 200.0], "air-revenge", 700, 60, 3);
}
