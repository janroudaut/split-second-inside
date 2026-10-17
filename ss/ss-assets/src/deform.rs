//! `.deform` files (`<Resident>|<dir>/<name>/<name>.deform`, reader `0xad6380`, docs/40 section 2). Only the point array is read.
//!
//! ```text
//!  +0x00 0x44464d02            magic
//!  +0x04 n_points              16 B each, read below
//!  +0x08 n_tris                3 x u16 each          (not read)
//!  +0x0c n_edges               16 B each             (not read)
//!  +0x10 n_a                   0x4c B records        (not read)
//!  +0x14 n_b                   0x88 B records        (not read)
//!  +0x18 n_c                   0x68 B records        (not read)
//!  +0x1c n_d                   (not read)
//!  +0x20 n_points x (x, y, z, 1.0)  f32
//! ```
//! The points are the cage vertices of the body: the vertex shaders of the car read three of them per vertex from the
//! deformation texture and place the vertex in their triangle frame.
use crate::bytes::{err, f32_at, u32_at};
use crate::Result;

pub const MAGIC: u32 = 0x4446_4d02;
const HEADER: usize = 0x20;

pub fn points(d: &[u8]) -> Result<Vec<[f32; 4]>> {
    if u32_at(d, 0)? != MAGIC {
        return err("deform magic", 0);
    }
    let n = u32_at(d, 4)? as usize;
    if n.checked_mul(16).and_then(|x| x.checked_add(HEADER)).is_none_or(|e| e > d.len()) {
        return err("deform points", 4);
    }
    (0..n)
        .map(|i| {
            let o = HEADER + 16 * i;
            Ok([f32_at(d, o)?, f32_at(d, o + 4)?, f32_at(d, o + 8)?, f32_at(d, o + 12)?])
        })
        .collect()
}
