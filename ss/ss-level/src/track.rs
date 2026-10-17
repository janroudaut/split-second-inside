//! AI track (`Event/RACING/TrackLogic/<sub>/Track.*`, loader 0x49d850; docs/34 section 5).
//!
//! | File | Reader | Content | Decoded |
//! |---|---|---|---|
//! | `.lip` | 0x49d180 opens, the others read | link/node graph of the racing lines | header, nodes, link end nodes; link geometry and the two tail tables are raw |
//! | `.linkorigins` | 0x49f180 | `u32 n, n x f32`: one value per link (distance along the lap, starts at `mStartingOffset` for link 0) | all |
//! | `.checkpoints` | 0x49efc0 | chunked struct list (see `serial`): `Location{Pos, Row0..2}`, `Size`, `AILink`, `NextCP` | one checkpoint per file |
//! | `.logicinfo` | 0x49e7a0 | `mFirstLink mFirstCheckpoint mLapCheckpoint mCircuitLength mStartingOffset mFirstLapLength mSecondLapLength mLapLinkToCPLength StartPositions` | all |
//! | `.nis` | 0x49d490 | route identifiers that powerplays open and close by CRC | all |
//!
//! ```text
//!  .lip   u32 x6 sizes (0x50 node, 0x100 link, 0x34, 0x30, 8, 0x10)   u32 x3 counts (nodes, links, sections)   u32 [?]
//!         +0x28  nodes   x 0x50:  f32 x3 tangent | f32 x3 position | u32 0 | u32 in_links[4] | u32 out_links[4] |
//!                                 f32 ? | u8 n_in, u8 n_out, u16 0 | u32 own index | u32 0 | f32 ?
//!         then   links x 0x100:   u32 end node, then 63 words (two vec4 near the start, the rest [?])
//!         then   links x 0x34:    13 words [?]        then  sections x 0x30  [?]        then 1,408 bytes of float tables [?]
//!  .nis   u8 'i' (0x69)  u8 count  count x { u16 id, name NUL-terminated, u8 flag }
//! ```
//! The start node of a link is the node whose `out_links` holds it.
use crate::names::crc32;
use crate::read::{count, err, Reader, Result};
use crate::serial::{self, Chunk};

#[derive(Debug, Clone, PartialEq)]
pub struct Route {
    pub id: u16,
    pub name: String,
    pub flag: bool,
}

impl Route {
    /// The CRC that powerplay `Route` parameters carry.
    pub fn crc(&self) -> u32 {
        crc32(self.name.as_bytes())
    }
}

pub fn parse_nis(d: &[u8]) -> Result<Vec<Route>> {
    let mut r = Reader::new(d);
    if r.bytes(1)? != b"i" {
        return err("not a route identifier file", 0);
    }
    let n = r.bytes(1)?[0] as usize;
    let mut out = Vec::with_capacity(n);
    for _ in 0..n {
        let b = r.bytes(2)?;
        let id = u16::from_le_bytes([b[0], b[1]]);
        let name = r.cstr()?;
        out.push(Route { id, name, flag: r.bytes(1)?[0] != 0 });
    }
    if !r.done() {
        return err("trailing bytes after the routes", r.at);
    }
    Ok(out)
}

pub fn parse_link_origins(d: &[u8]) -> Result<Vec<f32>> {
    let mut r = Reader::new(d);
    let n = r.u32()?;
    let n = count(&r, n, 4)?;
    let v = (0..n).map(|_| r.f32()).collect::<Result<Vec<_>>>()?;
    if !r.done() {
        return err("trailing bytes after the link origins", r.at);
    }
    Ok(v)
}

#[derive(Debug, Clone, PartialEq)]
pub struct LogicInfo {
    pub first_link: u32,
    pub first_checkpoint: u32,
    pub lap_checkpoint: u32,
    pub circuit_length: f32,
    pub starting_offset: f32,
    pub first_lap_length: f32,
    pub second_lap_length: f32,
    pub lap_link_to_cp_length: f32,
    /// Number of `StartPositions` entries (0 in all shipped files: the grid is in `.entities`).
    pub start_positions: u32,
}

pub fn parse_logic_info(d: &[u8]) -> Result<LogicInfo> {
    let root = serial::parse(d)?;
    let w = |n: &str| root.word_after(crc32(n.as_bytes())).ok_or(crate::read::Error { what: "missing logic info field", at: 0 });
    let f = |n: &str| w(n).map(f32::from_bits);
    Ok(LogicInfo {
        first_link: w("mFirstLink")?,
        first_checkpoint: w("mFirstCheckpoint")?,
        lap_checkpoint: w("mLapCheckpoint")?,
        circuit_length: f("mCircuitLength")?,
        starting_offset: f("mStartingOffset")?,
        first_lap_length: f("mFirstLapLength")?,
        second_lap_length: f("mSecondLapLength")?,
        lap_link_to_cp_length: f("mLapLinkToCPLength")?,
        start_positions: w("StartPositions")?,
    })
}

#[derive(Debug, Clone, PartialEq)]
pub struct Checkpoint {
    pub position: [f32; 3],
    /// `Row0..Row2` of the orientation.
    pub rows: [[f32; 3]; 3],
    pub size: [f32; 3],
    /// `AILink`: link index and fraction along it.
    pub link: u32,
    pub hit_fraction: f32,
    /// `NextCP`: index of the next checkpoint and its link.
    pub next_checkpoint: u32,
    pub next_link: u32,
}

fn vec3(c: &Chunk) -> Option<[f32; 3]> {
    let g = |k: &str| c.word_after(crc32(k.as_bytes())).map(f32::from_bits);
    Some([g("X")?, g("Y")?, g("Z")?])
}

fn find_deep<'a>(c: &'a Chunk, key: u32) -> Option<&'a Chunk> {
    c.find(key).or_else(|| c.chunks().find_map(|s| find_deep(s, key)))
}

/// The checkpoint list of a file. Every shipped file holds exactly one (the lap checkpoint at the start line).
pub fn parse_checkpoints(d: &[u8]) -> Result<Vec<Checkpoint>> {
    let root = serial::parse(d)?;
    let bad = |what| crate::read::Error { what, at: 0 };
    let key = |n: &str| crc32(n.as_bytes());
    let loc = find_deep(&root, key("Location")).ok_or(bad("no Location"))?;
    let pos = find_deep(loc, key("Pos")).and_then(vec3).ok_or(bad("no Pos"))?;
    let mut rows = [[0f32; 3]; 3];
    for (i, row) in rows.iter_mut().enumerate() {
        *row = find_deep(loc, key(&format!("Row{i}"))).and_then(vec3).ok_or(bad("no Row"))?;
    }
    let size = find_deep(&root, key("Size")).and_then(vec3).ok_or(bad("no Size"))?;
    let ail = find_deep(&root, key("AILink")).ok_or(bad("no AILink"))?;
    let next = find_deep(&root, key("NextCP")).ok_or(bad("no NextCP"))?;
    Ok(vec![Checkpoint {
        position: pos,
        rows,
        size,
        link: ail.word_after(key("mLinkIndex")).ok_or(bad("no mLinkIndex"))?,
        hit_fraction: ail.word_after(key("mHitFraction")).map(f32::from_bits).ok_or(bad("no mHitFraction"))?,
        next_checkpoint: next.word_after(key("mpCheckpoint")).ok_or(bad("no mpCheckpoint"))?,
        next_link: next.word_after(key("mLinkIndex")).ok_or(bad("no NextCP link"))?,
    }])
}

#[derive(Debug, Clone, PartialEq)]
pub struct Node {
    pub tangent: [f32; 3],
    pub position: [f32; 3],
    pub in_links: Vec<u32>,
    pub out_links: Vec<u32>,
    pub index: u32,
    /// Words 15 and 19 of the record, still unnamed.
    pub f15: f32,
    pub f19: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Link {
    /// Node at the end of the link.
    pub end_node: u32,
    /// Words 1..63 of the 256-byte record.
    pub raw: Vec<u32>,
    /// The two vec4 at words 1..8 (points with w = 1.0).
    pub points: [[f32; 4]; 2],
}

#[derive(Debug, Clone, PartialEq)]
pub struct Lip {
    pub sizes: [u32; 6],
    pub nodes: Vec<Node>,
    pub links: Vec<Link>,
    pub section_count: u32,
    /// Header word 9: 0 in docks A, nonzero elsewhere [?].
    pub word9: u32,
    /// Per-link table of 13 words each (0x34 bytes).
    pub link_table: Vec<[u32; 13]>,
    /// Bytes after the link table: sections (0x30 each) and the float tables.
    pub tail_bytes: usize,
}

impl Lip {
    /// Start node of every link (the node listing it in `out_links`); `None` for a link no node lists.
    pub fn start_nodes(&self) -> Vec<Option<u32>> {
        let mut v = vec![None; self.links.len()];
        for (i, n) in self.nodes.iter().enumerate() {
            for &l in &n.out_links {
                if let Some(s) = v.get_mut(l as usize) {
                    *s = Some(i as u32);
                }
            }
        }
        v
    }
}

pub fn parse_lip(d: &[u8]) -> Result<Lip> {
    let mut r = Reader::new(d);
    let mut sizes = [0u32; 6];
    for s in &mut sizes {
        *s = r.u32()?;
    }
    if sizes != [0x50, 0x100, 0x34, 0x30, 8, 0x10] {
        return err("unexpected record sizes", 0);
    }
    let (nn, nl, ns, word9) = (r.u32()?, r.u32()?, r.u32()?, r.u32()?);
    let nn = count(&r, nn, 0x50)?;
    let mut nodes = Vec::with_capacity(nn);
    for _ in 0..nn {
        let w: Vec<u32> = (0..20).map(|_| r.u32()).collect::<Result<_>>()?;
        let fl = |i: usize| f32::from_bits(w[i]);
        let (n_in, n_out) = ((w[16] & 0xff) as usize, (w[16] >> 8 & 0xff) as usize);
        if n_in > 4 || n_out > 4 {
            return err("node link count above 4", r.at);
        }
        nodes.push(Node {
            tangent: [fl(0), fl(1), fl(2)],
            position: [fl(3), fl(4), fl(5)],
            in_links: w[7..7 + n_in].to_vec(),
            out_links: w[11..11 + n_out].to_vec(),
            index: w[17],
            f15: fl(15),
            f19: fl(19),
        });
    }
    let nl = count(&r, nl, 0x100)?;
    let mut links = Vec::with_capacity(nl);
    for _ in 0..nl {
        let w: Vec<u32> = (0..64).map(|_| r.u32()).collect::<Result<_>>()?;
        let fl = |i: usize| f32::from_bits(w[i]);
        links.push(Link { end_node: w[0], points: [[fl(1), fl(2), fl(3), fl(4)], [fl(5), fl(6), fl(7), fl(8)]], raw: w[1..].to_vec() });
    }
    let mut link_table = Vec::with_capacity(nl);
    for _ in 0..nl {
        let mut t = [0u32; 13];
        for x in &mut t {
            *x = r.u32()?;
        }
        link_table.push(t);
    }
    Ok(Lip { sizes, nodes, links, section_count: ns, word9, link_table, tail_bytes: d.len() - r.at })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nis_roundtrip() {
        let mut d = vec![b'i', 2];
        d.extend([5, 0]);
        d.extend(b"AB-1\0");
        d.push(1);
        d.extend([7, 0, 0, 0]);
        let r = parse_nis(&d).unwrap();
        assert_eq!((r[0].id, r[0].name.as_str(), r[0].flag, r[1].name.as_str()), (5, "AB-1", true, ""));
        assert_eq!(r[0].crc(), crc32(b"AB-1"));
        for n in 0..d.len() {
            assert!(parse_nis(&d[..n]).is_err());
        }
    }

    #[test]
    fn origins() {
        let mut d = 2u32.to_le_bytes().to_vec();
        d.extend(1.5f32.to_le_bytes());
        d.extend(2.5f32.to_le_bytes());
        assert_eq!(parse_link_origins(&d).unwrap(), vec![1.5, 2.5]);
        assert!(parse_link_origins(&d[..11]).is_err());
    }

    #[test]
    fn lip_header_is_checked() {
        assert!(parse_lip(&[0; 64]).is_err());
        assert!(parse_lip(&[]).is_err());
    }
}
