use crate::bytes::{FormatError, Reader, err};

/// FMOD Designer 4 project (`FEV1`), parsed to the last byte of the 63 shipped files.
///
/// ```text
/// "FEV1" u32 version (0x3d0000) u32 a u32 b  string project          (a, b: sizes of unknown meaning)
/// u32 bank count, per bank: u32 flags  u32 max streams  8 bytes link  string name
/// category tree: string name  f32 volume  f32 pitch  u32 u32  u32 child count  children...
/// u32 top-level group count, per group (depth first):
///     string name  u32 reserved  u32 child count  u32 event count  events...  child groups...
///     event: u32 kind (8 complex, 0x10 simple)  string name  16-byte GUID  34 x u32 properties (the last is the layer count)
///            simple:  sound instance (58 bytes)
///            complex: layers, u32 parameter count, parameters, u32 property count, properties
///            u32 1  string category
///     layer:    u16 2  u16 priority (0xffff = -1)  u16 controlling parameter (0xffff = none)  u16 sound count  u16 envelope count
///               sounds (58 bytes each), envelopes
///     sound:    u16 sound-definition index  56 bytes (see [`SoundInstance`])
///     envelope: i32 dsp id (-1 starts a DSP)  string dsp name (may be empty)  u32 parameter  u32 target  u32 0
///               u32 point count, points (f32 x, f32 y, u32 shape), u32 controlling parameter  u32 flags
///     parameter: string name  f32 velocity  f32 min  f32 max  u32 flags  f32 seek speed  u32 count  u32 0
///     property:  string name  u32 1  f32 value
/// u32 N, N x 64-byte records (unexplained)
/// u32 sound-definition count, per definition:
///     string name  u32 play mode  u32 wave count
///     wave: u32 type (0 bank sample, 1 oscillator, 2 silent)  u32 weight  then
///           type 0: string file  string bank  u32 FSB sample index  u32 length in ms
///           type 1: u32 waveform  f32 frequency
/// u32 reverb count, per reverb: string name  33 x u32
/// chunks to the end of the file: u32 size (itself included)  4-byte tag  payload ("comp" holds a "sett" chunk)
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
    pub reverbs: Vec<Reverb>,
    pub chunks: Vec<Chunk>,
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
pub const SOUND_INSTANCE_LEN: usize = 58;

#[derive(Debug, Clone, PartialEq)]
pub struct Event {
    pub kind: u32,
    pub name: String,
    pub guid: [u8; 16],
    pub props: EventProps,
    /// The one sound of a simple event; complex events have layers instead.
    pub simple: Option<SoundInstance>,
    pub layers: Vec<Layer>,
    pub params: Vec<EventParam>,
    /// 3D and cone property defaults: 0, 31 or (once each) 2 and 35 entries in the shipped files.
    pub properties: Vec<EventProperty>,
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
    /// Word 33: the number of layers of a complex event (1 for a simple one).
    pub fn layer_count(&self) -> u32 {
        self.raw[33]
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Layer {
    pub kind: u16,
    pub priority: i16,
    /// Index into [`Event::params`] of the parameter that drives the layer; `None` for 0xffff.
    pub param: Option<u16>,
    pub sounds: Vec<SoundInstance>,
    pub envelopes: Vec<Envelope>,
}

/// One sound-definition instance in a layer. The 56 bytes after the index are 14 words; the named accessors are [inf]
/// from the value distributions over the 999 instances of the shipped files (word 2, 4, 5, 7, 8 are constant: 0, -1, 0, 0, 0; words 12 and 13 are 2).
#[derive(Debug, Clone, PartialEq)]
pub struct SoundInstance {
    pub sound_def: u16,
    pub raw: [u8; 56],
}

impl SoundInstance {
    fn w(&self, i: usize) -> u32 {
        u32::from_le_bytes(self.raw[i * 4..i * 4 + 4].try_into().unwrap())
    }
    fn f(&self, i: usize) -> f32 {
        f32::from_bits(self.w(i))
    }
    /// Word 0: 0 for 892 of 999 instances, else a small fraction.
    pub fn start(&self) -> f32 {
        self.f(0)
    }
    /// Word 1: 1.0 for 876 instances, 0.1 for 40.
    pub fn length(&self) -> f32 {
        self.f(1)
    }
    /// Word 3: 0 in the instances of the looping events (`BOAT_CREAKING`, `ALARM_BELL`, ...), 1 one-shot, 2 four times.
    pub fn loop_mode(&self) -> u32 {
        self.w(3)
    }
    /// Word 6: 0.7756 in 30 instances (the vehicle events), else 0.
    pub fn fine_tune(&self) -> f32 {
        self.f(6)
    }
    /// Word 9: 1.0 for 950 instances.
    pub fn volume(&self) -> f32 {
        self.f(9)
    }
    /// Words 10 and 11: -1.0 (none) or small times.
    pub fn crossfade(&self) -> (f32, f32) {
        (self.f(10), self.f(11))
    }
}

/// A curve on a layer: `target` 12 is the layer volume and 20 the layer pitch [inf]; 4 drives a parameter of the DSP named `dsp` (or of the last named one).
#[derive(Debug, Clone, PartialEq)]
pub struct Envelope {
    pub dsp_id: i32,
    pub dsp: String,
    pub dsp_param: u32,
    pub target: u32,
    pub reserved: u32,
    pub points: Vec<EnvPoint>,
    /// Index into [`Event::params`] of the controlling parameter [inf].
    pub control: u32,
    pub flags: u32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EnvPoint {
    /// Position along the controlling parameter, 0..1 of its range [inf].
    pub x: f32,
    pub y: f32,
    /// 1 in 847 of 918 points, 2 in 65, 4 in 4, 8 in 2.
    pub shape: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct EventParam {
    pub name: String,
    pub velocity: f32,
    pub min: f32,
    pub max: f32,
    pub flags: u32,
    pub seek_speed: f32,
    /// 0 to 49, meaning unknown.
    pub count: u32,
    pub reserved: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct EventProperty {
    pub name: String,
    pub kind: u32,
    pub value: f32,
}

impl Event {
    /// Every sound instance of the event, layer by layer.
    pub fn sounds(&self) -> impl Iterator<Item = &SoundInstance> {
        self.simple.iter().chain(self.layers.iter().flat_map(|l| l.sounds.iter()))
    }

    /// Indices into [`Fev::sound_defs`] of every instance.
    pub fn sound_def_refs(&self) -> Vec<u16> {
        self.sounds().map(|s| s.sound_def).collect()
    }

    pub fn param_names(&self) -> Vec<&str> {
        self.params.iter().map(|p| p.name.as_str()).collect()
    }

    pub fn property(&self, name: &str) -> Option<f32> {
        self.properties.iter().find(|p| p.name == name).map(|p| p.value)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct SoundDef {
    pub name: String,
    pub play_mode: u32,
    pub waves: Vec<Wave>,
}

pub mod wave_type {
    pub const BANK_SAMPLE: u32 = 0;
    pub const OSCILLATOR: u32 = 1;
    pub const SILENT: u32 = 2;
}

#[derive(Debug, Clone, PartialEq)]
pub struct Wave {
    /// A [`wave_type`].
    pub flags: u32,
    pub weight: u32,
    /// Empty unless a bank sample.
    pub file: String,
    pub bank: String,
    /// Index in the FSB; a few entries are stale (name differs, or index == sample count).
    pub fsb_index: u32,
    /// Length of the source wave in milliseconds (not exactly the encoded length).
    pub length_ms: u32,
    /// Oscillator waves: (waveform, frequency in Hz); (0, 440.0) in the two shipped examples (`Debug`, `Generic_LFE`).
    pub oscillator: Option<(u32, f32)>,
}

impl Wave {
    pub fn is_bank_sample(&self) -> bool {
        self.flags == wave_type::BANK_SAMPLE
    }
}

/// An EAX-style reverb preset. Words 0..12 read in the I3DL2 order (room, room HF, rolloff, decay time, decay HF ratio,
/// reflections, reflections delay, reverb, reverb delay, diffusion, density, HF reference) [inf]; the last word is 0x3f.
#[derive(Debug, Clone, PartialEq)]
pub struct Reverb {
    pub name: String,
    pub words: [u32; 33],
}

impl Reverb {
    pub fn f(&self, i: usize) -> f32 {
        f32::from_bits(self.words[i])
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Chunk {
    pub tag: [u8; 4],
    pub payload: Vec<u8>,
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
        let categories = vec![category(&mut r, 0)?];
        let mut groups = Vec::new();
        for _ in 0..r.u32()? {
            groups.push(group(&mut r, 0)?);
        }
        let n = r.u32()?;
        let mut unknown_records = Vec::new();
        for _ in 0..n {
            unknown_records.push(r.raw(64)?.try_into().unwrap());
        }
        let mut sound_defs = Vec::new();
        for _ in 0..r.u32()? {
            sound_defs.push(sound_def(&mut r)?);
        }
        let mut reverbs = Vec::new();
        for _ in 0..r.u32()? {
            let name = r.string()?;
            let mut words = [0u32; 33];
            for w in &mut words {
                *w = r.u32()?;
            }
            reverbs.push(Reverb { name, words });
        }
        let mut chunks = Vec::new();
        while r.p < d.len() {
            let size = r.u32()? as usize;
            if size < 8 {
                return err(format!("chunk of size {size} at {:#x}", r.p - 4));
            }
            let tag = r.raw(4)?.try_into().unwrap();
            chunks.push(Chunk { tag, payload: r.raw(size - 8)?.to_vec() });
        }
        Ok(Fev { version, header_a, header_b, project, banks, categories, groups, unknown_records, sound_defs, reverbs, chunks, total_bytes: d.len() })
    }

    pub fn event_count(&self) -> usize {
        fn n(g: &EventGroup) -> usize {
            g.events.len() + g.children.iter().map(n).sum::<usize>()
        }
        self.groups.iter().map(n).sum()
    }

    /// `group/subgroup/event` paths in file order.
    pub fn event_paths(&self) -> Vec<String> {
        self.events().into_iter().map(|(p, _)| p).collect()
    }

    /// Every event with its `group/subgroup/event` path, in file order.
    pub fn events(&self) -> Vec<(String, &Event)> {
        fn walk<'a>(g: &'a EventGroup, prefix: &str, out: &mut Vec<(String, &'a Event)>) {
            let p = format!("{prefix}{}/", g.name);
            out.extend(g.events.iter().map(|e| (format!("{p}{}", e.name), e)));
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

    /// The `(compression, sett)` floats of the "comp" chunk when it carries a "sett" sub-chunk.
    pub fn compression_settings(&self) -> Option<(f32, f32)> {
        let c = self.chunks.iter().find(|c| &c.tag == b"comp")?;
        let p = &c.payload;
        (p.len() == 16 && &p[4..8] == b"sett").then(|| {
            let f = |i: usize| f32::from_le_bytes(p[8 + i * 4..12 + i * 4].try_into().unwrap());
            (f(0), f(1))
        })
    }
}

fn sound_def(r: &mut Reader) -> Result<SoundDef, FormatError> {
    let name = r.string()?;
    let play_mode = r.u32()?;
    let mut waves = Vec::new();
    for _ in 0..r.u32()? {
        let flags = r.u32()?;
        let weight = r.u32()?;
        let mut w = Wave { flags, weight, file: String::new(), bank: String::new(), fsb_index: 0, length_ms: 0, oscillator: None };
        match flags {
            wave_type::BANK_SAMPLE => {
                w.file = r.string()?;
                w.bank = r.string()?;
                w.fsb_index = r.u32()?;
                w.length_ms = r.u32()?;
            }
            wave_type::OSCILLATOR => w.oscillator = Some((r.u32()?, r.f32()?)),
            wave_type::SILENT => {}
            t => return err(format!("wave type {t} in sound definition {name}")),
        }
        waves.push(w);
    }
    Ok(SoundDef { name, play_mode, waves })
}

fn category(r: &mut Reader, depth: usize) -> Result<Category, FormatError> {
    if depth > 16 {
        return err("category tree too deep");
    }
    let name = r.string()?;
    let (volume, pitch) = (r.f32()?, r.f32()?);
    let reserved = [r.u32()?, r.u32()?];
    let mut children = Vec::new();
    for _ in 0..r.u32()? {
        children.push(category(r, depth + 1)?);
    }
    Ok(Category { name, volume, pitch, reserved, children })
}

fn group(r: &mut Reader, depth: usize) -> Result<EventGroup, FormatError> {
    if depth > 16 {
        return err("group tree too deep");
    }
    let name = r.string()?;
    let reserved = r.u32()?;
    let nchild = r.u32()?;
    let nev = r.u32()?;
    let mut events = Vec::new();
    for _ in 0..nev {
        events.push(event(r)?);
    }
    let mut children = Vec::new();
    for _ in 0..nchild {
        children.push(group(r, depth + 1)?);
    }
    Ok(EventGroup { name, reserved, events, children })
}

fn limit(n: u32, max: u32, what: &str, at: usize) -> Result<usize, FormatError> {
    if n > max {
        return err(format!("{what} count {n} at {at:#x}"));
    }
    Ok(n as usize)
}

fn sound_instance(r: &mut Reader) -> Result<SoundInstance, FormatError> {
    Ok(SoundInstance { sound_def: r.u16()?, raw: r.raw(56)?.try_into().unwrap() })
}

fn event(r: &mut Reader) -> Result<Event, FormatError> {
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
    let mut ev = Event {
        kind,
        name,
        guid,
        props: EventProps { raw },
        simple: None,
        layers: Vec::new(),
        params: Vec::new(),
        properties: Vec::new(),
        category: String::new(),
    };
    if kind == EVENT_KIND_SIMPLE {
        ev.simple = Some(sound_instance(r)?);
    } else {
        for _ in 0..limit(raw[33], 64, "layer", r.p)? {
            ev.layers.push(layer(r)?);
        }
        for _ in 0..limit(r.u32()?, 256, "parameter", r.p)? {
            ev.params.push(EventParam {
                name: r.string()?,
                velocity: r.f32()?,
                min: r.f32()?,
                max: r.f32()?,
                flags: r.u32()?,
                seek_speed: r.f32()?,
                count: r.u32()?,
                reserved: r.u32()?,
            });
        }
        for _ in 0..limit(r.u32()?, 256, "property", r.p)? {
            ev.properties.push(EventProperty { name: r.string()?, kind: r.u32()?, value: r.f32()? });
        }
    }
    if r.u32()? != 1 {
        return err(format!("event {}: word before the category is not 1", ev.name));
    }
    ev.category = r.string()?;
    Ok(ev)
}

fn layer(r: &mut Reader) -> Result<Layer, FormatError> {
    let kind = r.u16()?;
    let priority = r.u16()? as i16;
    let param = Some(r.u16()?).filter(|&p| p != 0xffff);
    let (ns, ne) = (r.u16()?, r.u16()?);
    let mut sounds = Vec::new();
    for _ in 0..ns {
        sounds.push(sound_instance(r)?);
    }
    let mut envelopes = Vec::new();
    for _ in 0..ne {
        let dsp_id = r.i32()?;
        let dsp = r.string_or_empty()?;
        let dsp_param = r.u32()?;
        let target = r.u32()?;
        let reserved = r.u32()?;
        let mut points = Vec::new();
        for _ in 0..limit(r.u32()?, 4096, "envelope point", r.p)? {
            points.push(EnvPoint { x: r.f32()?, y: r.f32()?, shape: r.u32()? });
        }
        envelopes.push(Envelope { dsp_id, dsp, dsp_param, target, reserved, points, control: r.u32()?, flags: r.u32()? });
    }
    Ok(Layer { kind, priority, param, sounds, envelopes })
}
