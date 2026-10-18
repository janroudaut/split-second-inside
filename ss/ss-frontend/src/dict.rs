//! `DICT` string tables of `resident.ark` (one per language, `ssversion.ini` `[LOCALISATION] LANG`).
//!
//! ```text
//! +0x00 "DICT" | u32 8192 | u32 seed | u32 19 | u32 n | then n + 1 slots of 12 bytes from +0x14 | NUL | string pool
//! slot  u32 hash | u32 off | u32 0          hash = lookup2(lower-case key, seed); an empty slot has off 0
//! value file position = (position of the slot's `off` field) + off + 1 = 0x19 + 12 * slot + off
//! ```
use std::collections::HashMap;

const MAGIC: &[u8; 4] = b"DICT";
const SLOTS_AT: usize = 0x14;

fn mix(a: &mut u32, b: &mut u32, c: &mut u32) {
    *a = a.wrapping_sub(*b).wrapping_sub(*c) ^ (*c >> 13);
    *b = b.wrapping_sub(*c).wrapping_sub(*a) ^ (*a << 8);
    *c = c.wrapping_sub(*a).wrapping_sub(*b) ^ (*b >> 13);
    *a = a.wrapping_sub(*b).wrapping_sub(*c) ^ (*c >> 12);
    *b = b.wrapping_sub(*c).wrapping_sub(*a) ^ (*a << 16);
    *c = c.wrapping_sub(*a).wrapping_sub(*b) ^ (*b >> 5);
    *a = a.wrapping_sub(*b).wrapping_sub(*c) ^ (*c >> 3);
    *b = b.wrapping_sub(*c).wrapping_sub(*a) ^ (*a << 10);
    *c = c.wrapping_sub(*a).wrapping_sub(*b) ^ (*b >> 15);
}

/// Bob Jenkins' `lookup2` (exe `0xa180b0`).
pub fn lookup2(key: &[u8], seed: u32) -> u32 {
    let (mut a, mut b, mut c) = (0x9e37_79b9u32, 0x9e37_79b9u32, seed);
    let w = |s: &[u8]| s.iter().rev().fold(0u32, |v, &x| v << 8 | u32::from(x));
    let mut k = key;
    while k.len() >= 12 {
        a = a.wrapping_add(w(&k[0..4]));
        b = b.wrapping_add(w(&k[4..8]));
        c = c.wrapping_add(w(&k[8..12]));
        mix(&mut a, &mut b, &mut c);
        k = &k[12..];
    }
    c = c.wrapping_add(key.len() as u32);
    a = a.wrapping_add(w(&k[..k.len().min(4)]));
    if k.len() > 4 {
        b = b.wrapping_add(w(&k[4..k.len().min(8)]));
    }
    if k.len() > 8 {
        c = c.wrapping_add(w(&k[8..]) << 8);
    }
    mix(&mut a, &mut b, &mut c);
    c
}

#[derive(Debug, Clone)]
pub struct Dict {
    data: Vec<u8>,
    seed: u32,
    /// hash to value position in `data`
    slots: HashMap<u32, usize>,
}

impl Dict {
    pub fn parse(data: Vec<u8>) -> Option<Dict> {
        if data.get(..4)? != MAGIC {
            return None;
        }
        let u = |o: usize| data.get(o..o + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
        let (seed, n) = (u(8)?, u(0x10)? as usize);
        let mut slots = HashMap::with_capacity(n);
        for i in 0..=n {
            let at = SLOTS_AT + 12 * i;
            let (h, off) = (u(at)?, u(at + 4)? as usize);
            if off != 0 {
                let pos = at + 4 + off + 1;
                if pos >= data.len() {
                    return None;
                }
                slots.insert(h, pos);
            }
        }
        Some(Dict { data, seed, slots })
    }

    pub fn len(&self) -> usize {
        self.slots.len()
    }

    pub fn is_empty(&self) -> bool {
        self.slots.is_empty()
    }

    /// Value of `key` (case-insensitive); `None` when absent or empty.
    pub fn get(&self, key: &str) -> Option<&str> {
        let pos = *self.slots.get(&lookup2(key.to_ascii_lowercase().as_bytes(), self.seed))?;
        let end = pos + self.data[pos..].iter().position(|&b| b == 0)?;
        std::str::from_utf8(&self.data[pos..end]).ok().filter(|s| !s.is_empty())
    }

    /// What the exe shows: the value, else the key itself (`0xa15bf0` copies the key when the lookup fails).
    pub fn text<'a>(&'a self, key: &'a str) -> &'a str {
        self.get(key).unwrap_or(key)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn build(entries: &[(&str, &str)]) -> Vec<u8> {
        let seed = 0xf5e9_b889u32;
        let n = entries.len() + 3;
        let mut d = Vec::new();
        d.extend(MAGIC);
        d.extend(8192u32.to_le_bytes());
        d.extend(seed.to_le_bytes());
        d.extend(19u32.to_le_bytes());
        d.extend((n as u32).to_le_bytes());
        d.resize(SLOTS_AT + 12 * (n + 1), 0);
        d.push(0);
        for (i, (k, v)) in entries.iter().enumerate() {
            let slot = i + 1;
            let at = SLOTS_AT + 12 * slot;
            let pos = d.len();
            d.extend(v.as_bytes());
            d.push(0);
            d[at..at + 4].copy_from_slice(&lookup2(k.as_bytes(), seed).to_le_bytes());
            d[at + 4..at + 8].copy_from_slice(&((pos - at - 5) as u32).to_le_bytes());
        }
        d
    }

    #[test]
    fn lookup_is_case_insensitive_and_falls_back_to_the_key() {
        let d = Dict::parse(build(&[("text_back", "RETOUR"), ("text_select", "SÉLECT.")])).unwrap();
        assert_eq!(d.get("TEXT_BACK"), Some("RETOUR"));
        assert_eq!(d.text("TEXT_SELECT"), "SÉLECT.");
        assert_eq!(d.text("TEXT_NOPE"), "TEXT_NOPE");
        assert_eq!(d.len(), 2);
    }

    #[test]
    fn lookup2_known_value() {
        // text_music_volume in the shipped tables: slot hash 0x45119680 with seed 0xf5e9b889.
        assert_eq!(lookup2(b"text_music_volume", 0xf5e9_b889), 0x4511_9680);
    }

    #[test]
    fn rejects_bad_magic() {
        assert!(Dict::parse(vec![0; 64]).is_none());
    }
}
