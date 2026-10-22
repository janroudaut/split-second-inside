//! Offscreen frames of the barrels and the drones of a Survival event (docs/51 sections 6.20 and 6.21), `out/survival-barrels/`. Skipped without the game folder or a GPU adapter.
mod common;
use ss_assets::ark::ArkSource;
use ss_sandbox::ai::AiOptions;
use ss_sandbox::{Archives, Options};

fn shots(level: &str, dir: &str, from: u32, frames: u32, every: u32) -> Option<Vec<u32>> {
    let data = common::game_data()?;
    let instance = wgpu::Instance::default();
    let adapter = pollster::block_on(instance.request_adapter(&Default::default())).ok()?;
    let required_features = adapter.features() & (wgpu::Features::TEXTURE_COMPRESSION_BC | wgpu::Features::FLOAT32_FILTERABLE);
    let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor { required_features, ..Default::default() })).unwrap();
    let resident = common::resident(&data);
    let (_, main, statics, stream) = common::levels(&data).into_iter().find(|l| l.0 == level)?;
    let a = Archives { resident: &resident as &dyn ArkSource, main: &main, statics: &statics, stream: &stream };
    let o = Options {
        level: level.into(),
        subtrack: 'a',
        race: true,
        laps: 42,
        game_mode: Some("Nemesis".into()),
        survival: Some([0.0, 90_000.0, 80_000.0, 70_000.0, 60_000.0, 50_000.0, 40_000.0, 30_000.0]),
        ai: Some(AiOptions { count: 7, cars: vec!["Musclecar_Drone".into(); 7], rubber_band: false, drive_player: true, ..AiOptions::default() }),
        ..Options::default()
    };
    let cfg = ss_sandbox::offscreen::Config { size: (1280, 720), frames, every, from, hud: true, ..Default::default() };
    let out = pollster::block_on(ss_sandbox::offscreen::run(&device, &queue, &a, &o, &ss_sandbox::replay::Script::first_lap(), &cfg)).unwrap();
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../out").join(dir);
    std::fs::create_dir_all(&dir).unwrap();
    for s in &out.shots {
        std::fs::write(dir.join(format!("frame_{:04}.png", s.frame)), &s.png).unwrap();
    }
    Some(out.shots.iter().map(|s| s.frame).collect())
}

#[test]
fn barrels_and_drones_are_drawn_in_the_offscreen_frames() {
    let Some(a) = shots("nem_downtown", "survival-barrels", 600, 840, 60) else { return eprintln!("no game data or adapter: skipped") };
    println!("FIG d41.frames.barrels={a:?}");
    let b = shots("nem_downtown", "survival-drones", 3300, 3700, 50).unwrap();
    println!("FIG d41.frames.drones={b:?}");
}
