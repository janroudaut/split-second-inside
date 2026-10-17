use crate::bytes::{FormatError, err};
use crate::mp2::Mp2;
use crate::mpeg::{ChannelMode, FrameHeader, frames};

#[derive(Debug, Clone, PartialEq)]
pub struct Decoded {
    pub channels: u8,
    pub sample_rate: u32,
    /// Interleaved, full scale = 1.0.
    pub samples: Vec<f32>,
}

impl Decoded {
    pub fn frames(&self) -> usize {
        self.samples.len() / self.channels as usize
    }
}

pub fn decode_pcm8(data: &[u8], channels: u8, sample_rate: u32) -> Decoded {
    let samples = data.iter().map(|&b| (b as f32 - 128.0) / 128.0).collect();
    Decoded { channels, sample_rate, samples }
}

pub fn decode_pcm16(data: &[u8], channels: u8, sample_rate: u32) -> Decoded {
    let samples = data.chunks_exact(2).map(|c| i16::from_le_bytes([c[0], c[1]]) as f32 / 32768.0).collect();
    Decoded { channels, sample_rate, samples }
}

const STEP: [i32; 89] = [
    7, 8, 9, 10, 11, 12, 13, 14, 16, 17, 19, 21, 23, 25, 28, 31, 34, 37, 41, 45, 50, 55, 60, 66, 73, 80, 88, 97, 107,
    118, 130, 143, 157, 173, 190, 209, 230, 253, 279, 307, 337, 371, 408, 449, 494, 544, 598, 658, 724, 796, 876, 963,
    1060, 1166, 1282, 1411, 1552, 1707, 1878, 2066, 2272, 2499, 2749, 3024, 3327, 3660, 4026, 4428, 4871, 5358, 5894,
    6484, 7132, 7845, 8630, 9493, 10442, 11487, 12635, 13899, 15289, 16818, 18500, 20350, 22385, 24623, 27086, 29794,
    32767,
];
const INDEX: [i32; 8] = [-1, -1, -1, -1, 2, 4, 6, 8];

/// Xbox IMA ADPCM: one 36-byte block per channel (i16 predictor, step index, reserved, 64 samples), channels interleaved.
pub fn decode_ima_adpcm_xbox(data: &[u8], channels: u8, sample_rate: u32) -> Result<Decoded, FormatError> {
    let ch = channels as usize;
    if ch == 0 || data.len() % (36 * ch) != 0 {
        return err("IMA ADPCM data is not a whole number of blocks");
    }
    let mut samples = Vec::with_capacity(data.len() / 36 * 65);
    for group in data.chunks_exact(36 * ch) {
        let mut per_ch: Vec<Vec<f32>> = Vec::with_capacity(ch);
        for blk in group.chunks_exact(36) {
            let mut pred = i16::from_le_bytes([blk[0], blk[1]]) as i32;
            let mut idx = (blk[2] as i32).clamp(0, 88);
            let mut out = vec![pred as f32 / 32768.0];
            for &b in &blk[4..] {
                for nib in [b & 15, b >> 4] {
                    let step = STEP[idx as usize];
                    let mut diff = step >> 3;
                    if nib & 4 != 0 {
                        diff += step;
                    }
                    if nib & 2 != 0 {
                        diff += step >> 1;
                    }
                    if nib & 1 != 0 {
                        diff += step >> 2;
                    }
                    pred = (if nib & 8 != 0 { pred - diff } else { pred + diff }).clamp(-32768, 32767);
                    idx = (idx + INDEX[(nib & 7) as usize]).clamp(0, 88);
                    out.push(pred as f32 / 32768.0);
                }
            }
            per_ch.push(out);
        }
        for i in 0..65 {
            for c in &per_ch {
                samples.push(c[i]);
            }
        }
    }
    Ok(Decoded { channels, sample_rate, samples })
}

/// MPEG audio Layer II (the only codec in the shipped banks), frame by frame.
pub fn decode_mpeg(data: &[u8]) -> Result<Decoded, FormatError> {
    let fr = frames(data);
    let Some((first, _)) = fr.first() else {
        return err("no MPEG frame");
    };
    let channels = if first.mode == ChannelMode::Mono { 1 } else { 2 };
    let mut dec = Mp2::new();
    let mut samples = Vec::with_capacity(fr.len() * FrameHeader::SAMPLES_PER_FRAME * channels as usize);
    for (i, (h, f)) in fr.iter().enumerate() {
        dec.frame(h, f, &mut samples).map_err(|e| FormatError(format!("frame {i}: {e}")))?;
    }
    Ok(Decoded { channels, sample_rate: first.sample_rate, samples })
}
