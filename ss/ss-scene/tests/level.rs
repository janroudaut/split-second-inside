//! A level's static models through the scene renderer on a software adapter: every (pass, material) combination used by the
//! models gets its pipeline, then one frame is recorded. Skips without the game data or without an adapter.
mod common;
use ss_assets::ark::{find, sniff, stream_hash, ArkSource, Kind};
use ss_assets::model::{Model, StreamLoc};
use ss_materials::Library;
use ss_scene::scene::{Camera, IDENTITY};
use ss_scene::{Scene, Targets, Tweaks};
use std::collections::BTreeMap;
use std::time::Instant;

fn gpu() -> Option<(wgpu::Device, wgpu::Queue)> {
    let instance = wgpu::Instance::default();
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions::default())).ok()?;
    eprintln!("adapter: {:?}", adapter.get_info());
    pollster::block_on(adapter.request_device(&Default::default())).ok()
}

/// `SS_SCENE_LEVELS=all` or a comma list; the default is the smallest level.
fn wanted(name: &str) -> bool {
    match std::env::var("SS_SCENE_LEVELS") {
        Ok(v) => v == "all" || v.split(',').any(|x| x == name),
        Err(_) => name == "end_sequence",
    }
}

#[test]
fn level_pipelines_and_frame() {
    let data = data_or_skip!();
    let Some((device, queue)) = gpu() else { return eprintln!("no adapter: skipped") };
    for (name, main, statics, stream) in common::levels(&data).into_iter().filter(|l| wanted(&l.0)) {
        one_level(&device, &queue, &name, &main, &statics, &stream, Tweaks::default());
        if name == "end_sequence" || name == "airport_test_03" {
            one_level(&device, &queue, &format!("{name}+tweaks"), &main, &statics, &stream, Tweaks { pre_z: true, alpha_test: true });
        }
    }
}

fn one_level(device: &wgpu::Device, queue: &wgpu::Queue, name: &str, main: &common::FileArk, statics: &common::FileArk, stream: &common::FileArk, tweaks: Tweaks) {
    let lib = Library::from_ark(main);
    let mut scene = Scene::with_tweaks(device, queue, tweaks);
    let t0 = Instant::now();
    let (mut models, mut draws, mut skipped, mut missing, mut not_drawn, mut gaps) = (0, 0, 0, 0, 0, 0);
    let mut errors: BTreeMap<String, usize> = BTreeMap::new();
    for e in statics.entries().iter().filter(|e| e.stored > 0) {
        let Some(d) = statics.read(e) else { continue };
        if sniff(&d) != Kind::R0108 {
            continue;
        }
        let Ok(m) = Model::parse(&d) else { continue };
        let bin;
        let st: &[u8] = match m.stream_loc(&d) {
            StreamLoc::Internal(s) => &d[s..],
            StreamLoc::External => match find(stream.entries(), stream_hash(e.hash)).and_then(|be| stream.read(be)) {
                Some(b) => {
                    bin = b;
                    &bin[12..]
                }
                None => continue,
            },
            StreamLoc::None => continue,
        };
        let rep = pollster::block_on(scene.add_model(device, &m, st, &[&lib], 1));
        models += 1;
        draws += rep.draws;
        skipped += rep.meshes_skipped;
        missing += rep.missing_material;
        not_drawn += rep.not_drawn_pass;
        gaps += rep.input_gaps;
        for err in rep.build_errors {
            *errors.entry(err.replace("\n", " ").chars().take(420).collect()).or_default() += 1;
        }
    }
    let (nvs, nps) = scene.shader_count();
    println!(
        "FIG scene.{name}: models={models} draws={draws} pipelines={} vs_modules={nvs} ps_modules={nps} skipped_meshes={skipped} missing_material={missing} other_pass_entries={not_drawn} input_gaps={gaps} build_errors={} secs={:.1}",
        scene.pipeline_count(),
        errors.values().sum::<usize>(),
        t0.elapsed().as_secs_f32()
    );
    for (k, v) in &errors {
        println!("ERR {v} x {k}");
    }
    assert_eq!(gaps, 0);
    assert!(errors.is_empty(), "pipeline failures: {errors:?}");
    assert!(scene.pipeline_count() > 0);

    let t = Targets::new(device, 640, 360);
    let cam = Camera { view: IDENTITY, proj: IDENTITY, eye: [0.0; 3] };
    scene.finish();
    scene.set_camera(queue, &cam);
    let mut enc = device.create_command_encoder(&Default::default());
    let counts = scene.render(&mut enc, &t, &cam, [0.0, 0.0, 1.0, 1.0]);
    queue.submit([enc.finish()]);
    println!("FIG scene.{name}.frame: gbuffer_draws={} forward_draws={}", counts[0], counts[1]);
}
