use crate::ir::*;

/// First construct the interpreter and the translator both refuse, as a stable key (`op:lit`, `dst-file:RastOut`, ...).
pub fn unsupported(sh: &Shader) -> Option<String> {
    use Op::*;
    if sh.major != 3 || sh.minor != 0 {
        return Some(format!("version:{}.{}", sh.major, sh.minor));
    }
    for ins in &sh.insts {
        if !matches!(
            ins.op,
            Mov | Add | Sub | Mad | Mul | Rcp | Rsq | Dp3 | Dp4 | Min | Max | Slt | Sge | Exp | Log | Lrp | Frc | Pow | Abs | Nrm | SinCos
                | Rep | EndRep | If | Ifc | Else | EndIf | Break | BreakC | Mova | TexKill | TexLd | Cmp | Dp2Add | Dsx | Dsy | TexLdd | TexLdl
        ) {
            return Some(format!("op:{}", ins.op.name()));
        }
        if ins.pred.is_some() {
            return Some("predicated".into());
        }
        if let Some(d) = &ins.dst {
            if d.rel.is_some() {
                return Some("dst-rel".into());
            }
            if d.shift != 0 {
                return Some("dst-shift".into());
            }
            let ok = match d.file {
                File::Temp | File::ColorOut | File::DepthOut => true,
                File::Output => sh.stage == Stage::Vertex,
                File::Addr => ins.op == Mova && sh.stage == Stage::Vertex,
                _ => false,
            };
            if !ok {
                return Some(format!("dst-file:{:?}", d.file));
            }
        }
        for s in &ins.srcs {
            if !matches!(s.file, File::Temp | File::Input | File::Const | File::ConstInt | File::ConstBool | File::Misc | File::Sampler) {
                return Some(format!("src-file:{:?}", s.file));
            }
            if matches!(s.modifier, SrcMod::Dz | SrcMod::Dw | SrcMod::Not) {
                return Some(format!("src-mod:{:?}", s.modifier));
            }
            if s.rel.is_some_and(|r| s.file != File::Const || r.file != File::Addr) {
                return Some("rel-addressing".into());
            }
        }
    }
    None
}
