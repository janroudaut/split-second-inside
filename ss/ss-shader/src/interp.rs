//! Scalar f32 interpreter of the IR: the oracle the translator is tested against.
use crate::ir::*;
use crate::support;

#[derive(Debug, Clone, PartialEq)]
pub enum Lod {
    Implicit,
    Bias(f32),
    Level(f32),
    Grad([f32; 4], [f32; 4]),
}

pub trait Host {
    fn sample(&mut self, unit: u32, lod: Lod, coord: [f32; 4]) -> [f32; 4];
    fn deriv(&mut self, _v: [f32; 4], _y: bool) -> [f32; 4] {
        [0.0; 4]
    }
}

#[derive(Clone)]
pub struct Inputs {
    pub consts: Vec<[f32; 4]>,
    pub ints: [[i32; 4]; 16],
    pub bools: [bool; 32],
    pub v: [[f32; 4]; 16],
    pub vpos: [f32; 4],
    pub vface: f32,
}

impl Default for Inputs {
    fn default() -> Self {
        Inputs { consts: vec![[0.0; 4]; 256], ints: [[0; 4]; 16], bools: [false; 32], v: [[0.0; 4]; 16], vpos: [0.0; 4], vface: 1.0 }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Outputs {
    pub o: [[f32; 4]; 16],
    pub oc: [[f32; 4]; 4],
    pub depth: f32,
    pub killed: bool,
    pub temps: [[f32; 4]; 64],
    /// Some written component was NaN or infinite; GPUs disagree on those.
    pub nonfinite: bool,
    /// `log` or `pow` saw a non-positive base: the result relies on the |x| rule, which sm3sim does not model.
    pub abs_domain: bool,
}

const MAX_STEPS: usize = 2_000_000;

fn sat(x: f32) -> f32 {
    if x.is_nan() { 0.0 } else { x.clamp(0.0, 1.0) }
}

fn exp2(x: f32) -> f32 {
    x.exp2()
}

fn rsq(x: f32) -> f32 {
    1.0 / x.abs().sqrt()
}

fn pow(x: f32, y: f32) -> f32 {
    (y * x.abs().log2()).exp2()
}

/// Flat-block partner of every control-flow instruction.
fn partners(insts: &[Inst]) -> Vec<usize> {
    let mut alt = vec![0; insts.len()];
    let mut st: Vec<usize> = Vec::new();
    for (pc, i) in insts.iter().enumerate() {
        match i.op {
            Op::If | Op::Ifc | Op::Rep => st.push(pc),
            Op::Else => {
                let a = st.pop().unwrap();
                alt[a] = pc;
                st.push(pc);
            }
            Op::EndIf => {
                let a = st.pop().unwrap();
                alt[a] = pc;
            }
            Op::EndRep => {
                let a = st.pop().unwrap();
                alt[a] = pc;
                alt[pc] = a;
            }
            _ => {}
        }
    }
    let mut loops: Vec<usize> = Vec::new();
    for (pc, i) in insts.iter().enumerate() {
        match i.op {
            Op::Rep => loops.push(pc),
            Op::EndRep => {
                loops.pop();
            }
            Op::Break | Op::BreakC => alt[pc] = alt[*loops.last().unwrap()],
            _ => {}
        }
    }
    alt
}

pub fn run(sh: &Shader, inp: &Inputs, host: &mut dyn Host) -> Result<Outputs, String> {
    if let Some(u) = support::unsupported(sh) {
        return Err(u);
    }
    let alt = partners(&sh.insts);
    let mut consts = inp.consts.clone();
    consts.resize(256, [0.0; 4]);
    for &(i, v) in &sh.def_f {
        consts[i as usize] = v;
    }
    let mut ints = inp.ints;
    for &(i, v) in &sh.def_i {
        ints[i as usize] = v;
    }
    let mut bools = inp.bools;
    for &(i, v) in &sh.def_b {
        bools[i as usize] = v;
    }
    let mut r = [[0.0f32; 4]; 64];
    let mut a0 = [0i32; 4];
    let mut out = Outputs { o: [[0.0; 4]; 16], oc: [[0.0; 4]; 4], depth: 0.0, killed: false, temps: [[0.0; 4]; 64], nonfinite: false, abs_domain: false };
    let mut loops: Vec<(usize, i32)> = Vec::new();

    let read = |s: &Src, r: &[[f32; 4]; 64], a0: &[i32; 4]| -> Result<[f32; 4], String> {
        let idx = s.index as i64 + s.rel.map_or(0, |rl| a0[rl.comp as usize] as i64);
        let raw = match s.file {
            File::Temp => *r.get(s.index as usize).ok_or("temp index")?,
            File::Input => *inp.v.get(s.index as usize).ok_or("input index")?,
            File::Const => usize::try_from(idx).ok().and_then(|i| consts.get(i)).copied().unwrap_or([0.0; 4]),
            File::ConstInt => ints[s.index as usize].map(|x| x as f32),
            File::ConstBool => [bools[s.index as usize] as u8 as f32; 4],
            File::Misc => match s.index {
                0 => inp.vpos,
                _ => [inp.vface; 4],
            },
            _ => return Err("src file".into()),
        };
        let v = [raw[s.swizzle[0] as usize], raw[s.swizzle[1] as usize], raw[s.swizzle[2] as usize], raw[s.swizzle[3] as usize]];
        let f = |g: &dyn Fn(f32) -> f32| v.map(g);
        Ok(match s.modifier {
            SrcMod::None => v,
            SrcMod::Neg => f(&|x| -x),
            SrcMod::Bias => f(&|x| x - 0.5),
            SrcMod::BiasNeg => f(&|x| -(x - 0.5)),
            SrcMod::Bx2 => f(&|x| (x - 0.5) * 2.0),
            SrcMod::Bx2Neg => f(&|x| -((x - 0.5) * 2.0)),
            SrcMod::Comp => f(&|x| 1.0 - x),
            SrcMod::X2 => f(&|x| x * 2.0),
            SrcMod::X2Neg => f(&|x| -(x * 2.0)),
            SrcMod::Abs => f(&|x| x.abs()),
            SrcMod::AbsNeg => f(&|x| -x.abs()),
            _ => return Err("src modifier".into()),
        })
    };

    let (mut pc, mut steps) = (0usize, 0usize);
    while pc < sh.insts.len() {
        steps += 1;
        if steps > MAX_STEPS {
            return Err("step limit".into());
        }
        let ins = &sh.insts[pc];
        let mut s: Vec<[f32; 4]> = Vec::with_capacity(4);
        for x in &ins.srcs {
            if x.file != File::Sampler {
                s.push(read(x, &r, &a0)?);
            }
        }
        let each = |f: &dyn Fn(&[f32]) -> f32| -> [f32; 4] {
            let mut o = [0.0; 4];
            for (c, slot) in o.iter_mut().enumerate() {
                let args: Vec<f32> = s.iter().map(|v| v[c]).collect();
                *slot = f(&args);
            }
            o
        };
        let x0 = |k: usize| s[k][0];
        let res: [f32; 4] = match ins.op {
            Op::Mov => s[0],
            Op::Add => each(&|a| a[0] + a[1]),
            Op::Sub => each(&|a| a[0] - a[1]),
            Op::Mul => each(&|a| a[0] * a[1]),
            Op::Mad => each(&|a| a[0] * a[1] + a[2]),
            Op::Min => each(&|a| a[0].min(a[1])),
            Op::Max => each(&|a| a[0].max(a[1])),
            Op::Slt => each(&|a| (a[0] < a[1]) as u8 as f32),
            Op::Sge => each(&|a| (a[0] >= a[1]) as u8 as f32),
            Op::Lrp => each(&|a| a[0] * (a[1] - a[2]) + a[2]),
            Op::Frc => each(&|a| a[0] - a[0].floor()),
            Op::Abs => each(&|a| a[0].abs()),
            Op::Cmp => each(&|a| if a[0] >= 0.0 { a[1] } else { a[2] }),
            Op::Rcp => [1.0 / x0(0); 4],
            Op::Rsq => [rsq(x0(0)); 4],
            Op::Exp => [exp2(x0(0)); 4],
            Op::Log => {
                out.abs_domain |= x0(0) <= 0.0;
                [x0(0).abs().log2(); 4]
            }
            Op::Pow => {
                out.abs_domain |= x0(0) <= 0.0;
                [pow(x0(0), x0(1)); 4]
            }
            Op::Dp3 => [s[0][0] * s[1][0] + s[0][1] * s[1][1] + s[0][2] * s[1][2]; 4],
            Op::Dp4 => [s[0][0] * s[1][0] + s[0][1] * s[1][1] + s[0][2] * s[1][2] + s[0][3] * s[1][3]; 4],
            Op::Dp2Add => [s[0][0] * s[1][0] + s[0][1] * s[1][1] + s[2][0]; 4],
            Op::Nrm => {
                let d = s[0][0] * s[0][0] + s[0][1] * s[0][1] + s[0][2] * s[0][2];
                if d == 0.0 { [0.0; 4] } else { s[0].map(|x| x * (1.0 / d.sqrt())) }
            }
            Op::SinCos => [x0(0).cos(), x0(0).sin(), 0.0, 0.0],
            Op::Mova => {
                let d = ins.dst.as_ref().unwrap();
                for c in 0..4 {
                    if d.mask >> c & 1 != 0 {
                        a0[c] = (s[0][c] + 0.5).floor() as i32;
                    }
                }
                pc += 1;
                continue;
            }
            Op::Dsx | Op::Dsy => host.deriv(s[0], ins.op == Op::Dsy),
            Op::TexLd | Op::TexLdl | Op::TexLdd => {
                let unit = ins.srcs[1].index;
                let c = s[0];
                let (lod, coord) = match (ins.op, ins.ctl & 3) {
                    (Op::TexLd, 1) => (Lod::Implicit, c.map(|x| x / c[3])),
                    (Op::TexLd, 2) => (Lod::Bias(c[3]), c),
                    (Op::TexLd, _) => (Lod::Implicit, c),
                    (Op::TexLdl, _) => (Lod::Level(c[3]), c),
                    _ => (Lod::Grad(s[1], s[2]), c),
                };
                host.sample(unit, lod, coord)
            }
            Op::TexKill => {
                let d = ins.dst.as_ref().unwrap();
                let v = read(&Src { file: d.file, index: d.index, rel: None, swizzle: [0, 1, 2, 3], modifier: SrcMod::None }, &r, &a0)?;
                out.killed |= (0..3).any(|c| d.mask >> c & 1 != 0 && v[c] < 0.0);
                pc += 1;
                continue;
            }
            Op::If => {
                if s[0][0] == 0.0 {
                    pc = alt[pc] + 1;
                } else {
                    pc += 1;
                }
                continue;
            }
            Op::Ifc => {
                let c = Cmp::from_ctl(ins.ctl).ok_or("ifc comparison")?;
                pc = if c.eval(x0(0), x0(1)) { pc + 1 } else { alt[pc] + 1 };
                continue;
            }
            Op::Else => {
                pc = alt[pc] + 1;
                continue;
            }
            Op::EndIf | Op::Nop => {
                pc += 1;
                continue;
            }
            Op::Rep => {
                let n = ints[ins.srcs[0].index as usize][0];
                if n <= 0 {
                    pc = alt[pc] + 1;
                } else {
                    loops.push((pc, n));
                    pc += 1;
                }
                continue;
            }
            Op::EndRep => {
                let top = loops.last_mut().unwrap();
                top.1 -= 1;
                if top.1 > 0 {
                    pc = top.0 + 1;
                } else {
                    loops.pop();
                    pc += 1;
                }
                continue;
            }
            Op::Break => {
                loops.pop();
                pc = alt[pc] + 1;
                continue;
            }
            Op::BreakC => {
                let c = Cmp::from_ctl(ins.ctl).ok_or("breakc comparison")?;
                if c.eval(x0(0), x0(1)) {
                    loops.pop();
                    pc = alt[pc] + 1;
                } else {
                    pc += 1;
                }
                continue;
            }
            _ => return Err(format!("op:{}", ins.op.name())),
        };
        let d = ins.dst.as_ref().ok_or("missing destination")?;
        let res = if d.sat { res.map(sat) } else { res };
        for c in 0..4 {
            if d.mask >> c & 1 == 0 {
                continue;
            }
            out.nonfinite |= !res[c].is_finite();
            match d.file {
                File::Temp => r[d.index as usize][c] = res[c],
                File::Output => out.o[d.index as usize][c] = res[c],
                File::ColorOut => out.oc[d.index as usize][c] = res[c],
                File::DepthOut if c == 0 => out.depth = res[0],
                File::DepthOut => {}
                _ => return Err("dst file".into()),
            }
        }
        pc += 1;
    }
    out.temps = r;
    Ok(out)
}
