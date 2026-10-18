//! Bink 1 container (`.bik`, signature `BIK` + revision letter). Container only; the video packets are decoded by [`crate::bink_video`].
//!
//! ```text
//!  +0x00  "BIK" rev | u32 file size - 8 | u32 frames | u32 largest frame | u32 frames again
//!  +0x14  u32 width | u32 height | u32 fps numerator | u32 fps denominator | u32 video flags | u32 audio tracks n
//!         n x u32 unused | n x (u16 sample rate, u16 flags) | n x u32 track id
//!         (frames + 1) x u32 frame offsets, bit 0 = keyframe; the last one is the file size
//!  frame  per audio track: u32 length, then `length` bytes | video packet up to the next offset
//! ```
use crate::reader::{err, FormatError};

/// Audio flags of a track: 16-bit samples, stereo, DCT (not RDFT) coding.
pub const AUDIO_16BIT: u16 = 0x4000;
pub const AUDIO_STEREO: u16 = 0x2000;
pub const AUDIO_DCT: u16 = 0x1000;
/// Video flags: grey-scale, alpha plane.
pub const VIDEO_GRAY: u32 = 0x0002_0000;
pub const VIDEO_ALPHA: u32 = 0x0010_0000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AudioTrack {
    pub sample_rate: u16,
    pub flags: u16,
    pub id: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BinkHeader {
    /// Letter after `BIK`: `b`, `f`, `g`, `h` or `i` (all shipped files are `i`).
    pub revision: u8,
    pub frames: u32,
    pub largest_frame: u32,
    pub width: u32,
    pub height: u32,
    pub fps_num: u32,
    pub fps_den: u32,
    pub video_flags: u32,
    pub audio: Vec<AudioTrack>,
}

pub struct Bink<'a> {
    pub header: BinkHeader,
    data: &'a [u8],
    offsets: Vec<u32>,
}

fn u32_at(d: &[u8], p: usize) -> Result<u32, FormatError> {
    d.get(p..p + 4).map(|b| u32::from_le_bytes(b.try_into().unwrap())).ok_or_else(|| FormatError(format!("bink: truncated at {p:#x}")))
}

impl<'a> Bink<'a> {
    /// Parses the header and the frame table; `d` is the whole file or a prefix that covers the table (frames then fail).
    pub fn parse(d: &'a [u8]) -> Result<Bink<'a>, FormatError> {
        if d.get(..3) != Some(b"BIK") {
            return err("bink: bad signature");
        }
        let frames = u32_at(d, 8)?;
        let (width, height, n) = (u32_at(d, 0x14)?, u32_at(d, 0x18)?, u32_at(d, 0x28)? as usize);
        if frames == 0 || frames > 1 << 20 || n > 32 || width == 0 || height == 0 || width > 1 << 14 || height > 1 << 14 {
            return err("bink: implausible header");
        }
        let mut p = 0x2c + 4 * n;
        let mut audio = Vec::with_capacity(n);
        for i in 0..n {
            let v = u32_at(d, p + 4 * i)?;
            audio.push(AudioTrack { sample_rate: v as u16, flags: (v >> 16) as u16, id: u32_at(d, p + 4 * n + 4 * i)? });
        }
        p += 8 * n;
        let offsets = (0..=frames as usize).map(|i| u32_at(d, p + 4 * i)).collect::<Result<Vec<_>, _>>()?;
        let header = BinkHeader {
            revision: d[3],
            frames,
            largest_frame: u32_at(d, 0xc)?,
            width,
            height,
            fps_num: u32_at(d, 0x1c)?,
            fps_den: u32_at(d, 0x20)?,
            video_flags: u32_at(d, 0x24)?,
            audio,
        };
        if offsets.windows(2).any(|w| w[1] & !1 < w[0] & !1) {
            return err("bink: frame offsets not increasing");
        }
        Ok(Bink { header, data: d, offsets })
    }

    pub fn is_key(&self, frame: usize) -> bool {
        self.offsets.get(frame).is_some_and(|o| o & 1 != 0)
    }

    /// The bytes of frame `i` (audio packets then video packet).
    pub fn frame(&self, i: usize) -> Option<&'a [u8]> {
        let (a, b) = (*self.offsets.get(i)? & !1, *self.offsets.get(i + 1)? & !1);
        self.data.get(a as usize..b as usize)
    }

    /// `(audio packets, video packet)` of frame `i`; each audio packet is `u32 samples-bytes` + data without the length word.
    pub fn packets(&self, i: usize) -> Option<(Vec<&'a [u8]>, &'a [u8])> {
        let mut f = self.frame(i)?;
        let mut audio = Vec::new();
        for _ in 0..self.header.audio.len() {
            let n = u32::from_le_bytes(f.get(..4)?.try_into().unwrap()) as usize;
            audio.push(f.get(4..4 + n)?);
            f = &f[4 + n..];
        }
        Some((audio, f))
    }

    pub fn fps(&self) -> f64 {
        self.header.fps_num as f64 / self.header.fps_den.max(1) as f64
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tiny() -> Vec<u8> {
        let mut d = b"BIKi".to_vec();
        for v in [0u32, 2, 10, 2, 8, 8, 30, 1, 0, 1, 0, 0x4000_0000 | 22050, 7] {
            d.extend_from_slice(&v.to_le_bytes());
        }
        let table = d.len() + 12;
        for o in [table as u32 | 1, table as u32 + 10, table as u32 + 16] {
            d.extend_from_slice(&o.to_le_bytes());
        }
        d.extend_from_slice(&[1, 0, 0, 0, 0xaa, 1, 2, 3, 4, 9, 3, 0, 0, 0, 5, 6]);
        d
    }

    #[test]
    fn header_table_and_packets() {
        let d = tiny();
        let b = Bink::parse(&d).unwrap();
        assert_eq!((b.header.revision, b.header.frames, b.header.width, b.header.audio.len()), (b'i', 2, 8, 1));
        assert_eq!(b.header.audio[0], AudioTrack { sample_rate: 22050, flags: 0x4000, id: 7 });
        assert!(b.is_key(0) && !b.is_key(1));
        let (a, v) = b.packets(0).unwrap();
        assert_eq!((a, v), (vec![&[0xaa][..]], &[1, 2, 3, 4, 9][..]));
    }

    #[test]
    fn rejects_garbage() {
        assert!(Bink::parse(b"RIFF").is_err());
        let mut d = tiny();
        d.truncate(60);
        assert!(Bink::parse(&d).is_err());
    }
}
