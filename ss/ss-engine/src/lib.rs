#![forbid(unsafe_code)]
use std::ops::Range;

mod input;
mod touch;
mod view;
pub use input::*;
pub use touch::*;
pub use view::*;

use ssark::{ENTRY_SIZE, Entry, TABLE_START};

#[derive(Debug)]
pub struct StorageError(pub String);

/// Ranged reads of a named file; async because `Blob.slice().arrayBuffer()` is in the browser.
#[allow(async_fn_in_trait)]
pub trait Storage {
    async fn read_range(&self, name: &str, range: Range<u64>) -> Result<Vec<u8>, StorageError>;
}

pub async fn read_table<S: Storage>(s: &S, name: &str) -> Result<Vec<Entry>, StorageError> {
    let bad = || StorageError(format!("{name}: table .ark invalide"));
    let head = s.read_range(name, 0..TABLE_START as u64).await?;
    let n = u32::from_le_bytes(head.get(8..12).ok_or_else(bad)?.try_into().unwrap()) as u64;
    let full = s.read_range(name, 0..TABLE_START as u64 + n * ENTRY_SIZE as u64).await?;
    ssark::parse_table(&full).ok_or_else(bad)
}

pub async fn read_entry<S: Storage>(s: &S, name: &str, e: &Entry) -> Result<Vec<u8>, StorageError> {
    let r = ssark::stored_range(e);
    let raw = s.read_range(name, r.start as u64..r.end as u64).await?;
    ssark::decode(e, &raw).ok_or_else(|| StorageError(format!("{name}: entrée {:08x} illisible", e.hash)))
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Mem(Vec<u8>);
    impl Storage for Mem {
        async fn read_range(&self, _: &str, r: Range<u64>) -> Result<Vec<u8>, StorageError> {
            self.0.get(r.start as usize..r.end as usize).map(<[u8]>::to_vec).ok_or(StorageError("hors plage".into()))
        }
    }

    #[test]
    fn table_et_entree_brute() {
        let mut a = Vec::new();
        for v in [0x0001_0000u32, 0, 1, 0, 0, 0] {
            a.extend(v.to_le_bytes());
        }
        let data_off = (TABLE_START + ENTRY_SIZE) as u32;
        for v in [0u32, data_off, 3, 3, 7] {
            a.extend(v.to_le_bytes());
        }
        a.extend(b"abc");
        let m = Mem(a);
        let t = pollster::block_on(read_table(&m, "x")).unwrap();
        assert_eq!(t.len(), 1);
        assert_eq!(pollster::block_on(read_entry(&m, "x", &t[0])).unwrap(), b"abc");
    }
}
