//! `.entities` files (reader family around 0xae96a0; layout checked by `check_level_crate.py`).
//!
//! ```text
//!  +0x00  "ENTS"  u32 0  u32 3 (version)  u32 count     +0x10  16 zero bytes
//!  +0x20  count x record (packed, 97 bytes with the 28-character names that occur)
//!           name      NUL-terminated
//!           u32       64 (size of the payload below)
//!           f32 x3    position
//!           f32 x3    scale (1.0)
//!           f32 x9    3x3 matrix, row-major (determinant -1 in the start grids: a mirrored frame)
//!           f32       slot (1..count for start positions)
//! ```
use crate::read::{count, err, Reader, Result};

#[derive(Debug, Clone, PartialEq)]
pub struct Entity {
    pub name: String,
    pub position: [f32; 3],
    pub scale: [f32; 3],
    pub rotation: [[f32; 3]; 3],
    pub slot: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Entities {
    pub items: Vec<Entity>,
}

impl Entities {
    pub fn parse(d: &[u8]) -> Result<Entities> {
        let mut r = Reader::new(d);
        if r.bytes(4)? != b"ENTS" {
            return err("not an ENTS file", 0);
        }
        let (zero, version, n) = (r.u32()?, r.u32()?, r.u32()?);
        if zero != 0 || version != 3 {
            return err("unsupported ENTS version", 4);
        }
        if r.bytes(16)?.iter().any(|&b| b != 0) {
            return err("ENTS header not zero", 16);
        }
        let n = count(&r, n, 5 + 64)?;
        let mut items = Vec::with_capacity(n);
        for _ in 0..n {
            let name = r.cstr()?;
            if r.u32()? != 64 {
                return err("unexpected entity payload size", r.at);
            }
            let position = r.f32s::<3>()?;
            let scale = r.f32s::<3>()?;
            let m = r.f32s::<9>()?;
            let slot = r.f32()?;
            items.push(Entity { name, position, scale, rotation: [[m[0], m[1], m[2]], [m[3], m[4], m[5]], [m[6], m[7], m[8]]], slot });
        }
        if !r.done() {
            return err("trailing bytes after the entities", r.at);
        }
        Ok(Entities { items })
    }

    /// Start positions in grid order (slot 1 first). The names are `Entity_StartPosition_PlayerN` or
    /// `Entity_StartPositions_Player` (docks, downtown, ...); the slot is the trailing float.
    pub fn start_grid(&self) -> Vec<&Entity> {
        let mut v: Vec<&Entity> = self.items.iter().filter(|e| e.name.starts_with("Entity_StartPosition")).collect();
        v.sort_by(|a, b| a.slot.total_cmp(&b.slot));
        v
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(names: &[&str]) -> Vec<u8> {
        let mut d = b"ENTS".to_vec();
        d.extend([0, 0, 0, 0, 3, 0, 0, 0]);
        d.extend((names.len() as u32).to_le_bytes());
        d.extend([0u8; 16]);
        for (i, n) in names.iter().enumerate() {
            d.extend(n.as_bytes());
            d.push(0);
            d.extend(64u32.to_le_bytes());
            for f in [1.0f32, 2.0, 3.0, 1.0, 1.0, 1.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, (names.len() - i) as f32] {
                d.extend(f.to_le_bytes());
            }
        }
        d
    }

    #[test]
    fn start_grid_orders_by_slot() {
        let e = Entities::parse(&file(&["Entity_StartPosition_Player9", "Other", "Entity_StartPositions_Player"])).unwrap();
        let g = e.start_grid();
        assert_eq!(g.len(), 2);
        assert_eq!(g[0].slot, 1.0);
        assert_eq!(e.items[0].position, [1.0, 2.0, 3.0]);
    }

    #[test]
    fn truncation_and_trailing_bytes_are_errors() {
        let d = file(&["Entity_StartPosition_Player1"]);
        for n in 0..d.len() {
            assert!(Entities::parse(&d[..n]).is_err());
        }
        let mut x = d.clone();
        x.push(0);
        assert!(Entities::parse(&x).is_err());
    }
}
