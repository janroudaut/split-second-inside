//! Offscreen frames of the scripted drive (skipped without the game folder or a GPU adapter): the level is drawn, the picture moves.
mod common;
use ss_game::DisplayRate;
use ss_sandbox::offscreen::{run, Config};
use ss_sandbox::replay::Script;
use ss_sandbox::{Archives, Options};

#[test]
fn the_first_lap_renders_and_moves() {
    let data = data_or_skip!();
    let instance = wgpu::Instance::default();
    let Ok(adapter) = pollster::block_on(instance.request_adapter(&Default::default())) else { return eprintln!("no adapter: skipped") };
    let required_features = adapter.features() & (wgpu::Features::TEXTURE_COMPRESSION_BC | wgpu::Features::FLOAT32_FILTERABLE);
    let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor { required_features, ..Default::default() })).unwrap();
    let resident = common::resident(&data);
    let o = Options::default();
    let (_, main, statics, stream) = common::levels(&data).into_iter().find(|l| l.0 == o.level).unwrap();
    let a = Archives { resident: &resident, main: &main, statics: &statics, stream: &stream };
    let cfg = Config { size: (640, 360), frames: 240, every: 120, rate: DisplayRate::Hz60, ..Config::default() };
    let out = pollster::block_on(run(&device, &queue, &a, &o, &Script::first_lap(), &cfg)).unwrap();
    println!("FIG render.models={} render.draws={} render.pipelines={} render.build_errors={} render.textures_requested={} render.textures_uploaded={}", out.stats.models, out.stats.draws, out.stats.pipelines, out.stats.build_errors, out.stats.textures_requested, out.stats.textures_uploaded);
    assert!(out.stats.textures_uploaded * 10 > out.stats.textures_requested * 8, "most textures must reach the GPU");
    assert_eq!(out.stats.build_errors, 0, "{:?}", out.stats.first_error);
    assert!(out.stats.draws > 10_000);
    assert_eq!(out.shots.len(), 2);
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../out/first-lap");
    std::fs::create_dir_all(&dir).unwrap();
    for s in &out.shots {
        println!("FIG render.frame{}.lit={:.3} render.frame{}.change={:.2}", s.frame, s.lit, s.frame, s.change);
        assert!(s.lit > 0.3, "frame {} is mostly black", s.frame);
        std::fs::write(dir.join(format!("test_frame_{:03}.png", s.frame)), &s.png).unwrap();
    }
    assert!(out.shots[1..].iter().all(|s| s.change > 1.0), "consecutive shots must differ");
}
