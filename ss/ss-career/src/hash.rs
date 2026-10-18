//! The name hash of the exe's serialiser: reflected CRC-32 (table at `0xbc53d8`), seed `0xffffffff`, no final xor.

/// Hash of a field name as written.
pub fn crc(s: &str) -> u32 {
    let mut c = 0xFFFF_FFFFu32;
    for b in s.chars().map(|ch| if (ch as u32) < 256 { ch as u32 as u8 } else { b'?' }) {
        c ^= b as u32;
        for _ in 0..8 {
            c = (c >> 1) ^ (0xEDB8_8320 & 0u32.wrapping_sub(c & 1));
        }
    }
    c
}

/// Hash of a node name: `0xa3a430` maps ` :(),.<>` to `_` first.
pub fn node(s: &str) -> u32 {
    let t: String = s.chars().map(|c| if " :(),.<>".contains(c) { '_' } else { c }).collect();
    crc(&t)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_of_the_sample_file() {
        assert_eq!(crc("FileVersion"), 0x48E6_5B4B);
        assert_eq!(crc("Version"), 0x8F5E_15A0);
        assert_eq!(crc("SeasonMode"), 0x507F_4790);
        assert_eq!(crc("reminder0"), 0x7DB8_5601);
        assert_eq!(node("a b"), crc("a_b"));
    }
}
