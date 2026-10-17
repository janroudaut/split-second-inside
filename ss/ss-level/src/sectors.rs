//! `sectors/<level>.sectorinfo`: the streaming layout of the level (reader 0xae72a0; docs/34 section 3).
//!
//! ```text
//!  +0x00  f32 2.1      version                      (exe prints only the next field)
//!  +0x04  f32 300.0    "Sector size"
//!  +0x08  u32          "Sector count"
//!  +0x0c  count x 532-byte record
//!           +0x00  char[64]   name "qNNN" (bytes after the NUL are uninitialised memory of the exporter)
//!           +0x40  f32 x3     zero in all 11 levels
//!           +0x4c  f32 x8     quad A: 4 points (x, z)
//!           +0x6c  f32 x8     quad B: 4 points (x, z)
//!           +0x8c  u32 first  u32 count    range of the resource-index list below
//!           +0x94  16 x { u32 x4 flags, u32 n, u32 value }     (6 used, the others zero)
//!  then   u32 n1,  n1 x u32   resource indices; the ranges (first, count) tile this list in order
//!  then   u32 n2,  n2 x u32   n2 = number of `<level>.streamtex.NNN` entries; the value is a size (see `stream_size`)
//! ```
//! The exe turns a record into a sector object with four edge planes and measures the distance from the camera to
//! it (0x82d4e0); a sector farther than `Sectors/Streaming/e; Max Sector Stream Dist` (400, docs/review/12) is not
//! requested, and the request priority is `100000 - distance` (0x7c2750).
use crate::read::{count, err, Reader, Result};

/// `Sectors/Streaming/e; Max Sector Stream Dist` (0xd389f0, docs/review/12 section 5.2): a sector farther than this is not requested.
pub const MAX_SECTOR_STREAM_DIST: f32 = 400.0;
/// `100000 - distance` is the request priority of a sector (0xba7c80, 0x7c2750).
pub const PRIORITY_BASE: f32 = 100_000.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SectorItem {
    pub flags: [bool; 4],
    pub n: u32,
    pub value: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Sector {
    pub name: String,
    pub quad_a: [[f32; 2]; 4],
    pub quad_b: [[f32; 2]; 4],
    /// Range in `SectorInfo::resource_lists`.
    pub first: u32,
    pub count: u32,
    /// The 16 slots of the record; the unused ones are all zero.
    pub items: [SectorItem; 16],
}

#[derive(Debug, Clone, PartialEq)]
pub struct SectorInfo {
    pub version: f32,
    pub sector_size: f32,
    pub sectors: Vec<Sector>,
    /// Resource (streamed texture) indices, concatenated per sector.
    pub resource_lists: Vec<u32>,
    /// One value per streamed texture `<level>.streamtex.NNN`.
    pub resource_sizes: Vec<u32>,
}

impl Sector {
    /// Resource indices of this sector.
    pub fn resources<'a>(&self, info: &'a SectorInfo) -> &'a [u32] {
        let a = self.first as usize;
        info.resource_lists.get(a..a + self.count as usize).unwrap_or(&[])
    }

    /// Axis-aligned box of both quads in the (x, z) plane: (min, max).
    pub fn bounds_xz(&self) -> ([f32; 2], [f32; 2]) {
        let mut lo = [f32::INFINITY; 2];
        let mut hi = [f32::NEG_INFINITY; 2];
        for p in self.quad_a.iter().chain(&self.quad_b) {
            for k in 0..2 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
        }
        (lo, hi)
    }

    /// Numeric part of the `qNNN` name.
    pub fn number(&self) -> Option<u32> {
        self.name.strip_prefix('q')?.parse().ok()
    }
}

impl SectorInfo {
    pub fn parse(d: &[u8]) -> Result<SectorInfo> {
        let mut r = Reader::new(d);
        let (version, sector_size, n) = (r.f32()?, r.f32()?, r.u32()?);
        let n = count(&r, n, 532)?;
        let mut sectors = Vec::with_capacity(n);
        for _ in 0..n {
            let rec = r.bytes(532)?;
            let mut c = Reader::new(rec);
            let nm = c.bytes(64)?;
            let end = nm.iter().position(|&b| b == 0).unwrap_or(64);
            let name = String::from_utf8_lossy(&nm[..end]).into_owned();
            c.bytes(12)?;
            let mut quads = [[[0f32; 2]; 4]; 2];
            for q in &mut quads {
                for p in q.iter_mut() {
                    *p = [c.f32()?, c.f32()?];
                }
            }
            let (first, cnt) = (c.u32()?, c.u32()?);
            let mut items = [SectorItem { flags: [false; 4], n: 0, value: 0 }; 16];
            for it in &mut items {
                *it = SectorItem { flags: [c.u32()? != 0, c.u32()? != 0, c.u32()? != 0, c.u32()? != 0], n: c.u32()?, value: c.u32()? };
            }
            debug_assert!(c.done());
            sectors.push(Sector { name, quad_a: quads[0], quad_b: quads[1], first, count: cnt, items });
        }
        let n1 = r.u32()?;
        let n1 = count(&r, n1, 4)?;
        let resource_lists = (0..n1).map(|_| r.u32()).collect::<Result<Vec<_>>>()?;
        let n2 = r.u32()?;
        let n2 = count(&r, n2, 4)?;
        let resource_sizes = (0..n2).map(|_| r.u32()).collect::<Result<Vec<_>>>()?;
        if !r.done() {
            return err("trailing bytes after the sector info", r.at);
        }
        Ok(SectorInfo { version, sector_size, sectors, resource_lists, resource_sizes })
    }

    /// Ranges tile the list in order and every index addresses a resource.
    pub fn consistent(&self) -> bool {
        let mut next = 0u32;
        for s in &self.sectors {
            if s.first != next {
                return false;
            }
            next = s.first.saturating_add(s.count);
        }
        next as usize == self.resource_lists.len() && self.resource_lists.iter().all(|&i| (i as usize) < self.resource_sizes.len())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Vec<u8> {
        let mut d = Vec::new();
        for v in [2.1f32, 300.0] {
            d.extend(v.to_le_bytes());
        }
        d.extend(2u32.to_le_bytes());
        for (i, (first, cnt)) in [(0u32, 2u32), (2, 1)].into_iter().enumerate() {
            let mut rec = vec![0u8; 532];
            rec[..4].copy_from_slice(format!("q{i:03}").as_bytes());
            rec[10] = 0xb2; // garbage after the NUL
            rec[0x4c..0x50].copy_from_slice(&(-5.0f32).to_le_bytes());
            rec[0x8c..0x90].copy_from_slice(&first.to_le_bytes());
            rec[0x90..0x94].copy_from_slice(&cnt.to_le_bytes());
            d.extend(rec);
        }
        for v in [3u32, 1, 2, 3, 4, 100, 200, 300, 400] {
            d.extend(v.to_le_bytes());
        }
        d
    }

    #[test]
    fn parses_and_checks() {
        let s = SectorInfo::parse(&sample()).unwrap();
        assert_eq!((s.sectors.len(), s.sector_size), (2, 300.0));
        assert_eq!(s.sectors[1].name, "q001");
        assert_eq!(s.sectors[0].resources(&s), &[1, 2]);
        assert_eq!(s.sectors[1].resources(&s), &[3]);
        assert!(s.consistent());
        assert_eq!(s.sectors[0].bounds_xz().0[0], -5.0);
        assert_eq!(s.sectors[1].number(), Some(1));
    }

    #[test]
    fn truncated_never_panics() {
        let d = sample();
        for n in 0..d.len() {
            assert!(SectorInfo::parse(&d[..n]).is_err());
        }
    }
}
