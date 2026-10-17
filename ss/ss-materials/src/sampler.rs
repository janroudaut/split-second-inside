//! Sampler states of an IRDS sampler (docs/33 section 5).
//!
//! The eight pairs are always keys `0 1 2 4 5 6 7 9` in this order: `D3DSAMP_*` minus one, matching the order in which
//! the exe's apply routine `0x516a80` calls `SetSamplerState`.

use crate::irds::Sampler;

const KEYS: [u32; 8] = [0, 1, 2, 4, 5, 6, 7, 9];

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SamplerStates {
    /// U, V, W. Raw values 0 and 2 occur; `D3DTADDRESS` is taken as raw + 1 (wrap, clamp) **[inf]**.
    pub address: [u32; 3],
    /// `D3DTEXF_*`: 2 linear, 3 anisotropic (the exe maps a magnification filter of 3 to 2).
    pub mag_filter: u32,
    pub min_filter: u32,
    pub mip_filter: u32,
    pub lod_bias: f32,
    pub max_anisotropy: u32,
}

impl SamplerStates {
    pub fn of(s: &Sampler) -> Option<SamplerStates> {
        if s.states.iter().map(|p| p.0).ne(KEYS) {
            return None;
        }
        let v = |i: usize| s.states[i].1;
        Some(SamplerStates {
            address: [v(0), v(1), v(2)],
            mag_filter: v(3),
            min_filter: v(4),
            mip_filter: v(5),
            lod_bias: f32::from_bits(v(6)),
            max_anisotropy: v(7),
        })
    }
}
