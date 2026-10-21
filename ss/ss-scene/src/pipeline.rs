//! Shader modules and render pipelines for a (pass, vertex shader, pixel shader, vertex declaration) combination.
//!
//! Binding layout, fixed by `ss-shader`'s WGSL: vertex constants `@group(0)`, textures and samplers `@group(1)` (pixel
//! 0..15 / 32..47, vertex 16.. / 48..), pixel constants moved to `@group(2)` here because D3D9 keeps two register files
//! and the translator numbers both banks `@group(0) @binding(0)`.
use crate::state::{Pass, PassState};
use ss_materials::render_state::{vertex_elements, vertex_layout, VertexFormat as Vf};
use ss_shader::wgsl::{translate, Translated};
use std::collections::HashMap;
use wgpu::{ColorTargetState, DepthBiasState, DepthStencilState, VertexAttribute, VertexFormat};

pub struct Compiled {
    pub module: wgpu::ShaderModule,
    pub translated: Translated,
}

#[derive(Debug)]
pub enum BuildError {
    Parse(String),
    Translate(String),
    /// Validation message raised by wgpu while creating the module or the pipeline.
    Gpu(String),
}

impl std::fmt::Display for BuildError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            BuildError::Parse(s) | BuildError::Translate(s) | BuildError::Gpu(s) => f.write_str(s),
        }
    }
}

/// Source of the pixel shader as `ss-shader` emits it, adapted to the pipeline layout of this crate: the constant banks
/// move to group 2, `centroid` is dropped (the vertex outputs carry no sampling and one sample per pixel makes it moot) and, for the alpha-test pass, `fs_main` discards below `ALPHAREF` (the fixed-function test does not
/// exist in WebGPU).
pub fn pixel_source(wgsl: &str, alpha_ref: Option<u8>) -> String {
    let mut s = wgsl.replace("@group(0) @binding(", "@group(2) @binding(").replace("@interpolate(perspective, centroid) ", "");
    if let Some(r) = alpha_ref {
        s = s.replacen("@fragment fn fs_main(", "fn fs_inner(", 1);
        s.push_str(&format!(
            "@fragment fn fs_main(a: PsIn) -> PsOut {{\n  let o = fs_inner(a);\n  if (!(o.oc0.a > {:?})) {{ discard; }}\n  return o;\n}}\n",
            f32::from(r) / 255.0
        ));
    }
    s
}

fn fnv(b: &[u8]) -> u64 {
    b.iter().fold(0xcbf2_9ce4_8422_2325, |h, &c| (h ^ u64::from(c)).wrapping_mul(0x100_0000_01b3))
}

/// Modules by bytecode: a shader is translated and compiled once however many pipelines use it.
#[derive(Default)]
pub struct ShaderCache {
    vs: HashMap<u64, std::rc::Rc<Compiled>>,
    ps: HashMap<(u64, Option<u8>), std::rc::Rc<Compiled>>,
}

impl ShaderCache {
    pub fn len(&self) -> (usize, usize) {
        (self.vs.len(), self.ps.len())
    }

    pub fn is_empty(&self) -> bool {
        self.vs.is_empty() && self.ps.is_empty()
    }

    pub async fn vertex(&mut self, device: &wgpu::Device, code: &[u8]) -> Result<std::rc::Rc<Compiled>, BuildError> {
        let key = fnv(code);
        if let Some(c) = self.vs.get(&key) {
            return Ok(c.clone());
        }
        let c = std::rc::Rc::new(compile(device, code, |w| w.to_owned()).await?);
        self.vs.insert(key, c.clone());
        Ok(c)
    }

    pub async fn pixel(&mut self, device: &wgpu::Device, code: &[u8], alpha_ref: Option<u8>) -> Result<std::rc::Rc<Compiled>, BuildError> {
        let key = (fnv(code), alpha_ref);
        if let Some(c) = self.ps.get(&key) {
            return Ok(c.clone());
        }
        let c = std::rc::Rc::new(compile(device, code, |w| pixel_source(w, alpha_ref)).await?);
        self.ps.insert(key, c.clone());
        Ok(c)
    }
}

static CLOCK: std::sync::OnceLock<fn() -> f64> = std::sync::OnceLock::new();

/// The host's millisecond clock (wasm has no `Instant`), for [`timings`].
pub fn set_clock(f: fn() -> f64) {
    let _ = CLOCK.set(f);
}

fn now() -> f64 {
    CLOCK.get().map_or(0.0, |f| f())
}

static YIELD: std::sync::OnceLock<fn() -> std::pin::Pin<Box<dyn std::future::Future<Output = ()>>>> = std::sync::OnceLock::new();

/// The host's yield (see `ss_sandbox::progress::set_yield`): shader modules and pipelines hand control back after `YIELD_EVERY_MS` of work.
pub fn set_yield(f: fn() -> std::pin::Pin<Box<dyn std::future::Future<Output = ()>>>) {
    let _ = YIELD.set(f);
}

const YIELD_EVERY_MS: f64 = 10.0;

async fn yield_due() {
    thread_local!(static LAST: std::cell::Cell<f64> = const { std::cell::Cell::new(0.0) });
    let (Some(f), t) = (YIELD.get(), now()) else { return };
    if t - LAST.with(|l| l.get()) >= YIELD_EVERY_MS {
        f().await;
        LAST.with(|l| l.set(now()));
    }
}

thread_local! {
    static ACC: std::cell::Cell<[f64; 5]> = const { std::cell::Cell::new([0.0; 5]) };
    static UNCHECKED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Browser start-up option (`?fast=1`): shader modules and pipelines are created without awaiting a validation round trip each, so that the browser
/// can compile them in parallel. A failure then surfaces as an uncaptured device error (the host logs it) instead of a `BuildError`.
pub fn set_unchecked(on: bool) {
    UNCHECKED.with(|u| u.set(on));
}

fn unchecked() -> bool {
    UNCHECKED.with(|u| u.get())
}

fn add(i: usize, ms: f64) {
    ACC.with(|a| {
        let mut v = a.get();
        v[i] += ms;
        a.set(v);
    });
}

/// `[parse and translate ms, shader modules ms (with the validation round trip), pipelines ms (same), modules, pipelines]` since the start.
pub fn timings() -> [f64; 5] {
    ACC.with(|a| a.get())
}

async fn compile(device: &wgpu::Device, code: &[u8], adapt: impl FnOnce(&str) -> String) -> Result<Compiled, BuildError> {
    yield_due().await;
    let t0 = now();
    let sh = ss_shader::parse(code).map_err(|e| BuildError::Parse(e.to_string()))?;
    let translated = translate(&sh).map_err(BuildError::Translate)?;
    let t1 = now();
    add(0, t1 - t0);
    if unchecked() {
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: None, source: wgpu::ShaderSource::Wgsl(adapt(&translated.wgsl).into()) });
        add(1, now() - t1);
        add(3, 1.0);
        return Ok(Compiled { module, translated });
    }
    let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: None,
        source: wgpu::ShaderSource::Wgsl(adapt(&translated.wgsl).into()),
    });
    let r = match scope.pop().await {
        Some(e) => Err(BuildError::Gpu(e.to_string())),
        None => Ok(Compiled { module, translated }),
    };
    add(1, now() - t1);
    add(3, 1.0);
    r
}

/// One vertex stream of a model's declaration matched to a vertex shader.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct VertexInput {
    pub stride: u32,
    pub attributes: Vec<(u32, u32, u8)>,
}

fn format_of(f: Vf) -> (VertexFormat, u8) {
    match f {
        Vf::Float32 => (VertexFormat::Float32, 0),
        Vf::Float32x2 => (VertexFormat::Float32x2, 1),
        Vf::Float32x3 => (VertexFormat::Float32x3, 2),
        Vf::Float32x4 => (VertexFormat::Float32x4, 3),
        Vf::Unorm8x4 => (VertexFormat::Unorm8x4, 4),
        Vf::Unorm8x4Bgra => (VertexFormat::Unorm8x4Bgra, 5),
        Vf::Snorm16x2 => (VertexFormat::Snorm16x2, 6),
        Vf::Snorm16x4 => (VertexFormat::Snorm16x4, 7),
        Vf::Unorm16x2 => (VertexFormat::Unorm16x2, 8),
        Vf::Unorm16x4 => (VertexFormat::Unorm16x4, 9),
        Vf::Float16x2 => (VertexFormat::Float16x2, 10),
        Vf::Float16x4 => (VertexFormat::Float16x4, 11),
    }
}

fn wgpu_format(code: u8) -> VertexFormat {
    use VertexFormat::*;
    [Float32, Float32x2, Float32x3, Float32x4, Unorm8x4, Unorm8x4Bgra, Snorm16x2, Snorm16x4, Unorm16x2, Unorm16x4, Float16x2, Float16x4][code as usize]
}

impl VertexInput {
    /// Matches the declaration to the shader's inputs by (usage, index) as D3D9 does. `missing` lists inputs without an
    /// element (D3D9 would read 0, 0, 0, 1; none occurs in the game data).
    pub fn of(decl: &ss_assets::model::Decl, vs: &ss_shader::Shader) -> (VertexInput, usize) {
        let l = vertex_layout(&vertex_elements(decl), vs);
        let attributes = l.attributes.iter().map(|a| (a.shader_location, a.offset, format_of(a.format).1)).collect();
        (VertexInput { stride: decl.stride, attributes }, l.missing.len() + l.unsupported)
    }

    fn wgpu_attributes(&self) -> Vec<VertexAttribute> {
        self.attributes
            .iter()
            .map(|&(location, offset, f)| VertexAttribute { format: wgpu_format(f), offset: u64::from(offset), shader_location: location })
            .collect()
    }
}

pub struct PipelineDesc<'a> {
    pub pass: Pass,
    pub state: PassState,
    pub vs: &'a Compiled,
    pub ps: &'a Compiled,
    pub input: &'a VertexInput,
}

/// Builds a pipeline, reporting a validation failure as `Err` instead of the device's default panic.
pub async fn create(device: &wgpu::Device, d: &PipelineDesc<'_>) -> Result<wgpu::RenderPipeline, BuildError> {
    yield_due().await;
    let t0 = now();
    if unchecked() {
        let p = create_unchecked(device, d);
        add(2, now() - t0);
        add(4, 1.0);
        return Ok(p);
    }
    let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
    let p = create_unchecked(device, d);
    let r = match scope.pop().await {
        Some(e) => Err(BuildError::Gpu(e.to_string())),
        None => Ok(p),
    };
    add(2, now() - t0);
    add(4, 1.0);
    r
}

pub fn create_unchecked(device: &wgpu::Device, d: &PipelineDesc<'_>) -> wgpu::RenderPipeline {
    let st = &d.state;
    let writes = |i: u32| d.ps.translated.info.color_outputs.contains(&i);
    let blend = st.blend.map(|b| b.to_wgpu());
    let targets: Vec<Option<ColorTargetState>> = d
        .pass
        .phase()
        .colour_formats()
        .iter()
        .enumerate()
        .map(|(i, &format)| Some(ColorTargetState { format, blend, write_mask: st.write_mask(i, writes(i as u32)) }))
        .collect();
    let (front_face, cull_mode) = st.cull_face();
    let (constant, slope_scale) = st.bias();
    let attrs = d.input.wgpu_attributes();
    let buffers = [Some(wgpu::VertexBufferLayout { array_stride: u64::from(d.input.stride), step_mode: wgpu::VertexStepMode::Vertex, attributes: &attrs })];
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(d.pass.name()),
        layout: None,
        vertex: wgpu::VertexState { module: &d.vs.module, entry_point: Some("vs_main"), compilation_options: Default::default(), buffers: &buffers },
        fragment: Some(wgpu::FragmentState { module: &d.ps.module, entry_point: Some("fs_main"), compilation_options: Default::default(), targets: &targets }),
        primitive: wgpu::PrimitiveState { front_face, cull_mode, ..Default::default() },
        depth_stencil: Some(DepthStencilState {
            format: crate::graph::DEPTH_FORMAT,
            depth_write_enabled: Some(st.depth_test && st.depth_write),
            depth_compare: Some(if st.depth_test { crate::state::compare(st.depth_func) } else { wgpu::CompareFunction::Always }),
            stencil: Default::default(),
            bias: DepthBiasState { constant, slope_scale, clamp: 0.0 },
        }),
        multisample: Default::default(),
        multiview_mask: None,
        cache: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pixel_source_moves_banks_drops_centroid_and_wraps_the_alpha_test() {
        let src = "@group(0) @binding(0) var<uniform> cf: array<vec4<f32>, 224>;\nstruct PsIn { @location(2) @interpolate(perspective, centroid) v0: vec4<f32>, }\n@fragment fn fs_main(a: PsIn) -> PsOut {}\n";
        let plain = pixel_source(src, None);
        assert!(plain.contains("@group(2) @binding(0)") && !plain.contains("centroid") && plain.contains("@fragment fn fs_main("));
        let tested = pixel_source(src, Some(127));
        assert!(tested.contains("fn fs_inner(") && tested.contains("discard") && tested.contains("0.4980392"));
        assert_eq!(tested.matches("@fragment").count(), 1);
    }
}
