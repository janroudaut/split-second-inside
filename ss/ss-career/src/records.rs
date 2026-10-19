//! Local leaderboard cache of the original (`TrackRecords`, docs/49 section 5c): the best score per leaderboard of
//! `ui/network/leaderboard_def.xml`, kept by the profile in 100 slots of two 64-bit values (`LH<n>` the name hash, `RS<n>` the score).
//! Mirrors `0x795b60` (update), `0x795990` / `0x7959f0` (find, first free), `0x530450` (hash) and the key built by `0x802870`.
use crate::bin::{self, Item, Tree};
use crate::hash::{crc, node};
use crate::leaf::{kinds, scan, Kind};
use std::collections::HashMap;

pub const SLOTS: usize = 100;
/// `0x5f5e100`: a time-based score is this minus the time in hundredths of a second, so that a larger score is always better.
pub const TIME_BASE: u64 = 100_000_000;

/// `0x530450` with its second argument 0: `h = h * 31 + (signed char)c` over the bytes, 31-bit.
pub fn key_hash(s: &str) -> u32 {
    s.bytes().fold(0u32, |h, b| h.wrapping_mul(31).wrapping_add(b as i8 as i32 as u32)) & 0x7FFF_FFFF
}

/// Score of a time-based mode from the race time in hundredths of a second (wrapping, as the 64-bit subtraction of `0x802870`).
pub fn time_score(hundredths: u64) -> u64 {
    TIME_BASE.wrapping_sub(hundredths)
}

/// Score of a points mode: the 32-bit integer sign-extended.
pub fn points_score(points: i32) -> u64 {
    points as i64 as u64
}

/// Game modes whose score is a time (`0x485c30` formats these four as `%.2d:%.2d.%.2d`, the others as thousands-grouped integers).
pub fn is_time_mode(mode: &str) -> bool {
    ["QUICKRACE", "TIMETRIAL", "ELIMINATION", "HELICOPTERREVENGE"].iter().any(|m| m.eq_ignore_ascii_case(mode))
}

/// `%.2d:%.2d.%.2d` of `0x485c30` for a time-based score.
pub fn format_time(score: u64) -> String {
    let t = TIME_BASE.wrapping_sub(score);
    format!("{:02}:{:02}.{:02}", t / 6000, t / 100 % 60, t % 100)
}

/// The leaderboard names of `leaderboard_def.xml`, in file order (the loader `0x789370` keeps at most 100).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Boards(pub Vec<String>);

impl Boards {
    /// Commented-out definitions are ignored. The platform filter of the loader is not applied: every entry of the file says `ALL` **[inf]**.
    pub fn parse(xml: &str) -> Boards {
        let mut plain = String::with_capacity(xml.len());
        let mut rest = xml;
        while let Some(i) = rest.find("<!--") {
            plain += &rest[..i];
            rest = rest[i..].find("-->").map_or("", |j| &rest[i + j + 3..]);
        }
        plain += rest;
        let names = plain.split("<Leaderboard ").skip(1).filter_map(|t| t.split_once("Name=\"")?.1.split('"').next().map(str::to_string));
        Boards(names.take(SLOTS).collect())
    }

    /// `0x788b00`: the definition whose name matches, case-insensitively over the first 64 characters.
    pub fn find(&self, name: &str) -> Option<&str> {
        let cut = |s: &str| s.chars().take(64).flat_map(char::to_uppercase).collect::<String>();
        let n = cut(name);
        self.0.iter().map(String::as_str).find(|b| cut(b) == n)
    }
}

/// `<track>_<subtrack>_<mode>` in upper case (`0x802870`: `%s_%s_%s` of the folder, the subtrack and the mode file name, `.PARAMS` cut off).
pub fn board_name(track: &str, subtrack: &str, mode: &str) -> String {
    format!("{track}_{subtrack}_{mode}").to_uppercase()
}

/// The 100 slots as stored: `(LH, RS)`. A slot is free when `RS` and the low half of `LH` are zero (the test of the loader `0x419f30`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Records {
    pub slots: Vec<(u64, u64)>,
}

impl Default for Records {
    fn default() -> Self {
        Records { slots: vec![(0, 0); SLOTS] }
    }
}

fn free(s: &(u64, u64)) -> bool {
    s.1 == 0 && s.0 as u32 == 0
}

impl Records {
    pub fn used(&self) -> usize {
        self.slots.iter().filter(|s| !free(s)).count()
    }

    fn find(&self, hash: u32) -> Option<usize> {
        self.slots.iter().position(|s| !free(s) && s.0 as u32 == hash)
    }

    /// `0x795b60`. A zero score, a name missing from the definitions, or a full table store nothing. Otherwise the slot of the board (else the
    /// first free one) takes the hash and keeps the larger score; only a strictly greater score replaces. Returns the slot touched.
    pub fn update(&mut self, boards: &Boards, name: &str, score: u64) -> Option<usize> {
        if score == 0 {
            return None;
        }
        let hash = key_hash(boards.find(name)?);
        let slot = self.find(hash).or_else(|| self.slots.iter().position(free))?;
        let s = &mut self.slots[slot];
        s.0 = s.0 & !0xFFFF_FFFF | hash as u64;
        if s.1 < score {
            s.1 = score;
        }
        Some(slot)
    }

    /// `0x795db0` / `0x795e10`: the stored score of a board, if one was ever recorded.
    pub fn best(&self, boards: &Boards, name: &str) -> Option<u64> {
        let hash = key_hash(boards.find(name)?);
        self.find(hash).map(|i| self.slots[i].1)
    }

    /// What the serialiser `0x419dc0` writes: free slots as zeros.
    pub fn saved(&self) -> Vec<(u64, u64)> {
        self.slots.iter().map(|s| if free(s) { (0, 0) } else { *s }).collect()
    }
}

fn pair(f: &crate::leaf::Fields, i: usize) -> (u64, u64) {
    let get = |p: &str| match f.get(&format!("{p}{i}")) {
        Some(crate::leaf::Value::Bytes(b)) if b.len() == 8 => u64::from_le_bytes(b[..].try_into().unwrap()),
        _ => 0,
    };
    (get("LH"), get("RS"))
}

/// Reads the slots of a `TrackRecords` node's fields.
pub fn from_fields(f: &crate::leaf::Fields) -> Records {
    Records { slots: (0..SLOTS).map(|i| pair(f, i)).collect() }
}

/// Rewrites the `LH<n>` / `RS<n>` values of the `TrackRecords` node of an original save (file bytes in, file bytes out), keeping every other
/// byte and the field order. Free slots are written as zeros. For tests and tools on a COPY of the save: the port never writes the real file.
pub fn export(raw: &[u8], rec: &Records) -> Result<Vec<u8>, bin::Error> {
    let mut tree = Tree::parse(&bin::scramble(raw))?;
    let k = kinds();
    let mut want: HashMap<u32, [u8; 8]> = HashMap::new();
    for (i, (lh, rs)) in rec.saved().into_iter().enumerate() {
        want.insert(crc(&format!("LH{i}")), lh.to_le_bytes());
        want.insert(crc(&format!("RS{i}")), rs.to_le_bytes());
    }
    fn walk(items: &mut [Item], target: u32, k: &HashMap<u32, Kind>, want: &HashMap<u32, [u8; 8]>) {
        for it in items {
            if let Item::Node(n) = it {
                if n.name == target {
                    for l in n.items.iter_mut() {
                        if let Item::Leaf(b) = l {
                            let (fields, _) = scan(b, &|h| k.get(&h).copied());
                            for f in fields {
                                if let Some(v) = want.get(&f.hash) {
                                    b[f.at..f.end].copy_from_slice(v);
                                }
                            }
                        }
                    }
                }
                walk(&mut n.items, target, k, want);
            }
        }
    }
    walk(&mut tree.items, node("TrackRecords"), &k, &want);
    Ok(bin::scramble(&tree.encode()))
}

#[cfg(test)]
mod tests {
    use super::*;

    const XML: &str = "<Leaderboards><!-- <Leaderboard Name=\"OLD_ONE\" /> --><Leaderboard Name=\"DOCKS_A_QUICKRACE\" Type=\"BEST\"><Column/></Leaderboard><Leaderboard Name=\"DOCKS_A_TIMETRIAL\"/></Leaderboards>";

    fn boards() -> Boards {
        Boards::parse(XML)
    }

    #[test]
    fn hash_is_the_31_polynomial() {
        assert_eq!(key_hash("AB"), 0x821);
        assert_eq!(key_hash(""), 0);
        assert_eq!(key_hash("DOCKS_A_QUICKRACE"), 0x51F0_EA61);
    }

    #[test]
    fn definitions_skip_comments_and_match_any_case() {
        let b = boards();
        assert_eq!(b.0, ["DOCKS_A_QUICKRACE", "DOCKS_A_TIMETRIAL"]);
        assert_eq!(b.find("docks_a_timetrial"), Some("DOCKS_A_TIMETRIAL"));
        assert_eq!(b.find("OLD_ONE"), None);
        assert_eq!(board_name("docks", "A", "QuickRace"), "DOCKS_A_QUICKRACE");
    }

    #[test]
    fn only_a_strictly_greater_score_replaces() {
        let (b, mut r) = (boards(), Records::default());
        assert_eq!(r.update(&b, "DOCKS_A_QUICKRACE", time_score(9_000)), Some(0));
        assert_eq!(r.best(&b, "DOCKS_A_QUICKRACE"), Some(99_991_000));
        r.update(&b, "DOCKS_A_QUICKRACE", time_score(9_500));
        r.update(&b, "DOCKS_A_QUICKRACE", time_score(9_000));
        assert_eq!(r.best(&b, "DOCKS_A_QUICKRACE"), Some(99_991_000));
        r.update(&b, "DOCKS_A_QUICKRACE", time_score(8_999));
        assert_eq!(format_time(r.best(&b, "DOCKS_A_QUICKRACE").unwrap()), "01:29.99");
        assert_eq!(r.update(&b, "DOCKS_A_TIMETRIAL", 5), Some(1));
    }

    #[test]
    fn zero_unknown_and_full_tables_store_nothing() {
        let (b, mut r) = (boards(), Records::default());
        assert_eq!((r.update(&b, "DOCKS_A_QUICKRACE", 0), r.update(&b, "NOPE", 5)), (None, None));
        assert_eq!(r.used(), 0);
        r.slots = (0..SLOTS).map(|i| (0x100 + i as u64, 1)).collect();
        assert_eq!(r.update(&b, "DOCKS_A_QUICKRACE", 5), None);
        assert_eq!(r.slots[0], (0x100, 1));
    }

    #[test]
    fn a_new_board_takes_the_first_free_slot_and_keeps_the_high_half() {
        let (b, mut r) = (boards(), Records::default());
        r.slots[0] = (key_hash("OTHER") as u64, 7);
        r.slots[1] = (0xAB << 32 | key_hash("DOCKS_A_TIMETRIAL") as u64, 9);
        assert_eq!(r.update(&b, "DOCKS_A_QUICKRACE", 3), Some(2));
        assert_eq!(r.update(&b, "DOCKS_A_TIMETRIAL", 10), Some(1));
        assert_eq!(r.slots[1], (0xAB << 32 | key_hash("DOCKS_A_TIMETRIAL") as u64, 10));
    }

    #[test]
    fn negative_points_sign_extend() {
        assert_eq!(points_score(-1), u64::MAX);
        assert_eq!(points_score(4000), 4000);
        assert!(is_time_mode("quickrace") && !is_time_mode("Nemesis"));
    }
}
