//! The CPU block decoders (docs/45): the same frame drawn on a device with BC compression and on one without it must agree.
mod common;
use ss_game::DisplayRate;
use ss_sandbox::offscreen::{run, Config};
use ss_sandbox::replay::Script;
use ss_sandbox::{Archives, Options};

/// RGBA bytes of a PNG written by `ss_sandbox::png::encode` (stored deflate blocks, filter byte 0).
fn rgba(png: &[u8], width: usize) -> Vec<u8> {
    let at = png.windows(4).position(|w| w == b"IDAT").unwrap() + 4 + 2;
    let (mut raw, mut i) = (Vec::new(), at);
    loop {
        let len = u16::from_le_bytes([png[i + 1], png[i + 2]]) as usize;
        raw.extend(&png[i + 5..i + 5 + len]);
        if png[i] == 1 {
            break;
        }
        i += 5 + len;
    }
    raw.chunks(width * 4 + 1).flat_map(|r| r[1..].to_vec()).collect()
}

#[test]
fn cpu_decoded_textures_draw_the_same_frame() {
    let data = data_or_skip!();
    let instance = wgpu::Instance::default();
    let Ok(adapter) = pollster::block_on(instance.request_adapter(&Default::default())) else { return eprintln!("no adapter: skipped") };
    if !adapter.features().contains(wgpu::Features::TEXTURE_COMPRESSION_BC) {
        return eprintln!("adapter has no BC: nothing to compare");
    }
    let resident = common::resident(&data);
    let o = Options::default();
    let (_, main, statics, stream) = common::levels(&data).into_iter().find(|l| l.0 == o.level).unwrap();
    let a = Archives { resident: &resident, main: &main, statics: &statics, stream: &stream };
    let cfg = Config { size: (640, 360), frames: 120, every: 120, rate: DisplayRate::Hz60, ..Config::default() };
    let draw = |bc: bool| {
        let base = wgpu::Features::FLOAT32_FILTERABLE | if bc { wgpu::Features::TEXTURE_COMPRESSION_BC } else { wgpu::Features::empty() };
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor { required_features: adapter.features() & base, ..Default::default() })).unwrap();
        pollster::block_on(run(&device, &queue, &a, &o, &Script::first_lap(), &cfg)).unwrap()
    };
    let (gpu, cpu) = (draw(true), draw(false));
    let (x, y) = (rgba(&gpu.shots[0].png, 640), rgba(&cpu.shots[0].png, 640));
    let diff = x.iter().zip(&y).map(|(a, b)| (i32::from(*a) - i32::from(*b)).unsigned_abs() as f64).sum::<f64>() / x.len() as f64;
    let big = x.chunks(4).zip(y.chunks(4)).filter(|(a, b)| a.iter().zip(*b).any(|(p, q)| p.abs_diff(*q) > 24)).count() as f64 / (x.len() / 4) as f64;
    println!(
        "FIG bc_fallback.uploaded_gpu={} bc_fallback.uploaded_cpu={} bc_fallback.requested={} bc_fallback.models={} bc_fallback.draws={} bc_fallback.pipelines={} bc_fallback.mean_abs_diff={diff:.3} bc_fallback.pixels_off_by_24={big:.4}",
        gpu.stats.textures_uploaded, cpu.stats.textures_uploaded, gpu.stats.textures_requested, gpu.stats.models, gpu.stats.draws, gpu.stats.pipelines
    );
    assert_eq!(gpu.stats.textures_uploaded, cpu.stats.textures_uploaded);
    assert_eq!(cpu.stats.build_errors, 0, "{:?}", cpu.stats.first_error);
    assert!(diff < 1.0 && big < 0.01, "CPU-decoded frame differs: mean {diff}, {big} of the pixels");
}
