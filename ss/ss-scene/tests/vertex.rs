//! The engine-fed matrices against the interpreter: a real vertex shader fed `TransViewProj` as `engine_constant` builds it
//! must put a vertex at `v * ViewProj` (row vectors), which pins the register layout (register k = column k).
mod common;
use ss_assets::ark::{find, sniff, stream_hash, ArkSource, Kind};
use ss_assets::model::{decode_positions, Model, StreamLoc};
use ss_materials::{model_materials, Library};
use ss_scene::scene::{engine_constant, mul, Camera};
use ss_shader::interp::{run, Host, Inputs, Lod};
use ss_shader::{File, Op};

struct NoTex;
impl Host for NoTex {
    fn sample(&mut self, _: u32, _: Lod, _: [f32; 4]) -> [f32; 4] {
        [0.0; 4]
    }
}

fn camera() -> Camera {
    let (eye, at) = ([0.0f32, 100.0, -300.0], [0.0f32, 0.0, 0.0]);
    let sub = |a: [f32; 3], b: [f32; 3]| [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    let norm = |a: [f32; 3]| {
        let l = (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt();
        [a[0] / l, a[1] / l, a[2] / l]
    };
    let cross = |a: [f32; 3], b: [f32; 3]| [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
    let dot = |a: [f32; 3], b: [f32; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let z = norm(sub(at, eye));
    let x = norm(cross([0.0, 1.0, 0.0], z));
    let y = cross(z, x);
    let view = [x[0], y[0], z[0], 0.0, x[1], y[1], z[1], 0.0, x[2], y[2], z[2], 0.0, -dot(x, eye), -dot(y, eye), -dot(z, eye), 1.0];
    let (n, f, h) = (1.0f32, 2000.0f32, 1.0 / (30.0f32.to_radians()).tan());
    let proj = [h * 9.0 / 16.0, 0.0, 0.0, 0.0, 0.0, h, 0.0, 0.0, 0.0, 0.0, f / (f - n), 1.0, 0.0, 0.0, -n * f / (f - n), 0.0];
    Camera { view, proj, eye }
}

#[test]
fn trans_view_proj_puts_vertices_at_v_times_view_proj() {
    let data = data_or_skip!();
    let (_, main, statics, stream) = common::levels(&data).into_iter().find(|l| l.0 == "end_sequence").unwrap();
    let lib = Library::from_ark(&main);
    let cam = camera();
    let vp = mul(&cam.view, &cam.proj);
    let (mut shaders, mut vertices, mut worst) = (0, 0, 0.0f32);
    let mut seen = std::collections::BTreeSet::new();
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
        let meshes = m.meshes(st);
        for en in model_materials(&m, &[&lib], 1).entries {
            let Ok(mat) = en.material else { continue };
            let Some(mesh) = meshes.iter().find(|x| Some(x.node) == en.node) else { continue };
            let vs_code = mat.shader.vs_code();
            if !seen.insert(vs_code.to_vec()) {
                continue;
            }
            let Ok(sh) = ss_shader::parse(vs_code) else { continue };
            let Ok(b) = mat.bindings() else { continue };
            let Some(tvp) = b.iter().find(|x| x.name == "TransViewProj" && x.stage == ss_shader::Stage::Vertex) else { continue };
            if sh.insts.iter().any(|i| matches!(i.op, Op::Loop | Op::Rep | Op::Call | Op::If | Op::Ifc)) {
                continue;
            }
            let decl = &m.decls[mesh.decl];
            let pos_in = sh.decls.iter().find(|d| d.file == File::Input && d.usage == ss_shader::usage::POSITION && d.usage_index == 0).map(|d| d.index);
            let pos_out = sh.decls.iter().find(|d| d.file == File::Output && d.usage == ss_shader::usage::POSITION && d.usage_index == 0).map(|d| d.index);
            let (Some(pi), Some(po)) = (pos_in, pos_out) else { continue };
            let Ok(pos) = decode_positions(mesh.vertices, mesh.stride, decl) else { continue };
            let mut inp = Inputs::default();
            let reg = tvp.code_register() as usize;
            for (i, row) in engine_constant("TransViewProj", 4, &cam).unwrap().into_iter().enumerate() {
                inp.consts[reg + i] = row;
            }
            for (name, base) in [("Trans", 0usize), ("NormalTrans", 0)] {
                if let Some(t) = b.iter().find(|x| x.name == name && x.stage == ss_shader::Stage::Vertex) {
                    for (i, row) in engine_constant(name, t.count as usize, &cam).unwrap_or_default().into_iter().enumerate() {
                        inp.consts[t.code_register() as usize + base + i] = row;
                    }
                }
            }
            for p in pos.iter().take(4) {
                inp.v[pi as usize] = [p[0], p[1], p[2], 1.0];
                let Ok(out) = run(&sh, &inp, &mut NoTex) else { continue };
                let want: Vec<f32> = (0..4).map(|c| p[0] * vp[c] + p[1] * vp[4 + c] + p[2] * vp[8 + c] + vp[12 + c]).collect();
                let got = out.o[po as usize];
                let err = (0..4).map(|c| (got[c] - want[c]).abs() / want[3].abs().max(1.0)).fold(0.0, f32::max);
                worst = worst.max(err);
                vertices += 1;
            }
            shaders += 1;
        }
    }
    println!("FIG scene.vertex_check: shaders={shaders} vertices={vertices} worst_relative_error={worst:e}");
    assert!(shaders > 5 && vertices > 20);
    assert!(worst < 1e-3, "worst relative error {worst}");
}
