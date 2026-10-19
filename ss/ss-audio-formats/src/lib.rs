//! Parsers for the audio data formats of Split/Second: FMOD `.fsb` (FSB4) sample banks,
//! `.fev` (FEV1) event projects, `DynamicMixer.xml`, `Engine_States.xml` and the Tonic engine banks (`.tonic`, `.tonic2`).
//! No I/O and no playback: every entry point takes bytes.
#![forbid(unsafe_code)]

mod bink_audio;
mod bytes;
mod decode;
mod engine_states;
mod fev;
mod fsb;
mod mixer;
mod mp2;
mod mp2_window;
mod mpeg;
mod tonic;

pub use bink_audio::BinkAudio;
pub use bytes::FormatError;
pub use decode::{Decoded, decode_ima_adpcm_xbox, decode_mpeg, decode_pcm16, decode_pcm8};
pub use engine_states::{AudioState, EngineStates, FloatParameter};
pub use fev::*;
pub use fsb::*;
pub use mixer::*;
pub use mpeg::{FrameHeader, MpegVersion, frames};
pub use tonic::{Sweep, TonicBank, TonicItem};

/// FNV-1a over the i16 quantisation of `samples`; the golden-hash tests use it.
pub fn pcm_hash(samples: &[f32]) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for s in samples {
        let q = (s * 32768.0).round().clamp(-32768.0, 32767.0) as i16;
        for b in q.to_le_bytes() {
            h = (h ^ b as u64).wrapping_mul(0x100000001b3);
        }
    }
    h
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ima_adpcm_block() {
        let mut blk = vec![0u8; 36];
        blk[0..2].copy_from_slice(&1000i16.to_le_bytes());
        blk[2] = 10;
        blk[4] = 0x07;
        let d = decode_ima_adpcm_xbox(&blk, 1, 44100).unwrap();
        assert_eq!(d.frames(), 65);
        assert_eq!(d.samples[0], 1000.0 / 32768.0);
        // nibble 7 at step index 10 (step 19): diff = 2 + 19 + 9 + 4 = 34
        assert_eq!((d.samples[1] * 32768.0).round() as i32, 1034);
        assert!(decode_ima_adpcm_xbox(&blk[..35], 1, 44100).is_err());
    }

    #[test]
    fn pcm() {
        assert_eq!(decode_pcm16(&[0, 0x80, 0xff, 0x7f], 1, 8000).samples, [-1.0, 32767.0 / 32768.0]);
        assert_eq!(decode_pcm8(&[0, 128, 255], 1, 8000).samples[1], 0.0);
    }

    #[test]
    fn mpeg_header() {
        let h = FrameHeader::parse(&[0xff, 0xfd, 0x90, 0x40]).unwrap();
        assert_eq!((h.bitrate_kbps, h.sample_rate, h.channels, h.frame_len()), (160, 44100, 2, 522));
        assert!(FrameHeader::parse(&[0xff, 0xfb, 0x90, 0x40]).is_err(), "Layer III is not Layer II");
    }

    #[test]
    fn bad_magic() {
        assert!(Fsb::parse(b"FSB3....").is_err());
        assert!(Fev::parse(b"FEV2....").is_err());
    }
}
