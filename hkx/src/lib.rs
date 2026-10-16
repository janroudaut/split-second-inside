//! Reader for Havok 5.5 binary packfiles (`.hkx` / `.w57`). No I/O.
//!
//! All integers are little-endian; only the 32-bit layout and file version 5 are accepted.
//!
//! ```text
//!  Header (0x40 bytes), then `num_sections` section headers
//!   byte   0       1       2       3
//!        +-------+-------+-------+-------+
//!  0x00  |       magic0 = 0x57e0e057      |
//!  0x04  |       magic1 = 0x10c0c010      |
//!  0x08  |       user_tag                 |
//!  0x0c  |       file_version (= 5)       |
//!        +-------+-------+-------+-------+
//!  0x10  |pointer| little| reuse | empty |  layout rules: pointer size (4), endianness (1 = little),
//!        | size  | endian|padding| base  |  reuse padding, empty base class optimisation
//!        +-------+-------+-------+-------+
//!  0x14  |       num_sections (<= 16)     |
//!  0x18  |       contents_section         |  section holding the root object
//!  0x1c  |       contents_offset          |  offset of the root object in that section's data
//!  0x20  |       class_names_section      |
//!  0x24  |       class_names_offset       |
//!  0x28  |       contents_version         |  NUL-terminated string (up to 0x38), e.g. "Havok-5.5.0-r1"
//!  0x38  |       not read                 |
//!  0x3c  |       not read                 |
//!        +-------+-------+-------+-------+
//!
//!  Section header (0x30 bytes), at 0x40 + i * 0x30
//!        +-------+-------+-------+-------+
//!  0x00  |       name (NUL-terminated, 19 bytes + 1 pad = 0x14)       |
//!        +-------+-------+-------+-------+
//!  0x14  |       data_start               |  absolute file offset of the section data
//!  0x18  |       local_fixups             |  the six offsets below are relative to data_start
//!  0x1c  |       global_fixups            |  and non-decreasing:
//!  0x20  |       virtual_fixups           |  local <= global <= virtual <= exports <= imports <= end
//!  0x24  |       exports                  |  (exports and imports are not read)
//!  0x28  |       imports                  |
//!  0x2c  |       end                      |
//!        +-------+-------+-------+-------+
//!
//!  Section data, from data_start
//!  +-----------------+-------+--------+---------+---------+---------+
//!  | objects         | local | global | virtual | exports | imports |
//!  | (0 .. local)    | fixups| fixups | fixups  |         |         |
//!  +-----------------+-------+--------+---------+---------+---------+
//!
//!  Fixup tables; a table ends at the next table or at a first word of 0xffffffff
//!    local   (2 words)  src, dst                               pointer at src -> dst, same section
//!    global  (3 words)  src, dst_section, dst                  pointer at src -> another section
//!    virtual (3 words)  object, class_name_section, class_name_offset   gives the object its class
//! ```
#![forbid(unsafe_code)]
mod reflect;
pub use reflect::*;

use std::collections::HashMap;
use std::fmt;

pub const MAGIC: [u32; 2] = [0x57e0_e057, 0x10c0_c010];
const HEADER_SIZE: usize = 0x40;
const SECTION_HEADER_SIZE: usize = 0x30;
const END: u32 = 0xffff_ffff;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    Truncated { what: &'static str, at: usize },
    BadMagic,
    Unsupported(String),
    Corrupt(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Truncated { what, at } => write!(f, "tronqué ({what} @ {at:#x})"),
            Error::BadMagic => write!(f, "magie invalide"),
            Error::Unsupported(s) => write!(f, "non supporté : {s}"),
            Error::Corrupt(s) => write!(f, "corrompu : {s}"),
        }
    }
}
impl std::error::Error for Error {}

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Layout {
    pub pointer_size: u8,
    pub little_endian: bool,
    pub reuse_padding: bool,
    pub empty_base_class_opt: bool,
}

#[derive(Debug, Clone)]
pub struct Header {
    pub user_tag: u32,
    pub file_version: u32,
    pub layout: Layout,
    pub num_sections: u32,
    pub contents_section: u32,
    pub contents_offset: u32,
    pub class_names_section: u32,
    pub class_names_offset: u32,
    pub contents_version: String,
}

/// Position in the logical file: (section, offset relative to the start of the section data).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Ref {
    pub section: u32,
    pub offset: u32,
}

#[derive(Debug, Clone)]
pub struct Section {
    pub name: String,
    /// Absolute file offsets.
    pub data_start: u32,
    pub local_fixups: u32,
    pub global_fixups: u32,
    pub virtual_fixups: u32,
    pub exports: u32,
    pub imports: u32,
    pub end: u32,
    /// (source, destination) within the same section.
    pub local: Vec<(u32, u32)>,
    /// (source, destination section, destination).
    pub global: Vec<(u32, u32, u32)>,
    /// (object, class-name section, class-name offset).
    pub virt: Vec<(u32, u32, u32)>,
}

impl Section {
    pub fn data_len(&self) -> u32 {
        self.local_fixups
    }
}

#[derive(Debug, Clone)]
pub struct Object {
    pub at: Ref,
    pub class: String,
    /// Distance to the next object in the section (or the end of the data); upper bound on the size.
    pub span: u32,
}

pub struct Packfile<'a> {
    pub data: &'a [u8],
    pub header: Header,
    pub sections: Vec<Section>,
    /// String offset -> (signature, name).
    pub class_names: HashMap<u32, (u32, String)>,
    pub objects: Vec<Object>,
    pointers: HashMap<Ref, Ref>,
}

pub(crate) fn u32_at(d: &[u8], at: usize, what: &'static str) -> Result<u32> {
    d.get(at..at + 4)
        .map(|b| u32::from_le_bytes(b.try_into().unwrap()))
        .ok_or(Error::Truncated { what, at })
}

fn cstr(d: &[u8], at: usize) -> Result<String> {
    let s = d.get(at..).ok_or(Error::Truncated { what: "chaîne", at })?;
    let n = s.iter().position(|&b| b == 0).ok_or(Error::Truncated { what: "chaîne", at })?;
    Ok(String::from_utf8_lossy(&s[..n]).into_owned())
}

impl<'a> Packfile<'a> {
    pub fn parse(data: &'a [u8]) -> Result<Self> {
        if data.len() < HEADER_SIZE {
            return Err(Error::Truncated { what: "en-tête", at: 0 });
        }
        let w = |i: usize| u32_at(data, i, "en-tête");
        if [w(0)?, w(4)?] != MAGIC {
            return Err(Error::BadMagic);
        }
        let layout = Layout {
            pointer_size: data[0x10],
            little_endian: data[0x11] != 0,
            reuse_padding: data[0x12] != 0,
            empty_base_class_opt: data[0x13] != 0,
        };
        if layout.pointer_size != 4 || !layout.little_endian {
            return Err(Error::Unsupported(format!("layout {layout:?}")));
        }
        let header = Header {
            user_tag: w(8)?,
            file_version: w(0xc)?,
            layout,
            num_sections: w(0x14)?,
            contents_section: w(0x18)?,
            contents_offset: w(0x1c)?,
            class_names_section: w(0x20)?,
            class_names_offset: w(0x24)?,
            contents_version: cstr(data, 0x28)?,
        };
        if header.file_version != 5 {
            return Err(Error::Unsupported(format!("version de fichier {}", header.file_version)));
        }
        if header.num_sections > 16 {
            return Err(Error::Corrupt(format!("{} sections", header.num_sections)));
        }
        let mut sections = Vec::new();
        for i in 0..header.num_sections as usize {
            sections.push(Self::parse_section(data, HEADER_SIZE + i * SECTION_HEADER_SIZE)?);
        }
        let mut pf = Packfile {
            data,
            header,
            sections,
            class_names: HashMap::new(),
            objects: Vec::new(),
            pointers: HashMap::new(),
        };
        pf.index()?;
        Ok(pf)
    }

    fn parse_section(d: &[u8], at: usize) -> Result<Section> {
        let name = cstr(d.get(..at + 19).ok_or(Error::Truncated { what: "section", at })?, at)?;
        let f = |i: usize| u32_at(d, at + 0x14 + 4 * i, "section");
        let mut s = Section {
            name,
            data_start: f(0)?,
            local_fixups: f(1)?,
            global_fixups: f(2)?,
            virtual_fixups: f(3)?,
            exports: f(4)?,
            imports: f(5)?,
            end: f(6)?,
            local: vec![],
            global: vec![],
            virt: vec![],
        };
        let ordered = s.local_fixups <= s.global_fixups
            && s.global_fixups <= s.virtual_fixups
            && s.virtual_fixups <= s.exports
            && s.exports <= s.imports
            && s.imports <= s.end;
        if !ordered || s.data_start as usize + s.end as usize > d.len() {
            return Err(Error::Corrupt(format!("section {} hors du fichier", s.name)));
        }
        let base = s.data_start as usize;
        let table = |from: u32, to: u32, n: usize| -> Result<Vec<Vec<u32>>> {
            let mut out = vec![];
            let mut p = base + from as usize;
            while p + 4 * n <= base + to as usize {
                let first = u32_at(d, p, "fixup")?;
                if first == END {
                    break;
                }
                out.push((0..n).map(|k| u32_at(d, p + 4 * k, "fixup")).collect::<Result<_>>()?);
                p += 4 * n;
            }
            Ok(out)
        };
        s.local = table(s.local_fixups, s.global_fixups, 2)?.iter().map(|v| (v[0], v[1])).collect();
        s.global = table(s.global_fixups, s.virtual_fixups, 3)?.iter().map(|v| (v[0], v[1], v[2])).collect();
        s.virt = table(s.virtual_fixups, s.exports, 3)?.iter().map(|v| (v[0], v[1], v[2])).collect();
        Ok(s)
    }

    fn index(&mut self) -> Result<()> {
        let cn = self.header.class_names_section as usize;
        if cn >= self.sections.len() {
            return Err(Error::Corrupt("section des noms de classes absente".into()));
        }
        let bytes = self.section_data(cn as u32)?;
        let mut p = 0usize;
        let mut names = HashMap::new();
        while p + 5 <= bytes.len() {
            let sig = u32_at(bytes, p, "classname")?;
            if bytes[p + 4] != 9 {
                break;
            }
            let name = cstr(bytes, p + 5)?;
            let next = p + 5 + name.len() + 1;
            names.insert(p as u32 + 5, (sig, name));
            p = next;
        }
        self.class_names = names;

        let mut pointers = HashMap::new();
        for (si, s) in self.sections.iter().enumerate() {
            for &(src, dst) in &s.local {
                pointers.insert(Ref { section: si as u32, offset: src }, Ref { section: si as u32, offset: dst });
            }
            for &(src, ds, dst) in &s.global {
                pointers.insert(Ref { section: si as u32, offset: src }, Ref { section: ds, offset: dst });
            }
        }
        self.pointers = pointers;

        let mut objects = vec![];
        for (si, s) in self.sections.iter().enumerate() {
            let mut v: Vec<_> = s.virt.iter().collect();
            v.sort();
            for (k, &&(off, cs, co)) in v.iter().enumerate() {
                if cs != self.header.class_names_section {
                    return Err(Error::Corrupt(format!("fixup virtuel vers la section {cs}")));
                }
                let class = self
                    .class_names
                    .get(&co)
                    .ok_or_else(|| Error::Corrupt(format!("nom de classe @{co:#x} inconnu")))?
                    .1
                    .clone();
                let next = v.get(k + 1).map_or(s.data_len(), |n| n.0);
                objects.push(Object { at: Ref { section: si as u32, offset: off }, class, span: next - off });
            }
        }
        self.objects = objects;
        Ok(())
    }

    pub fn section_data(&self, i: u32) -> Result<&'a [u8]> {
        let s = self.sections.get(i as usize).ok_or_else(|| Error::Corrupt(format!("section {i}")))?;
        let a = s.data_start as usize;
        Ok(&self.data[a..a + s.data_len() as usize])
    }

    pub fn section_by_name(&self, name: &str) -> Option<u32> {
        self.sections.iter().position(|s| s.name == name).map(|i| i as u32)
    }

    /// Target of the pointer stored at `at` (None if null, or without a fixup).
    pub fn pointer(&self, at: Ref) -> Option<Ref> {
        self.pointers.get(&at).copied()
    }

    pub fn contents(&self) -> Option<&Object> {
        let r = Ref { section: self.header.contents_section, offset: self.header.contents_offset };
        self.objects.iter().find(|o| o.at == r)
    }

    pub fn c_string(&self, at: Ref) -> Result<String> {
        cstr(self.section_data(at.section)?, at.offset as usize)
    }
}
