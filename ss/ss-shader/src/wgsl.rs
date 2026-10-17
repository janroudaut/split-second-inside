//! IR to WGSL. Every shader becomes `sm3_main(inp: In) -> Res` over plain `vec4<f32>` registers plus a
//! thin entry point (`vs_main` / `fs_main`) that maps the D3D9 conventions onto WGSL builtins and locations.
use crate::ir::*;
use crate::support;
use std::collections::BTreeSet;
use std::fmt::Write;

pub const VS_TEXTURE_BASE: u32 = 16;
pub const SAMPLER_BINDING_BASE: u32 = 32;

#[derive(Debug, Clone)]
pub struct IoVar {
    pub index: u32,
    pub usage: u8,
    pub usage_index: u8,
    /// `None` for the position output (builtin).
    pub location: Option<u32>,
}

#[derive(Debug, Clone)]
pub struct SamplerBinding {
    pub unit: u32,
    pub kind: SamplerKind,
    pub texture_binding: u32,
    pub sampler_binding: u32,
}

#[derive(Debug, Clone)]
pub struct ShaderInfo {
    pub stage: Stage,
    pub inputs: Vec<IoVar>,
    pub outputs: Vec<IoVar>,
    pub color_outputs: Vec<u32>,
    pub writes_depth: bool,
    pub samplers: Vec<SamplerBinding>,
    pub uses_float_consts: bool,
    pub uses_int_consts: bool,
    pub uses_bool_consts: bool,
    pub uses_vpos: bool,
    pub uses_vface: bool,
    /// Field names of the `In` / `Res` structs of `sm3_main`, in declaration order.
    pub body_inputs: Vec<String>,
    pub body_outputs: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct Translated {
    pub wgsl: String,
    pub info: ShaderInfo,
}

/// Inter-stage `@location` of a D3D9 semantic; the vertex outputs and pixel inputs of any pair line up by construction.
pub fn interstage_location(usage: u8, index: u8) -> Option<u32> {
    use crate::ir::usage::*;
    let i = index as u32;
    match (usage, i) {
        (COLOR, 0..=1) => Some(i),
        (TEXCOORD, 0..=9) => Some(2 + i),
        (FOG, 0) => Some(12),
        (NORMAL, 0) => Some(13),
        (TANGENT, 0) => Some(14),
        (BINORMAL, 0) => Some(15),
        _ => None,
    }
}

pub fn float_lit(f: f32) -> String {
    if f.is_finite() && (f == 0.0 || f.abs() >= f32::MIN_POSITIVE) {
        let s = format!("{f:?}");
        if s.contains('e') && !s.contains('.') { s.replacen('e', ".0e", 1) } else { s }
    } else {
        format!("bitcast<f32>({:#010x}u)", f.to_bits())
    }
}

const XYZW: [char; 4] = ['x', 'y', 'z', 'w'];

struct Tr<'a> {
    sh: &'a Shader,
    body: String,
    n: usize,
    ind: usize,
    info_ints: bool,
    info_bools: bool,
}

fn vec4(v: &[f32; 4]) -> String {
    format!("vec4<f32>({}, {}, {}, {})", float_lit(v[0]), float_lit(v[1]), float_lit(v[2]), float_lit(v[3]))
}

impl Tr<'_> {
    fn line(&mut self, s: &str) {
        let pad = "  ".repeat(self.ind + 1);
        let _ = writeln!(self.body, "{pad}{s}");
    }

    fn bind(&mut self, e: &str) -> String {
        self.n += 1;
        let name = format!("t{}", self.n);
        self.line(&format!("let {name} = {e};"));
        name
    }

    fn int_const(&mut self, n: u32) -> String {
        if self.sh.def_i.iter().any(|d| d.0 == n) {
            format!("i{n}")
        } else {
            self.info_ints = true;
            format!("ci[{n}]")
        }
    }

    fn bool_const(&mut self, n: u32) -> String {
        if let Some(d) = self.sh.def_b.iter().find(|d| d.0 == n) {
            format!("{}", d.1)
        } else {
            self.info_bools = true;
            format!("(cb[{}][{}] != 0u)", n / 4, n % 4)
        }
    }

    fn src(&mut self, s: &Src) -> Result<String, String> {
        let base = match s.file {
            File::Temp => format!("r{}", s.index),
            File::Input => format!("inp.v{}", s.index),
            File::Const => match s.rel {
                Some(r) => format!("cr(a0.{} + {}i)", XYZW[r.comp as usize], s.index),
                None if self.sh.def_f.iter().any(|d| d.0 == s.index) => format!("c{}", s.index),
                None => {
                    let lim = if self.sh.stage == Stage::Vertex { 256 } else { 224 };
                    if s.index >= lim {
                        return Err("const-index".into());
                    }
                    format!("cf[{}]", s.index)
                }
            },
            File::ConstInt => format!("vec4<f32>({})", self.int_const(s.index)),
            File::ConstBool => format!("vec4<f32>(f32({}))", self.bool_const(s.index)),
            File::Misc if s.index == 0 => "inp.vpos".into(),
            File::Misc => "vec4<f32>(inp.vface)".into(),
            f => return Err(format!("src-file:{f:?}")),
        };
        let sw: String = s.swizzle.iter().map(|&c| XYZW[c as usize]).collect();
        let e = if sw == "xyzw" { base } else { format!("{base}.{sw}") };
        Ok(match s.modifier {
            SrcMod::None => e,
            SrcMod::Neg => format!("(-{e})"),
            SrcMod::Bias => format!("({e} - vec4<f32>(0.5))"),
            SrcMod::BiasNeg => format!("(-({e} - vec4<f32>(0.5)))"),
            SrcMod::Bx2 => format!("(({e} - vec4<f32>(0.5)) * 2.0)"),
            SrcMod::Bx2Neg => format!("(-(({e} - vec4<f32>(0.5)) * 2.0))"),
            SrcMod::Comp => format!("(vec4<f32>(1.0) - {e})"),
            SrcMod::X2 => format!("({e} * 2.0)"),
            SrcMod::X2Neg => format!("(-({e} * 2.0))"),
            SrcMod::Abs => format!("abs({e})"),
            SrcMod::AbsNeg => format!("(-abs({e}))"),
            m => return Err(format!("src-mod:{m:?}")),
        })
    }

    fn sampler(&self, unit: u32) -> Result<SamplerKind, String> {
        self.sh.decls.iter().find(|d| d.file == File::Sampler && d.index == unit).and_then(|d| d.sampler).ok_or_else(|| "undeclared-sampler".to_string())
    }

    fn assign(&mut self, d: &Dst, e: &str) -> Result<(), String> {
        let name = match d.file {
            File::Temp => format!("r{}", d.index),
            File::Output => format!("o{}", d.index),
            File::ColorOut => format!("oc{}", d.index),
            File::DepthOut => "depth".into(),
            File::Addr => "a0".into(),
            f => return Err(format!("dst-file:{f:?}")),
        };
        let e = if d.sat { format!("saturate({e})") } else { e.to_string() };
        if d.file == File::DepthOut {
            if d.mask & 1 != 0 {
                self.line(&format!("{name} = ({e}).x;"));
            }
            return Ok(());
        }
        if d.mask == 15 && d.file != File::Addr {
            self.line(&format!("{name} = {e};"));
            return Ok(());
        }
        let t = if d.file == File::Addr { self.bind(&format!("vec4<i32>(floor({e} + vec4<f32>(0.5)))")) } else { self.bind(&e) };
        for c in 0..4 {
            if d.mask >> c & 1 != 0 {
                self.line(&format!("{name}.{0} = {t}.{0};", XYZW[c]));
            }
        }
        Ok(())
    }

    fn inst(&mut self, ins: &Inst) -> Result<(), String> {
        let mut s: Vec<String> = Vec::new();
        for x in &ins.srcs {
            if x.file != File::Sampler {
                s.push(self.src(x)?);
            }
        }
        let v4 = |x: &str| format!("vec4<f32>({x})");
        let e = match ins.op {
            Op::Mov => s[0].clone(),
            Op::Add => format!("({} + {})", s[0], s[1]),
            Op::Sub => format!("({} - {})", s[0], s[1]),
            Op::Mul => format!("({} * {})", s[0], s[1]),
            Op::Mad => format!("({} * {} + {})", s[0], s[1], s[2]),
            Op::Min => format!("min({}, {})", s[0], s[1]),
            Op::Max => format!("max({}, {})", s[0], s[1]),
            Op::Slt => format!("select(vec4<f32>(0.0), vec4<f32>(1.0), {} < {})", s[0], s[1]),
            Op::Sge => format!("select(vec4<f32>(0.0), vec4<f32>(1.0), {} >= {})", s[0], s[1]),
            Op::Lrp => format!("({0} * ({1} - {2}) + {2})", s[0], s[1], s[2]),
            Op::Frc => format!("fract({})", s[0]),
            Op::Abs => format!("abs({})", s[0]),
            Op::Cmp => format!("select({}, {}, {} >= vec4<f32>(0.0))", s[2], s[1], s[0]),
            Op::Rcp => v4(&format!("1.0 / {}.x", s[0])),
            Op::Rsq => v4(&format!("inverseSqrt(abs({}.x))", s[0])),
            Op::Exp => v4(&format!("exp2({}.x)", s[0])),
            Op::Log => v4(&format!("log2(abs({}.x))", s[0])),
            Op::Pow => v4(&format!("exp2({1}.x * log2(abs({0}.x)))", s[0], s[1])),
            Op::Dp3 => v4(&format!("dot({}.xyz, {}.xyz)", s[0], s[1])),
            Op::Dp4 => v4(&format!("dot({}, {})", s[0], s[1])),
            Op::Dp2Add => v4(&format!("dot({}.xy, {}.xy) + {}.x", s[0], s[1], s[2])),
            Op::SinCos => {
                let t = self.bind(&format!("{}.x", s[0]));
                format!("vec4<f32>(cos({t}), sin({t}), 0.0, 0.0)")
            }
            Op::Nrm => {
                let t = self.bind(&s[0]);
                format!("select({t} * inverseSqrt(dot({t}.xyz, {t}.xyz)), vec4<f32>(0.0), dot({t}.xyz, {t}.xyz) == 0.0)")
            }
            Op::Mova => s[0].clone(),
            Op::Dsx => format!("dpdx({})", s[0]),
            Op::Dsy => format!("dpdy({})", s[0]),
            Op::TexLd | Op::TexLdl | Op::TexLdd => {
                let unit = ins.srcs[1].index;
                let kind = self.sampler(unit)?;
                let comps = if kind == SamplerKind::Dim2 { "xy" } else { "xyz" };
                let c = self.bind(&s[0]);
                let (t, sm) = (format!("tex_s{unit}"), format!("smp_s{unit}"));
                match (ins.op, ins.ctl & 3) {
                    _ if self.sh.stage == Stage::Vertex && ins.op != Op::TexLdl => return Err("vs-implicit-lod".into()),
                    (Op::TexLd, 0) => format!("textureSample({t}, {sm}, {c}.{comps})"),
                    (Op::TexLd, 1) => format!("textureSample({t}, {sm}, {c}.{comps} / {c}.w)"),
                    (Op::TexLd, 2) => format!("textureSampleBias({t}, {sm}, {c}.{comps}, {c}.w)"),
                    (Op::TexLdl, _) => format!("textureSampleLevel({t}, {sm}, {c}.{comps}, {c}.w)"),
                    (Op::TexLdd, _) => format!("textureSampleGrad({t}, {sm}, {c}.{comps}, {0}.{comps}, {1}.{comps})", s[1], s[2]),
                    _ => return Err("texld-flags".into()),
                }
            }
            Op::TexKill => {
                let d = ins.dst.as_ref().ok_or("texkill operand")?;
                let r = self.src(&Src { file: d.file, index: d.index, rel: None, swizzle: [0, 1, 2, 3], modifier: SrcMod::None })?;
                let t = self.bind(&r);
                let conds: Vec<String> = (0..3).filter(|c| d.mask >> c & 1 != 0).map(|c| format!("{t}.{} < 0.0", XYZW[c])).collect();
                if !conds.is_empty() {
                    self.line(&format!("if ({}) {{ discard; }}", conds.join(" || ")));
                }
                return Ok(());
            }
            Op::If => {
                let c = self.bool_const(ins.srcs[0].index);
                if ins.srcs[0].file != File::ConstBool {
                    return Err("if-source".into());
                }
                self.line(&format!("if ({c}) {{"));
                self.ind += 1;
                return Ok(());
            }
            Op::Ifc | Op::BreakC => {
                let c = Cmp::from_ctl(ins.ctl).ok_or("comparison")?;
                let cond = format!("{}.x {} {}.x", s[0], c.wgsl(), s[1]);
                if ins.op == Op::Ifc {
                    self.line(&format!("if ({cond}) {{"));
                    self.ind += 1;
                } else {
                    self.line(&format!("if ({cond}) {{ break; }}"));
                }
                return Ok(());
            }
            Op::Else => {
                self.ind -= 1;
                self.line("} else {");
                self.ind += 1;
                return Ok(());
            }
            Op::EndIf | Op::EndRep => {
                self.ind -= 1;
                self.line("}");
                return Ok(());
            }
            Op::Rep => {
                let n = self.int_const(ins.srcs[0].index);
                self.n += 1;
                let k = format!("k{}", self.n);
                self.line(&format!("for (var {k}: i32 = 0; {k} < {n}.x; {k}++) {{"));
                self.ind += 1;
                return Ok(());
            }
            Op::Break => {
                self.line("break;");
                return Ok(());
            }
            Op::Nop => return Ok(()),
            op => return Err(format!("op:{}", op.name())),
        };
        let d = ins.dst.as_ref().ok_or("missing destination")?;
        self.assign(d, &e)
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub struct Options {
    /// Adds every used temporary (`r#`) to the `Res` struct; for debugging and the oracle tests.
    pub expose_temps: bool,
}

pub fn translate(sh: &Shader) -> Result<Translated, String> {
    translate_with(sh, Options::default())
}

pub fn translate_with(sh: &Shader, opts: Options) -> Result<Translated, String> {
    if let Some(u) = support::unsupported(sh) {
        return Err(u);
    }
    let vs = sh.stage == Stage::Vertex;
    let mut tr = Tr { sh, body: String::new(), n: 0, ind: 0, info_ints: false, info_bools: false };
    for ins in &sh.insts {
        tr.inst(ins)?;
    }

    let mut temps = BTreeSet::new();
    let (mut uses_f, mut uses_rel, mut vpos, mut vface, mut depth) = (false, false, false, false, false);
    let mut colors = BTreeSet::new();
    for ins in &sh.insts {
        for s in &ins.srcs {
            match s.file {
                File::Temp => drop(temps.insert(s.index)),
                File::Const => {
                    uses_f |= s.rel.is_some() || !sh.def_f.iter().any(|d| d.0 == s.index);
                    uses_rel |= s.rel.is_some();
                }
                File::Misc => {
                    vpos |= s.index == 0;
                    vface |= s.index == 1;
                }
                _ => {}
            }
        }
        if let Some(d) = &ins.dst {
            match d.file {
                File::Temp => drop(temps.insert(d.index)),
                File::ColorOut => drop(colors.insert(d.index)),
                File::DepthOut => depth = true,
                _ => {}
            }
            if ins.op == Op::TexKill && d.file == File::Temp {
                temps.insert(d.index);
            }
        }
    }
    let uses_a0 = uses_rel || sh.insts.iter().any(|i| i.op == Op::Mova);

    let mut inputs = Vec::new();
    for d in sh.decls.iter().filter(|d| d.file == File::Input) {
        let location = if vs { Some(d.index) } else { Some(interstage_location(d.usage, d.usage_index).ok_or_else(|| format!("ps-input-usage:{}.{}", d.usage, d.usage_index))?) };
        inputs.push(IoVar { index: d.index, usage: d.usage, usage_index: d.usage_index, location });
    }
    let mut outputs = Vec::new();
    if vs {
        for d in sh.decls.iter().filter(|d| d.file == File::Output) {
            if d.usage == usage::PSIZE {
                continue;
            }
            let location = if d.usage == usage::POSITION && d.usage_index == 0 {
                None
            } else {
                Some(interstage_location(d.usage, d.usage_index).ok_or_else(|| format!("vs-output-usage:{}.{}", d.usage, d.usage_index))?)
            };
            outputs.push(IoVar { index: d.index, usage: d.usage, usage_index: d.usage_index, location });
        }
        if !outputs.iter().any(|o| o.location.is_none()) {
            return Err("vs-no-position".into());
        }
    }
    let tex_base = if vs { VS_TEXTURE_BASE } else { 0 };
    let samplers: Vec<SamplerBinding> = sh
        .decls
        .iter()
        .filter_map(|d| d.sampler.map(|kind| SamplerBinding { unit: d.index, kind, texture_binding: tex_base + d.index, sampler_binding: SAMPLER_BINDING_BASE + tex_base + d.index }))
        .collect();

    let mut o = String::new();
    if !vs {
        o.push_str("diagnostic(off, derivative_uniformity);\n");
    }
    let nconst = if vs { 256 } else { 224 };
    if uses_f {
        let _ = writeln!(o, "@group(0) @binding(0) var<uniform> cf: array<vec4<f32>, {nconst}>;");
    }
    if tr.info_ints {
        o.push_str("@group(0) @binding(1) var<uniform> ci: array<vec4<i32>, 16>;\n");
    }
    if tr.info_bools {
        o.push_str("@group(0) @binding(2) var<uniform> cb: array<vec4<u32>, 8>;\n");
    }
    for s in &samplers {
        let ty = match s.kind {
            SamplerKind::Dim2 => "texture_2d<f32>",
            SamplerKind::Cube => "texture_cube<f32>",
            SamplerKind::Volume => "texture_3d<f32>",
        };
        let _ = writeln!(o, "@group(1) @binding({}) var tex_s{}: {ty};", s.texture_binding, s.unit);
        let _ = writeln!(o, "@group(1) @binding({}) var smp_s{}: sampler;", s.sampler_binding, s.unit);
    }
    for (i, v) in &sh.def_f {
        let _ = writeln!(o, "const c{i} = {};", vec4(v));
    }
    for (i, v) in &sh.def_i {
        let _ = writeln!(o, "const i{i} = vec4<i32>({}, {}, {}, {});", v[0], v[1], v[2], v[3]);
    }
    if uses_rel {
        o.push_str(&format!("fn cr(i: i32) -> vec4<f32> {{\n  if (i < 0 || i >= {nconst}) {{ return vec4<f32>(0.0); }}\n"));
        for (i, _) in &sh.def_f {
            let _ = writeln!(o, "  if (i == {i}) {{ return c{i}; }}");
        }
        o.push_str("  return cf[i];\n}\n");
    }

    let mut body_in: Vec<String> = inputs.iter().map(|i| format!("v{}", i.index)).collect();
    if vpos {
        body_in.push("vpos".into());
    }
    if vface {
        body_in.push("vface".into());
    }
    let mut body_out: Vec<String> = if vs {
        outputs.iter().map(|i| format!("o{}", i.index)).collect()
    } else {
        colors.iter().map(|i| format!("oc{i}")).collect()
    };
    if depth {
        body_out.push("depth".into());
    }
    for v in [&mut body_in, &mut body_out] {
        if v.is_empty() {
            v.push("dummy".into());
        }
    }
    let own_outputs = body_out.len();
    if opts.expose_temps {
        body_out.extend(temps.iter().map(|t| format!("r{t}")));
    }
    let fty = |n: &str| if matches!(n, "vface" | "depth" | "dummy") { "f32" } else { "vec4<f32>" };
    o.push_str("struct In {\n");
    for n in &body_in {
        let _ = writeln!(o, "  {n}: {},", fty(n));
    }
    o.push_str("}\nstruct Res {\n");
    for n in &body_out {
        let _ = writeln!(o, "  {n}: {},", fty(n));
    }
    o.push_str("}\n");

    o.push_str("fn sm3_main(inp: In) -> Res {\n");
    for t in &temps {
        let _ = writeln!(o, "  var r{t} = vec4<f32>();");
    }
    if uses_a0 {
        o.push_str("  var a0 = vec4<i32>();\n");
    }
    for n in &body_out[..own_outputs] {
        let _ = writeln!(o, "  var {n}: {};", fty(n));
    }
    o.push_str(&tr.body);
    o.push_str("  var res: Res;\n");
    for n in &body_out {
        let _ = writeln!(o, "  res.{n} = {n};");
    }
    o.push_str("  return res;\n}\n");

    if vs {
        o.push_str("struct VsIn {\n");
        for i in &inputs {
            let _ = writeln!(o, "  @location({}) v{}: vec4<f32>,", i.index, i.index);
        }
        o.push_str("}\nstruct VsOut {\n");
        for i in &outputs {
            match i.location {
                None => {
                    let _ = writeln!(o, "  @builtin(position) o{}: vec4<f32>,", i.index);
                }
                Some(l) => {
                    let _ = writeln!(o, "  @location({l}) o{}: vec4<f32>,", i.index);
                }
            }
        }
        o.push_str("}\n@vertex fn vs_main(a: VsIn) -> VsOut {\n  var b: In;\n");
        for i in &inputs {
            let _ = writeln!(o, "  b.v{0} = a.v{0};", i.index);
        }
        o.push_str("  let r = sm3_main(b);\n  var out: VsOut;\n");
        for i in &outputs {
            let _ = writeln!(o, "  out.o{0} = r.o{0};", i.index);
        }
        o.push_str("  return out;\n}\n");
    } else {
        o.push_str("struct PsIn {\n  @builtin(position) frag: vec4<f32>,\n  @builtin(front_facing) front: bool,\n");
        for (d, i) in sh.decls.iter().filter(|d| d.file == File::Input).zip(&inputs) {
            let interp = if d.centroid { "@interpolate(perspective, centroid) " } else { "" };
            let _ = writeln!(o, "  @location({}) {interp}v{}: vec4<f32>,", i.location.unwrap(), i.index);
        }
        o.push_str("}\nstruct PsOut {\n");
        for c in &colors {
            let _ = writeln!(o, "  @location({c}) oc{c}: vec4<f32>,");
        }
        if depth {
            o.push_str("  @builtin(frag_depth) depth: f32,\n");
        }
        o.push_str("}\n@fragment fn fs_main(a: PsIn) -> PsOut {\n  var b: In;\n");
        for i in &inputs {
            let _ = writeln!(o, "  b.v{0} = a.v{0};", i.index);
        }
        if vpos {
            o.push_str("  b.vpos = vec4<f32>(a.frag.xy - vec2<f32>(0.5), a.frag.z, a.frag.w);\n");
        }
        if vface {
            o.push_str("  b.vface = select(-1.0, 1.0, a.front);\n");
        }
        o.push_str("  let r = sm3_main(b);\n  var out: PsOut;\n");
        for n in &body_out[..own_outputs] {
            let _ = writeln!(o, "  out.{n} = r.{n};");
        }
        o.push_str("  return out;\n}\n");
    }

    Ok(Translated {
        wgsl: o,
        info: ShaderInfo {
            stage: sh.stage,
            inputs,
            outputs,
            color_outputs: colors.into_iter().collect(),
            writes_depth: depth,
            samplers,
            uses_float_consts: uses_f,
            uses_int_consts: tr.info_ints,
            uses_bool_consts: tr.info_bools,
            uses_vpos: vpos,
            uses_vface: vface,
            body_inputs: body_in,
            body_outputs: body_out,
        },
    })
}
