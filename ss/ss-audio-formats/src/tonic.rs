//! Tonic engine banks: `Audio/Tonic/_OutputFiles/<car>.tonic` (44.1 kHz) and `.tonic2` (21 kHz), docs/42 section 6.
//!
//! ```text
//! file  : u32 version(8), u32 0, u32 n_sweeps, u32 n_one_shots, u32 n_loops, u32 rate, u32 padded(0)
//!         sweeps..., one_shots..., loops...
//! sweep : u32 n_grains, u32 channels(2), u32 kind(0 Accel, 1 OverRun)   then n_grains x grain
//! grain : u32 n_items(= channels)                                        then n_items x item
//! item  : u32 samples, u32 bytes, 3 x u32 (grains: three f32; one-shots: 2, rate, kind)   then `bytes` of payload
//! payload: blocks of 32 bytes = BE u16 step index, BE i16 predictor, 28 bytes = 56 IMA nibbles (low nibble first)
//! ```
use crate::bytes::{FormatError, Reader, err};

const STEP: [i32; 89] = [
    7, 8, 9, 10, 11, 12, 13, 14, 16, 17, 19, 21, 23, 25, 28, 31, 34, 37, 41, 45, 50, 55, 60, 66, 73, 80, 88, 97, 107,
    118, 130, 143, 157, 173, 190, 209, 230, 253, 279, 307, 337, 371, 408, 449, 494, 544, 598, 658, 724, 796, 876, 963,
    1060, 1166, 1282, 1411, 1552, 1707, 1878, 2066, 2272, 2499, 2749, 3024, 3327, 3660, 4026, 4428, 4871, 5358, 5894,
    6484, 7132, 7845, 8630, 9493, 10442, 11487, 12635, 13899, 15289, 16818, 18500, 20350, 22385, 24623, 27086, 29794,
    32767,
];
const INDEX: [i32; 8] = [-1, -1, -1, -1, 2, 4, 6, 8];
const BLOCK_BYTES: usize = 32;
const BLOCK_SAMPLES: usize = 56;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TonicItem<'a> {
    pub samples: u32,
    /// The three header words after the length: grain items hold three `f32` (see [`TonicItem::floats`]).
    pub words: [u32; 3],
    pub data: &'a [u8],
}

impl TonicItem<'_> {
    pub fn floats(&self) -> [f32; 3] {
        self.words.map(f32::from_bits)
    }

    /// 16-bit samples; every block restarts from its own header state, which equals the running state.
    pub fn decode(&self) -> Vec<i16> {
        let n = self.samples as usize;
        let mut out = Vec::with_capacity(n);
        for blk in self.data.chunks_exact(BLOCK_BYTES) {
            let mut idx = (u16::from_be_bytes([blk[0], blk[1]]) as i32).clamp(0, 88);
            let mut pred = i16::from_be_bytes([blk[2], blk[3]]) as i32;
            for &b in &blk[4..] {
                for nib in [b & 15, b >> 4] {
                    if out.len() == n {
                        return out;
                    }
                    let step = STEP[idx as usize];
                    let mut diff = step >> 3;
                    if nib & 1 != 0 {
                        diff += step >> 2;
                    }
                    if nib & 2 != 0 {
                        diff += step >> 1;
                    }
                    if nib & 4 != 0 {
                        diff += step;
                    }
                    pred = (if nib & 8 != 0 { pred - diff } else { pred + diff }).clamp(-32768, 32767);
                    idx = (idx + INDEX[(nib & 7) as usize]).clamp(0, 88);
                    out.push(pred as i16);
                }
            }
        }
        out
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Sweep<'a> {
    /// 0 `Accel`, 1 `OverRun`.
    pub kind: u32,
    pub channels: u32,
    /// `grains[g][channel]`; consecutive grains are consecutive slices of one recorded run.
    pub grains: Vec<Vec<TonicItem<'a>>>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TonicBank<'a> {
    pub sample_rate: u32,
    pub sweeps: Vec<Sweep<'a>>,
    /// Gear and pop one-shots; `words[2]` is the kind (index into `Accel, OverRun, UpGearExit, UpGearEngage, DownGearExit, DownGearEngage, Backfire, Pop`).
    pub one_shots: Vec<TonicItem<'a>>,
    pub loops: Vec<TonicItem<'a>>,
}

fn item<'a>(r: &mut Reader<'a>) -> Result<TonicItem<'a>, FormatError> {
    let samples = r.u32()?;
    let bytes = r.u32()? as usize;
    let words = [r.u32()?, r.u32()?, r.u32()?];
    if bytes % BLOCK_BYTES != 0 || (samples as usize).div_ceil(BLOCK_SAMPLES) * BLOCK_BYTES != bytes {
        return err(format!("item of {samples} samples cannot be {bytes} bytes"));
    }
    Ok(TonicItem { samples, words, data: r.raw(bytes)? })
}

impl<'a> TonicBank<'a> {
    pub fn parse(d: &'a [u8]) -> Result<Self, FormatError> {
        let mut r = Reader::new(d);
        let h = [r.u32()?, r.u32()?, r.u32()?, r.u32()?, r.u32()?, r.u32()?, r.u32()?];
        if h[0] != 8 || h[6] != 0 {
            return err(format!("not a Tonic bank: version {} padded {}", h[0], h[6]));
        }
        let mut sweeps = Vec::new();
        for _ in 0..h[2] {
            let (n, channels, kind) = (r.u32()?, r.u32()?, r.u32()?);
            let mut grains = Vec::new();
            for _ in 0..n {
                let m = r.u32()?;
                if m != channels {
                    return err(format!("grain of {m} items in a {channels}-channel sweep"));
                }
                grains.push((0..m).map(|_| item(&mut r)).collect::<Result<_, _>>()?);
            }
            sweeps.push(Sweep { kind, channels, grains });
        }
        let one_shots = (0..h[3]).map(|_| item(&mut r)).collect::<Result<_, _>>()?;
        let loops = (0..h[4]).map(|_| item(&mut r)).collect::<Result<_, _>>()?;
        if r.p != d.len() {
            return err(format!("{} trailing bytes", d.len() - r.p));
        }
        Ok(TonicBank { sample_rate: h[5], sweeps, one_shots, loops })
    }

    pub fn sweep(&self, kind: u32) -> Option<&Sweep<'a>> {
        self.sweeps.iter().find(|s| s.kind == kind)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One block: index 0, predictor 100, nibbles 0x7 (+) then 0xF (-) repeated.
    fn block() -> Vec<u8> {
        let mut b = vec![0, 0, 0, 100];
        b.extend([0xF7; 28]);
        b
    }

    fn le(v: &mut Vec<u8>, w: &[u32]) {
        for x in w {
            v.extend(x.to_le_bytes());
        }
    }

    #[test]
    fn ima_steps_match_the_formula() {
        let b = block();
        let it = TonicItem { samples: 3, words: [0; 3], data: &b };
        // 7 at step 7: 0 + 1 + 3 + 7 = 11, index to 8 (step 16); F: -(2 + 4 + 8 + 16) = -30, index to 16 (step 34); 7: +(4 + 8 + 17 + 34) = 63
        assert_eq!(it.decode(), [111, 81, 144]);
    }

    #[test]
    fn bank_round_trip() {
        let mut f = Vec::new();
        le(&mut f, &[8, 0, 1, 1, 1, 44100, 0]);
        le(&mut f, &[1, 2, 1, 2]);
        for _ in 0..2 {
            le(&mut f, &[56, 32, 0, 0, 0]);
            f.extend(block());
        }
        le(&mut f, &[10, 32, 2, 44100, 7]);
        f.extend(block());
        le(&mut f, &[10, 32, 2, 44100, 0]);
        f.extend(block());
        let b = TonicBank::parse(&f).unwrap();
        assert_eq!((b.sample_rate, b.sweeps.len(), b.sweeps[0].grains[0].len()), (44100, 1, 2));
        assert_eq!((b.one_shots[0].words[2], b.loops.len()), (7, 1));
        assert_eq!(b.sweep(1).unwrap().grains.len(), 1);
        assert_eq!(b.one_shots[0].decode().len(), 10);
        f.push(0);
        assert!(TonicBank::parse(&f).is_err());
    }
}
