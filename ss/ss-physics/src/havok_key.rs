//! The entry gate of the solver, `0x6e29b0(kind)`: Havok's licence key check (docs/25 section 17). It compares a hash of the key text with the key word, product by product; a key
//! with bit 31 set is an expiry time instead and reads the clock. The shipped key is the first kind: the gate never reads the clock. Pure: the clock is a parameter and the
//! messages the exe raises are only counted. Replayed by `specs/data/vehicle-golden-havok-key.tsv`; the solver path of the crate does not call it (it would answer `true`).

/// The table at `0xbfdd7c`: one word per product class.
pub const PRODUCTS: [u32; 12] = [0x72e6ef51, 0x6e453245, 0x176af579, 0x3641e1ef, 0x159a9fb2, 0x4f2a6a81, 0x4caea74a, 0xe227fec2, 0x89c57fec, 0x32749123, 0x563a5b70, 0x32269fe2];

/// The window of an expiry key: it is valid for the 34,000,000 seconds (`0x209a5ad`) before its date.
const WINDOW: i32 = 0x209a5ad;

#[derive(Debug, PartialEq, Eq)]
pub struct Gate {
    pub ok: bool,
    /// Calls of the error reporter `0x669950`.
    pub reports: u32,
    /// Calls of the clock.
    pub clock_reads: u32,
}

fn find(s: &[u8], c: u8) -> Option<usize> {
    s.iter().position(|&b| b == c)
}

/// `0x75bf40`-free model of the gate: `key` is the text at `0xbca558` (up to its NUL), `word` the word at `0xbca570`, `kind` the argument, `now` the clock.
pub fn gate(key: &[u8], word: u32, kind: u32, now: i32) -> Gate {
    let key = &key[..find(key, 0).unwrap_or(key.len())];
    let mut g = Gate { ok: false, reports: 0, clock_reads: 0 };
    let finish = |g: &mut Gate, p: usize| {
        if (kind == 1 || kind == 2) && (6..=9).contains(&p) {
            g.reports += 1;
            g.ok = false;
        } else if kind == 4 || p < 10 {
            g.ok = true;
        } else {
            g.reports += 1;
            g.ok = false;
        }
    };
    for (p, &product) in PRODUCTS.iter().enumerate() {
        let Some(i1) = find(key, b'.') else { break };
        if key[i1..].windows(5).any(|w| w == b"Prime") && (kind == 1 || kind == 2) {
            g.reports += 1;
        }
        let Some(i2) = find(&key[i1 + 1..], b'.') else { break };
        let tail = &key[i1 + 1 + i2 + 1..];
        if word >> 31 != 0 {
            let expiry = ((word & 0x7fff_ffff) ^ product) as i32;
            g.clock_reads += 1;
            if expiry <= now || expiry.wrapping_sub(now) >= WINDOW {
                continue;
            }
            finish(&mut g, p);
            return g;
        }
        let mut h = 0u32;
        if !tail.is_empty() {
            for &c in tail[1..].iter().chain(&[0u8]) {
                h = h.wrapping_mul(23).wrapping_add(c as i8 as i32 as u32);
            }
        }
        if (h ^ product) & 0x7fff_ffff == word {
            finish(&mut g, p);
            return g;
        }
    }
    g.reports += 1;
    g
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::island::golden::parse;

    #[test]
    fn gate_replays_the_executable() {
        let text = include_str!("../../../specs/data/vehicle-golden-havok-key.tsv");
        let mut bad = 0;
        for (n, l) in text.lines().enumerate() {
            let (i, o) = parse(l);
            let key: Vec<u8> = (0..6).flat_map(|k| i[&format!("ikey.{k}")].to_le_bytes()).collect();
            let g = gate(&key, i["iword"], i["imode.0"], i["imode.1"] as i32);
            let want = (o["ok"] != 0, o["nrep"], o["ntime"]);
            if (g.ok, g.reports, g.clock_reads) != want {
                bad += 1;
                eprintln!("row {n}: got {g:?} want {want:?}");
            }
        }
        assert_eq!(bad, 0);
        let shipped = gate(b"CLIENT.PhAn.BlackRockSS", 0x5ede4f83, 0, 0);
        assert_eq!(shipped, Gate { ok: true, reports: 0, clock_reads: 0 });
    }
}
