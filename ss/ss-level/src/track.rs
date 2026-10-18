//! AI track (`Event/RACING/TrackLogic/<sub>/Track.*`, loader 0x49d850; docs/34 section 5).
//!
//! | File | Reader | Content | Decoded |
//! |---|---|---|---|
//! | `.lip` | 0x49d180 opens, the others read | link/node graph of the racing lines | all (nodes, links with planes and lengths, sections, the three extras; a few extra words are unnamed) |
//! | `.linkorigins` | 0x49f180 | `u32 n, n x f32`: one value per link (distance along the lap, starts at `mStartingOffset` for link 0) | all |
//! | `.checkpoints` | 0x49efc0 | chunked struct list (see `serial`): `Location{Pos, Row0..2}`, `Size`, `AILink`, `NextCP` | one checkpoint per file |
//! | `.logicinfo` | 0x49e7a0 | `mFirstLink mFirstCheckpoint mLapCheckpoint mCircuitLength mStartingOffset mFirstLapLength mSecondLapLength mLapLinkToCPLength StartPositions` | all |
//! | `.nis` | 0x49d490 | route identifiers that powerplays open and close by CRC | all |
//!
//! ```text
//!  .lip   u32 x6 sizes (0x50 node, 0x100 link, 0x34 section, 0x30 node extra, 8 link extra, 0x10 section extra)
//!         u32 x3 counts (nodes n, links l, sections c)                        file offset 0x24, then the blocks with no gap:
//!         n x 0x50 nodes | l x 0x100 links | c x 0x34 sections | n x 0x30 node extras | l x 8 link extras | c x 0x10 section extras
//!
//!  node (0x50)      +0x00 f32 x4 quaternion x y z w   +0x10 f32 x3 position        +0x1c 0
//!                   +0x20 u32 x4 in-links             +0x30 u32 x4 out-links
//!                   +0x40 f32 width                   +0x44 u8 n_in, u8 n_out       +0x48 own index (= extra index)   +0x4c 0
//!  link (0x100)     +0x00 start node  +0x04 end node  +0x08 vec4 box min (w=1)  +0x18 vec4 box max (w=1)  +0x28 0 0  +0x30 f32 x4 quaternion
//!                   +0x40 vec3 start plane  +0x50 vec3 end plane  +0x60 vec3 left plane  +0x70 vec3 right plane   (each in a vec4, w = 0)
//!                   +0x80..+0xbc the same four vec4 with y = +-0       +0xc0 f32 left length  +0xc4 right length  +0xc8 centre length
//!                   +0xcc section  +0xd0 u32 x4 previous links  +0xe0 u32 x4 next links  +0xf0 u8 n_prev, u8 n_next
//!                   +0xf4 f32 start distance in section  +0xf8 own index (= link extra index)  +0xfc 0
//!  section (0x34)   +0x00 first link  +0x04 last link  +0x08 f32 length  +0x0c u8 n_prev, u8 n_next, u16 link count
//!                   +0x10 u32 x4 previous sections  +0x20 u32 x4 next sections  +0x30 own index (= section extra index)
//!  node extra (0x30) 12 words: [3] racing fraction, [9] respot speed, [10] bytes can-respot / ? / crash zone / drop zone, [1] [2] [4] [5] [7] [8] [11] undecoded
//!  link extra (8)   f32 x2        section extra (0x10)  f32 1.0, 0, 0, 4 bytes
//!  .nis   u8 'i' (0x69)  u8 count  count x { u16 id, name NUL, u8 flag }
//! ```
//! The blocks are read by `0xae8520` with the fixups `0xae8ea0` (node), `0x49d000` (link) and `0xae9010` (section) turning indices into pointers.
//! Claims are pinned by `specs/checks/check_ai_lane.py` and `tests/lane.rs`. The start node of a link is also the node whose `out_links` holds it.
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

fn find_deep(c: &Chunk, key: u32) -> Option<&Chunk> {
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

/// Words 1 and 2 of a node extra are `-1.0` when unset; word 3 is the racing-line fraction across the width, from the `-side` edge.
#[derive(Debug, Clone, PartialEq)]
pub struct NodeExtra {
    pub words: [u32; 12],
}

impl NodeExtra {
    pub fn f(&self, i: usize) -> f32 {
        f32::from_bits(self.words[i])
    }
    /// Racing-line position across the width, 0 = the `-side` edge, 0.5 = the centre (`0xa1db10`).
    pub fn racing_fraction(&self) -> f32 {
        self.f(3)
    }
    /// "Respot Speed Overwrite" of the track dump (0 when unset).
    pub fn respot_speed(&self) -> f32 {
        self.f(9)
    }
    pub fn can_respot(&self) -> bool {
        self.words[10] & 0xFF != 0
    }
    pub fn crash_zone(&self) -> bool {
        self.words[10] >> 16 & 0xFF != 0
    }
    pub fn drop_zone(&self) -> bool {
        self.words[10] >> 24 != 0
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Node {
    /// Orientation (x, y, z, w); `+x` of the frame is the lateral axis, `+z` the direction of travel. Not always unit length.
    pub quat: [f32; 4],
    pub position: [f32; 3],
    pub in_links: Vec<u32>,
    pub out_links: Vec<u32>,
    /// Width of the road across the node, metres.
    pub width: f32,
    pub index: u32,
    pub extra: NodeExtra,
}

/// Hamilton product `a * b` as `0x500f90` computes it (x, y, z, w), operation by operation.
fn qmul(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    let c = [b[2] * a[1] - b[1] * a[2], b[0] * a[2] - a[0] * b[2], a[0] * b[1] - b[0] * a[1]];
    [
        b[0] * a[3] + a[0] * b[3] + c[0],
        b[1] * a[3] + a[1] * b[3] + c[1],
        b[2] * a[3] + a[2] * b[3] + c[2],
        a[3] * b[3] - (a[0] * b[0] + a[2] * b[2] + b[1] * a[1]),
    ]
}

/// `q v conj(q)` as `0x5010f0` computes it: two Hamilton products, no normalisation (equal to the rotation for a unit `q`; bit for bit
/// against the interpreter in `ss-ai/tests/lane_golden.rs`).
pub fn rotate(q: [f32; 4], v: [f32; 3]) -> [f32; 3] {
    let t = qmul(q, [v[0], v[1], v[2], 0.0]);
    let r = qmul(t, [-q[0], -q[1], -q[2], q[3]]);
    [r[0], r[1], r[2]]
}

impl Node {
    /// Lateral unit axis of the node frame (towards the `+side` edge).
    pub fn side(&self) -> [f32; 3] {
        rotate(self.quat, [1.0, 0.0, 0.0])
    }
    /// Direction of travel of the node frame.
    pub fn forward(&self) -> [f32; 3] {
        rotate(self.quat, [0.0, 0.0, 1.0])
    }
    /// Point at `k` times half the width from the centre along the lateral axis (`-1` = `0xa1d6d0`, `+1` = `0xa1d760`).
    pub fn edge(&self, k: f32) -> [f32; 3] {
        let (s, h) = (self.side(), self.width * 0.5 * k);
        [self.position[0] + s[0] * h, self.position[1] + s[1] * h, self.position[2] + s[2] * h]
    }
    /// The racing-line point of the node (`0xa1db10`): the `-side` edge plus the racing fraction of the span between the edges.
    pub fn racing_point(&self) -> [f32; 3] {
        let (a, b, f) = (self.edge(-1.0), self.edge(1.0), self.extra.racing_fraction());
        [a[0] + (b[0] - a[0]) * f, a[1] + (b[1] - a[1]) * f, a[2] + (b[2] - a[2]) * f]
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Link {
    pub start_node: u32,
    pub end_node: u32,
    /// Bounding box (min, max) with `w = 1.0`, around the four edge corners with a margin (about 2 m sideways, 15 m up and down).
    pub points: [[f32; 4]; 2],
    /// Orientation of the link frame (+0x30); its forward is the direction start to end.
    pub quat: [f32; 4],
    /// Plane normals (x, y, z): the start plane (forward of the start node), the end plane (backward of the end node), the left
    /// edge plane (through the `-side` edge, pointing to `+side`) and the right edge plane. Normalised by the editor, not by the loader.
    pub start_plane: [f32; 3],
    pub end_plane: [f32; 3],
    pub left_plane: [f32; 3],
    pub right_plane: [f32; 3],
    /// Lengths of the left edge, the right edge and the centre line between the two nodes.
    pub lengths: [f32; 3],
    pub section: u32,
    pub prev_links: Vec<u32>,
    pub next_links: Vec<u32>,
    /// Distance of the link start from the start of its section along the line (0 for the first link of a section), +0xf4.
    pub distance: f32,
    pub index: u32,
    /// The two floats of the link extra (cumulative distance from the lap origin, remaining distance).
    pub extra: [f32; 2],
    /// Words 1..64 of the 256-byte record (the whole record without the start node), kept for the words that are not decoded.
    pub raw: Vec<u32>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Section {
    pub first_link: u32,
    pub last_link: u32,
    pub length: f32,
    pub link_count: u32,
    pub prev_sections: Vec<u32>,
    pub next_sections: Vec<u32>,
    pub extra: [u32; 4],
}

#[derive(Debug, Clone, PartialEq)]
pub struct Lip {
    pub sizes: [u32; 6],
    pub nodes: Vec<Node>,
    pub links: Vec<Link>,
    pub sections: Vec<Section>,
    pub section_count: u32,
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

fn list(w: &[u32], n: usize) -> Result<Vec<u32>> {
    if n > w.len() {
        return err("link list longer than 4", 0);
    }
    Ok(w[..n].to_vec())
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
    let (nn, nl, ns) = (r.u32()?, r.u32()?, r.u32()?);
    let (nn, nl, ns) = (count(&r, nn, 0x80)?, count(&r, nl, 0x108)?, count(&r, ns, 0x44)?);
    let words = |r: &mut Reader, n: usize| (0..n).map(|_| r.u32()).collect::<Result<Vec<u32>>>();
    let fl = f32::from_bits;
    let mut raw_nodes = Vec::with_capacity(nn);
    for _ in 0..nn {
        raw_nodes.push(words(&mut r, 20)?);
    }
    let mut raw_links = Vec::with_capacity(nl);
    for _ in 0..nl {
        raw_links.push(words(&mut r, 64)?);
    }
    let mut raw_secs = Vec::with_capacity(ns);
    for _ in 0..ns {
        raw_secs.push(words(&mut r, 13)?);
    }
    let mut nodes = Vec::with_capacity(nn);
    for w in raw_nodes {
        let (n_in, n_out) = ((w[17] & 0xff) as usize, (w[17] >> 8 & 0xff) as usize);
        if n_in > 4 || n_out > 4 {
            return err("node link count above 4", r.at);
        }
        let extra = NodeExtra { words: words(&mut r, 12)?.try_into().unwrap() };
        nodes.push(Node {
            quat: [fl(w[0]), fl(w[1]), fl(w[2]), fl(w[3])],
            position: [fl(w[4]), fl(w[5]), fl(w[6])],
            in_links: list(&w[8..12], n_in)?,
            out_links: list(&w[12..16], n_out)?,
            width: fl(w[16]),
            index: w[18],
            extra,
        });
    }
    let mut links = Vec::with_capacity(nl);
    for w in raw_links {
        let (n_prev, n_next) = ((w[60] & 0xff) as usize, (w[60] >> 8 & 0xff) as usize);
        let v3 = |i: usize| [fl(w[i]), fl(w[i + 1]), fl(w[i + 2])];
        let b = r.bytes(8)?;
        let extra = [f32::from_le_bytes(b[..4].try_into().unwrap()), f32::from_le_bytes(b[4..].try_into().unwrap())];
        links.push(Link {
            start_node: w[0],
            end_node: w[1],
            points: [[fl(w[2]), fl(w[3]), fl(w[4]), fl(w[5])], [fl(w[6]), fl(w[7]), fl(w[8]), fl(w[9])]],
            quat: [fl(w[12]), fl(w[13]), fl(w[14]), fl(w[15])],
            start_plane: v3(16),
            end_plane: v3(20),
            left_plane: v3(24),
            right_plane: v3(28),
            lengths: v3(48),
            section: w[51],
            prev_links: list(&w[52..56], n_prev)?,
            next_links: list(&w[56..60], n_next)?,
            distance: fl(w[61]),
            index: w[62],
            extra,
            raw: w[1..].to_vec(),
        });
    }
    let mut sections = Vec::with_capacity(ns);
    for w in raw_secs {
        let (n_prev, n_next) = ((w[3] & 0xff) as usize, (w[3] >> 8 & 0xff) as usize);
        let x = words(&mut r, 4)?;
        sections.push(Section {
            first_link: w[0],
            last_link: w[1],
            length: fl(w[2]),
            link_count: w[3] >> 16,
            prev_sections: list(&w[4..8], n_prev)?,
            next_sections: list(&w[8..12], n_next)?,
            extra: x.try_into().unwrap(),
        });
    }
    if !r.done() {
        return err("trailing bytes after the section extras", r.at);
    }
    Ok(Lip { sizes, nodes, links, sections, section_count: ns as u32 })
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
