//! Typed access to `.ark` entries on top of `ssark` (table parser, LZSS, path hash). No I/O.
use crate::bytes::u32_at;
pub use ssark::Entry;

/// What an entry holds, from its first bytes (the exe never sniffs: resources are read by position).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Kind {
    Irds,
    Rdhs,
    Cxf,
    Sxet,
    Gfx,
    W57,
    R0108,
    /// Text starting `!directory: /`.
    Params,
    Text,
    Bin,
}

pub fn sniff(b: &[u8]) -> Kind {
    match b {
        [b'I', b'R', b'D', b'S', ..] => Kind::Irds,
        [b'R', b'D', b'H', b'S', ..] => Kind::Rdhs,
        [b'C', b'X', b'F', 0, ..] => Kind::Cxf,
        [b'S', b'X', b'E', b'T', ..] => Kind::Sxet,
        [b'G', b'F', b'X', ..] => Kind::Gfx,
        [0x57, 0xe0, 0xe0, 0x57, 0x10, 0xc0, 0xc0, 0x10, ..] => Kind::W57,
        [1, 0, 8, 0, ..] => Kind::R0108,
        _ if b.iter().take(16).all(|c| matches!(c, 9 | 10 | 13 | 32..=126)) => {
            if b.starts_with(b"!directory: /") { Kind::Params } else { Kind::Text }
        }
        _ => Kind::Bin,
    }
}

/// Source of decoded entries; the platform layer implements it (file, `Blob`, memory).
pub trait ArkSource {
    fn entries(&self) -> &[Entry];
    /// Whole decoded entry.
    fn read(&self, e: &Entry) -> Option<Vec<u8>>;
    /// First `n` decoded bytes (fewer for a short entry). Implementations may read less than the whole entry.
    fn head(&self, e: &Entry, n: usize) -> Option<Vec<u8>> {
        let mut v = self.read(e)?;
        v.truncate(n);
        Some(v)
    }
}

/// Stored bytes needed to decode the first `n` bytes of an entry (LZSS costs at most 9 stored bytes per 8 output bytes).
pub fn head_stored_len(n: usize) -> usize {
    4 + n + n / 8 + 16
}

/// Decode the first `n` bytes from a prefix of the stored bytes (see [`head_stored_len`]).
pub fn decode_head(e: &Entry, stored_prefix: &[u8], n: usize) -> Option<Vec<u8>> {
    if e.flag == 0 {
        return Some(stored_prefix[..n.min(stored_prefix.len())].to_vec());
    }
    let size = u32_at(stored_prefix, 0).ok()? as usize;
    Some(ssark::lzss(stored_prefix.get(4..)?, size.min(n)))
}

/// An archive held in memory.
pub struct MemArk<'a> {
    data: &'a [u8],
    entries: Vec<Entry>,
}

impl<'a> MemArk<'a> {
    pub fn new(data: &'a [u8]) -> Option<Self> {
        Some(MemArk { entries: ssark::parse_table(data)?, data })
    }
}

impl ArkSource for MemArk<'_> {
    fn entries(&self) -> &[Entry] {
        &self.entries
    }

    fn read(&self, e: &Entry) -> Option<Vec<u8>> {
        ssark::read_entry(self.data, e)
    }

    fn head(&self, e: &Entry, n: usize) -> Option<Vec<u8>> {
        let r = ssark::stored_range(e);
        let end = r.end.min(r.start.saturating_add(head_stored_len(n)));
        decode_head(e, self.data.get(r.start..end)?, n)
    }
}

/// Entry by path hash (`h*31 + c`); the tables are sorted by ascending hash.
pub fn find(entries: &[Entry], hash: u32) -> Option<&Entry> {
    let i = entries.partition_point(|e| e.hash < hash);
    entries.get(i).filter(|e| e.hash == hash)
}

/// `hash(path + ".stream")` from `hash(path)`: the `.bin` of a model's external stream (docs/17 section 6.2).
pub fn stream_hash(model_hash: u32) -> u32 {
    model_hash.wrapping_mul(31u32.wrapping_pow(7)).wrapping_add(ssark::hash_path(".stream"))
}
