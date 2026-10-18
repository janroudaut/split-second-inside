//! Texture hash to DDS bytes over the level archive, its stream archive and `resident.ark` (docs/17 section 6.6, docs/23 section 5).
use crate::archives::Archives;
use ss_assets::ark::{sniff, Kind};
use ss_assets::level::{LevelSources, Manifest};
use ss_assets::texture::Sxet;
use ss_scene::TextureLoader;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

#[derive(Clone, Copy)]
enum Loc {
    /// Full image in a `.bin` of the stream archive.
    Streamed(u32),
    /// Entry `entry` of the `SXET` container `container` of the level (`false`) or resident (`true`) archive.
    Entry { resident: bool, container: u32, entry: usize },
}

pub struct Textures<'a> {
    a: &'a Archives<'a>,
    map: HashMap<u32, Loc>,
    containers: RefCell<HashMap<(bool, u32), Option<Rc<(Vec<u8>, Sxet)>>>>,
}

impl<'a> Textures<'a> {
    pub fn new(a: &'a Archives<'a>) -> Textures<'a> {
        let mut map = HashMap::new();
        for e in a.resident.entries().iter().filter(|e| e.stored > 0) {
            let Some(h) = a.resident.head(e, 0x28) else { continue };
            if sniff(&h) != Kind::Sxet || h.len() < 0x14 {
                continue;
            }
            let n = u32::from_le_bytes(h[0x10..0x14].try_into().unwrap()) as usize;
            let Some(t) = a.resident.head(e, 0x28 + 0x40 * n) else { continue };
            for k in 0..n {
                if let Some(b) = t.get(0x28 + 0x40 * k + 4..0x28 + 0x40 * k + 8) {
                    map.entry(u32::from_le_bytes(b.try_into().unwrap())).or_insert(Loc::Entry { resident: true, container: e.hash, entry: k });
                }
            }
        }
        let mf = Manifest::build(&LevelSources { main: a.main, statics: a.statics, stream: a.stream });
        for t in &mf.textures {
            let loc = match (t.streamed, t.embedded) {
                (Some(bin), _) => Loc::Streamed(bin),
                (None, Some(_)) => Loc::Entry { resident: false, container: t.container, entry: t.entry },
                (None, None) => continue,
            };
            map.insert(t.info.hash, loc);
        }
        Textures { a, map, containers: RefCell::new(HashMap::new()) }
    }

    pub fn len(&self) -> usize {
        self.map.len()
    }

    pub fn is_empty(&self) -> bool {
        self.map.is_empty()
    }

    fn container(&self, resident: bool, hash: u32) -> Option<Rc<(Vec<u8>, Sxet)>> {
        self.containers
            .borrow_mut()
            .entry((resident, hash))
            .or_insert_with(|| {
                let src = if resident { self.a.resident } else { self.a.main };
                let e = ss_assets::ark::find(src.entries(), hash)?;
                let d = src.read(e)?;
                let sx = Sxet::parse(&d).ok()?;
                Some(Rc::new((d, sx)))
            })
            .clone()
    }
}

/// The textures of one resident container first (a car's `<car>.textures` or `<car>_whls.textures`), then the shared map: the same
/// texture name is in many cars' containers, and each model reads its own car's.
pub struct Scoped<'a, 'b> {
    base: &'b Textures<'a>,
    container: u32,
}

impl<'a> Textures<'a> {
    pub fn scoped<'b>(&'b self, container_path: &str) -> Scoped<'a, 'b> {
        Scoped { base: self, container: ss_level::names::hash(container_path) }
    }
}

impl TextureLoader for Scoped<'_, '_> {
    fn dds(&self, hash: u32) -> Option<Vec<u8>> {
        if let Some(c) = self.base.container(true, self.container) {
            if let Some(k) = c.1.entries.iter().position(|e| e.hash == hash) {
                if let Some(i) = c.1.image_of_entry(k) {
                    return Some(c.0[c.1.images[i].clone()].to_vec());
                }
            }
        }
        self.base.dds(hash)
    }
}

impl TextureLoader for Textures<'_> {
    fn dds(&self, hash: u32) -> Option<Vec<u8>> {
        match *self.map.get(&hash)? {
            Loc::Streamed(bin) => {
                let e = ss_assets::ark::find(self.a.stream.entries(), bin)?;
                self.a.stream.read(e).map(|d| d[4..].to_vec())
            }
            Loc::Entry { resident, container, entry } => {
                let c = self.container(resident, container)?;
                let image = c.1.image_of_entry(entry)?;
                Some(c.0[c.1.images[image].clone()].to_vec())
            }
        }
    }
}
