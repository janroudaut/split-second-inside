//! Runs the translated WGSL of texture-free shaders in a compute pass on a real adapter and compares it with the
//! interpreter on random inputs. Skips when `out/` or an adapter is absent.
use ss_shader::interp::{Host, Inputs, Lod, run};
use ss_shader::wgsl::{Options, translate_with};
use ss_shader::*;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

struct NoTex;
impl Host for NoTex {
    fn sample(&mut self, _: u32, _: Lod, _: [f32; 4]) -> [f32; 4] {
        unreachable!()
    }
}

struct Rng(u64);
impl Rng {
    fn f(&mut self, lo: f32, hi: f32) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        lo + (hi - lo) * ((self.0 >> 40) as f32 / (1u64 << 24) as f32)
    }
}

fn distinct_shaders() -> Vec<Vec<u8>> {
    fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
        let Ok(rd) = std::fs::read_dir(dir) else { return };
        for e in rd.flatten() {
            let p = e.path();
            // out/preview and out/viewer hold copies of extracted files
            if p.is_dir() && p.parent().is_some_and(|q| q.ends_with("out")) && matches!(p.file_name().and_then(|n| n.to_str()), Some("preview" | "viewer")) {
                continue;
            }
            if p.is_dir() {
                walk(&p, out);
            } else if p.extension().is_some_and(|x| x == "cxf" || x == "fxc") {
                out.push(p);
            }
        }
    }
    let mut files = Vec::new();
    walk(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../out"), &mut files);
    files.sort();
    let mut set = BTreeSet::new();
    for f in files {
        let d = std::fs::read(f).unwrap();
        set.extend(scan(&d).into_iter().map(|(_, b)| b.to_vec()));
    }
    set.into_iter().collect()
}

const CASES: usize = 32;

fn parse_ok(sh: &Shader) -> bool {
    let mut depth = 0i32;
    for i in &sh.insts {
        match i.op {
            Op::If | Op::Ifc | Op::Rep => depth += 1,
            Op::EndIf | Op::EndRep => depth -= 1,
            _ => {}
        }
    }
    depth == 0
}
struct Gpu {
    device: wgpu::Device,
    queue: wgpu::Queue,
}

/// Runs `sh` on the adapter for CASES random inputs; returns (compared components, skipped components, mismatches).
fn check(g: &Gpu, sh: &Shader, rng: &mut Rng, tag: usize, temps: bool) -> (usize, usize, Vec<String>) {
    let (device, queue) = (&g.device, &g.queue);
    let (mut cases, mut skipped, mut bad) = (0, 0, Vec::new());
    let ran = tag;
        let tr = translate_with(sh, Options { expose_temps: temps }).unwrap();
        let info = &tr.info;
        let nin = info.body_inputs.len();
        let nout = info.body_outputs.len();
        let mut src = tr.wgsl.clone();
        src.push_str(&format!("@group(3) @binding(0) var<storage, read> gin: array<vec4<f32>>;\n@group(3) @binding(1) var<storage, read_write> gout: array<vec4<f32>>;\n"));
        src.push_str("@compute @workgroup_size(32) fn cs_main(@builtin(global_invocation_id) id: vec3<u32>) {\n  let n = id.x;\n  var b: In;\n");
        for (k, name) in info.body_inputs.iter().enumerate() {
            let rhs = format!("gin[n * {nin}u + {k}u]");
            let _ = match name.as_str() {
                "vface" | "dummy" => std::fmt::Write::write_fmt(&mut src, format_args!("  b.{name} = {rhs}.x;\n")),
                _ => std::fmt::Write::write_fmt(&mut src, format_args!("  b.{name} = {rhs};\n")),
            };
        }
        src.push_str("  let r = sm3_main(b);\n");
        for (k, name) in info.body_outputs.iter().enumerate() {
            let v = if matches!(name.as_str(), "depth" | "dummy") { format!("vec4<f32>(r.{name}, 0.0, 0.0, 0.0)") } else { format!("r.{name}") };
            let _ = std::fmt::Write::write_fmt(&mut src, format_args!("  gout[n * {nout}u + {k}u] = {v};\n"));
        }
        src.push_str("}\n");

        let mut consts = vec![[0.0f32; 4]; 256];
        for c in consts.iter_mut().flatten() {
            *c = rng.f(-1.5, 2.0);
        }
        let ints: Vec<[i32; 4]> = (0..16).map(|_| [rng.f(0.0, 4.0) as i32, 0, 1, 0]).collect();
        let bools: Vec<u32> = (0..32).map(|_| (rng.f(0.0, 1.0) > 0.5) as u32).collect();
        let mut gin = Vec::new();
        let mut inputs = Vec::new();
        for _ in 0..CASES {
            let mut inp = Inputs::default();
            inp.consts = consts.clone();
            inp.ints.copy_from_slice(&ints);
            for (b, v) in inp.bools.iter_mut().zip(&bools) {
                *b = *v != 0;
            }
            for name in &info.body_inputs {
                let q: [f32; 4] = std::array::from_fn(|_| rng.f(-1.5, 2.0));
                match name.as_str() {
                    "vpos" => inp.vpos = q,
                    "vface" => inp.vface = if q[0] > 0.0 { 1.0 } else { -1.0 },
                    "dummy" => {}
                    v => inp.v[v[1..].parse::<usize>().unwrap()] = q,
                }
                gin.extend_from_slice(&if name == "vface" { [inp.vface; 4] } else { q });
            }
            inputs.push(inp);
        }

        let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: None, source: wgpu::ShaderSource::Wgsl(src.clone().into()) });
        let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: None,
            layout: None,
            module: &module,
            entry_point: Some("cs_main"),
            compilation_options: Default::default(),
            cache: None,
        });
        let buf = |size: usize, usage| device.create_buffer(&wgpu::BufferDescriptor { label: None, size: size.max(16) as u64, usage, mapped_at_creation: false });
        let u = wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST;
        let st = wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::COPY_SRC;
        let (b_f, b_i, b_b) = (buf(4096, u), buf(256, u), buf(128, u));
        let b_in = buf(gin.len() * 4, st);
        let b_out = buf(CASES * nout * 16, st);
        let b_read = buf(CASES * nout * 16, wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST);
        queue.write_buffer(&b_f, 0, &consts.iter().flatten().flat_map(|f| f.to_le_bytes()).collect::<Vec<_>>());
        queue.write_buffer(&b_i, 0, &ints.iter().flatten().flat_map(|f| f.to_le_bytes()).collect::<Vec<_>>());
        queue.write_buffer(&b_b, 0, &bools.chunks(1).flat_map(|c| [c[0], 0, 0, 0]).flat_map(|f: u32| f.to_le_bytes()).take(128).collect::<Vec<_>>());
        queue.write_buffer(&b_in, 0, &gin.iter().flat_map(|f| f.to_le_bytes()).collect::<Vec<_>>());
        let mut entries0 = Vec::new();
        if info.uses_float_consts {
            entries0.push(wgpu::BindGroupEntry { binding: 0, resource: b_f.as_entire_binding() });
        }
        if info.uses_int_consts {
            entries0.push(wgpu::BindGroupEntry { binding: 1, resource: b_i.as_entire_binding() });
        }
        if info.uses_bool_consts {
            entries0.push(wgpu::BindGroupEntry { binding: 2, resource: b_b.as_entire_binding() });
        }
        let mut enc = device.create_command_encoder(&Default::default());
        {
            let mut pass = enc.begin_compute_pass(&Default::default());
            pass.set_pipeline(&pipeline);
            if !entries0.is_empty() {
                let g0 = device.create_bind_group(&wgpu::BindGroupDescriptor { label: None, layout: &pipeline.get_bind_group_layout(0), entries: &entries0 });
                pass.set_bind_group(0, &g0, &[]);
            }
            let g3 = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: None,
                layout: &pipeline.get_bind_group_layout(3),
                entries: &[wgpu::BindGroupEntry { binding: 0, resource: b_in.as_entire_binding() }, wgpu::BindGroupEntry { binding: 1, resource: b_out.as_entire_binding() }],
            });
            pass.set_bind_group(3, &g3, &[]);
            pass.dispatch_workgroups(1, 1, 1);
        }
        enc.copy_buffer_to_buffer(&b_out, 0, &b_read, 0, (CASES * nout * 16) as u64);
        queue.submit([enc.finish()]);
        if let Some(e) = pollster::block_on(scope.pop()) {
            panic!("wgpu validation error: {e}\n{src}");
        }
        b_read.slice(..).map_async(wgpu::MapMode::Read, |r| r.unwrap());
        device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
        let data: Vec<f32> = b_read.slice(..).get_mapped_range().unwrap().chunks(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect();
        for (n, inp) in inputs.iter().enumerate() {
            let want = run(sh, inp, &mut NoTex).unwrap();
            if want.nonfinite {
                skipped += nout * 4;
                continue;
            }
            for (k, name) in info.body_outputs.iter().enumerate() {
                let w = match name.as_str() {
                    "depth" => [want.depth, 0.0, 0.0, 0.0],
                    "dummy" => continue,
                    s if s.starts_with('r') => want.temps[s[1..].parse::<usize>().unwrap()],
                    s if s.starts_with("oc") => want.oc[s[2..].parse::<usize>().unwrap()],
                    s => want.o[s[1..].parse::<usize>().unwrap()],
                };
                let g = &data[(n * nout + k) * 4..][..4];
                let comps = if name == "depth" { 1 } else { 4 };
                for c in 0..comps {
                    if !w[c].is_finite() || w[c].abs() > 1e4 {
                        skipped += 1;
                        continue;
                    }
                    cases += 1;
                    if !((g[c] - w[c]).abs() <= 3e-3 * w[c].abs().max(1.0)) {
                        if std::env::var("SS_GPU_DUMP").is_ok_and(|v| v == ran.to_string()) {
                            println!("{src}");
                        }
                        bad.push(format!("{:?} shader#{ran} case {n} {name}.{c}: gpu {} interp {}", sh.stage, g[c], w[c]));
                    }
                }
            }
        }
    (cases, skipped, bad)
}


#[test]
fn translated_wgsl_matches_interpreter_on_gpu() {
    let all = distinct_shaders();
    if all.is_empty() {
        eprintln!("skip: out/ absent");
        return;
    }
    let instance = wgpu::Instance::default();
    let Ok(adapter) = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions::default())) else {
        eprintln!("skip: no adapter");
        return;
    };
    let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default())).unwrap();
    eprintln!("adapter: {:?}", adapter.get_info());

    let texture_free = |sh: &Shader| !sh.insts.iter().any(|i| matches!(i.op, Op::TexLd | Op::TexLdl | Op::TexLdd | Op::Dsx | Op::Dsy | Op::TexKill));
    let max: usize = std::env::var("SS_GPU_MAX").ok().and_then(|v| v.parse().ok()).unwrap_or(2000);
    let cands: Vec<(Shader, Vec<u8>)> = all.iter().filter_map(|b| parse(b).ok().map(|s| (s, b.clone()))).filter(|(s, _)| texture_free(s)).collect();
    let step = cands.len().div_ceil(max).max(1);

    let g = Gpu { device, queue };
    let temps = std::env::var("SS_GPU_TEMPS").is_ok();
    let (mut rng, mut ran, mut cases, mut skipped, mut bad) = (Rng(0x9E3779B97F4A7C15), 0, 0, 0, Vec::new());
    for (sh, _) in cands.iter().step_by(step) {
        ran += 1;
        let state = rng.0;
        let (c, sk, b) = check(&g, sh, &mut rng, ran, temps);
        cases += c;
        skipped += sk;
        bad.extend(b);
        if std::env::var("SS_GPU_BISECT").is_ok_and(|v| v == ran.to_string()) {
            for k in 1..=sh.insts.len() {
                let mut p = sh.clone();
                p.insts.truncate(k);
                if !matches!(p.insts[k - 1].op, Op::Rep | Op::If | Op::Ifc | Op::Else) && parse_ok(&p) {
                    let (_, _, b) = check(&g, &p, &mut Rng(state), ran, true);
                    if !b.is_empty() {
                        println!("first divergence after instruction {k}: {:?}\n  {}", sh.insts[k - 1], b[0]);
                        break;
                    }
                }
            }
        }
    }
    println!("GPU shaders={ran} candidates={} components={cases} nonfinite_or_huge_skipped={skipped} mismatches={}", cands.len(), bad.len());
    for b in bad.iter().take(15) {
        println!("  {b}");
    }
    assert!(ran > 0);
    assert!(bad.len() * 200 <= cases, "more than 0.5% mismatches");
}
