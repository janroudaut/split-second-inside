//! Menu flow over the real `resident.ark` (skipped without the game folder or a GPU adapter): the lists come from the data, the
//! menu draws through the overlay pass and returns a race selection.
mod common;
use ss_frontend::flow::Key;
use ss_frontend::screens::Language;
use ss_sandbox::menu::{menu_data, MenuLayer, ResidentSource};
use ss_settings::{Env, MemoryStorage, Settings};

#[test]
fn the_lists_come_from_the_archive() {
    let data = data_or_skip!();
    let resident = common::resident(&data);
    let d = menu_data(&resident);
    println!("FIG menu.vehicles={} menu.tracks={}", d.cars.len(), d.tracks.len());
    assert!(d.cars.len() >= 60 && d.cars.iter().any(|c| c.0 == "musclecar_12"), "{} cars", d.cars.len());
    let src = ResidentSource(&resident);
    use ss_frontend::screens::Source;
    assert!(src.read("ui/frontend/flash/fe_pressstart_overlay.gfx").is_some());
    assert!(src.read("_unnamed/9ffa88c5.txt").is_some());
    assert!(src.read("nothing/here").is_none());
}

#[test]
fn the_menu_draws_on_the_gpu_and_reaches_a_race() {
    let data = data_or_skip!();
    let instance = wgpu::Instance::default();
    let Ok(adapter) = pollster::block_on(instance.request_adapter(&Default::default())) else { return eprintln!("no adapter: skipped") };
    let (device, queue) = pollster::block_on(adapter.request_device(&Default::default())).unwrap();
    let resident = common::resident(&data);
    let format = wgpu::TextureFormat::Rgba8Unorm;
    let mut layer = MenuLayer::new(&device, format, &resident, Language::French, Settings::default(), Env::default(), Box::new(MemoryStorage::default())).expect("menu");
    let (w, h) = (1280u32, 720u32);
    let tex = device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let view = tex.create_view(&Default::default());
    let lit = |layer: &mut MenuLayer| {
        layer.draw(&device, &queue, &view, (w, h), 0.0);
        let buf = device.create_buffer(&wgpu::BufferDescriptor { label: None, size: u64::from(w * h * 4), usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ, mapped_at_creation: false });
        let mut enc = device.create_command_encoder(&Default::default());
        enc.copy_texture_to_buffer(
            tex.as_image_copy(),
            wgpu::TexelCopyBufferInfo { buffer: &buf, layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(w * 4), rows_per_image: Some(h) } },
            wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        );
        queue.submit([enc.finish()]);
        buf.slice(..).map_async(wgpu::MapMode::Read, |r| r.unwrap());
        device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
        let view = buf.slice(..).get_mapped_range().expect("mapped");
        view.chunks_exact(4).filter(|p| p[0] > 90 || p[1] > 90 || p[2] > 90).count()
    };
    for _ in 0..30 {
        layer.menu.update(1.0 / 30.0);
    }
    let title = lit(&mut layer);
    println!("FIG menu.title_lit_pixels={title}");
    assert!(title > 300, "the press-start text reaches the target ({title} bright pixels)");
    for k in [Key::Accept, Key::Accept, Key::Accept, Key::Accept, Key::Accept] {
        layer.menu.key(k);
        layer.menu.update(0.1);
    }
    assert!(layer.menu.selection().is_some());
}
