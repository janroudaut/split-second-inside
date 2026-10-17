use crate::ir::*;
use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParseError {
    Truncated,
    BadVersion(u32),
    UnknownOpcode(u16),
    BadOperand(&'static str),
    BadNesting(&'static str),
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ParseError::Truncated => write!(f, "truncated bytecode"),
            ParseError::BadVersion(v) => write!(f, "unsupported version token {v:#010x}"),
            ParseError::UnknownOpcode(o) => write!(f, "unknown opcode {o}"),
            ParseError::BadOperand(s) => write!(f, "bad operand: {s}"),
            ParseError::BadNesting(s) => write!(f, "bad control-flow nesting: {s}"),
        }
    }
}

impl std::error::Error for ParseError {}

fn reg_type(t: u32) -> u8 {
    (((t >> 28) & 7) | ((t >> 8) & 0x18)) as u8
}

fn rel_of(t: u32) -> Rel {
    Rel { file: File::from_type(reg_type(t)), comp: ((t >> 16) & 3) as u8 }
}

fn swizzle_of(t: u32) -> [u8; 4] {
    let s = (t >> 16) & 0xFF;
    [(s & 3) as u8, ((s >> 2) & 3) as u8, ((s >> 4) & 3) as u8, ((s >> 6) & 3) as u8]
}

fn dst_of(t: u32, rel: Option<Rel>) -> Dst {
    let m = (t >> 20) & 15;
    let sh = ((t >> 24) & 15) as i8;
    Dst {
        file: File::from_type(reg_type(t)),
        index: t & 0x7FF,
        rel,
        mask: ((t >> 16) & 15) as u8,
        sat: m & 1 != 0,
        pp: m & 2 != 0,
        centroid: m & 4 != 0,
        shift: if sh >= 8 { sh - 16 } else { sh },
    }
}

fn has_dst(op: Op) -> bool {
    use Op::*;
    !matches!(
        op,
        Nop | Call | CallNz | Loop | Ret | EndLoop | Label | Rep | EndRep | If | Ifc | Else | EndIf | Break | BreakC | BreakP
    )
}

/// Splits the parameter tokens of one instruction into destination and sources, attaching each relative-address token to its parameter.
fn params(a: &[u32], dst: bool) -> Result<(Option<Dst>, Vec<Src>), ParseError> {
    let (mut d, mut s, mut j) = (None, Vec::new(), 0);
    while j < a.len() {
        let x = a[j];
        let first = j == 0;
        let rel = if x >> 13 & 1 != 0 {
            j += 1;
            Some(rel_of(*a.get(j).ok_or(ParseError::Truncated)?))
        } else {
            None
        };
        if first && dst {
            d = Some(dst_of(x, rel));
        } else {
            let modifier = SrcMod::from_bits(((x >> 24) & 15) as u8).ok_or(ParseError::BadOperand("source modifier"))?;
            s.push(Src { file: File::from_type(reg_type(x)), index: x & 0x7FF, rel, swizzle: swizzle_of(x), modifier });
        }
        j += 1;
    }
    Ok((d, s))
}

fn ctab_of(blob: &[u8]) -> Option<Vec<CtabConst>> {
    let b = blob.get(4..)?;
    let u32_at = |o: usize| Some(u32::from_le_bytes(b.get(o..o + 4)?.try_into().ok()?));
    let u16_at = |o: usize| Some(u16::from_le_bytes(b.get(o..o + 2)?.try_into().ok()?));
    let (n, info) = (u32_at(12)? as usize, u32_at(16)? as usize);
    let mut out = Vec::new();
    for k in 0..n {
        let e = info.checked_add(k.checked_mul(20)?)?;
        let off = u32_at(e)? as usize;
        let len = b.get(off..)?.iter().position(|&c| c == 0)?;
        out.push(CtabConst {
            name: b[off..off + len].iter().map(|&c| c as char).collect(),
            reg_set: u16_at(e + 4)?,
            index: u16_at(e + 6)?,
            count: u16_at(e + 8)?,
        });
    }
    Some(out)
}

/// Parses a program starting at its version token and ending with the `0x0000FFFF` token.
pub fn parse(code: &[u8]) -> Result<Shader, ParseError> {
    let t: Vec<u32> = code.chunks_exact(4).map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect();
    let ver = *t.first().ok_or(ParseError::Truncated)?;
    let stage = match ver >> 16 {
        0xFFFE => Stage::Vertex,
        0xFFFF => Stage::Pixel,
        _ => return Err(ParseError::BadVersion(ver)),
    };
    let (major, minor) = (((ver >> 8) & 0xFF) as u8, (ver & 0xFF) as u8);
    if !(2..=3).contains(&major) {
        return Err(ParseError::BadVersion(ver));
    }
    let mut sh = Shader {
        stage,
        major,
        minor,
        ctab: Vec::new(),
        decls: Vec::new(),
        def_f: Vec::new(),
        def_i: Vec::new(),
        def_b: Vec::new(),
        insts: Vec::new(),
    };
    let mut flow: Vec<Op> = Vec::new();
    let mut i = 1;
    loop {
        let tok = *t.get(i).ok_or(ParseError::Truncated)?;
        let code = (tok & 0xFFFF) as u16;
        if code == 0xFFFF {
            break;
        }
        if code == 0xFFFE {
            let n = ((tok >> 16) & 0x7FFF) as usize;
            let body = t.get(i + 1..i + 1 + n).ok_or(ParseError::Truncated)?;
            let bytes: Vec<u8> = body.iter().flat_map(|w| w.to_le_bytes()).collect();
            if bytes.starts_with(b"CTAB") {
                sh.ctab = ctab_of(&bytes).ok_or(ParseError::BadOperand("CTAB"))?;
            }
            i += 1 + n;
            continue;
        }
        let n = ((tok >> 24) & 15) as usize;
        let mut a = t.get(i + 1..i + 1 + n).ok_or(ParseError::Truncated)?;
        i += 1 + n;
        match code {
            31 => {
                let (u, d) = (*a.first().ok_or(ParseError::Truncated)?, *a.get(1).ok_or(ParseError::Truncated)?);
                let file = File::from_type(reg_type(d));
                let sampler = (file == File::Sampler)
                    .then(|| match (u >> 27) & 15 {
                        2 => Ok(SamplerKind::Dim2),
                        3 => Ok(SamplerKind::Cube),
                        4 => Ok(SamplerKind::Volume),
                        _ => Err(ParseError::BadOperand("sampler type")),
                    })
                    .transpose()?;
                sh.decls.push(Decl {
                    file,
                    index: d & 0x7FF,
                    mask: ((d >> 16) & 15) as u8,
                    usage: (u & 31) as u8,
                    usage_index: ((u >> 16) & 15) as u8,
                    centroid: (d >> 20) & 4 != 0,
                    sampler,
                });
                continue;
            }
            47 | 48 | 81 => {
                let need = if code == 47 { 2 } else { 5 };
                if a.len() != need {
                    return Err(ParseError::BadOperand("def"));
                }
                let idx = a[0] & 0x7FF;
                match code {
                    81 => sh.def_f.push((idx, [f32::from_bits(a[1]), f32::from_bits(a[2]), f32::from_bits(a[3]), f32::from_bits(a[4])])),
                    48 => sh.def_i.push((idx, [a[1] as i32, a[2] as i32, a[3] as i32, a[4] as i32])),
                    _ => sh.def_b.push((idx, a[1] != 0)),
                }
                continue;
            }
            _ => {}
        }
        let op = Op::from_code(code).ok_or(ParseError::UnknownOpcode(code))?;
        let pred = if tok >> 28 & 1 != 0 {
            let (&p, rest) = a.split_last().ok_or(ParseError::Truncated)?;
            a = rest;
            Some(Src { file: File::from_type(reg_type(p)), index: p & 0x7FF, rel: None, swizzle: swizzle_of(p), modifier: SrcMod::from_bits(((p >> 24) & 15) as u8).ok_or(ParseError::BadOperand("predicate modifier"))? })
        } else {
            None
        };
        let (dst, srcs) = params(a, has_dst(op) || op == Op::TexKill)?;
        match op {
            Op::If | Op::Rep | Op::Loop => flow.push(op),
            Op::Else if flow.last() == Some(&Op::If) => {
                flow.pop();
                flow.push(Op::Else);
            }
            Op::Else => return Err(ParseError::BadNesting("else without if")),
            Op::Ifc => flow.push(Op::If),
            Op::EndIf if matches!(flow.pop(), Some(Op::If | Op::Else)) => {}
            Op::EndRep if flow.pop() == Some(Op::Rep) => {}
            Op::EndLoop if flow.pop() == Some(Op::Loop) => {}
            Op::EndIf | Op::EndRep | Op::EndLoop => return Err(ParseError::BadNesting("unmatched end")),
            Op::Break | Op::BreakC | Op::BreakP if !flow.iter().any(|o| matches!(o, Op::Rep | Op::Loop)) => {
                return Err(ParseError::BadNesting("break outside loop"));
            }
            _ => {}
        }
        sh.insts.push(Inst { op, ctl: ((tok >> 16) & 0xFF) as u8, dst, srcs, pred });
    }
    if !flow.is_empty() {
        return Err(ParseError::BadNesting("unterminated block"));
    }
    Ok(sh)
}

/// Finds the bytecodes of a `.cxf` / `.fxc` container: version token preceded by a u32 length and ended by the END token.
pub fn scan(data: &[u8]) -> Vec<(usize, &[u8])> {
    let mut out = Vec::new();
    let mut s = 4;
    while s + 4 <= data.len() {
        if data[s] == 0 && data[s + 1] == 3 && (data[s + 2] == 0xFE || data[s + 2] == 0xFF) && data[s + 3] == 0xFF {
            let ln = u32::from_le_bytes([data[s - 4], data[s - 3], data[s - 2], data[s - 1]]) as usize;
            if (8..0x20000).contains(&ln) && s + ln <= data.len() && data[s + ln - 4..s + ln] == [0xFF, 0xFF, 0, 0] {
                out.push((s, &data[s..s + ln]));
            }
        }
        s += 1;
    }
    out
}
