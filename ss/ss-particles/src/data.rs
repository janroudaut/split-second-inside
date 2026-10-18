//! The particle class container (`.bin` entries of the level and resident archives, anonymous in the name table; found by content).
//!
//! ```text
//!  +0x00  u32 kind        1 = flare / light / geometry classes, 2 = vehicle, 3 = standard (timeline) and screen classes
//!  +0x04  u32 size        count x stride + 12 for kinds 2 and 3  [obs: check_particles]
//!  +0x08  u32 0, u32 0
//!  +0x10  u32 count       number of records
//!  +0x14  u32 0x10        header words before the first record (the record starts at +0x20)
//!  +0x20  record x count, `stride` bytes each: 896 vehicle, 736 standard/screen, 512 or 576 flare/light/geometry
//!           record +0x000 .. : the class data (fields of `particle-fields.tsv`)
//!           id    : 32 bytes ASCII "<seconds>.<signed int>" (the editor's class id)       at +0x2a0 vehicle, +0x200 standard
//!           name  : 32 bytes ASCII, the class name (what a timeline's `Effect_Name` ends with, case-insensitive) at id + 0x20
//!           draw block (LightMode ... SpriteUpAxis) at name + 0x20
//!  after the records: a footer of 108 (standard) or 244 (vehicle) bytes, not read
//! ```
//! The three structs of a vehicle record are read by `0x7b8410` (`0xaeb670` at +0x10, `0xaed6b0` at +0x200, `0xaeb090` at +0x2e0).

pub const FIELDS_TSV: &str = include_str!("fields.tsv");

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layout {
    /// 896-byte records: modulation block at +0x200, draw block at +0x2e0.
    Vehicle,
    /// 736-byte records: no modulation block, draw block at +0x240.
    Standard,
}

impl Layout {
    pub fn stride(self) -> usize {
        match self {
            Layout::Vehicle => 896,
            Layout::Standard => 736,
        }
    }
    pub fn name_offset(self) -> usize {
        match self {
            Layout::Vehicle => 0x2c0,
            Layout::Standard => 0x220,
        }
    }
    /// Byte shift of a field of the vehicle struct in this layout (draw block only).
    pub fn shift(self, vehicle_offset: usize) -> Option<usize> {
        match (self, vehicle_offset) {
            (Layout::Vehicle, o) => Some(o),
            (Layout::Standard, 0x200..=0x29f) => None,
            (Layout::Standard, o) if o >= 0x2e0 => Some(o - 0xa0),
            (Layout::Standard, o) => Some(o),
        }
    }
}

pub struct ClassFile<'a> {
    pub kind: u32,
    pub layout: Layout,
    pub records: Vec<&'a [u8]>,
}

fn u32_at(b: &[u8], o: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(o..o + 4)?.try_into().ok()?))
}

/// Reads a vehicle (kind 2) or standard (kind 3) class file; `None` for anything else.
pub fn parse(b: &[u8]) -> Option<ClassFile<'_>> {
    let kind = u32_at(b, 0)?;
    let layout = match kind {
        2 => Layout::Vehicle,
        3 => Layout::Standard,
        _ => return None,
    };
    let count = u32_at(b, 0x10)? as usize;
    let stride = layout.stride();
    if u32_at(b, 0x14)? != 0x10 || u32_at(b, 4)? as usize != count * stride + 12 {
        return None;
    }
    if 0x20 + count * stride > b.len() || count > 4096 {
        return None;
    }
    let records: Vec<&[u8]> = (0..count).map(|k| &b[0x20 + k * stride..0x20 + (k + 1) * stride]).collect();
    if records.iter().any(|r| !r[layout.name_offset()..layout.name_offset() + 32].iter().all(|&c| c == 0 || (32..127).contains(&c))) {
        return None;
    }
    Some(ClassFile { kind, layout, records })
}

pub fn record_name(layout: Layout, rec: &[u8]) -> String {
    let n = &rec[layout.name_offset()..layout.name_offset() + 32];
    String::from_utf8_lossy(&n[..n.iter().position(|&c| c == 0).unwrap_or(32)]).into_owned()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FieldType {
    Float,
    Bool,
    Int,
    Enum,
}

#[derive(Clone, Debug)]
pub struct Field {
    pub offset: usize,
    pub name: &'static str,
    pub ty: FieldType,
    pub min: f32,
    pub max: f32,
    pub labels: Vec<&'static str>,
}

/// The table of `analysis/particle-fields.tsv` (extracted from the visitors `0xaeb670`, `0xaeb090`, `0xaed6b0`).
pub fn fields() -> Vec<Field> {
    FIELDS_TSV
        .lines()
        .skip(1)
        .map(|l| {
            let c: Vec<&'static str> = l.split('\t').collect();
            Field {
                offset: usize::from_str_radix(&c[0][2..], 16).unwrap(),
                name: c[1],
                ty: match c[2] {
                    "float" => FieldType::Float,
                    "bool" => FieldType::Bool,
                    "int" => FieldType::Int,
                    _ => FieldType::Enum,
                },
                min: c[3].parse().unwrap_or(f32::MIN),
                max: c[4].parse().unwrap_or(f32::MAX),
                labels: if c[5].is_empty() { vec![] } else { c[5].split('|').collect() },
            }
        })
        .collect()
}

/// A record with the named float / enum / bool fields set (the rest zero), for tests and tools.
pub fn build_record(layout: Layout, name: &str, set: &[(&str, f32)]) -> Vec<u8> {
    let mut r = vec![0u8; layout.stride()];
    let table = fields();
    for (n, v) in set {
        let f = table.iter().find(|f| f.name == *n).unwrap_or_else(|| panic!("no field {n}"));
        let o = layout.shift(f.offset).unwrap_or_else(|| panic!("{n} not in this layout"));
        match f.ty {
            FieldType::Float => r[o..o + 4].copy_from_slice(&v.to_le_bytes()),
            FieldType::Bool => r[o] = (*v != 0.0) as u8,
            _ => r[o..o + 4].copy_from_slice(&(*v as u32).to_le_bytes()),
        }
    }
    let o = layout.name_offset();
    r[o..o + name.len()].copy_from_slice(name.as_bytes());
    r
}
