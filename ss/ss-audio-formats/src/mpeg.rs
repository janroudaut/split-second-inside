use crate::bytes::{FormatError, err};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MpegVersion {
    V1,
    V2,
    V25,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChannelMode {
    Stereo,
    /// Intensity stereo above subband `bound`.
    JointStereo { bound: usize },
    DualChannel,
    Mono,
}

/// Header of one MPEG audio Layer II frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FrameHeader {
    pub version: MpegVersion,
    pub bitrate_index: usize,
    pub bitrate_kbps: u32,
    pub sample_rate_index: usize,
    pub has_crc: bool,
    pub mode: ChannelMode,
    pub sample_rate: u32,
    pub padding: bool,
    pub channels: u8,
}

const BITRATE_V1: [u32; 15] = [0, 32, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320, 384];
const BITRATE_V2: [u32; 15] = [0, 8, 16, 24, 32, 40, 48, 56, 64, 80, 96, 112, 128, 144, 160];

impl FrameHeader {
    pub const SAMPLES_PER_FRAME: usize = 1152;

    pub fn parse(h: &[u8]) -> Result<Self, FormatError> {
        let Some(&[b0, b1, b2, b3]) = h.first_chunk::<4>() else {
            return err("short MPEG header");
        };
        if b0 != 0xff || b1 & 0xe0 != 0xe0 {
            return err("no MPEG sync");
        }
        let version = match (b1 >> 3) & 3 {
            3 => MpegVersion::V1,
            2 => MpegVersion::V2,
            0 => MpegVersion::V25,
            _ => return err("reserved MPEG version"),
        };
        if (b1 >> 1) & 3 != 2 {
            return err("not Layer II");
        }
        let br_idx = (b2 >> 4) as usize;
        let sr_idx = ((b2 >> 2) & 3) as usize;
        if br_idx == 0 || br_idx == 15 || sr_idx == 3 {
            return err("free-format or reserved bitrate/sample rate");
        }
        let table = if version == MpegVersion::V1 { &BITRATE_V1 } else { &BITRATE_V2 };
        let base = [44100, 48000, 32000][sr_idx];
        let sample_rate = match version {
            MpegVersion::V1 => base,
            MpegVersion::V2 => base / 2,
            MpegVersion::V25 => base / 4,
        };
        let mode = match b3 >> 6 {
            0 => ChannelMode::Stereo,
            1 => ChannelMode::JointStereo { bound: 4 * (1 + ((b3 >> 4) & 3) as usize) },
            2 => ChannelMode::DualChannel,
            _ => ChannelMode::Mono,
        };
        Ok(FrameHeader {
            version,
            bitrate_index: br_idx,
            sample_rate_index: sr_idx,
            has_crc: b1 & 1 == 0,
            mode,
            bitrate_kbps: table[br_idx],
            sample_rate,
            padding: b2 & 2 != 0,
            channels: if b3 >> 6 == 3 { 1 } else { 2 },
        })
    }

    pub fn frame_len(&self) -> usize {
        (144 * self.bitrate_kbps * 1000 / self.sample_rate) as usize + self.padding as usize
    }
}

/// Splits a Layer II stream into frames; stops at the first non-frame byte (the padding after the last frame).
pub fn frames(data: &[u8]) -> Vec<(FrameHeader, &[u8])> {
    let mut out = Vec::new();
    let mut p = 0;
    while let Ok(h) = FrameHeader::parse(&data[p..]) {
        let n = h.frame_len();
        if p + n > data.len() {
            break;
        }
        out.push((h, &data[p..p + n]));
        p += n;
    }
    out
}
