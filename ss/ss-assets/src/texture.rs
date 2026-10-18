//! DDS images and `SXET` texture containers (docs/17 section 6.6, docs/23).
//!
//! ```text
//!  SXET container                                  streamed .bin (in a .stream archive)
//!  +0x00 "SXET" | 12 | 0 | W3                      +0x00 u32 = file size - 4
//!  +0x10 n | 24 | 0 | I | 1 | w9 | 0               +0x04 "DDS " image
//!        (I = n/2 when the container has 2n entries for n images, else 0)
//!  +0x28 n x 0x40 B entry:
//!        0 | hash | 0x0000ffff | fmt | faces | mips | width | height | extra | zeros
//!  tab   dir: 0 (total) | 0 | n | tab | n x (0x18 + 0x40 k, 0, offset of image k from the data start)
//!        (the dir of a doubled container is a longer record table, not decoded)
//!  data  W3 + 16: images, each  u32 size | "DDS " image of `size` bytes
//!  tail  optional "MN2C" | repeat (u32 hash, u32 len, name bytes)   one name per image
//! ```
//! DDS: 128-byte header (`DDS ` + 124), then for each layer (6 for a cube map) its mip chain, which is the layout of
//! wgpu `TextureDataOrder::LayerMajor`. Block-compressed mips are rounded up to 4x4 blocks (see [`Mip`]); BC formats
//! need the `TEXTURE_COMPRESSION_BC` feature, often missing on WebGL2: `bcdecode` is the CPU fallback.
use crate::bytes::{err, need, u32_at};
use crate::Result;
use std::ops::Range;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PixelFormat {
    /// DXT1, 8 bytes per 4x4 block. wgpu `Bc1RgbaUnorm`.
    Bc1,
    /// DXT2/3, 16 bytes per block. wgpu `Bc2RgbaUnorm`.
    Bc2,
    /// DXT4/5, 16 bytes per block. wgpu `Bc3RgbaUnorm`.
    Bc3,
    /// A8R8G8B8 (masks `ff0000 ff00 ff ff000000`). wgpu `Bgra8Unorm`.
    Bgra8,
}

impl PixelFormat {
    pub fn block_bytes(self) -> usize {
        match self {
            PixelFormat::Bc1 => 8,
            PixelFormat::Bc2 | PixelFormat::Bc3 => 16,
            PixelFormat::Bgra8 => 4,
        }
    }

    pub fn is_compressed(self) -> bool {
        self != PixelFormat::Bgra8
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dim {
    D2,
    /// Six faces, face-major (+X -X +Y -Y +Z -Z) with the mip chain inside each face.
    Cube,
    /// Depth in the header; each mip stores all its slices.
    Volume,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Mip {
    pub width: u32,
    pub height: u32,
    pub depth: u32,
    /// Extent to give wgpu: rounded up to 4x4 blocks for BC formats (a 1x1 DXT1 mip is a 4x4 texture region).
    pub physical_width: u32,
    pub physical_height: u32,
    /// Row pitch for `write_texture`; `rows_per_image` counts block rows for BC formats.
    pub bytes_per_row: usize,
    pub rows_per_image: usize,
    /// Offset in the payload, relative to the start of the layer.
    pub offset: usize,
    pub size: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dds<'a> {
    pub format: PixelFormat,
    /// DXT2 and DXT4 (alpha already multiplied into the colour).
    pub premultiplied: bool,
    pub dim: Dim,
    pub width: u32,
    pub height: u32,
    pub depth: u32,
    pub mip_count: u32,
    pub payload: &'a [u8],
}

const HEADER: usize = 128;

impl<'a> Dds<'a> {
    /// `d` starts at the `DDS ` magic; trailing bytes are ignored (see [`Dds::total_len`]).
    pub fn parse(d: &'a [u8]) -> Result<Dds<'a>> {
        if d.get(..8) != Some(b"DDS \x7c\x00\x00\x00") {
            return err("dds magic", 0);
        }
        need(d, HEADER, "dds header")?;
        let (height, width, depth0, mips) = (u32_at(d, 12)?, u32_at(d, 16)?, u32_at(d, 24)?, u32_at(d, 28)?);
        let (pf_flags, bits, caps2) = (u32_at(d, 80)?, u32_at(d, 88)?, u32_at(d, 112)?);
        let (format, premultiplied) = match &d[84..88] {
            b"DXT1" => (PixelFormat::Bc1, false),
            b"DXT2" => (PixelFormat::Bc2, true),
            b"DXT3" => (PixelFormat::Bc2, false),
            b"DXT4" => (PixelFormat::Bc3, true),
            b"DXT5" => (PixelFormat::Bc3, false),
            [0, 0, 0, 0]
                if pf_flags & 0x41 == 0x41
                    && bits == 32
                    && [u32_at(d, 92)?, u32_at(d, 96)?, u32_at(d, 100)?, u32_at(d, 104)?] == [0xff0000, 0xff00, 0xff, 0xff00_0000] =>
            {
                (PixelFormat::Bgra8, false)
            }
            _ => return err("pixel format", 84),
        };
        let dim = if caps2 & 0x200 != 0 {
            Dim::Cube
        } else if caps2 & 0x20_0000 != 0 {
            Dim::Volume
        } else {
            Dim::D2
        };
        if width == 0 || height == 0 || width > 1 << 16 || height > 1 << 16 {
            return err("dds size", 12);
        }
        let mut t = Dds {
            format,
            premultiplied,
            dim,
            width,
            height,
            depth: if dim == Dim::Volume { depth0.max(1) } else { 1 },
            mip_count: mips.max(1),
            payload: &[],
        };
        let len = t.payload_len();
        need(d, HEADER + len, "dds payload")?;
        t.payload = &d[HEADER..HEADER + len];
        Ok(t)
    }

    pub fn layers(&self) -> u32 {
        if self.dim == Dim::Cube { 6 } else { 1 }
    }

    /// Mip chain of one layer.
    pub fn mips(&self) -> Vec<Mip> {
        let (mut w, mut h, mut dp, mut o) = (self.width, self.height, self.depth, 0usize);
        (0..self.mip_count)
            .map(|_| {
                let (bh, bpr) = if self.format.is_compressed() {
                    ((h as usize).div_ceil(4), (w as usize).div_ceil(4) * self.format.block_bytes())
                } else {
                    (h as usize, w as usize * 4)
                };
                let size = bpr * bh * dp as usize;
                let pad = |v: u32| if self.format.is_compressed() { v.div_ceil(4) * 4 } else { v };
                let m = Mip { width: w, height: h, depth: dp, physical_width: pad(w), physical_height: pad(h), bytes_per_row: bpr, rows_per_image: bh, offset: o, size };
                o += size;
                (w, h, dp) = ((w / 2).max(1), (h / 2).max(1), (dp / 2).max(1));
                m
            })
            .collect()
    }

    pub fn payload_len(&self) -> usize {
        self.layers() as usize * self.mips().iter().map(|m| m.size).sum::<usize>()
    }

    /// Header plus payload.
    pub fn total_len(&self) -> usize {
        HEADER + self.payload.len()
    }

    /// Bytes of one (layer, mip).
    pub fn subresource(&self, layer: u32, level: u32) -> Option<&'a [u8]> {
        let mips = self.mips();
        let m = mips.get(level as usize)?;
        if layer >= self.layers() {
            return None;
        }
        let base = layer as usize * mips.iter().map(|m| m.size).sum::<usize>();
        self.payload.get(base + m.offset..base + m.offset + m.size)
    }
}

/// A `.bin` of a `.stream` archive that holds a texture: `u32 size` then a DDS of exactly `size` bytes.
pub fn streamed_bin(d: &[u8]) -> Result<Dds<'_>> {
    let size = u32_at(d, 0)? as usize;
    if size + 4 != d.len() {
        return err("stream bin size", 0);
    }
    let t = Dds::parse(&d[4..])?;
    if t.total_len() != size {
        return err("stream bin dds size", 4);
    }
    Ok(t)
}

/// A `.streamtex` entry: `u32 size | DDS` repeated to the end of the file; the byte range of each DDS.
pub fn streamtex_images(d: &[u8]) -> Result<Vec<Range<usize>>> {
    let mut out = Vec::new();
    let mut p = 0;
    while p < d.len() {
        let size = u32_at(d, p)? as usize;
        let end = p.saturating_add(4).saturating_add(size);
        if d.get(p + 4..p + 8) != Some(b"DDS ") || end > d.len() {
            return err("streamtex image", p);
        }
        out.push(p + 4..end);
        p = end;
    }
    Ok(out)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SxetEntry {
    pub hash: u32,
    /// 33 DXT1, 36 DXT4, 37 DXT5, 2 A8R8G8B8.
    pub fmt: u32,
    /// 1, 6 for cube maps, the depth for volumes.
    pub faces: u32,
    pub mips: u32,
    pub width: u32,
    pub height: u32,
    /// 0 or 1, not interpreted.
    pub extra: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sxet {
    pub entries: Vec<SxetEntry>,
    /// `2n` entries for `n` images (98 containers). Where entries `2j` and `2j+1` share a hash (5,411 pairs, 5,409 in
    /// the level containers) entry `2j` is embedded as image `j` and `2j+1` lives in a `.bin`; the other entries of
    /// such a container (resident) have no known image.
    pub doubled: bool,
    /// Byte range of each embedded DDS in the container.
    pub images: Vec<Range<usize>>,
    /// (hash, name) per image, in image order; empty without a tail.
    pub names: Vec<(u32, String)>,
    entry_image: Vec<Option<usize>>,
}

impl Sxet {
    pub fn parse(d: &[u8]) -> Result<Sxet> {
        if d.get(..4) != Some(b"SXET") || u32_at(d, 4)? != 12 {
            return err("sxet magic", 0);
        }
        let n = u32_at(d, 0x10)? as usize;
        need(d, 0x28 + 0x40 * n.min(1 << 24), "sxet table")?;
        let mut entries = Vec::with_capacity(n.min(4096));
        for k in 0..n {
            let o = 0x28 + 0x40 * k;
            if u32_at(d, o)? != 0 || u32_at(d, o + 8)? != 0xffff {
                return err("sxet entry", o);
            }
            entries.push(SxetEntry {
                hash: u32_at(d, o + 4)?,
                fmt: u32_at(d, o + 0xc)?,
                faces: u32_at(d, o + 0x10)?,
                mips: u32_at(d, o + 0x14)?,
                width: u32_at(d, o + 0x18)?,
                height: u32_at(d, o + 0x1c)?,
                extra: u32_at(d, o + 0x20)?,
            });
        }
        let doubled = n > 0 && u32_at(d, 0x18)? as usize * 2 == n;
        let data = (u32_at(d, 0xc)? as usize).saturating_add(16);
        let mut images = Vec::new();
        let mut p = data;
        while d.get(p.saturating_add(4)..p.saturating_add(8)) == Some(b"DDS ") {
            let s = u32_at(d, p)? as usize;
            need(d, p.saturating_add(4).saturating_add(s), "sxet image")?;
            images.push(p + 4..p + 4 + s);
            p += 4 + s;
        }
        if images.len() != if doubled { n / 2 } else { n } {
            return err("sxet image count", p);
        }
        let mut entry_image = vec![None; n];
        if doubled {
            for j in 0..images.len() {
                if entries[2 * j].hash == entries[2 * j + 1].hash {
                    entry_image[2 * j] = Some(j);
                }
            }
        } else if n > 0 {
            let tab = 0x28 + 0x40 * n;
            if u32_at(d, tab + 4)? != 0 || u32_at(d, tab + 8)? as usize != n || u32_at(d, tab + 12)? as usize != tab {
                return err("sxet dir", tab);
            }
            for (k, slot) in entry_image.iter_mut().enumerate() {
                let off = u32_at(d, tab + 16 + 12 * k + 8)? as usize;
                *slot = images.iter().position(|r| r.start - 4 == data + off);
                if slot.is_none() {
                    return err("sxet dir offset", tab + 16 + 12 * k);
                }
            }
        }
        let mut names = Vec::new();
        if p < d.len() {
            if d.get(p..p + 4) != Some(b"MN2C") {
                return err("sxet tail", p);
            }
            let mut q = p + 4;
            while q < d.len() {
                let (h, l) = (u32_at(d, q)?, u32_at(d, q + 4)? as usize);
                let Some(b) = d.get(q + 8..q + 8 + l) else { return err("sxet name", q) };
                names.push((h, String::from_utf8_lossy(b).into_owned()));
                q += 8 + l;
            }
            if names.len() != images.len() {
                return err("sxet name count", p);
            }
        }
        Ok(Sxet { entries, doubled, images, names, entry_image })
    }

    /// Index of the embedded image of entry `k`; `None` when the entry's image is in a `.bin`.
    pub fn image_of_entry(&self, k: usize) -> Option<usize> {
        self.entry_image.get(k).copied().flatten()
    }

    /// Resident doubled container (all 87): entry `j + n/2` has the hash of entry `j` and is the full image of embedded image `j`;
    /// the full images are the `.streamtex` entry next to the container (`x.textures` -> `x.streamtex`), in entry order.
    pub fn has_streamtex_halves(&self) -> bool {
        let h = self.entries.len() / 2;
        self.doubled && (0..h).all(|j| self.entries[j].hash == self.entries[j + h].hash)
    }

    /// Large half of a pair: its image is a `.bin` of the `.stream` archive.
    pub fn is_streamed_half(&self, k: usize) -> bool {
        self.doubled && k % 2 == 1 && self.entries[k].hash == self.entries[k - 1].hash
    }

    pub fn dds<'a>(&self, d: &'a [u8], image: usize) -> Result<Dds<'a>> {
        let Some(r) = self.images.get(image) else { return err("sxet image index", image) };
        Dds::parse(&d[r.clone()])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dds(fourcc: &[u8; 4], w: u32, h: u32, mips: u32, caps2: u32, payload: usize) -> Vec<u8> {
        let mut d = vec![0u8; HEADER + payload];
        d[..8].copy_from_slice(b"DDS \x7c\0\0\0");
        d[12..16].copy_from_slice(&h.to_le_bytes());
        d[16..20].copy_from_slice(&w.to_le_bytes());
        d[28..32].copy_from_slice(&mips.to_le_bytes());
        d[84..88].copy_from_slice(fourcc);
        d[112..116].copy_from_slice(&caps2.to_le_bytes());
        d
    }

    #[test]
    fn streamtex_is_size_prefixed_dds_images_to_the_end() {
        let img = dds(b"DXT5", 4, 4, 1, 0, 16);
        let mut f = Vec::new();
        for _ in 0..2 {
            f.extend_from_slice(&(img.len() as u32).to_le_bytes());
            f.extend_from_slice(&img);
        }
        let r = streamtex_images(&f).unwrap();
        assert_eq!(r, vec![4..4 + img.len(), 8 + img.len()..8 + 2 * img.len()]);
        f.push(0);
        assert!(streamtex_images(&f).is_err());
    }

    #[test]
    fn dxt1_chain_rounds_up_to_blocks() {
        // 8x8 + 4x4 + 2x2 + 1x1: 4 + 1 + 1 + 1 blocks of 8 bytes
        let buf = dds(b"DXT1", 8, 8, 4, 0, 56);
        let t = Dds::parse(&buf).unwrap();
        assert_eq!(t.mips().iter().map(|m| m.size).collect::<Vec<_>>(), [32, 8, 8, 8]);
        assert_eq!(t.total_len(), HEADER + 56);
        assert_eq!(t.format, PixelFormat::Bc1);
    }

    #[test]
    fn one_by_one_dxt1_mip_is_a_4x4_block() {
        let buf = dds(b"DXT1", 1, 1, 1, 0, 8);
        let m = Dds::parse(&buf).unwrap().mips()[0];
        assert_eq!((m.physical_width, m.physical_height, m.bytes_per_row, m.rows_per_image, m.size), (4, 4, 8, 1, 8));
    }

    #[test]
    fn cube_has_six_layers_and_dxt4_is_premultiplied_bc3() {
        let buf = dds(b"DXT4", 4, 4, 1, 0xfe00, 6 * 16);
        let t = Dds::parse(&buf).unwrap();
        assert_eq!((t.dim, t.layers(), t.format, t.premultiplied), (Dim::Cube, 6, PixelFormat::Bc3, true));
        assert_eq!(t.subresource(5, 0).map(<[u8]>::len), Some(16));
        assert!(t.subresource(6, 0).is_none());
    }

    #[test]
    fn truncated_payload_is_an_error() {
        assert!(Dds::parse(&dds(b"DXT1", 8, 8, 1, 0, 31)).is_err());
    }
}
