//! MPEG-1/2 audio Layer II decoder (ISO/IEC 11172-3 and 13818-3), written for the shipped banks.
//! Unlike strict decoders it accepts the stereo 32 kbps frames that FMOD's encoder produced.
use crate::bytes::{FormatError, err};
use crate::mp2_window::SYNTHESIS_WINDOW;
use crate::mpeg::{ChannelMode, FrameHeader, MpegVersion};

struct QuantClass {
    levels: u32,
    grouped: bool,
    /// Bits of a codeword (grouped) or of one sample.
    bits: u32,
    c: f32,
    d: f32,
}

const fn q(levels: u32, grouped: bool, bits: u32, c: f32, d: f32) -> QuantClass {
    QuantClass { levels, grouped, bits, c, d }
}

/// ISO/IEC 11172-3 Table 3-B.4.
const QUANT: [QuantClass; 17] = [
    q(3, true, 5, 1.333_333_3, 0.5),
    q(5, true, 7, 1.6, 0.5),
    q(7, false, 3, 1.142_857_1, 0.25),
    q(9, true, 10, 1.777_777_8, 0.5),
    q(15, false, 4, 1.066_666_7, 0.125),
    q(31, false, 5, 1.032_258, 0.062_5),
    q(63, false, 6, 1.015_873, 0.031_25),
    q(127, false, 7, 1.007_874, 0.015_625),
    q(255, false, 8, 1.003_921_6, 0.007_812_5),
    q(511, false, 9, 1.001_956_9, 0.003_906_25),
    q(1023, false, 10, 1.000_977_5, 0.001_953_125),
    q(2047, false, 11, 1.000_488_5, 0.000_976_562_5),
    q(4095, false, 12, 1.000_244_2, 0.000_488_281_25),
    q(8191, false, 13, 1.000_122_1, 0.000_244_140_63),
    q(16383, false, 14, 1.000_061, 0.000_122_070_31),
    q(32767, false, 15, 1.000_030_5, 0.000_061_035_156),
    q(65535, false, 16, 1.000_015_3, 0.000_030_517_578),
];

/// (bits of the allocation field, class of each allocation code), ISO Tables 3-B.2a-d.
const SB_QUANT: [(u32, [u8; 16]); 8] = [
    (2, [0, 0, 1, 16, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]),
    (2, [0, 0, 1, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]),
    (3, [0, 0, 1, 3, 4, 5, 6, 7, 0, 0, 0, 0, 0, 0, 0, 0]),
    (3, [0, 0, 1, 2, 3, 4, 5, 16, 0, 0, 0, 0, 0, 0, 0, 0]),
    (4, [0, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14]),
    (4, [0, 0, 1, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15]),
    (4, [0, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 16]),
    (4, [0, 0, 2, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16]),
];

/// Subbands per allocation table and the `SB_QUANT` row of each subband: tables a, b, c, d, then the MPEG-2 table.
const SB_TABLES: [(usize, [u8; 32]); 5] = [
    (27, [7, 7, 7, 6, 6, 6, 6, 6, 6, 6, 6, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0]),
    (30, [7, 7, 7, 6, 6, 6, 6, 6, 6, 6, 6, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0]),
    (8, [5, 5, 2, 2, 2, 2, 2, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]),
    (12, [5, 5, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]),
    (30, [4, 4, 4, 4, 2, 2, 2, 2, 2, 2, 2, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 0, 0]),
];

/// Allocation table index by [sample rate index][mono as usize][bitrate index] for MPEG-1 (the layout of the
/// ISO 11172-3 Annex B selection rules by bitrate per channel).
const TABLE_SELECT: [[[u8; 16]; 2]; 3] = [
    [[0, 2, 2, 2, 2, 2, 2, 0, 0, 0, 1, 1, 1, 1, 1, 0], [0, 2, 2, 0, 0, 0, 1, 1, 1, 1, 1, 1, 1, 1, 1, 0]],
    [[0, 2, 2, 2, 2, 2, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0], [0, 2, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]],
    [[0, 3, 3, 3, 3, 3, 3, 0, 0, 0, 1, 1, 1, 1, 1, 0], [0, 3, 3, 0, 0, 0, 1, 1, 1, 1, 1, 1, 1, 1, 1, 0]],
];

struct Bits<'a> {
    d: &'a [u8],
    pos: usize,
}

impl Bits<'_> {
    fn get(&mut self, n: u32) -> Result<u32, FormatError> {
        let mut v = 0u32;
        for _ in 0..n {
            let byte = self.d.get(self.pos >> 3).ok_or_else(|| FormatError("frame data exhausted".into()))?;
            v = (v << 1) | ((byte >> (7 - (self.pos & 7))) & 1) as u32;
            self.pos += 1;
        }
        Ok(v)
    }
}

pub(crate) struct Mp2 {
    v: [[f32; 1024]; 2],
    voff: [usize; 2],
    matrix: Box<[[f32; 32]; 64]>,
    scale: [f32; 64],
}

impl Mp2 {
    pub fn new() -> Self {
        let mut matrix = Box::new([[0f32; 32]; 64]);
        for (i, row) in matrix.iter_mut().enumerate() {
            for (k, m) in row.iter_mut().enumerate() {
                *m = (((16 + i) * (2 * k + 1)) as f64 * std::f64::consts::PI / 64.0).cos() as f32;
            }
        }
        let mut scale = [0f32; 64];
        for (i, s) in scale.iter_mut().enumerate() {
            *s = 2f64.powf(1.0 - i as f64 / 3.0) as f32;
        }
        Mp2 { v: [[0.0; 1024]; 2], voff: [0; 2], matrix, scale }
    }

    /// Decodes one frame (header included) and appends 1152 interleaved samples per channel.
    pub fn frame(&mut self, h: &FrameHeader, f: &[u8], out: &mut Vec<f32>) -> Result<(), FormatError> {
        let nch = if h.mode == ChannelMode::Mono { 1 } else { 2 };
        let table = if h.version == MpegVersion::V1 {
            TABLE_SELECT[[0, 1, 2][h.sample_rate_index]][(nch == 1) as usize][h.bitrate_index] as usize
        } else {
            4
        };
        let (sblimit, bands) = &SB_TABLES[table];
        let sblimit = *sblimit;
        let bound = match h.mode {
            ChannelMode::JointStereo { bound } => bound.min(sblimit),
            _ => sblimit,
        };
        let mut b = Bits { d: f, pos: 8 * (4 + 2 * h.has_crc as usize) };
        let mut alloc = [[0u8; 32]; 2];
        for sb in 0..sblimit {
            let nbal = SB_QUANT[bands[sb] as usize].0;
            alloc[0][sb] = b.get(nbal)? as u8;
            if nch == 2 {
                alloc[1][sb] = if sb >= bound { alloc[0][sb] } else { b.get(nbal)? as u8 };
            }
        }
        let mut scfsi = [[0u32; 32]; 2];
        for sb in 0..sblimit {
            for ch in 0..nch {
                if alloc[ch][sb] != 0 {
                    scfsi[ch][sb] = b.get(2)?;
                }
            }
        }
        let mut sf = [[[0f32; 3]; 32]; 2];
        for sb in 0..sblimit {
            for ch in 0..nch {
                if alloc[ch][sb] == 0 {
                    continue;
                }
                let s = &mut sf[ch][sb];
                let idx = match scfsi[ch][sb] {
                    0 => [b.get(6)? as usize, b.get(6)? as usize, b.get(6)? as usize],
                    1 => {
                        let a = b.get(6)? as usize;
                        [a, a, b.get(6)? as usize]
                    }
                    2 => [b.get(6)? as usize; 3],
                    _ => {
                        let a = b.get(6)? as usize;
                        let c = b.get(6)? as usize;
                        [a, c, c]
                    }
                };
                if idx.iter().any(|&i| i > 62) {
                    return err("invalid scalefactor index 63");
                }
                for k in 0..3 {
                    s[k] = self.scale[idx[k]];
                }
            }
        }
        let start = out.len();
        out.resize(start + 1152 * nch, 0.0);
        for gr in 0..12 {
            let mut sub = [[[0f32; 3]; 32]; 2];
            for sb in 0..sblimit {
                let nchs = if sb >= bound { 1 } else { nch };
                for ch in 0..nchs {
                    let code = alloc[ch][sb] as usize;
                    if code == 0 {
                        continue;
                    }
                    let qc = &QUANT[SB_QUANT[bands[sb] as usize].1[code] as usize];
                    let mut raw = [0u32; 3];
                    if qc.grouped {
                        let mut w = b.get(qc.bits)?;
                        for r in &mut raw {
                            *r = w % qc.levels;
                            w /= qc.levels;
                        }
                    } else {
                        for r in &mut raw {
                            *r = b.get(qc.bits)?;
                        }
                    }
                    let nb = 32 - (qc.levels).leading_zeros();
                    let nb = if qc.levels.is_power_of_two() { nb - 1 } else { nb };
                    for (t, &r) in raw.iter().enumerate() {
                        let x = qc.c * (r as f32 * 2.0 / (1u32 << nb) as f32 - 1.0 + qc.d);
                        sub[ch][sb][t] = x * sf[ch][sb][gr / 4];
                        if sb >= bound && nch == 2 {
                            sub[1][sb][t] = x * sf[1][sb][gr / 4];
                        }
                    }
                }
            }
            for t in 0..3 {
                for ch in 0..nch {
                    let mut s = [0f32; 32];
                    for sb in 0..32 {
                        s[sb] = sub[ch][sb][t];
                    }
                    let pcm = self.synth(ch, &s);
                    let slot = (gr * 3 + t) * 32;
                    for (j, p) in pcm.iter().enumerate() {
                        out[start + (slot + j) * nch + ch] = *p;
                    }
                }
            }
        }
        Ok(())
    }

    fn synth(&mut self, ch: usize, s: &[f32; 32]) -> [f32; 32] {
        let v = &mut self.v[ch];
        let off = (self.voff[ch] + 1024 - 64) % 1024;
        self.voff[ch] = off;
        for i in 0..64 {
            let mut acc = 0f32;
            for k in 0..32 {
                acc += self.matrix[i][k] * s[k];
            }
            v[(off + i) % 1024] = acc;
        }
        let mut pcm = [0f32; 32];
        for (j, p) in pcm.iter_mut().enumerate() {
            let mut acc = 0f32;
            for i in 0..8 {
                acc += v[(off + 128 * i + j) % 1024] * SYNTHESIS_WINDOW[64 * i + j] as f32;
                acc += v[(off + 128 * i + 96 + j) % 1024] * SYNTHESIS_WINDOW[64 * i + 32 + j] as f32;
            }
            *p = acc / 65536.0;
        }
        pcm
    }
}
