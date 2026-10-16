//! Split/Second `.ark` archive. All integers are little-endian `u32`.
//!
//! ```text
//!  Header (0x18 bytes), then `count` entries of 20 bytes, then the entry data
//!   byte   0       1       2       3
//!        +-------+-------+-------+-------+
//!  0x00  |       0x00010000 (magic)       |
//!        +-------+-------+-------+-------+
//!  0x04  |       0x10 + 20 * count        |  not read (holds in all 42 archives)
//!        +-------+-------+-------+-------+
//!  0x08  |            count              |
//!        +-------+-------+-------+-------+
//!  0x0c  |            0x10               |  not read
//!        +-------+-------+-------+-------+
//!  0x10  |              0                |  not read
//!        +-------+-------+-------+-------+
//!  0x14  |       0x10 + 20 * count        |  not read (repeats 0x04)
//!        +-------+-------+-------+-------+
//!  0x18  |  entry 0 | entry 1 | ...        |  20 bytes each
//!        +-------+-------+-------+-------+
//!
//!  Entry (20 bytes)
//!        +-------+-------+-------+-------+
//!  +0x00 |     flag (0 or 1)             |  1: LZSS; 0: stored raw (empty if stored == 0)
//!        +-------+-------+-------+-------+
//!  +0x04 |     offset from file start    |
//!        +-------+-------+-------+-------+
//!  +0x08 |     stored size               |  bytes occupied at `offset`
//!        +-------+-------+-------+-------+
//!  +0x0c |     size                      |  decompressed size; wrong in `.stream.ark`
//!        +-------+-------+-------+-------+
//!  +0x10 |     hash of the path          |  h = h*31 + c, u32, seed 0
//!        +-------+-------+-------+-------+
//!
//!  Data of a compressed entry (flag 1), `stored` bytes at `offset`
//!        +-------+-------+-------+-------+
//!  +0x00 |     decompressed size         |  authoritative
//!        +-------+-------+-------+-------+
//!  +0x04 |     LZSS groups ...           |
//!        +-------+-------+-------+-------+
//!
//!  LZSS group: one flag byte (bit 0 first), then 8 items. 4096-byte ring,
//!  write position starts at 4078, ring initially zero.
//!    bit 1: literal             bit 0: reference
//!       +--------+                 +--------+--------+
//!       |  byte  |                 |   b0   |   b1   |  pos = b0 | (b1 & 0xf0) << 4
//!       +--------+                 +--------+--------+  len = (b1 & 0x0f) + 3, copied from ring[pos..]
//! ```
//!
//! The entry stored right after the table lists the paths, one per line (frontend archive only).
#![forbid(unsafe_code)]

use std::collections::HashMap;

pub const TABLE_START: usize = 0x18;
pub const ENTRY_SIZE: usize = 20;

#[derive(Debug, Clone, Copy)]
pub struct Entry {
    pub flag: u32,
    pub offset: u32,
    pub stored: u32,
    pub size: u32,
    pub hash: u32,
}

pub fn hash_path(p: &str) -> u32 {
    p.bytes().fold(0u32, |h, c| h.wrapping_mul(31).wrapping_add(c as u32))
}

fn u32le(d: &[u8], o: usize) -> Option<u32> {
    Some(u32::from_le_bytes(d.get(o..o + 4)?.try_into().ok()?))
}

pub fn parse_table(d: &[u8]) -> Option<Vec<Entry>> {
    if u32le(d, 0)? != 0x0001_0000 {
        return None;
    }
    let n = u32le(d, 8)? as usize;
    (0..n)
        .map(|i| {
            let o = TABLE_START + i * ENTRY_SIZE;
            Some(Entry {
                flag: u32le(d, o)?,
                offset: u32le(d, o + 4)?,
                stored: u32le(d, o + 8)?,
                size: u32le(d, o + 12)?,
                hash: u32le(d, o + 16)?,
            })
        })
        .collect()
}

pub fn lzss(src: &[u8], size: usize) -> Vec<u8> {
    let mut ring = [0u8; 4096];
    let mut r = 4078usize;
    let mut out = Vec::with_capacity(size);
    let mut i = 0;
    while i < src.len() && out.len() < size {
        let f = src[i];
        i += 1;
        for b in 0..8 {
            if out.len() >= size || i >= src.len() {
                break;
            }
            if f >> b & 1 == 1 {
                let c = src[i];
                i += 1;
                out.push(c);
                ring[r] = c;
                r = (r + 1) & 4095;
            } else {
                if i + 1 >= src.len() {
                    break;
                }
                let p = src[i] as usize | (src[i + 1] as usize & 0xf0) << 4;
                let n = (src[i + 1] as usize & 15) + 3;
                i += 2;
                for k in 0..n {
                    let c = ring[(p + k) & 4095];
                    out.push(c);
                    ring[r] = c;
                    r = (r + 1) & 4095;
                }
            }
        }
    }
    out.truncate(size);
    out
}

/// Stored bytes of an entry in the archive: lets callers read only that range (huge file, browser).
pub fn stored_range(e: &Entry) -> std::ops::Range<usize> {
    e.offset as usize..(e.offset + e.stored) as usize
}

pub fn decode(e: &Entry, raw: &[u8]) -> Option<Vec<u8>> {
    if e.flag == 0 {
        return Some(raw.to_vec());
    }
    let size = u32le(raw, 0)? as usize;
    let out = lzss(raw.get(4..)?, size);
    (out.len() == size).then_some(out)
}

pub fn read_entry(d: &[u8], e: &Entry) -> Option<Vec<u8>> {
    decode(e, d.get(stored_range(e))?)
}

/// Name table entry: the one whose data starts right after the table.
pub fn name_table(d: &[u8], entries: &[Entry]) -> Option<Vec<String>> {
    let e = entries.iter().filter(|e| e.stored > 0).min_by_key(|e| e.offset)?;
    let txt = String::from_utf8_lossy(&read_entry(d, e)?).into_owned();
    Some(txt.lines().filter(|l| !l.is_empty()).map(str::to_owned).collect())
}

pub fn names_by_hash(names: Vec<String>) -> HashMap<u32, String> {
    names.into_iter().map(|n| (hash_path(&n), n)).collect()
}

pub fn ext_for(b: &[u8]) -> &'static str {
    match b.get(..4) {
        Some(b"IRDS") => "irds",
        Some(b"RDHS") => "rdhs",
        Some(b"CXF\0") => "cxf",
        Some(b"SXET") => "sxet",
        Some([b'G', b'F', b'X', _]) => "gfx",
        Some([0x57, 0xe0, 0xe0, 0x57]) => "w57",
        Some([1, 0, 8, 0]) => "r0108",
        Some(s) if s.iter().all(|c| matches!(c, 9 | 10 | 13 | 32..=126)) => "txt",
        _ => "bin",
    }
}

pub fn load_names(tsv: &str) -> HashMap<u32, String> {
    tsv.lines()
        .filter_map(|l| {
            let (h, n) = l.split_once('\t')?;
            Some((u32::from_str_radix(h, 16).ok()?, n.to_owned()))
        })
        .collect()
}
