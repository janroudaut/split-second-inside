//! The IRDS, RDHS and CXF entries of one archive.
use crate::cxf::{self, Cxf};
use crate::irds::{Irds, Record};
use crate::rdhs::{self, Rdhs};
use ss_assets::ark::{sniff, ArkSource, Kind};
use std::collections::BTreeMap;

#[derive(Debug, Default)]
pub struct Library {
    pub irds: Vec<Irds>,
    pub rdhs: Vec<Rdhs>,
    pub cxf: Vec<Cxf>,
    /// Entries that failed to parse: (kind, path hash, reason).
    pub errors: Vec<(Kind, u32, String)>,
    /// Records whose key was already taken by an earlier record (the first wins).
    pub duplicate_keys: usize,
    /// Duplicates whose content differs from the first record.
    pub conflicting_keys: usize,
    /// Shader names defined twice with different bytecode (the first wins).
    pub conflicting_shaders: usize,
    records: BTreeMap<u32, Vec<(usize, usize)>>,
    shaders: BTreeMap<String, (usize, usize)>,
    schemas: BTreeMap<String, (usize, usize)>,
}

#[derive(Debug, Clone, Copy)]
pub struct ShaderRef<'a> {
    pub cxf: &'a Cxf,
    pub block: &'a cxf::Block,
    /// False when the block of the requested variant digit is absent and the base name was used.
    pub variant_hit: bool,
}

impl<'a> ShaderRef<'a> {
    pub fn vs_code(&self) -> &'a [u8] {
        self.cxf.code(&self.block.vs)
    }

    pub fn ps_code(&self) -> &'a [u8] {
        self.cxf.code(&self.block.ps)
    }
}

impl Library {
    pub fn from_ark(src: &dyn ArkSource) -> Library {
        let mut lib = Library::default();
        for e in src.entries().iter().filter(|e| e.stored > 0) {
            let Some(h) = src.head(e, 16) else { continue };
            let kind = sniff(&h);
            if !matches!(kind, Kind::Irds | Kind::Rdhs | Kind::Cxf) {
                continue;
            }
            let Some(d) = src.read(e) else { continue };
            lib.add(kind, e.hash, d);
        }
        lib
    }

    pub fn add(&mut self, kind: Kind, hash: u32, data: Vec<u8>) {
        let failed = match kind {
            Kind::Irds => Irds::parse(&data).map(|f| self.push_irds(f)).err(),
            Kind::Rdhs => Rdhs::parse(&data).map(|f| self.push_rdhs(f)).err(),
            Kind::Cxf => Cxf::parse(data).map(|f| self.push_cxf(f)).err(),
            _ => None,
        };
        if let Some(e) = failed {
            self.errors.push((kind, hash, e.to_string()));
        }
    }

    fn push_irds(&mut self, f: Irds) {
        let i = self.irds.len();
        for (j, r) in f.records.iter().enumerate() {
            let at = self.records.entry(r.key).or_default();
            if let Some(&(pi, pj)) = at.first() {
                self.duplicate_keys += 1;
                let old = if pi == i { &f.records[pj] } else { &self.irds[pi].records[pj] };
                self.conflicting_keys += usize::from(old != r);
            }
            at.push((i, j));
        }
        self.irds.push(f);
    }

    fn push_rdhs(&mut self, f: Rdhs) {
        let i = self.rdhs.len();
        for (j, b) in f.blocks.iter().enumerate() {
            self.schemas.entry(b.name.clone()).or_insert((i, j));
        }
        self.rdhs.push(f);
    }

    fn push_cxf(&mut self, f: Cxf) {
        let i = self.cxf.len();
        for (j, b) in f.blocks.iter().enumerate() {
            match self.shaders.get(&b.name) {
                None => {
                    self.shaders.insert(b.name.clone(), (i, j));
                }
                Some(&(pi, pj)) => {
                    let (old, ob) = (&self.cxf[pi], &self.cxf[pi].blocks[pj]);
                    if old.code(&ob.vs) != f.code(&b.vs) || old.code(&ob.ps) != f.code(&b.ps) {
                        self.conflicting_shaders += 1;
                    }
                }
            }
        }
        self.cxf.push(f);
    }

    /// First record with the key (file order).
    pub fn record(&self, key: u32) -> Option<&Record> {
        self.candidates(key).next()
    }

    /// Every record with the key, one per IRDS file that defines it.
    pub fn candidates(&self, key: u32) -> impl Iterator<Item = &Record> {
        self.records.get(&key).into_iter().flatten().map(|&(i, j)| &self.irds[i].records[j])
    }

    pub fn records(&self) -> impl Iterator<Item = &Record> {
        self.irds.iter().flat_map(|f| f.records.iter())
    }

    pub fn keys(&self) -> impl Iterator<Item = u32> + '_ {
        self.records.keys().copied()
    }

    /// Schema of a shader block by exact name (digit included).
    pub fn schema(&self, name: &str) -> Option<&rdhs::Block> {
        let &(i, j) = self.schemas.get(name)?;
        Some(&self.rdhs[i].blocks[j])
    }

    pub fn shader_names(&self) -> impl Iterator<Item = &str> {
        self.shaders.keys().map(String::as_str)
    }

    /// Lookup of `0x5105f0`: the first character of the name is replaced by the device variant digit; when no block has
    /// that name, the name as stored is used.
    pub fn shader(&self, name: &str, variant: u8) -> Option<ShaderRef<'_>> {
        let get = |n: &str, variant_hit| {
            let &(i, j) = self.shaders.get(n)?;
            Some(ShaderRef { cxf: &self.cxf[i], block: &self.cxf[i].blocks[j], variant_hit })
        };
        let mut patched = name.to_owned();
        if patched.is_char_boundary(1) {
            patched.replace_range(..1, &char::from(b'0' + variant % 10).to_string());
        }
        get(&patched, true).or_else(|| get(name, false))
    }
}
