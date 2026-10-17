use crate::bytes::{FormatError, Reader, err};

/// FMOD Designer 4 project (`FEV1`), as far as the shipped files show.
///
/// ```text
/// "FEV1" u32 version (0x3d0000) u32 a u32 b  string project
/// u32 bank count, per bank: u32 flags  u32 max streams  8 bytes link  string name
/// category tree: string name  f32 volume  f32 pitch  u32 u32  u32 child count  children...
/// u32 top-level group count, per group (depth first):
///     string name  u32 reserved  u32 child count  u32 event count  events...  child groups...
///     event: u32 kind (8 or 0x10)  string name  16-byte GUID  0x88-byte property block
///            variable tail  string category (u32 length, text, NUL)
/// u32 N, N x 64-byte records (unexplained)
/// u32 sound-definition count, per definition:
///     string name  u32 play mode  u32 wave count
///     wave: u32 0  u32 weight  string file  string bank  u32 FSB sample index  u32 length in ms
/// trailer (a 4-byte tag such as "comp"; the 8-byte variants end at EOF)
/// ```
#[derive(Debug, Clone, PartialEq)]
pub struct Fev {
    pub version: u32,
    pub header_a: u32,
    pub header_b: u32,
    pub project: String,
    pub banks: Vec<FevBank>,
    pub categories: Vec<Category>,
    pub groups: Vec<EventGroup>,
    pub unknown_records: Vec<[u8; 64]>,
    pub sound_defs: Vec<SoundDef>,
    pub trailer: Vec<u8>,
    /// Bytes whose layout is not decoded (event tails, the 64-byte records, the trailer).
    pub opaque_bytes: usize,
    pub total_bytes: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub struct FevBank {
    pub flags: u32,
    pub max_streams: u32,
    /// Equals bytes 0x18..0x20 of the matching `.fsb`.
    pub link: [u8; 8],
    pub name: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Category {
    pub name: String,
    pub volume: f32,
    pub pitch: f32,
    pub reserved: [u32; 2],
    pub children: Vec<Category>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct EventGroup {
    pub name: String,
    pub reserved: u32,
    pub events: Vec<Event>,
    pub children: Vec<EventGroup>,
}

pub const EVENT_PROPS_LEN: usize = 0x88;
pub const EVENT_KIND_COMPLEX: u32 = 8;
pub const EVENT_KIND_SIMPLE: u32 = 0x10;

#[derive(Debug, Clone, PartialEq)]
pub struct Event {
    pub kind: u32,
    pub name: String,
    pub guid: [u8; 16],
    pub props: EventProps,
    /// Layers, parameters and envelopes: only partly decoded, see [`Event::sound_def_refs`].
    pub tail: Vec<u8>,
    pub category: String,
}

/// The 0x88-byte property block; field names are [inf] from the values (defaults 1.0, 128, 10000.0, 360).
#[derive(Debug, Clone, PartialEq)]
pub struct EventProps {
    pub raw: [u32; 34],
}

impl EventProps {
    fn f(&self, i: usize) -> f32 {
        f32::from_bits(self.raw[i])
    }
    pub fn volume(&self) -> f32 {
        self.f(0)
    }
    pub fn pitch(&self) -> f32 {
        self.f(1)
    }
    pub fn pitch_randomization(&self) -> f32 {
        self.f(2)
    }
    pub fn volume_randomization(&self) -> f32 {
        self.f(3)
    }
    pub fn priority(&self) -> u32 {
        self.raw[4]
    }
    pub fn max_playbacks(&self) -> u32 {
        self.raw[5]
    }
    pub fn min_distance(&self) -> f32 {
        self.f(8)
    }
    pub fn max_distance(&self) -> f32 {
        self.f(9)
    }
    pub fn cone_inside_angle(&self) -> f32 {
        self.f(19)
    }
    pub fn cone_outside_angle(&self) -> f32 {
        self.f(20)
    }
    /// 800 and 600 in the looping "Rewind" events [inf: fade times in ms].
    pub fn fade_in_ms(&self) -> u32 {
        self.raw[27]
    }
    pub fn fade_out_ms(&self) -> u32 {
        self.raw[28]
    }
}

impl Event {
    /// Indices into [`Fev::sound_defs`]. Simple events (0x10) start their tail with a u16 index; complex events (8)
    /// hold one per layer, found by the byte pattern `02 00 ff ff 00 00 01 00 00 00 <u16>` [obs on 41 events, not a grammar].
    pub fn sound_def_refs(&self) -> Vec<u16> {
        if self.kind == EVENT_KIND_SIMPLE {
            return self.tail.get(..2).map(|b| vec![u16::from_le_bytes([b[0], b[1]])]).unwrap_or_default();
        }
        const PAT: [u8; 10] = [2, 0, 0xff, 0xff, 0, 0, 1, 0, 0, 0];
        self.tail
            .windows(12)
            .filter(|w| w[..10] == PAT)
            .map(|w| u16::from_le_bytes([w[10], w[11]]))
            .collect()
    }

    /// Length-prefixed ASCII strings found in the tail (event parameter names such as `param00`).
    pub fn tail_strings(&self) -> Vec<String> {
        let t = &self.tail;
        let mut out = Vec::new();
        let mut i = 0;
        while i + 5 <= t.len() {
            let n = u32::from_le_bytes(t[i..i + 4].try_into().unwrap()) as usize;
            if (2..=64).contains(&n)
                && i + 4 + n <= t.len()
                && t[i + 3 + n] == 0
                && t[i + 4..i + 3 + n].iter().all(|c| (32..127).contains(c))
            {
                out.push(t[i + 4..i + 3 + n].iter().map(|&c| c as char).collect());
                i += 4 + n;
            } else {
                i += 1;
            }
        }
        out
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct SoundDef {
    pub name: String,
    pub play_mode: u32,
    pub waves: Vec<Wave>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Wave {
    pub flags: u32,
    pub weight: u32,
    pub file: String,
    pub bank: String,
    /// Index in the FSB; a few entries are stale (name differs, or index == sample count).
    pub fsb_index: u32,
    /// Length of the source wave in milliseconds (not exactly the encoded length).
    pub length_ms: u32,
}

impl Fev {
    pub fn parse(d: &[u8]) -> Result<Self, FormatError> {
        let mut r = Reader::new(d);
        if r.raw(4)? != b"FEV1" {
            return err("not a FEV1 file");
        }
        let version = r.u32()?;
        let (header_a, header_b) = (r.u32()?, r.u32()?);
        let project = r.string()?;
        let mut banks = Vec::new();
        for _ in 0..r.u32()? {
            banks.push(FevBank { flags: r.u32()?, max_streams: r.u32()?, link: r.raw(8)?.try_into().unwrap(), name: r.string()? });
        }
        let mut categories = Vec::new();
        let mut names = Vec::new();
        categories.push(category(&mut r, &mut names, 0)?);
        let mut opaque = 0;
        let mut groups = Vec::new();
        for _ in 0..r.u32()? {
            groups.push(group(&mut r, &names, &mut opaque, 0)?);
        }
        let n = r.u32()?;
        let mut unknown_records = Vec::new();
        for _ in 0..n {
            unknown_records.push(r.raw(64)?.try_into().unwrap());
        }
        opaque += unknown_records.len() * 64;
        let mut sound_defs = Vec::new();
        for _ in 0..r.u32()? {
            let name = r.string()?;
            let play_mode = r.u32()?;
            let mut waves = Vec::new();
            for _ in 0..r.u32()? {
                waves.push(Wave {
                    flags: r.u32()?,
                    weight: r.u32()?,
                    file: r.string()?,
                    bank: r.string()?,
                    fsb_index: r.u32()?,
                    length_ms: r.u32()?,
                });
            }
            sound_defs.push(SoundDef { name, play_mode, waves });
        }
        let trailer = d[r.p..].to_vec();
        opaque += trailer.len();
        Ok(Fev {
            version,
            header_a,
            header_b,
            project,
            banks,
            categories,
            groups,
            unknown_records,
            sound_defs,
            trailer,
            opaque_bytes: opaque,
            total_bytes: d.len(),
        })
    }

    pub fn event_count(&self) -> usize {
        fn n(g: &EventGroup) -> usize {
            g.events.len() + g.children.iter().map(n).sum::<usize>()
        }
        self.groups.iter().map(n).sum()
    }

    /// `group/subgroup/event` paths in file order.
    pub fn event_paths(&self) -> Vec<String> {
        fn walk(g: &EventGroup, prefix: &str, out: &mut Vec<String>) {
            let p = format!("{prefix}{}/", g.name);
            out.extend(g.events.iter().map(|e| format!("{p}{}", e.name)));
            g.children.iter().for_each(|c| walk(c, &p, out));
        }
        let mut out = Vec::new();
        self.groups.iter().for_each(|g| walk(g, "", &mut out));
        out
    }

    pub fn category_names(&self) -> Vec<&str> {
        fn walk<'a>(c: &'a Category, out: &mut Vec<&'a str>) {
            out.push(&c.name);
            c.children.iter().for_each(|x| walk(x, out));
        }
        let mut out = Vec::new();
        self.categories.iter().for_each(|c| walk(c, &mut out));
        out
    }
}

fn category(r: &mut Reader, names: &mut Vec<String>, depth: usize) -> Result<Category, FormatError> {
    if depth > 16 {
        return err("category tree too deep");
    }
    let name = r.string()?;
    names.push(name.clone());
    let (volume, pitch) = (r.f32()?, r.f32()?);
    let reserved = [r.u32()?, r.u32()?];
    let mut children = Vec::new();
    for _ in 0..r.u32()? {
        children.push(category(r, names, depth + 1)?);
    }
    Ok(Category { name, volume, pitch, reserved, children })
}

fn group(r: &mut Reader, cats: &[String], opaque: &mut usize, depth: usize) -> Result<EventGroup, FormatError> {
    if depth > 16 {
        return err("group tree too deep");
    }
    let name = r.string()?;
    let reserved = r.u32()?;
    let nchild = r.u32()?;
    let nev = r.u32()?;
    let mut events = Vec::new();
    for _ in 0..nev {
        let at = r.p;
        let kind = r.u32()?;
        if kind != EVENT_KIND_COMPLEX && kind != EVENT_KIND_SIMPLE {
            return err(format!("event kind {kind:#x} at {at:#x}"));
        }
        let name = r.string()?;
        let guid = r.raw(16)?.try_into().unwrap();
        let mut raw = [0u32; 34];
        for v in &mut raw {
            *v = r.u32()?;
        }
        let tail_start = r.p;
        let (end, category) = find_category(r.d, tail_start, cats)
            .ok_or_else(|| FormatError(format!("event {name}: no category after {tail_start:#x}")))?;
        let tail = r.d[tail_start..end].to_vec();
        *opaque += tail.len();
        r.p = end;
        r.string()?;
        events.push(Event { kind, name, guid, props: EventProps { raw }, tail, category });
    }
    let mut children = Vec::new();
    for _ in 0..nchild {
        children.push(group(r, cats, opaque, depth + 1)?);
    }
    Ok(EventGroup { name, reserved, events, children })
}

/// Earliest position at or after `from` holding the length-prefixed name of a known category.
fn find_category(d: &[u8], from: usize, cats: &[String]) -> Option<(usize, String)> {
    let mut best: Option<(usize, String)> = None;
    for c in cats {
        let mut pat = ((c.len() + 1) as u32).to_le_bytes().to_vec();
        pat.extend_from_slice(c.as_bytes());
        pat.push(0);
        let limit = best.as_ref().map_or(d.len(), |b| b.0 + pat.len());
        if let Some(i) = d[from..limit.min(d.len())].windows(pat.len()).position(|w| w == pat.as_slice()) {
            if best.as_ref().is_none_or(|b| from + i < b.0) {
                best = Some((from + i, c.clone()));
            }
        }
    }
    best
}
