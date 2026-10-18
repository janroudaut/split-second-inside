//! CPU decoders of the block-compressed formats, for devices without `TEXTURE_COMPRESSION_BC` (most WebGL2-class and mobile GPUs).
//! Output is RGBA8, `width * height` texels (the 4x4 padding of the last blocks is cropped). Pure functions, no I/O.
use crate::texture::PixelFormat;

fn rgb565(c: u16) -> [u8; 3] {
    let (r, g, b) = ((c >> 11) & 31, (c >> 5) & 63, c & 31);
    [((r << 3) | (r >> 2)) as u8, ((g << 2) | (g >> 4)) as u8, ((b << 3) | (b >> 2)) as u8]
}

/// The four colours of a BC1/BC2/BC3 colour block; `punch` (BC1 only) makes index 3 transparent black when `c0 <= c1`.
fn colours(b: &[u8], punch: bool) -> [[u8; 4]; 4] {
    let (c0, c1) = (u16::from_le_bytes([b[0], b[1]]), u16::from_le_bytes([b[2], b[3]]));
    let (a, z) = (rgb565(c0), rgb565(c1));
    let mix = |wa: u32, wz: u32, d: u32| {
        let f = |i: usize| ((u32::from(a[i]) * wa + u32::from(z[i]) * wz) / d) as u8;
        [f(0), f(1), f(2), 255]
    };
    let opaque = |c: [u8; 3]| [c[0], c[1], c[2], 255];
    if c0 > c1 || !punch {
        [opaque(a), opaque(z), mix(2, 1, 3), mix(1, 2, 3)]
    } else {
        [opaque(a), opaque(z), mix(1, 1, 2), [0; 4]]
    }
}

/// The eight alpha (or channel) values of a BC3/BC4/BC5 block from its two end points.
fn ramp(e0: u8, e1: u8) -> [u8; 8] {
    let (a, b) = (u32::from(e0), u32::from(e1));
    let t = |wa: u32, wb: u32, d: u32| ((a * wa + b * wb) / d) as u8;
    if e0 > e1 {
        [e0, e1, t(6, 1, 7), t(5, 2, 7), t(4, 3, 7), t(3, 4, 7), t(2, 5, 7), t(1, 6, 7)]
    } else {
        [e0, e1, t(4, 1, 5), t(3, 2, 5), t(2, 3, 5), t(1, 4, 5), 0, 255]
    }
}

/// 3-bit indices of 16 texels from the 6 bytes after the two end points.
fn idx3(b: &[u8]) -> impl Fn(usize) -> usize {
    let v = b[..6].iter().rev().fold(0u64, |a, &x| (a << 8) | u64::from(x));
    move |i| ((v >> (3 * i)) & 7) as usize
}

fn blocks(w: u32, h: u32, bytes: usize, data: &[u8], mut f: impl FnMut(&[u8], &mut dyn FnMut(usize, usize, [u8; 4]))) -> Option<Vec<u8>> {
    let (bw, bh) = (w.div_ceil(4) as usize, h.div_ceil(4) as usize);
    if data.len() < bw * bh * bytes {
        return None;
    }
    let mut out = vec![0u8; w as usize * h as usize * 4];
    for by in 0..bh {
        for bx in 0..bw {
            f(&data[(by * bw + bx) * bytes..][..bytes], &mut |i, j, px| {
                let (x, y) = (bx * 4 + i, by * 4 + j);
                if x < w as usize && y < h as usize {
                    out[(y * w as usize + x) * 4..][..4].copy_from_slice(&px);
                }
            });
        }
    }
    Some(out)
}

/// `None` when `data` is shorter than the blocks of a `width` x `height` image or the format is not block-compressed.
pub fn decode(format: PixelFormat, width: u32, height: u32, data: &[u8]) -> Option<Vec<u8>> {
    match format {
        PixelFormat::Bc1 => blocks(width, height, 8, data, |b, put| {
            let c = colours(b, true);
            for k in 0..16 {
                put(k % 4, k / 4, c[usize::from(b[4 + k / 4] >> (2 * (k % 4))) & 3]);
            }
        }),
        PixelFormat::Bc2 => blocks(width, height, 16, data, |b, put| {
            let c = colours(&b[8..], false);
            for k in 0..16 {
                let mut px = c[usize::from(b[8 + 4 + k / 4] >> (2 * (k % 4))) & 3];
                px[3] = ((b[k / 2] >> (4 * (k % 2))) & 15) * 17;
                put(k % 4, k / 4, px);
            }
        }),
        PixelFormat::Bc3 => blocks(width, height, 16, data, |b, put| {
            let (c, a, i) = (colours(&b[8..], false), ramp(b[0], b[1]), idx3(&b[2..]));
            for k in 0..16 {
                let mut px = c[usize::from(b[8 + 4 + k / 4] >> (2 * (k % 4))) & 3];
                px[3] = a[i(k)];
                put(k % 4, k / 4, px);
            }
        }),
        PixelFormat::Bgra8 => None,
    }
}

/// BC5 (two BC4 channels, `ATI2`) to RGBA8 with blue 0 and alpha 255. The game's data has no such texture (`Dds::parse` rejects the FourCC);
/// kept because the web fallback is specified for the three block formats of the D3D9 era.
pub fn decode_bc5(width: u32, height: u32, data: &[u8]) -> Option<Vec<u8>> {
    blocks(width, height, 16, data, |b, put| {
        let (r, g, ir, ig) = (ramp(b[0], b[1]), ramp(b[8], b[9]), idx3(&b[2..]), idx3(&b[10..]));
        for k in 0..16 {
            put(k % 4, k / 4, [r[ir(k)], g[ig(k)], 0, 255]);
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const RED: u16 = 0xf800;
    const BLUE: u16 = 0x001f;

    fn bc1(c0: u16, c1: u16, idx: [u8; 4]) -> Vec<u8> {
        [c0.to_le_bytes().as_slice(), &c1.to_le_bytes(), &idx].concat()
    }

    #[test]
    fn bc1_four_colour_block() {
        // row 0 uses indices 0 1 2 3, the other rows index 0
        let px = decode(PixelFormat::Bc1, 4, 4, &bc1(RED, BLUE, [0b11_10_01_00, 0, 0, 0])).unwrap();
        let at = |x: usize, y: usize| px[(y * 4 + x) * 4..][..4].to_vec();
        assert_eq!(at(0, 0), [255, 0, 0, 255]);
        assert_eq!(at(1, 0), [0, 0, 255, 255]);
        assert_eq!(at(2, 0), [170, 0, 85, 255]);
        assert_eq!(at(3, 0), [85, 0, 170, 255]);
        assert_eq!(at(0, 3), [255, 0, 0, 255]);
    }

    #[test]
    fn bc1_three_colour_block_has_transparent_black() {
        let px = decode(PixelFormat::Bc1, 4, 4, &bc1(BLUE, RED, [0b11_10_01_00, 0, 0, 0])).unwrap();
        assert_eq!(&px[8..12], [127, 0, 127, 255]);
        assert_eq!(&px[12..16], [0, 0, 0, 0]);
    }

    #[test]
    fn bc3_alpha_ramps_and_crop() {
        // 8-value ramp 255..0: index k of texel k, then BC1 colour block all red
        let mut idx = 0u64;
        for k in 0..16 {
            idx |= ((k % 8) as u64) << (3 * k);
        }
        let mut b = vec![255, 0];
        b.extend(&idx.to_le_bytes()[..6]);
        b.extend(bc1(RED, RED, [0; 4]));
        let px = decode(PixelFormat::Bc3, 3, 2, &b).unwrap();
        assert_eq!(px.len(), 3 * 2 * 4);
        let a: Vec<u8> = (0..3).map(|x| px[x * 4 + 3]).collect();
        assert_eq!(a, [255, 0, 218]);
        assert_eq!(&px[..3], [255, 0, 0]);
        // second row is texel 4..6 of the block
        assert_eq!(px[3 * 4 + 3], ramp(255, 0)[4]);
        assert_eq!((ramp(10, 200)[6], ramp(10, 200)[7]), (0, 255));
    }

    #[test]
    fn bc2_explicit_alpha_and_bc5_channels() {
        let mut b = vec![0x21, 0x43, 0, 0, 0, 0, 0, 0];
        b.extend(bc1(RED, BLUE, [0; 4]));
        let px = decode(PixelFormat::Bc2, 4, 4, &b).unwrap();
        assert_eq!([px[3], px[7], px[11]], [17, 34, 51]);
        let mut b = vec![200, 100, 0, 0, 0, 0, 0, 0, 50, 60, 0, 0, 0, 0, 0, 0];
        let px = decode_bc5(4, 4, &b).unwrap();
        assert_eq!(&px[..4], [200, 50, 0, 255]);
        b.truncate(8);
        assert!(decode_bc5(4, 4, &b).is_none());
    }
}
