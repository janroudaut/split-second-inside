//! Bink 1 audio, DCT variant (track flag `0x1000`, all 94 shipped videos). Decodes one packet of the container (docs/47 section 5.4) to float PCM.
//!
//! ```text
//! packet  u32 reported bytes of 16-bit PCM | blocks, each ending on a 32-bit boundary, until the packet is used up
//! block   (bits are read least significant first)
//!         2 bits skipped
//!         per channel:
//!           2 x float (5-bit power p, 23-bit mantissa m, 1 sign bit: m * 2^(p - 23) * root): coefficients 0 and 1
//!           num_bands x 8 bits: quantiser index (clamped to 95) of each critical band
//!           coefficients 2..frame_len in runs: [1 bit rle, if set 4 bits: run = RLE[v] * 8, else 8], 4-bit width w,
//!             w = 0: zeros; else per coefficient w bits |c| and, if c != 0, 1 sign bit; value = +-c * quant(band of the index)
//!         then the DCT-III of each channel and a linear cross-fade of the first overlap_len samples with the tail of the previous block
//! ```
//! `frame_len` is 512, 1024 or 2048 for rates under 22,050, under 44,100 and above; `overlap_len` is `frame_len / 16`; channels are coded
//! separately (stereo flag `0x2000`). Written from the bit layout the data shows and checked against FFmpeg's `binkaudio_dct` on the shipped files
//! (`specs/checks/check_bink_audio.py`): the largest difference is float rounding (about 2e-8 on samples of 0.05).

const CRITICAL_FREQS: [u32; 25] = [100, 200, 300, 400, 510, 630, 770, 920, 1080, 1270, 1480, 1720, 2000, 2320, 2700, 3150, 3700, 4400, 5300, 6400, 7700, 9500, 12000, 15500, 24500];
const RLE: [usize; 16] = [2, 3, 4, 5, 6, 8, 9, 10, 11, 12, 13, 14, 15, 16, 32, 64];

pub const STEREO: u16 = 0x2000;
pub const DCT: u16 = 0x1000;

struct Bits<'a> {
    d: &'a [u8],
    pos: usize,
}

impl Bits<'_> {
    /// `n <= 32` bits, past the end read as zero.
    fn get(&mut self, n: usize) -> u32 {
        let mut v = 0u64;
        for i in 0..n {
            let p = self.pos + i;
            let bit = self.d.get(p >> 3).map_or(0, |b| (b >> (p & 7)) & 1);
            v |= u64::from(bit) << i;
        }
        self.pos += n;
        v as u32
    }

    fn float(&mut self) -> f64 {
        let p = self.get(5) as i32;
        let m = f64::from(self.get(23));
        let f = m * 2f64.powi(p - 23);
        if self.get(1) != 0 { -f } else { f }
    }
}

pub struct BinkAudio {
    pub channels: usize,
    pub sample_rate: u32,
    frame_len: usize,
    overlap: usize,
    root: f64,
    quant: [f64; 96],
    bands: Vec<usize>,
    previous: Vec<Vec<f64>>,
    first: bool,
    /// `cos(pi * j / (2 * frame_len))` for `j` in `0..4 * frame_len`.
    cos: Vec<f64>,
}

impl BinkAudio {
    /// `None` for the RDFT variant (no shipped file uses it).
    pub fn new(sample_rate: u32, flags: u16) -> Option<BinkAudio> {
        if flags & DCT == 0 {
            return None;
        }
        let channels = if flags & STEREO != 0 { 2 } else { 1 };
        let bits = if sample_rate < 22050 { 9 } else if sample_rate < 44100 { 10 } else { 11 };
        let frame_len = 1usize << bits;
        let root = frame_len as f64 / ((frame_len as f64).sqrt() * 32768.0);
        let mut quant = [0.0; 96];
        for (i, q) in quant.iter_mut().enumerate() {
            *q = (i as f64 * 0.152_891_647_872_219_54).exp() * root;
        }
        let half = sample_rate.div_ceil(2) as usize;
        let mut nb = 1;
        while nb < 25 && half as u32 > CRITICAL_FREQS[nb - 1] {
            nb += 1;
        }
        let mut bands = vec![2usize];
        bands.extend((1..nb).map(|i| (CRITICAL_FREQS[i - 1] as usize * frame_len / half) & !1));
        bands.push(frame_len);
        let cos = (0..4 * frame_len).map(|j| (std::f64::consts::PI * j as f64 / (2 * frame_len) as f64).cos()).collect();
        Some(BinkAudio { channels, sample_rate, frame_len, overlap: frame_len / 16, root, quant, bands, previous: vec![Vec::new(); channels], first: true, cos })
    }

    /// Samples per channel of one block.
    pub fn block_samples(&self) -> usize {
        self.frame_len - self.overlap
    }

    /// Decodes a packet (its first word, the reported PCM size, is skipped); interleaved samples in -1..1.
    pub fn decode_packet(&mut self, packet: &[u8]) -> Vec<f32> {
        let mut br = Bits { d: packet, pos: 32 };
        let mut out = Vec::new();
        while br.pos / 8 < packet.len() {
            self.block(&mut br, &mut out);
            br.pos = br.pos.next_multiple_of(32);
        }
        out
    }

    fn block(&mut self, br: &mut Bits, out: &mut Vec<f32>) {
        let (fl, ch) = (self.frame_len, self.channels);
        br.get(2);
        let mut planes = Vec::with_capacity(ch);
        for _ in 0..ch {
            let mut co = vec![0.0f64; fl];
            co[0] = br.float() * self.root;
            co[1] = br.float() * self.root;
            let q: Vec<f64> = (0..self.bands.len() - 1).map(|_| self.quant[br.get(8).min(95) as usize]).collect();
            let (mut k, mut qq, mut i) = (0usize, q[0], 2usize);
            while i < fl {
                let j = if br.get(1) != 0 { i + RLE[br.get(4) as usize] * 8 } else { i + 8 };
                let j = j.min(fl);
                let width = br.get(4) as usize;
                if width == 0 {
                    i = j;
                    while self.bands[k] < i {
                        qq = q[k];
                        k += 1;
                    }
                } else {
                    while i < j {
                        if self.bands[k] == i {
                            qq = q[k];
                            k += 1;
                        }
                        let c = br.get(width);
                        if c != 0 {
                            let v = qq * f64::from(c);
                            co[i] = if br.get(1) != 0 { -v } else { v };
                        }
                        i += 1;
                    }
                }
            }
            planes.push(self.dct3(&co));
        }
        let overlap = self.overlap;
        let mut res = vec![Vec::new(); ch];
        for c in 0..ch {
            let mut o = planes[c].clone();
            if !self.first {
                let count = (overlap * ch) as f64;
                for (i, v) in o.iter_mut().take(overlap).enumerate() {
                    let j = (c + i * ch) as f64;
                    *v = (self.previous[c][i] * (count - j) + *v * j) / count;
                }
            }
            self.previous[c] = planes[c][fl - overlap..].to_vec();
            o.truncate(fl - overlap);
            res[c] = o;
        }
        self.first = false;
        for i in 0..fl - overlap {
            for r in &res {
                out.push(r[i] as f32);
            }
        }
    }

    /// `(2 / N) * sum_n x[n] cos(pi (2k + 1) n / 2N)` (coefficient 0 at full weight), as the real part of a zero-padded 2N-point inverse DFT.
    fn dct3(&self, x: &[f64]) -> Vec<f64> {
        let n = self.frame_len;
        let m = 2 * n;
        let mut re = vec![0.0f64; m];
        let mut im = vec![0.0f64; m];
        for (i, &c) in x.iter().enumerate() {
            re[i] = c * self.cos[i];
            im[i] = c * self.cos[(i + 3 * n) % (4 * n)];
        }
        fft_inverse(&mut re, &mut im);
        let scale = 2.0 / n as f64;
        re.truncate(n);
        re.iter_mut().for_each(|v| *v *= scale);
        re
    }
}

/// In-place unnormalised radix-2 transform with kernel `e^{+2 pi i jk / n}`; `n` is a power of two.
fn fft_inverse(re: &mut [f64], im: &mut [f64]) {
    let n = re.len();
    let mut j = 0;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j |= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut len = 2;
    while len <= n {
        let ang = 2.0 * std::f64::consts::PI / len as f64;
        for start in (0..n).step_by(len) {
            for k in 0..len / 2 {
                let (wr, wi) = ((ang * k as f64).cos(), (ang * k as f64).sin());
                let (a, b) = (start + k, start + k + len / 2);
                let (tr, ti) = (re[b] * wr - im[b] * wi, re[b] * wi + im[b] * wr);
                (re[b], im[b]) = (re[a] - tr, im[a] - ti);
                (re[a], im[a]) = (re[a] + tr, im[a] + ti);
            }
        }
        len <<= 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_silent_packet_decodes_to_zeros_and_the_geometry_follows_the_rate() {
        let mut a = BinkAudio::new(44100, STEREO | DCT).unwrap();
        assert_eq!((a.channels, a.block_samples(), a.bands.len()), (2, 1920, 26));
        // 32-bit count, 2 skipped bits, then every float, quantiser and width field is zero: one block of zeros
        let mut p = vec![0u8; 4];
        p.extend(vec![0u8; 4 * 40]);
        let pcm = a.decode_packet(&p);
        assert!(pcm.len() >= 2 * 1920 && pcm.iter().all(|s| *s == 0.0));
        assert!(BinkAudio::new(44100, 0x4000).is_none());
        assert_eq!(BinkAudio::new(11025, DCT).unwrap().block_samples(), 480);
    }

    #[test]
    fn the_fast_transform_equals_the_direct_sum() {
        let a = BinkAudio::new(44100, DCT).unwrap();
        let n = a.frame_len;
        let x: Vec<f64> = (0..n).map(|i| ((i * 7919 % 211) as f64 - 105.0) / 37.0).collect();
        let fast = a.dct3(&x);
        for k in (0..n).step_by(37) {
            let direct: f64 = (0..n).map(|i| x[i] * a.cos[(i * (2 * k + 1)) % (4 * n)]).sum::<f64>() * 2.0 / n as f64;
            assert!((fast[k] - direct).abs() < 1e-9, "{k}: {} {direct}", fast[k]);
        }
    }
}
