//! Pass keys: CRC-32 of the lower-case pass name, no final inversion (`0xa37720`, docs/17 section 5.6).

pub fn crc32(s: &[u8]) -> u32 {
    let mut c = !0u32;
    for &b in s {
        c ^= u32::from(b);
        for _ in 0..8 {
            c = if c & 1 != 0 { (c >> 1) ^ 0xedb8_8320 } else { c >> 1 };
        }
    }
    c
}

pub fn pass_key(name: &str) -> u32 {
    crc32(name.as_bytes())
}

/// Passes of the exe: 15 registrars (`0x7a0ce0..0x7a1658`), three more literals, and `alpha_motion` found by search only.
pub const PASSES: [&str; 24] = [
    "opaque",
    "alphatest",
    "shadow_opaque",
    "shadow_alphatest",
    "corona",
    "decal_alphablend",
    "pre_zed",
    "opaque_far",
    "opaquebackdrop",
    "unlit",
    "decal_alphatest",
    "alpha",
    "default",
    "posh_alpha",
    "alphatest_reflection",
    "opaque_reflection",
    "skydome",
    "ss_water",
    "alpha_motion",
    "lightprepass",
    "decal_add",
    "decal_mul",
    "shadow_opaque_unoptimised",
    "shadow_alphatest_unoptimised",
];

pub fn pass_name(key: u32) -> Option<&'static str> {
    PASSES.iter().copied().find(|n| pass_key(n) == key)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_of_the_19_passes_used_by_models() {
        let used = [
            (0xf774_8979, "opaque"),
            (0x800c_69b3, "alphatest"),
            (0xd926_c6b4, "shadow_opaque"),
            (0xebff_0f9c, "shadow_alphatest"),
            (0x9849_30d9, "corona"),
            (0x5426_fba6, "decal_alphablend"),
            (0x019e_6c8c, "pre_zed"),
            (0x8d80_f6c4, "opaque_far"),
            (0x4aea_e701, "opaquebackdrop"),
            (0x718c_b0e2, "unlit"),
            (0x63f5_f0f3, "decal_alphatest"),
            (0x2f1f_c695, "alpha"),
            (0x1ca1_ff20, "default"),
            (0x187a_bcc0, "posh_alpha"),
            (0x6697_19d0, "alphatest_reflection"),
            (0xff9d_9911, "opaque_reflection"),
            (0x33a6_fb64, "skydome"),
            (0xa54b_25b6, "ss_water"),
            (0xf101_821c, "alpha_motion"),
        ];
        for (k, n) in used {
            assert_eq!(pass_key(n), k, "{n}");
            assert_eq!(pass_name(k), Some(n));
        }
        assert_eq!(pass_key("error"), 0xa222_438e);
    }
}
