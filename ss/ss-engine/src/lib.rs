#![forbid(unsafe_code)]
use std::ops::Range;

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

pub const DEAD_ZONE: f32 = 0.15;

#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct Pad {
    pub left: [f32; 2],
    pub right: [f32; 2],
    pub triggers: [f32; 2],
    pub buttons: u32,
}

pub mod button {
    pub const A: u32 = 1;
    pub const B: u32 = 1 << 1;
    pub const X: u32 = 1 << 2;
    pub const Y: u32 = 1 << 3;
    pub const LB: u32 = 1 << 4;
    pub const RB: u32 = 1 << 5;
    pub const START: u32 = 1 << 6;
    pub const BACK: u32 = 1 << 7;
}

#[derive(Clone, Default, Debug)]
pub struct InputState {
    pub pads: Vec<Pad>,
    pub keys: Vec<String>,
}

pub trait Input {
    fn poll(&mut self) -> InputState;
}

/// Radial dead zone with rescaling: 0 below `dz`, then a continuous ramp up to 1.
pub fn dead_zone(v: [f32; 2], dz: f32) -> [f32; 2] {
    let m = v[0].hypot(v[1]);
    if m <= dz {
        return [0.0; 2];
    }
    let k = ((m - dz) / (1.0 - dz)).min(1.0) / m;
    [v[0] * k, v[1] * k]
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

    #[test]
    fn zone_morte() {
        assert_eq!(dead_zone([0.1, 0.05], DEAD_ZONE), [0.0, 0.0]);
        assert_eq!(dead_zone([1.0, 0.0], DEAD_ZONE), [1.0, 0.0]);
        let [x, _] = dead_zone([0.5, 0.0], DEAD_ZONE);
        assert!((x - 0.35 / 0.85).abs() < 1e-6);
    }
}
