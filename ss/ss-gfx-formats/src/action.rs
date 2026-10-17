//! ActionScript 1/2 bytecode (SWF "ActionRecord" streams) disassembler.
use crate::reader::{FormatError, Reader, err};

#[derive(Debug, Clone, PartialEq)]
pub enum PushValue {
    Str(String),
    Float(f32),
    Null,
    Undefined,
    Register(u8),
    Bool(bool),
    Double(f64),
    Int(i32),
    Constant(u16),
}

#[derive(Debug, Clone, PartialEq)]
pub enum ActionData {
    None,
    GotoFrame(u16),
    GetUrl { url: String, target: String },
    StoreRegister(u8),
    ConstantPool(Vec<String>),
    WaitForFrame { frame: u16, skip: u8 },
    SetTarget(String),
    GotoLabel(String),
    WaitForFrame2(u8),
    /// The body (`code_size` bytes) follows the record and is decoded as ordinary actions of the same block.
    DefineFunction { name: String, params: Vec<String>, code_size: u16 },
    DefineFunction2 { name: String, params: Vec<(u8, String)>, register_count: u8, flags: u16, code_size: u16 },
    Try { flags: u8, try_size: u16, catch_size: u16, finally_size: u16, catch_name: Option<String>, catch_register: Option<u8> },
    With(u16),
    Push(Vec<PushValue>),
    Jump(i16),
    GetUrl2(u8),
    If(i16),
    GotoFrame2 { flags: u8, scene_bias: Option<u16> },
    /// Opcodes 0x80+ the table below does not know.
    Raw(Vec<u8>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Action {
    /// Byte offset in the block.
    pub offset: u32,
    pub code: u8,
    pub data: ActionData,
}

impl Action {
    pub fn mnemonic(&self) -> &'static str {
        mnemonic(self.code).unwrap_or("Unknown")
    }
}

pub fn mnemonic(code: u8) -> Option<&'static str> {
    Some(match code {
        0x00 => "End",
        0x04 => "NextFrame",
        0x05 => "PreviousFrame",
        0x06 => "Play",
        0x07 => "Stop",
        0x08 => "ToggleQuality",
        0x09 => "StopSounds",
        0x0A => "Add",
        0x0B => "Subtract",
        0x0C => "Multiply",
        0x0D => "Divide",
        0x0E => "Equals",
        0x0F => "Less",
        0x10 => "And",
        0x11 => "Or",
        0x12 => "Not",
        0x13 => "StringEquals",
        0x14 => "StringLength",
        0x15 => "StringExtract",
        0x17 => "Pop",
        0x18 => "ToInteger",
        0x1C => "GetVariable",
        0x1D => "SetVariable",
        0x20 => "SetTarget2",
        0x21 => "StringAdd",
        0x22 => "GetProperty",
        0x23 => "SetProperty",
        0x24 => "CloneSprite",
        0x25 => "RemoveSprite",
        0x26 => "Trace",
        0x27 => "StartDrag",
        0x28 => "EndDrag",
        0x29 => "StringLess",
        0x2A => "Throw",
        0x2B => "CastOp",
        0x2C => "ImplementsOp",
        0x30 => "RandomNumber",
        0x31 => "MBStringLength",
        0x32 => "CharToAscii",
        0x33 => "AsciiToChar",
        0x34 => "GetTime",
        0x35 => "MBStringExtract",
        0x36 => "MBCharToAscii",
        0x37 => "MBAsciiToChar",
        0x3A => "Delete",
        0x3B => "Delete2",
        0x3C => "DefineLocal",
        0x3D => "CallFunction",
        0x3E => "Return",
        0x3F => "Modulo",
        0x40 => "NewObject",
        0x41 => "DefineLocal2",
        0x42 => "InitArray",
        0x43 => "InitObject",
        0x44 => "TypeOf",
        0x45 => "TargetPath",
        0x46 => "Enumerate",
        0x47 => "Add2",
        0x48 => "Less2",
        0x49 => "Equals2",
        0x4A => "ToNumber",
        0x4B => "ToString",
        0x4C => "PushDuplicate",
        0x4D => "StackSwap",
        0x4E => "GetMember",
        0x4F => "SetMember",
        0x50 => "Increment",
        0x51 => "Decrement",
        0x52 => "CallMethod",
        0x53 => "NewMethod",
        0x54 => "InstanceOf",
        0x55 => "Enumerate2",
        0x60 => "BitAnd",
        0x61 => "BitOr",
        0x62 => "BitXor",
        0x63 => "BitLShift",
        0x64 => "BitRShift",
        0x65 => "BitURShift",
        0x66 => "StrictEquals",
        0x67 => "Greater",
        0x68 => "StringGreater",
        0x69 => "Extends",
        0x81 => "GotoFrame",
        0x83 => "GetURL",
        0x87 => "StoreRegister",
        0x88 => "ConstantPool",
        0x8A => "WaitForFrame",
        0x8B => "SetTarget",
        0x8C => "GotoLabel",
        0x8D => "WaitForFrame2",
        0x8E => "DefineFunction2",
        0x8F => "Try",
        0x94 => "With",
        0x96 => "Push",
        0x99 => "Jump",
        0x9A => "GetURL2",
        0x9B => "DefineFunction",
        0x9D => "If",
        0x9E => "Call",
        0x9F => "GotoFrame2",
        _ => return None,
    })
}

fn push(payload: &[u8]) -> Result<Vec<PushValue>, FormatError> {
    let mut r = Reader::new(payload);
    let mut out = Vec::new();
    while r.remaining() > 0 {
        out.push(match r.u8()? {
            0 => PushValue::Str(r.cstr()?),
            1 => PushValue::Float(r.f32()?),
            2 => PushValue::Null,
            3 => PushValue::Undefined,
            4 => PushValue::Register(r.u8()?),
            5 => PushValue::Bool(r.u8()? != 0),
            // The two halves of the double are stored swapped.
            6 => {
                let lo = r.u32()? as u64;
                let hi = r.u32()? as u64;
                PushValue::Double(f64::from_bits(hi << 32 | lo))
            }
            7 => PushValue::Int(r.u32()? as i32),
            8 => PushValue::Constant(r.u8()? as u16),
            9 => PushValue::Constant(r.u16()?),
            t => return err(format!("push type {t}")),
        });
    }
    Ok(out)
}

fn record(code: u8, pl: &[u8]) -> Result<ActionData, FormatError> {
    let mut r = Reader::new(pl);
    let d = match code {
        0x81 => ActionData::GotoFrame(r.u16()?),
        0x83 => ActionData::GetUrl { url: r.cstr()?, target: r.cstr()? },
        0x87 => ActionData::StoreRegister(r.u8()?),
        0x88 => {
            let n = r.u16()?;
            ActionData::ConstantPool((0..n).map(|_| r.cstr()).collect::<Result<_, _>>()?)
        }
        0x8A => ActionData::WaitForFrame { frame: r.u16()?, skip: r.u8()? },
        0x8B => ActionData::SetTarget(r.cstr()?),
        0x8C => ActionData::GotoLabel(r.cstr()?),
        0x8D => ActionData::WaitForFrame2(r.u8()?),
        0x8E => {
            let name = r.cstr()?;
            let n = r.u16()?;
            let register_count = r.u8()?;
            let flags = r.u16()?;
            let params = (0..n).map(|_| Ok((r.u8()?, r.cstr()?))).collect::<Result<_, FormatError>>()?;
            ActionData::DefineFunction2 { name, params, register_count, flags, code_size: r.u16()? }
        }
        0x8F => {
            let flags = r.u8()?;
            let (try_size, catch_size, finally_size) = (r.u16()?, r.u16()?, r.u16()?);
            let (catch_name, catch_register) = if flags & 4 == 0 { (Some(r.cstr()?), None) } else { (None, Some(r.u8()?)) };
            ActionData::Try { flags, try_size, catch_size, finally_size, catch_name, catch_register }
        }
        0x94 => ActionData::With(r.u16()?),
        0x96 => return Ok(ActionData::Push(push(pl)?)),
        0x99 => ActionData::Jump(r.i16()?),
        0x9A => ActionData::GetUrl2(r.u8()?),
        0x9B => {
            let name = r.cstr()?;
            let n = r.u16()?;
            let params = (0..n).map(|_| r.cstr()).collect::<Result<_, _>>()?;
            ActionData::DefineFunction { name, params, code_size: r.u16()? }
        }
        0x9D => ActionData::If(r.i16()?),
        0x9F => {
            let flags = r.u8()?;
            ActionData::GotoFrame2 { flags, scene_bias: if flags & 2 != 0 { Some(r.u16()?) } else { None } }
        }
        0x9E => ActionData::None,
        _ => return Ok(ActionData::Raw(pl.to_vec())),
    };
    if r.remaining() != 0 {
        return err(format!("action {code:#x}: {} unread bytes", r.remaining()));
    }
    Ok(d)
}

/// Linear decode of a block. The block must end exactly on an `End` action; function bodies are not
/// separated from the code around them (a body is a run of actions that follows its `DefineFunction`).
pub fn disassemble(block: &[u8]) -> Result<Vec<Action>, FormatError> {
    let mut r = Reader::new(block);
    let mut out = Vec::new();
    loop {
        let offset = r.p as u32;
        let code = r.u8()?;
        if mnemonic(code).is_none() {
            return err(format!("unknown opcode {code:#x} at {offset:#x}"));
        }
        let data = if code >= 0x80 {
            let n = r.u16()? as usize;
            record(code, r.raw(n)?)?
        } else {
            ActionData::None
        };
        out.push(Action { offset, code, data });
        if code == 0 {
            break;
        }
    }
    if r.remaining() != 0 {
        return err(format!("{} bytes after End", r.remaining()));
    }
    Ok(out)
}
