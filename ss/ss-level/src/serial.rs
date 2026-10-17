//! Chunked serialisation used by `Track.checkpoints` and `Track.logicinfo` (reader family 0xa386f0 / 0xa39e80).
//!
//! ```text
//!  u32 0x00030000                     version 3
//!  chunk := u32 0xCDAB0DF0 (marker)   u32 size   body[size]
//!  body  := words and nested chunks; a field is a pair  u32 key = names::crc32(field name), value (f32/u32/nested chunk)
//!           a chunk ends with the footer word 0xBADCADDE, counted in its size
//! ```
//! A struct chunk starts with the key of its type or field name. This module only splits the byte structure; the typed
//! readers are in `track`.
use crate::read::{err, Reader, Result};

pub const MARKER: u32 = 0xCDAB_0DF0;
pub const FOOTER: u32 = 0xBADC_ADDE;
pub const VERSION: u32 = 0x0003_0000;

#[derive(Debug, Clone, PartialEq)]
pub enum Item {
    Word(u32),
    Chunk(Chunk),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Chunk {
    pub items: Vec<Item>,
}

impl Chunk {
    /// First word of the body (the key of the struct or field), if the body starts with a word.
    pub fn key(&self) -> Option<u32> {
        match self.items.first() {
            Some(Item::Word(w)) => Some(*w),
            _ => None,
        }
    }

    pub fn chunks(&self) -> impl Iterator<Item = &Chunk> {
        self.items.iter().filter_map(|i| if let Item::Chunk(c) = i { Some(c) } else { None })
    }

    /// Value following `key` among the direct words.
    pub fn word_after(&self, key: u32) -> Option<u32> {
        self.items.windows(2).find_map(|w| match (&w[0], &w[1]) {
            (Item::Word(k), Item::Word(v)) if *k == key => Some(*v),
            _ => None,
        })
    }

    pub fn find(&self, key: u32) -> Option<&Chunk> {
        self.chunks().find(|c| c.key() == Some(key))
    }

    pub fn footers(&self) -> usize {
        self.items.iter().filter(|i| matches!(i, Item::Word(FOOTER))).count()
    }
}

fn chunk(r: &mut Reader, depth: usize) -> Result<Chunk> {
    if depth > 16 {
        return err("chunks nested too deep", r.at);
    }
    let size = r.u32()? as usize;
    let end = r.at.checked_add(size).filter(|&e| e <= r.d.len());
    let Some(end) = end else { return err("chunk size exceeds data", r.at) };
    if !size.is_multiple_of(4) {
        return err("chunk size not a multiple of 4", r.at);
    }
    let mut items = Vec::new();
    while r.at < end {
        let w = r.u32()?;
        if w == MARKER {
            let sub = chunk(r, depth + 1)?;
            if r.at > end {
                return err("nested chunk overruns its parent", r.at);
            }
            items.push(Item::Chunk(sub));
        } else {
            items.push(Item::Word(w));
        }
    }
    Ok(Chunk { items })
}

/// The file: version word, then one marker chunk covering the rest.
pub fn parse(d: &[u8]) -> Result<Chunk> {
    let mut r = Reader::new(d);
    if r.u32()? != VERSION {
        return err("unsupported serialisation version", 0);
    }
    if r.u32()? != MARKER {
        return err("missing chunk marker", 4);
    }
    let c = chunk(&mut r, 0)?;
    if !r.done() {
        return err("trailing bytes after the root chunk", r.at);
    }
    Ok(c)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nested() {
        let mut d = Vec::new();
        for w in [VERSION, MARKER, 28, 7, MARKER, 12, 1, 2, FOOTER, FOOTER] {
            d.extend(w.to_le_bytes());
        }
        let c = parse(&d).unwrap();
        assert_eq!(c.key(), Some(7));
        assert_eq!(c.chunks().count(), 1);
        assert_eq!(c.footers(), 1);
        for n in 0..d.len() {
            assert!(parse(&d[..n]).is_err());
        }
    }
}
