//! Headless passes on a software adapter (lavapipe under Linux). Skips when no adapter is available.
use ss_render::graph::PostParams;
use ss_render::post::{Bright, Curve, ExpLum, Exposure, Inputs, LogLum, Pass, PostChain, Tone, Uniforms, check_output_format, gaussian, reference};
use ss_render::targets::{Caps, RenderTargets, TargetId as T};
use ss_render::wgpu;

struct Gpu {
    device: wgpu::Device,
    queue: wgpu::Queue,
    caps: Caps,
}

fn gpu() -> Option<Gpu> {
    let instance = wgpu::Instance::default();
    let Ok(adapter) = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions::default())) else {
        eprintln!("skip: no wgpu adapter (backends compiled in: {:?})", pollster::block_on(instance.enumerate_adapters(wgpu::Backends::all())).len());
        return None;
    };
    eprintln!("adapter: {:?}", adapter.get_info());
    let (device, queue) = pollster::block_on(adapter.request_device(&Default::default())).ok()?;
    Some(Gpu { device, queue, caps: Caps::probe(&adapter) })
}

fn clear(g: &Gpu, view: &wgpu::TextureView, c: [f64; 4]) {
    let mut enc = g.device.create_command_encoder(&Default::default());
    drop(enc.begin_render_pass(&wgpu::RenderPassDescriptor {
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color { r: c[0], g: c[1], b: c[2], a: c[3] }), store: wgpu::StoreOp::Store },
        })],
        ..Default::default()
    }));
    g.queue.submit([enc.finish()]);
}

fn read(g: &Gpu, tex: &wgpu::Texture, bpp: u32) -> Vec<u8> {
    let s = tex.size();
    let row = (s.width * bpp).next_multiple_of(256);
    let buf = g.device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: (row * s.height) as u64,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut enc = g.device.create_command_encoder(&Default::default());
    enc.copy_texture_to_buffer(
        tex.as_image_copy(),
        wgpu::TexelCopyBufferInfo { buffer: &buf, layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: None } },
        s,
    );
    g.queue.submit([enc.finish()]);
    buf.slice(..).map_async(wgpu::MapMode::Read, |r| r.unwrap());
    g.device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
    let data = buf.slice(..).get_mapped_range().unwrap();
    (0..s.height).flat_map(|y| data[(y * row) as usize..(y * row + s.width * bpp) as usize].to_vec()).collect()
}

fn f32s(b: &[u8]) -> Vec<f32> {
    b.chunks(4).map(|c| f32::from_le_bytes(c.try_into().unwrap())).collect()
}

fn half(b: u16) -> f32 {
    let (s, e, m) = ((b >> 15) as i32, ((b >> 10) & 31) as i32, (b & 1023) as f32);
    let v = if e == 0 { m / 1024.0 * 2f32.powi(-14) } else { (1.0 + m / 1024.0) * 2f32.powi(e - 15) };
    if s == 1 { -v } else { v }
}

fn texture(g: &Gpu, format: wgpu::TextureFormat, w: u32, h: u32) -> wgpu::Texture {
    g.device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    })
}

fn submit(g: &Gpu, f: impl FnOnce(&mut wgpu::CommandEncoder)) {
    let mut enc = g.device.create_command_encoder(&Default::default());
    f(&mut enc);
    g.queue.submit([enc.finish()]);
}

#[test]
fn caps_of_the_test_adapter() {
    let Some(g) = gpu() else { return };
    assert!(g.caps.rgba16f && g.caps.r32f, "{:?}", g.caps);
    assert!(g.caps.depth.is_some());
}

#[test]
fn copy_and_unpack_passes() {
    let Some(g) = gpu() else { return };
    let rt = RenderTargets::new(&g.device, g.caps, 64, 64).unwrap();
    let mut post = PostChain::new(&g.device);
    clear(&g, rt.view(T::Scene), [0.25, 0.5, 0.75, 1.0]);
    submit(&g, |e| {
        post.draw(e, Pass::Copy { unpack: false }, &Uniforms::default(), &Inputs { a: Some(rt.view(T::Scene)), ..Default::default() }, rt.view(T::HalfHdr), rt.format(T::HalfHdr));
        post.draw(e, Pass::Copy { unpack: true }, &Uniforms::default(), &Inputs { a: Some(rt.view(T::Scene)), ..Default::default() }, rt.view(T::QuartHdr), rt.format(T::QuartHdr));
    });
    let h: Vec<f32> = read(&g, rt.texture(T::HalfHdr), 8).chunks(2).map(|c| half(u16::from_le_bytes([c[0], c[1]]))).collect();
    assert_eq!(&h[..4], &[0.25, 0.5, 0.75, 1.0]);
    assert_eq!(h.len(), 32 * 32 * 4);
    let q: Vec<f32> = read(&g, rt.texture(T::QuartHdr), 8).chunks(2).map(|c| half(u16::from_le_bytes([c[0], c[1]]))).collect();
    for (i, x) in [0.25, 0.5, 0.75].into_iter().enumerate() {
        assert!((q[i] - reference::unpack(x)).abs() < 2e-3, "{} vs {}", q[i], reference::unpack(x));
    }
}

#[test]
fn gaussian_of_a_flat_image_is_flat() {
    let Some(g) = gpu() else { return };
    let rt = RenderTargets::new(&g.device, g.caps, 64, 64).unwrap();
    let mut post = PostChain::new(&g.device);
    clear(&g, rt.view(T::HalfHdr), [0.5, 0.25, 1.0, 1.0]);
    let u = gaussian([1.0 / 32.0; 2], [1.0, 0.0], 2.0);
    assert!((u.0.iter().map(|t| t[2]).take(13).sum::<f32>() - 1.0).abs() < 1e-5);
    submit(&g, |e| post.draw(e, Pass::Gauss, &u, &Inputs { a: Some(rt.view(T::HalfHdr)), ..Default::default() }, rt.view(T::HalfHdrTemp), rt.format(T::HalfHdrTemp)));
    let h: Vec<f32> = read(&g, rt.texture(T::HalfHdrTemp), 8).chunks(2).map(|c| half(u16::from_le_bytes([c[0], c[1]]))).collect();
    for p in h.chunks(4) {
        assert!((p[0] - 0.5).abs() < 2e-3 && (p[1] - 0.25).abs() < 2e-3 && (p[2] - 1.0).abs() < 2e-3);
    }
}

fn params(tone: Tone) -> PostParams {
    let e = Exposure { a: 0.8, b: 0.6 };
    PostParams {
        log: LogLum { taps: [[0.0; 2]; 4], lo: 0.001, hi: 3.0, rect: [0.0, 0.0, 1.0, 1.0] },
        exp: ExpLum { rate: 0.5, mix: 0.7, mul: 1.1, add: 0.05 },
        bright: Bright { exposure: e, threshold: 0.1, tone: [0.8, 0.9, 1.0] },
        tone,
        grade: None,
        blur_passes: 1,
        blur_sigma: 2.0,
        lum_blur_passes: 2,
    }
}

fn tone(filmic: bool, bloom: bool, gamma: bool) -> Tone {
    Tone {
        exposure: Exposure { a: 0.8, b: 0.6 },
        curve: if filmic { Curve::Filmic { g: 0.9, w: 0.4, k: 1.3 } } else { Curve::Reinhard { white: 1.5 } },
        bloom_curve: bloom.then_some(1.2),
        gamma,
    }
}

#[test]
fn frame_matches_the_reference_for_all_eight_tone_mapper_variants() {
    let Some(g) = gpu() else { return };
    let rt = RenderTargets::new(&g.device, g.caps, 64, 64).unwrap();
    let mut post = PostChain::new(&g.device);
    let out = texture(&g, wgpu::TextureFormat::Rgba8Unorm, 8, 8);
    let ov = out.create_view(&Default::default());
    let scene = [0.5f32, 0.25, 0.125];
    let mut seen = std::collections::HashSet::new();
    for variant in 0..8 {
        let (filmic, bloom, gamma) = (variant & 1 != 0, variant & 2 != 0, variant & 4 != 0);
        let p = params(tone(filmic, bloom, gamma));
        clear(&g, rt.view(T::Scene), [0.5, 0.25, 0.125, 1.0]);
        clear(&g, rt.view(T::LastAvgLuminance), [0.0; 4]);
        submit(&g, |e| post.frame(e, &rt, &p, &ov, wgpu::TextureFormat::Rgba8Unorm).unwrap());
        let x = reference::log_luminance(scene, p.log.lo, p.log.hi);
        let lum = reference::exp_luminance(x, 0.0, &p.exp);
        let l = f32s(&read(&g, rt.texture(T::AlOne), 4))[0];
        assert!((l - lum).abs() < 1e-3 * lum.max(1.0), "luminance {l} vs {lum}");
        let br = reference::bright(&p.bright, scene, lum);
        let want = reference::tonemap(&p.tone, scene, lum, br);
        let got = read(&g, &out, 4);
        seen.insert(got[..3].to_vec());
        for i in 0..3 {
            let w = (want[i].clamp(0.0, 1.0) * 255.0).round();
            assert!((got[i] as f32 - w).abs() <= 2.0, "variant {variant} ch {i}: {} vs {w}", got[i]);
        }
        // the new average is stored for the next frame
        let last = f32s(&read(&g, rt.texture(T::LastAvgLuminance), 4))[0];
        assert!((last - l).abs() < 1e-6);
    }
    assert!(seen.len() >= 6, "variants must differ: {seen:?}");
}

#[test]
fn adaptation_moves_toward_the_target_over_frames() {
    let Some(g) = gpu() else { return };
    let rt = RenderTargets::new(&g.device, g.caps, 64, 64).unwrap();
    let mut post = PostChain::new(&g.device);
    let out = texture(&g, wgpu::TextureFormat::Rgba8Unorm, 8, 8);
    let ov = out.create_view(&Default::default());
    let p = params(tone(false, false, false));
    clear(&g, rt.view(T::Scene), [1.0, 1.0, 1.0, 1.0]);
    clear(&g, rt.view(T::LastAvgLuminance), [0.0; 4]);
    let mut last = 0.0;
    let x = reference::log_luminance([1.0; 3], p.log.lo, p.log.hi);
    for _ in 0..3 {
        submit(&g, |e| post.frame(e, &rt, &p, &ov, wgpu::TextureFormat::Rgba8Unorm).unwrap());
        let l = f32s(&read(&g, rt.texture(T::AlOne), 4))[0];
        let want = reference::exp_luminance(x, last, &p.exp);
        assert!((l - want).abs() < 1e-3 * want.max(1.0), "{l} vs {want}");
        last = l;
    }
}

#[test]
fn srgb_outputs_are_refused() {
    assert!(check_output_format(wgpu::TextureFormat::Rgba8UnormSrgb).is_err());
    assert!(check_output_format(wgpu::TextureFormat::Bgra8Unorm).is_ok());
}

#[test]
fn settled_exposure_follows_key_over_average() {
    let Some(g) = gpu() else { return };
    let rt = RenderTargets::new(&g.device, g.caps, 64, 64).unwrap();
    let mut post = PostChain::new(&g.device);
    let out = texture(&g, wgpu::TextureFormat::Rgba8Unorm, 8, 8);
    let ov = out.create_view(&Default::default());
    let (key, hi) = (0.19, 5.0);
    let exposure = Exposure { a: key, b: 1.0 };
    let p = PostParams {
        log: LogLum { taps: [[-0.015, -0.015], [0.015, -0.015], [-0.015, 0.015], [0.015, 0.015]], lo: 0.045, hi, rect: [0.0, 0.0, 1.0, 1.0] },
        exp: ExpLum { rate: 0.1, mix: 1.0, mul: 1.0, add: 0.0 },
        bright: Bright { exposure, threshold: 10.0, tone: [1.0; 3] },
        tone: Tone { exposure, curve: Curve::Reinhard { white: 1e9 }, bloom_curve: None, gamma: false },
        grade: None,
        blur_passes: 1,
        blur_sigma: 1.0,
        lum_blur_passes: 8,
    };
    clear(&g, rt.view(T::Scene), [0.8, 0.8, 0.8, 1.0]);
    clear(&g, rt.view(T::LastAvgLuminance), [0.0; 4]);
    submit(&g, |e| post.adapt(e, &rt, &p, 90));
    submit(&g, |e| post.frame(e, &rt, &p, &ov, wgpu::TextureFormat::Rgba8Unorm).unwrap());
    let l = f32s(&read(&g, rt.texture(T::AlOne), 4))[0];
    let want = 1.0 / 0.8;
    assert!((l - want).abs() < 0.05 * want, "luminance texel {l}, expected {want}");
    let got = read(&g, &out, 4)[0] as f32 / 255.0;
    assert!((got - key / (1.0 + key)).abs() < 0.01, "grey 0.8 must come out at the key through the curve: {got}");
}

#[test]
fn luminance_above_one_is_clamped_so_the_exposure_stops_at_the_key() {
    let Some(g) = gpu() else { return };
    let rt = RenderTargets::new(&g.device, g.caps, 64, 64).unwrap();
    let mut post = PostChain::new(&g.device);
    let out = texture(&g, wgpu::TextureFormat::Rgba8Unorm, 8, 8);
    let ov = out.create_view(&Default::default());
    let exposure = Exposure { a: 0.19, b: 1.0 };
    let p = PostParams {
        log: LogLum { taps: [[-1.0 / 32.0, -1.0 / 32.0], [1.0 / 32.0, -1.0 / 32.0], [-1.0 / 32.0, 1.0 / 32.0], [1.0 / 32.0, 1.0 / 32.0]], lo: 0.045, hi: 5.0, rect: [1.0 / 16.0, 1.0 / 16.0, 0.875, 0.875] },
        exp: ExpLum { rate: 1.0, mix: 1.0, mul: 1.0, add: 0.0 },
        bright: Bright { exposure, threshold: 10.0, tone: [1.0; 3] },
        tone: Tone { exposure, curve: Curve::Reinhard { white: 1e9 }, bloom_curve: None, gamma: false },
        grade: None,
        blur_passes: 1,
        blur_sigma: 1.0,
        lum_blur_passes: 8,
    };
    clear(&g, rt.view(T::Scene), [3.0, 3.0, 3.0, 1.0]);
    clear(&g, rt.view(T::LastAvgLuminance), [0.0; 4]);
    submit(&g, |e| post.frame(e, &rt, &p, &ov, wgpu::TextureFormat::Rgba8Unorm).unwrap());
    let l = f32s(&read(&g, rt.texture(T::AlOne), 4))[0];
    assert!((l - 1.0).abs() < 1e-3, "the stored luminance saturates at 1 (MulAdd = 1, 0): {l}");
    let x = 3.0 * 0.19;
    let got = read(&g, &out, 4)[0] as f32 / 255.0;
    assert!((got - x / (1.0 + x)).abs() < 0.01, "exposure is the key itself above 1: {got}");
}

fn grade(blend: f32) -> ss_render::post::Grade {
    ss_render::post::Grade { input_blend: blend, gradient: [0.0; 4], gradient_band: [0.0, 1.0], vignette_colour: [0.0; 3], vignette: [0.0, 0.0, 10.0, 10.0], cube_blend: 0.0 }
}

#[test]
fn grade_pass_cube_lookup_and_passthrough() {
    let Some(g) = gpu() else { return };
    let src = texture(&g, wgpu::TextureFormat::Rgba8Unorm, 8, 8);
    clear(&g, &src.create_view(&Default::default()), [0.25, 0.5, 0.75, 1.0]);
    let cube = texture(&g, wgpu::TextureFormat::Rgba8Unorm, 1024, 32);
    clear(&g, &cube.create_view(&Default::default()), [0.2, 0.4, 0.6, 1.0]);
    let out = texture(&g, wgpu::TextureFormat::Rgba8Unorm, 8, 8);
    let mut post = PostChain::new(&g.device);
    for (blend, want) in [(0.0, [0.25, 0.5, 0.75]), (1.0, [0.2, 0.4, 0.6])] {
        let inp = Inputs { a: Some(&src.create_view(&Default::default())), b: Some(&cube.create_view(&Default::default())), ..Default::default() };
        submit(&g, |e| post.draw(e, Pass::Grade, &grade(blend).pack(), &inp, &out.create_view(&Default::default()), wgpu::TextureFormat::Rgba8Unorm));
        let px = read(&g, &out, 4);
        for k in 0..3 {
            assert!((px[k] as f32 / 255.0 - want[k]).abs() < 0.01, "blend {blend}: {:?}", &px[..4]);
        }
    }
}
