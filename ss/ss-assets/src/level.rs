//! Level manifest (docs/17 sections 6.1, 6.2, 6.6; docs/23).
//!
//! ```text
//!  NAME.ark               IRDS, RDHS, CXF, SXET (one streaming container), params, w57, text
//!  NAME.static.ark        r0108 models (all stored raw); external streams point into NAME.stream.ark
//!  NAME.stream.ark        .bin: model streams (12-byte header 0,size,0) and streamed textures (u32 size + DDS)
//!
//!  model hash h  --h*31^7 + hash(".stream")-->  .bin of its stream
//!  streaming SXET odd entries, in order  <-->  texture .bin files sorted by ascending hash
//! ```
//! Not decoded: placements (instance transforms, sector layout, `.sectorInfo`), the format of the `w57`, `GFX` and
//! text entries of the level archive, and the IRDS records behind the material keys (listed, not parsed).
use crate::ark::{find, sniff, stream_hash, ArkSource, Kind};
use crate::model::{Model, StreamLoc, Variant};
use crate::texture::{Sxet, SxetEntry};
use std::collections::BTreeSet;

pub struct LevelSources<'a> {
    pub main: &'a dyn ArkSource,
    pub statics: &'a dyn ArkSource,
    pub stream: &'a dyn ArkSource,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ModelStream {
    Internal,
    /// `.bin` hash in the stream archive, and whether the archive has it.
    External { bin: u32, present: bool },
    Missing,
}

#[derive(Debug, Clone)]
pub struct ModelRef {
    /// Path hash of the entry in the static archive.
    pub hash: u32,
    pub variant: Variant,
    pub nodes: usize,
    pub draws: usize,
    pub buffers: usize,
    /// Union box of the bounds elements; the whole model's extent in its own space.
    pub bounds_min: Option<[f32; 3]>,
    pub bounds_max: Option<[f32; 3]>,
    pub stream: ModelStream,
    /// Distinct material keys (IRDS record keys of the level archive) and pass keys used.
    pub materials: BTreeSet<u32>,
    pub pass_keys: BTreeSet<u32>,
}

#[derive(Debug, Clone)]
pub struct TextureRef {
    /// Hash of the SXET container entry in the level archive.
    pub container: u32,
    /// Entry index in the container.
    pub entry: usize,
    pub info: SxetEntry,
    pub name: Option<String>,
    /// Image index in the container when embedded.
    pub embedded: Option<usize>,
    /// `.bin` hash in the stream archive when the entry is the large half of a streaming pair.
    pub streamed: Option<u32>,
}

#[derive(Debug, Default)]
pub struct Manifest {
    pub models: Vec<ModelRef>,
    pub textures: Vec<TextureRef>,
    /// Entries of the level archive by kind: (hash, kind).
    pub assets: Vec<(u32, Kind)>,
    /// `.bin` of the stream archive that are not model streams nor DDS (should be empty).
    pub stream_unknown: Vec<u32>,
    pub model_errors: Vec<(u32, String)>,
    /// Streaming pairs whose count differs from the number of texture `.bin` files (should be false).
    pub stream_mismatch: bool,
}

fn extent(m: &Model) -> (Option<[f32; 3]>, Option<[f32; 3]>) {
    let mut it = m.bounds.iter();
    let Some(f) = it.next() else { return (None, None) };
    let (mut lo, mut hi) = (f.min, f.max);
    for b in it {
        for k in 0..3 {
            lo[k] = lo[k].min(b.min[k]);
            hi[k] = hi[k].max(b.max[k]);
        }
    }
    (Some(lo), Some(hi))
}

impl Manifest {
    pub fn build(src: &LevelSources) -> Manifest {
        let mut mf = Manifest::default();
        let (stream_tab, stream) = (src.stream.entries(), src.stream);

        for e in src.statics.entries().iter().filter(|e| e.stored > 0) {
            let Some(d) = src.statics.read(e) else { continue };
            match Model::parse(&d) {
                Err(err) => mf.model_errors.push((e.hash, err.to_string())),
                Ok(m) => {
                    let bin = stream_hash(e.hash);
                    let stream = match m.stream_loc(&d) {
                        StreamLoc::Internal(_) => ModelStream::Internal,
                        StreamLoc::External => ModelStream::External { bin, present: find(stream_tab, bin).is_some() },
                        StreamLoc::None => ModelStream::Missing,
                    };
                    let (bounds_min, bounds_max) = extent(&m);
                    mf.models.push(ModelRef {
                        hash: e.hash,
                        variant: m.variant,
                        nodes: m.nodes.len(),
                        draws: m.draws.len(),
                        buffers: m.buffers.len(),
                        bounds_min,
                        bounds_max,
                        stream,
                        materials: m.members().map(|(_, e)| e.material).collect(),
                        pass_keys: m.members().map(|(k, _)| k).collect(),
                    });
                }
            }
        }

        let model_bins: BTreeSet<u32> = mf.models.iter().map(|m| stream_hash(m.hash)).collect();
        let mut tex_bins = Vec::new();
        for e in stream_tab.iter().filter(|e| e.stored > 0) {
            let Some(h) = stream.head(e, 12) else { continue };
            let dds = h.get(4..8) == Some(b"DDS ");
            if dds {
                tex_bins.push(e.hash);
            } else if !(model_bins.contains(&e.hash) || h.len() == 12 && h[..4] == [0; 4] && h[8..12] == [0; 4]) {
                mf.stream_unknown.push(e.hash);
            }
        }

        let mut pairs = Vec::new();
        for e in src.main.entries().iter().filter(|e| e.stored > 0) {
            let Some(h) = src.main.head(e, 64) else { continue };
            let kind = sniff(&h);
            mf.assets.push((e.hash, kind));
            if kind != Kind::Sxet {
                continue;
            }
            let Some(d) = src.main.read(e) else { continue };
            let Ok(sx) = Sxet::parse(&d) else { continue };
                        for (k, info) in sx.entries.iter().enumerate() {
                let name = sx.image_of_entry(k).and_then(|i| sx.names.get(i)).map(|n| n.1.clone());
                let t = TextureRef { container: e.hash, entry: k, info: *info, name, embedded: sx.image_of_entry(k), streamed: None };
                if sx.is_streamed_half(k) {
                    pairs.push(mf.textures.len());
                }
                mf.textures.push(t);
            }
        }
        if !pairs.is_empty() {
            mf.stream_mismatch = pairs.len() != tex_bins.len();
            for (i, &ti) in pairs.iter().enumerate() {
                mf.textures[ti].streamed = tex_bins.get(i).copied();
                let prev = ti - 1;
                mf.textures[ti].name = mf.textures[prev].name.clone();
            }
        }
        mf
    }
}
