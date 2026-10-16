//! `hkClass` reflection embedded in the `__types__` section, and generic object decoding.
//!
//! Layouts read by `read_class` (32-bit packfile; `ptr` is a pointer resolved through the fixups):
//!
//! ```text
//!  hkClass                                  hkClassEnum (16 bytes)            item (8 bytes)
//!   byte   0       1       2       3         0x00 name ptr                     0x00 value (i32)
//!        +-------+-------+-------+-------+   0x04 items ptr                    0x04 name ptr
//!  0x00  |       name ptr                 |   0x08 n_items (i32)
//!  0x04  |       parent ptr (hkClass)     |   0x0c not read
//!  0x08  |       object_size              |
//!  0x0c  |       not read                 |
//!  0x10  |       enums ptr (hkClassEnum[])|
//!  0x14  |       n_enums (i32)            |
//!  0x18  |       members ptr              |
//!  0x1c  |       n_members (i32)          |
//!  0x20  |       not read                 |
//!        +-------+-------+-------+-------+
//!
//!  hkClassMember (24 bytes)
//!   byte   0       1       2       3
//!        +-------+-------+-------+-------+
//!  0x00  |       name ptr                 |
//!  0x04  |       class ptr (or null)      |
//!  0x08  |       enum ptr (or null)       |
//!        +-------+-------+-------+-------+
//!  0x0c  |  type | subtype|   array_size   |
//!  0x10  |     flags      |     offset     |  offset of the member inside the object
//!  0x14  |       not read                 |
//!        +-------+-------+-------+-------+
//! ```
use crate::{Error, Packfile, Ref, Result, u32_at};
use std::collections::HashMap;

pub mod ty {
    pub const BOOL: u8 = 1;
    pub const CHAR: u8 = 2;
    pub const INT8: u8 = 3;
    pub const UINT8: u8 = 4;
    pub const INT16: u8 = 5;
    pub const UINT16: u8 = 6;
    pub const INT32: u8 = 7;
    pub const UINT32: u8 = 8;
    pub const INT64: u8 = 9;
    pub const UINT64: u8 = 10;
    pub const REAL: u8 = 11;
    pub const VECTOR4: u8 = 12;
    pub const QUATERNION: u8 = 13;
    pub const MATRIX3: u8 = 14;
    pub const ROTATION: u8 = 15;
    pub const QSTRANSFORM: u8 = 16;
    pub const MATRIX4: u8 = 17;
    pub const TRANSFORM: u8 = 18;
    pub const POINTER: u8 = 20;
    pub const FUNCTIONPOINTER: u8 = 21;
    pub const ARRAY: u8 = 22;
    pub const INPLACEARRAY: u8 = 23;
    pub const ENUM: u8 = 24;
    pub const STRUCT: u8 = 25;
    pub const SIMPLEARRAY: u8 = 26;
    pub const HOMOGENEOUSARRAY: u8 = 27;
    pub const VARIANT: u8 = 28;
    pub const CSTRING: u8 = 29;
    pub const ULONG: u8 = 30;
}

#[derive(Debug, Clone)]
pub struct ClassEnum {
    pub name: String,
    pub items: Vec<(String, i32)>,
}

#[derive(Debug, Clone)]
pub struct Member {
    pub name: String,
    pub class: Option<String>,
    pub enum_def: Option<ClassEnum>,
    pub ty: u8,
    pub subtype: u8,
    pub array_size: u16,
    pub flags: u16,
    pub offset: u16,
}

#[derive(Debug, Clone)]
pub struct Class {
    pub name: String,
    pub parent: Option<String>,
    pub object_size: u32,
    pub enums: Vec<ClassEnum>,
    pub members: Vec<Member>,
}

#[derive(Debug, Clone, Default)]
pub struct Reflection {
    pub classes: HashMap<String, Class>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Bool(bool),
    Int(i64),
    Real(f32),
    Floats(Vec<f32>),
    Str(Option<String>),
    Ptr(Option<Ref>),
    Enum(i64, Option<String>),
    Array(Vec<Value>),
    Struct(String, Vec<(String, Value)>),
    Unsupported(u8),
}

impl Value {
    pub fn field(&self, name: &str) -> Option<&Value> {
        match self {
            Value::Struct(_, f) => f.iter().find(|(n, _)| n == name).map(|(_, v)| v),
            _ => None,
        }
    }
}

fn read_i32(d: &[u8], at: usize) -> Result<i32> {
    u32_at(d, at, "champ").map(|v| v as i32)
}

impl Reflection {
    pub fn from_packfile(pf: &Packfile) -> Result<Self> {
        let mut classes = HashMap::new();
        for o in pf.objects.iter().filter(|o| o.class == "hkClass") {
            let c = Self::read_class(pf, o.at)?;
            classes.insert(c.name.clone(), c);
        }
        Ok(Reflection { classes })
    }

    fn name_at(pf: &Packfile, at: Ref) -> Result<Option<String>> {
        pf.pointer(at).map(|p| pf.c_string(p)).transpose()
    }

    fn read_enum(pf: &Packfile, at: Ref) -> Result<ClassEnum> {
        let d = pf.section_data(at.section)?;
        let o = at.offset as usize;
        let name = Self::name_at(pf, at)?.unwrap_or_default();
        let n = read_i32(d, o + 8)?;
        let mut items = vec![];
        if let Some(arr) = pf.pointer(Ref { offset: at.offset + 4, ..at }) {
            for i in 0..n.max(0) as u32 {
                let e = Ref { offset: arr.offset + 8 * i, ..arr };
                let v = read_i32(d, e.offset as usize)?;
                items.push((Self::name_at(pf, Ref { offset: e.offset + 4, ..e })?.unwrap_or_default(), v));
            }
        }
        Ok(ClassEnum { name, items })
    }

    fn read_class(pf: &Packfile, at: Ref) -> Result<Class> {
        let d = pf.section_data(at.section)?;
        let o = at.offset;
        let ptr = |k: u32| Ref { offset: o + k, ..at };
        let name = Self::name_at(pf, at)?.ok_or_else(|| Error::Corrupt("hkClass sans nom".into()))?;
        let parent = match pf.pointer(ptr(4)) {
            Some(p) => Self::name_at(pf, p)?,
            None => None,
        };
        let object_size = u32_at(d, (o + 8) as usize, "hkClass")?;
        let mut enums = vec![];
        let n_enums = read_i32(d, (o + 0x14) as usize)?.max(0) as u32;
        if let Some(a) = pf.pointer(ptr(0x10)) {
            for i in 0..n_enums {
                enums.push(Self::read_enum(pf, Ref { offset: a.offset + 16 * i, ..a })?);
            }
        }
        let mut members = vec![];
        let n_mem = read_i32(d, (o + 0x1c) as usize)?.max(0) as u32;
        if let Some(a) = pf.pointer(ptr(0x18)) {
            for i in 0..n_mem {
                let m = Ref { offset: a.offset + 24 * i, ..a };
                let mo = m.offset as usize;
                let at4 = |k: u32| Ref { offset: m.offset + k, ..m };
                let class = match pf.pointer(at4(4)) {
                    Some(c) => Self::name_at(pf, c)?,
                    None => None,
                };
                let enum_def = match pf.pointer(at4(8)) {
                    Some(e) => Some(Self::read_enum(pf, e)?),
                    None => None,
                };
                let meta = d.get(mo + 12..mo + 20).ok_or(Error::Truncated { what: "hkClassMember", at: mo })?;
                members.push(Member {
                    name: Self::name_at(pf, m)?.unwrap_or_default(),
                    class,
                    enum_def,
                    ty: meta[0],
                    subtype: meta[1],
                    array_size: u16::from_le_bytes([meta[2], meta[3]]),
                    flags: u16::from_le_bytes([meta[4], meta[5]]),
                    offset: u16::from_le_bytes([meta[6], meta[7]]),
                });
            }
        }
        Ok(Class { name, parent, object_size, enums, members })
    }

    /// Members of the class and its ancestors, ancestors first.
    pub fn all_members(&self, class: &str) -> Vec<&Member> {
        let mut chain = vec![];
        let mut cur = self.classes.get(class);
        while let Some(c) = cur {
            chain.push(c);
            cur = c.parent.as_ref().and_then(|p| self.classes.get(p));
            if chain.len() > 64 {
                break;
            }
        }
        chain.iter().rev().flat_map(|c| c.members.iter()).collect()
    }

    fn scalar_size(&self, ty: u8, subtype: u8, class: Option<&str>) -> Option<u32> {
        use ty::*;
        Some(match ty {
            BOOL | CHAR | INT8 | UINT8 => 1,
            INT16 | UINT16 => 2,
            INT32 | UINT32 | REAL | POINTER | FUNCTIONPOINTER | CSTRING | ULONG => 4,
            INT64 | UINT64 | SIMPLEARRAY | VARIANT => 8,
            VECTOR4 | QUATERNION => 16,
            MATRIX3 | ROTATION | QSTRANSFORM => 48,
            MATRIX4 | TRANSFORM => 64,
            ARRAY | INPLACEARRAY | HOMOGENEOUSARRAY => 12,
            ENUM => self.scalar_size(subtype, 0, None)?,
            STRUCT => self.classes.get(class?)?.object_size,
            _ => return None,
        })
    }

    pub fn decode_object(&self, pf: &Packfile, at: Ref, class: &str) -> Result<Value> {
        self.decode_struct(pf, at, class, 0)
    }

    fn decode_struct(&self, pf: &Packfile, at: Ref, class: &str, depth: u8) -> Result<Value> {
        if depth > 8 {
            return Err(Error::Corrupt("structures trop imbriquées".into()));
        }
        if !self.classes.contains_key(class) {
            return Err(Error::Corrupt(format!("classe {class} sans réflexion")));
        }
        let mut fields = vec![];
        for m in self.all_members(class) {
            let base = at.offset + m.offset as u32;
            let n = m.array_size.max(1) as u32;
            let sz = self.scalar_size(m.ty, m.subtype, m.class.as_deref());
            let one = |i: u32| -> Result<Value> {
                let r = Ref { offset: base + i * sz.unwrap_or(0), ..at };
                self.decode_value(pf, r, m.ty, m.subtype, m.class.as_deref(), m.enum_def.as_ref(), depth)
            };
            let v = if m.array_size > 0 && sz.is_some() {
                Value::Array((0..n).map(one).collect::<Result<_>>()?)
            } else {
                one(0)?
            };
            fields.push((m.name.clone(), v));
        }
        Ok(Value::Struct(class.to_string(), fields))
    }

    #[allow(clippy::too_many_arguments)]
    fn decode_value(
        &self,
        pf: &Packfile,
        at: Ref,
        t: u8,
        sub: u8,
        class: Option<&str>,
        en: Option<&ClassEnum>,
        depth: u8,
    ) -> Result<Value> {
        use ty::*;
        let d = pf.section_data(at.section)?;
        let o = at.offset as usize;
        let bytes = |n: usize| d.get(o..o + n).ok_or(Error::Truncated { what: "valeur", at: o });
        let f32s = |n: usize| -> Result<Vec<f32>> {
            (0..n).map(|i| u32_at(d, o + 4 * i, "float").map(f32::from_bits)).collect()
        };
        let int = |t: u8| -> Result<i64> {
            Ok(match t {
                BOOL | UINT8 | CHAR => bytes(1)?[0] as i64,
                INT8 => bytes(1)?[0] as i8 as i64,
                INT16 => i16::from_le_bytes(bytes(2)?.try_into().unwrap()) as i64,
                UINT16 => u16::from_le_bytes(bytes(2)?.try_into().unwrap()) as i64,
                INT32 => read_i32(d, o)? as i64,
                UINT32 | ULONG => u32_at(d, o, "valeur")? as i64,
                INT64 => i64::from_le_bytes(bytes(8)?.try_into().unwrap()),
                UINT64 => u64::from_le_bytes(bytes(8)?.try_into().unwrap()) as i64,
                _ => return Err(Error::Corrupt(format!("type entier {t}"))),
            })
        };
        Ok(match t {
            BOOL => Value::Bool(bytes(1)?[0] != 0),
            CHAR | INT8 | UINT8 | INT16 | UINT16 | INT32 | UINT32 | INT64 | UINT64 | ULONG => Value::Int(int(t)?),
            REAL => Value::Real(f32::from_bits(u32_at(d, o, "real")?)),
            VECTOR4 | QUATERNION => Value::Floats(f32s(4)?),
            MATRIX3 | ROTATION | QSTRANSFORM => Value::Floats(f32s(12)?),
            MATRIX4 | TRANSFORM => Value::Floats(f32s(16)?),
            POINTER | VARIANT => Value::Ptr(pf.pointer(at)),
            CSTRING => Value::Str(pf.pointer(at).map(|p| pf.c_string(p)).transpose()?),
            ENUM => {
                let v = int(sub)?;
                let name = en.and_then(|e| e.items.iter().find(|(_, x)| *x as i64 == v)).map(|(n, _)| n.clone());
                Value::Enum(v, name)
            }
            STRUCT => self.decode_struct(pf, at, class.ok_or_else(|| Error::Corrupt("STRUCT sans classe".into()))?, depth + 1)?,
            ARRAY | SIMPLEARRAY => {
                let n = read_i32(d, o + 4)?;
                let Some(p) = pf.pointer(at) else { return Ok(Value::Array(vec![])) };
                if n < 0 {
                    return Err(Error::Corrupt("taille de tableau négative".into()));
                }
                let Some(es) = self.scalar_size(sub, 0, class) else { return Ok(Value::Unsupported(sub)) };
                let mut out = vec![];
                for i in 0..n as u32 {
                    let r = Ref { offset: p.offset + i * es, ..p };
                    out.push(self.decode_value(pf, r, sub, 0, class, None, depth)?);
                }
                Value::Array(out)
            }
            other => Value::Unsupported(other),
        })
    }
}
