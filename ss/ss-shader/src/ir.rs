//! Typed form of a Direct3D 9 SM2/SM3 program. Control flow stays flat (matching
//! `if/else/endif` and `rep/endrep` pairs are validated by the parser).

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Stage {
    Vertex,
    Pixel,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash, PartialOrd, Ord)]
pub enum File {
    Temp,
    Input,
    Const,
    /// `a#` in vertex shaders, `t#` in ps_2.
    Addr,
    RastOut,
    AttrOut,
    /// `o#` of SM3 vertex shaders (also called texcoord-out).
    Output,
    ConstInt,
    ColorOut,
    DepthOut,
    Sampler,
    ConstBool,
    Loop,
    Misc,
    Label,
    Predicate,
    /// Register types the translator does not know (const banks 2-4, float16 temps).
    Other(u8),
}

impl File {
    pub fn from_type(t: u8) -> File {
        match t {
            0 => File::Temp,
            1 => File::Input,
            2 => File::Const,
            3 => File::Addr,
            4 => File::RastOut,
            5 => File::AttrOut,
            6 => File::Output,
            7 => File::ConstInt,
            8 => File::ColorOut,
            9 => File::DepthOut,
            10 => File::Sampler,
            14 => File::ConstBool,
            15 => File::Loop,
            17 => File::Misc,
            18 => File::Label,
            19 => File::Predicate,
            n => File::Other(n),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SrcMod {
    None,
    Neg,
    Bias,
    BiasNeg,
    Bx2,
    Bx2Neg,
    Comp,
    X2,
    X2Neg,
    Dz,
    Dw,
    Abs,
    AbsNeg,
    Not,
}

impl SrcMod {
    pub fn from_bits(b: u8) -> Option<SrcMod> {
        use SrcMod::*;
        Some(match b {
            0 => None,
            1 => Neg,
            2 => Bias,
            3 => BiasNeg,
            4 => Bx2,
            5 => Bx2Neg,
            6 => Comp,
            7 => X2,
            8 => X2Neg,
            9 => Dz,
            10 => Dw,
            11 => Abs,
            12 => AbsNeg,
            13 => Not,
            _ => return Option::None,
        })
    }
}

/// Relative address `[a0.c + n]` or `[aL + n]`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Rel {
    pub file: File,
    pub comp: u8,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Src {
    pub file: File,
    pub index: u32,
    pub rel: Option<Rel>,
    pub swizzle: [u8; 4],
    pub modifier: SrcMod,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Dst {
    pub file: File,
    pub index: u32,
    pub rel: Option<Rel>,
    /// Bit i enables component i (x = bit 0).
    pub mask: u8,
    pub sat: bool,
    pub pp: bool,
    pub centroid: bool,
    pub shift: i8,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash, PartialOrd, Ord)]
pub enum Op {
    Nop,
    Mov,
    Add,
    Sub,
    Mad,
    Mul,
    Rcp,
    Rsq,
    Dp3,
    Dp4,
    Min,
    Max,
    Slt,
    Sge,
    Exp,
    Log,
    Lit,
    Dst,
    Lrp,
    Frc,
    M4x4,
    M4x3,
    M3x4,
    M3x3,
    M3x2,
    Call,
    CallNz,
    Loop,
    Ret,
    EndLoop,
    Label,
    Pow,
    Crs,
    Sgn,
    Abs,
    Nrm,
    SinCos,
    Rep,
    EndRep,
    If,
    Ifc,
    Else,
    EndIf,
    Break,
    BreakC,
    Mova,
    TexKill,
    TexLd,
    Cmp,
    Dp2Add,
    Dsx,
    Dsy,
    TexLdd,
    SetP,
    TexLdl,
    BreakP,
}

impl Op {
    pub fn from_code(c: u16) -> Option<Op> {
        use Op::*;
        Some(match c {
            0 => Nop,
            1 => Mov,
            2 => Add,
            3 => Sub,
            4 => Mad,
            5 => Mul,
            6 => Rcp,
            7 => Rsq,
            8 => Dp3,
            9 => Dp4,
            10 => Min,
            11 => Max,
            12 => Slt,
            13 => Sge,
            14 => Exp,
            15 => Log,
            16 => Lit,
            17 => Dst,
            18 => Lrp,
            19 => Frc,
            20 => M4x4,
            21 => M4x3,
            22 => M3x4,
            23 => M3x3,
            24 => M3x2,
            25 => Call,
            26 => CallNz,
            27 => Loop,
            28 => Ret,
            29 => EndLoop,
            30 => Label,
            32 => Pow,
            33 => Crs,
            34 => Sgn,
            35 => Abs,
            36 => Nrm,
            37 => SinCos,
            38 => Rep,
            39 => EndRep,
            40 => If,
            41 => Ifc,
            42 => Else,
            43 => EndIf,
            44 => Break,
            45 => BreakC,
            46 => Mova,
            65 => TexKill,
            66 => TexLd,
            88 => Cmp,
            90 => Dp2Add,
            91 => Dsx,
            92 => Dsy,
            93 => TexLdd,
            94 => SetP,
            95 => TexLdl,
            96 => BreakP,
            _ => return None,
        })
    }

    pub fn name(self) -> &'static str {
        use Op::*;
        match self {
            Nop => "nop",
            Mov => "mov",
            Add => "add",
            Sub => "sub",
            Mad => "mad",
            Mul => "mul",
            Rcp => "rcp",
            Rsq => "rsq",
            Dp3 => "dp3",
            Dp4 => "dp4",
            Min => "min",
            Max => "max",
            Slt => "slt",
            Sge => "sge",
            Exp => "exp",
            Log => "log",
            Lit => "lit",
            Dst => "dst",
            Lrp => "lrp",
            Frc => "frc",
            M4x4 => "m4x4",
            M4x3 => "m4x3",
            M3x4 => "m3x4",
            M3x3 => "m3x3",
            M3x2 => "m3x2",
            Call => "call",
            CallNz => "callnz",
            Loop => "loop",
            Ret => "ret",
            EndLoop => "endloop",
            Label => "label",
            Pow => "pow",
            Crs => "crs",
            Sgn => "sgn",
            Abs => "abs",
            Nrm => "nrm",
            SinCos => "sincos",
            Rep => "rep",
            EndRep => "endrep",
            If => "if",
            Ifc => "ifc",
            Else => "else",
            EndIf => "endif",
            Break => "break",
            BreakC => "breakc",
            Mova => "mova",
            TexKill => "texkill",
            TexLd => "texld",
            Cmp => "cmp",
            Dp2Add => "dp2add",
            Dsx => "dsx",
            Dsy => "dsy",
            TexLdd => "texldd",
            SetP => "setp",
            TexLdl => "texldl",
            BreakP => "breakp",
        }
    }
}

/// Comparison selector of `ifc`, `breakc`, `setp`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Cmp {
    Gt,
    Eq,
    Ge,
    Lt,
    Ne,
    Le,
}

impl Cmp {
    pub fn from_ctl(c: u8) -> Option<Cmp> {
        Some(match c & 7 {
            1 => Cmp::Gt,
            2 => Cmp::Eq,
            3 => Cmp::Ge,
            4 => Cmp::Lt,
            5 => Cmp::Ne,
            6 => Cmp::Le,
            _ => return None,
        })
    }
    pub fn eval(self, a: f32, b: f32) -> bool {
        match self {
            Cmp::Gt => a > b,
            Cmp::Eq => a == b,
            Cmp::Ge => a >= b,
            Cmp::Lt => a < b,
            Cmp::Ne => a != b,
            Cmp::Le => a <= b,
        }
    }
    pub fn wgsl(self) -> &'static str {
        match self {
            Cmp::Gt => ">",
            Cmp::Eq => "==",
            Cmp::Ge => ">=",
            Cmp::Lt => "<",
            Cmp::Ne => "!=",
            Cmp::Le => "<=",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Inst {
    pub op: Op,
    /// Instruction-token control bits 16..23 (comparison for `ifc`, projection/bias for `texld`).
    pub ctl: u8,
    pub dst: Option<Dst>,
    pub srcs: Vec<Src>,
    pub pred: Option<Src>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SamplerKind {
    Dim2,
    Cube,
    Volume,
}

/// `dcl` of an input/output register (usage) or a sampler (texture type).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Decl {
    pub file: File,
    pub index: u32,
    pub mask: u8,
    pub usage: u8,
    pub usage_index: u8,
    pub centroid: bool,
    pub sampler: Option<SamplerKind>,
}

/// D3DDECLUSAGE values.
pub mod usage {
    pub const POSITION: u8 = 0;
    pub const BLENDWEIGHT: u8 = 1;
    pub const BLENDINDICES: u8 = 2;
    pub const NORMAL: u8 = 3;
    pub const PSIZE: u8 = 4;
    pub const TEXCOORD: u8 = 5;
    pub const TANGENT: u8 = 6;
    pub const BINORMAL: u8 = 7;
    pub const COLOR: u8 = 10;
    pub const FOG: u8 = 11;
}

#[derive(Clone, Debug, PartialEq)]
pub struct CtabConst {
    pub name: String,
    /// 0 bool, 1 int4, 2 float4, 3 sampler.
    pub reg_set: u16,
    pub index: u16,
    pub count: u16,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Shader {
    pub stage: Stage,
    pub major: u8,
    pub minor: u8,
    pub ctab: Vec<CtabConst>,
    pub decls: Vec<Decl>,
    pub def_f: Vec<(u32, [f32; 4])>,
    pub def_i: Vec<(u32, [i32; 4])>,
    pub def_b: Vec<(u32, bool)>,
    pub insts: Vec<Inst>,
}
