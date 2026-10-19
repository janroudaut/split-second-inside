use std::ops::Range;

use crate::bytes::{FormatError, Reader, err};
use crate::mpeg::FrameHeader;

/// FSB4 file header, 0x30 bytes.
///
/// ```text
/// 0x00 "FSB4"
/// 0x04 u32 sample count      0x08 u32 sample-header block size   0x0c u32 data size
/// 0x10 u32 version (0x40000) 0x14 u32 header mode (0x40 in all banks)
/// 0x30 sample headers, then zero padding so that the data block starts on a 32-byte boundary
/// 0x18 8 bytes bank link (also stored in the .fev)   0x20 16 bytes hash
/// ```
#[derive(Debug, Clone, PartialEq)]
pub struct FsbHeader {
    pub num_samples: u32,
    pub sample_headers_size: u32,
    pub data_size: u32,
    pub version: u32,
    pub mode: u32,
    pub bank_link: [u8; 8],
    pub hash: [u8; 16],
}

pub const FSB_HEADER_SIZE: usize = 0x30;
/// Sample payloads start on 32-byte boundaries.
pub const FSB_DATA_ALIGN: u64 = 32;

pub mod sample_mode {
    pub const MONO: u32 = 0x20;
    pub const STEREO: u32 = 0x40;
    /// Set on the samples whose name says "loop"; equals the sync-point presence in every shipped bank.
    pub const LOOP: u32 = 0x8000_0000;
}

/// One sample header: 0x50 bytes, optionally followed by a `SYNC` block.
///
/// ```text
/// +0x00 u16 header size (0x50, or 0x50 + 8 + 4n with n sync points)
/// +0x02 30 bytes name (NUL padded)
/// +0x20 u32 length in samples    +0x24 u32 compressed bytes
/// +0x28 u32 loop start           +0x2c u32 loop end (inclusive)
/// +0x30 u32 mode                 +0x34 u32 default frequency
/// +0x38 u16 default volume  i16 pan  u16 priority  u16 channels
/// +0x40 f32 min distance  f32 max distance  i32 variable frequency  u16 variable volume  i16 variable pan
/// +0x50 optional: "SYNC" u32 n, n x u32 (sample positions), then either nothing or n x 256 bytes of NUL-padded labels
///       (the labelled variant is `Swooshes.fsb` only, n = 1, label "Loop Start")
/// ```
#[derive(Debug, Clone, PartialEq)]
pub struct FsbSample {
    pub name: String,
    pub length_samples: u32,
    pub compressed_bytes: u32,
    pub loop_start: u32,
    pub loop_end: u32,
    pub mode: u32,
    pub default_freq: u32,
    pub default_volume: u16,
    pub default_pan: i16,
    pub default_priority: u16,
    pub channels: u16,
    pub min_distance: f32,
    pub max_distance: f32,
    pub var_freq: i32,
    pub var_volume: u16,
    pub var_pan: i16,
    pub sync_points: Vec<u32>,
    pub sync_labels: Vec<String>,
    /// Offset of the payload from the start of the data block.
    pub data_offset: u64,
}

impl FsbSample {
    pub fn is_looping(&self) -> bool {
        self.mode & sample_mode::LOOP != 0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Codec {
    /// MPEG audio Layer II: all 422 samples of the shipped banks.
    MpegLayer2,
    /// Not present in the shipped data; flag 0x0040_0000 is the FMOD value [inf].
    ImaAdpcm,
    Unknown,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Fsb {
    pub header: FsbHeader,
    pub samples: Vec<FsbSample>,
}

impl Fsb {
    /// Needs only the first `0x30 + sample_headers_size` bytes; see [`Fsb::headers_len`].
    pub fn parse(d: &[u8]) -> Result<Self, FormatError> {
        let mut r = Reader::new(d);
        if r.raw(4)? != b"FSB4" {
            return err("not an FSB4 file");
        }
        let num_samples = r.u32()?;
        let sample_headers_size = r.u32()?;
        let data_size = r.u32()?;
        let version = r.u32()?;
        let mode = r.u32()?;
        let bank_link = r.raw(8)?.try_into().unwrap();
        let hash = r.raw(16)?.try_into().unwrap();
        let header = FsbHeader { num_samples, sample_headers_size, data_size, version, mode, bank_link, hash };
        let mut hr = Reader::new(r.raw(sample_headers_size as usize)?);
        let mut samples = Vec::with_capacity(num_samples as usize);
        let mut data_offset = 0u64;
        for i in 0..num_samples {
            let start = hr.p;
            let size = hr.u16()? as usize;
            let name_raw = hr.raw(30)?;
            let name_end = name_raw.iter().position(|&c| c == 0).unwrap_or(30);
            let name = name_raw[..name_end].iter().map(|&c| c as char).collect();
            let mut s = FsbSample {
                name,
                length_samples: hr.u32()?,
                compressed_bytes: hr.u32()?,
                loop_start: hr.u32()?,
                loop_end: hr.u32()?,
                mode: hr.u32()?,
                default_freq: hr.u32()?,
                default_volume: hr.u16()?,
                default_pan: hr.u16()? as i16,
                default_priority: hr.u16()?,
                channels: hr.u16()?,
                min_distance: hr.f32()?,
                max_distance: hr.f32()?,
                var_freq: hr.u32()? as i32,
                var_volume: hr.u16()?,
                var_pan: hr.u16()? as i16,
                sync_points: Vec::new(),
                sync_labels: Vec::new(),
                data_offset,
            };
            if size < 0x50 {
                return err(format!("sample {i}: header size {size} < 0x50"));
            }
            if size > 0x50 {
                let mut x = Reader::new(hr.raw(start + size - hr.p)?);
                if x.raw(4)? != b"SYNC" {
                    return err(format!("sample {i}: unknown header extension"));
                }
                let n = x.u32()?;
                for _ in 0..n {
                    s.sync_points.push(x.u32()?);
                }
                if x.d.len() - x.p == n as usize * 256 {
                    for _ in 0..n {
                        let raw = x.raw(256)?;
                        let end = raw.iter().position(|&c| c == 0).unwrap_or(256);
                        s.sync_labels.push(raw[..end].iter().map(|&c| c as char).collect());
                    }
                }
                if x.p != x.d.len() {
                    return err(format!("sample {i}: {} unexplained bytes after the sync points", x.d.len() - x.p));
                }
            }
            data_offset += (s.compressed_bytes as u64).div_ceil(FSB_DATA_ALIGN) * FSB_DATA_ALIGN;
            samples.push(s);
        }
        if hr.d[hr.p..].iter().any(|&b| b != 0) || (FSB_HEADER_SIZE + sample_headers_size as usize) % FSB_DATA_ALIGN as usize != 0 {
            return err("header block padding is not zero or the data block is not 32-byte aligned");
        }
        Ok(Fsb { header, samples })
    }

    pub fn headers_len(d: &[u8]) -> Option<usize> {
        let n = u32::from_le_bytes(d.get(8..12)?.try_into().ok()?) as usize;
        Some(FSB_HEADER_SIZE + n)
    }

    pub fn data_start(&self) -> u64 {
        FSB_HEADER_SIZE as u64 + self.header.sample_headers_size as u64
    }

    /// Absolute byte range of the payload of sample `i` in the file.
    pub fn sample_range(&self, i: usize) -> Option<Range<u64>> {
        let s = self.samples.get(i)?;
        let a = self.data_start() + s.data_offset;
        Some(a..a + s.compressed_bytes as u64)
    }

    pub fn file_len(&self) -> u64 {
        self.data_start() + self.header.data_size as u64
    }

    pub fn codec(&self, i: usize, payload: &[u8]) -> Codec {
        let Some(s) = self.samples.get(i) else { return Codec::Unknown };
        if FrameHeader::parse(payload).is_ok() {
            Codec::MpegLayer2
        } else if s.mode & 0x0040_0000 != 0 {
            Codec::ImaAdpcm
        } else {
            Codec::Unknown
        }
    }
}
