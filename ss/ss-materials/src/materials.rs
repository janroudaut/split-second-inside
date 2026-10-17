//! Link from a material key to its record, shader pair and bindings (docs/33 sections 3, 4).
use crate::irds::{Param, Record, Sampler};
use crate::library::{Library, ShaderRef};
use crate::{cxf, rdhs};
use ss_assets::model::Model;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Missing {
    /// No IRDS record has the key in any of the libraries.
    Record,
    /// The record's shader name has no block in the library that holds the record.
    Shader,
}

#[derive(Debug, Clone, Copy)]
pub struct Material<'a> {
    pub key: u32,
    pub library: &'a Library,
    pub record: &'a Record,
    pub shader: ShaderRef<'a>,
    pub schema: Option<&'a rdhs::Block>,
}

/// Where the value of a shader constant comes from.
#[derive(Debug, Clone, Copy)]
pub enum Source<'a> {
    Material(&'a Param),
    Sampler(&'a Sampler),
    /// Not in the record: supplied by the engine.
    Engine,
}

/// A float4 constant or a sampler of a stage, bound by name.
#[derive(Debug, Clone)]
pub struct Binding<'a> {
    pub stage: ss_shader::Stage,
    pub name: &'a str,
    /// [`cxf::FLOAT4`] or [`cxf::SAMPLER`].
    pub kind: u32,
    /// Register in the CXF stage table, which the engine writes; it differs from the CTAB one for `gPackedOutput` and a
    /// few more constants (docs/33 section 4).
    pub register: u32,
    pub count: u32,
    /// The same name in the CTAB of the bytecode; absent for constants that only the stage table lists.
    pub ctab: Option<ss_shader::CtabConst>,
    pub source: Source<'a>,
}

impl Binding<'_> {
    /// Register the stored bytecode reads: the CTAB one when the constant has a CTAB entry, else the table one.
    pub fn code_register(&self) -> u32 {
        self.ctab.as_ref().map_or(self.register, |c| u32::from(c.index))
    }
}

/// First library holding the key wins. `variant` is the device digit of `0x5105f0` (docs/33 section 4).
pub fn resolve<'a>(libs: &[&'a Library], key: u32, variant: u8) -> Result<Material<'a>, Missing> {
    let (library, record) = libs.iter().find_map(|l| l.record(key).map(|r| (*l, r))).ok_or(Missing::Record)?;
    let shader = library.shader(&record.shader, variant).ok_or(Missing::Shader)?;
    let schema = library.schema(&shader.block.name);
    Ok(Material { key, library, record, shader, schema })
}

impl<'a> Material<'a> {
    /// Constants and samplers of both stages from the CXF stage tables, bound by name to the record and to the CTAB.
    pub fn bindings(&self) -> Result<Vec<Binding<'a>>, ss_shader::ParseError> {
        let (cxf, block, record) = (self.shader.cxf, self.shader.block, self.record);
        let mut out = Vec::new();
        for (stage, st, params) in [(ss_shader::Stage::Vertex, &block.vs, &record.vs), (ss_shader::Stage::Pixel, &block.ps, &record.ps)] {
            let sh = ss_shader::parse(cxf.code(st))?;
            for c in &st.consts {
                let sampler = c.kind == cxf::SAMPLER;
                let source = if sampler {
                    let pixel = stage == ss_shader::Stage::Pixel;
                    record.samplers.iter().find(|s| pixel && s.name == c.name).map_or(Source::Engine, Source::Sampler)
                } else {
                    params.iter().find(|p| p.name == c.name).map_or(Source::Engine, Source::Material)
                };
                let ctab = sh.ctab.iter().find(|t| t.name == c.name && (t.reg_set == 3) == sampler).cloned();
                out.push(Binding { stage, name: &c.name, kind: c.kind, register: c.register, count: c.count, ctab, source });
            }
        }
        Ok(out)
    }
}

/// One (pass, material) pair of a model, attached to the draw of its node.
#[derive(Debug, Clone)]
pub struct PassEntry<'a> {
    pub pass_key: u32,
    pub node: Option<usize>,
    pub draw: Option<usize>,
    pub decl: u32,
    pub material_key: u32,
    pub material: Result<Material<'a>, Missing>,
}

#[derive(Debug, Clone)]
pub struct ModelMaterials<'a> {
    pub entries: Vec<PassEntry<'a>>,
    /// Draws that no entry references.
    pub unreferenced_draws: Vec<usize>,
}

impl<'a> ModelMaterials<'a> {
    /// The (pass, material) pairs of each referenced draw, in model order.
    pub fn by_draw(&self) -> std::collections::BTreeMap<usize, Vec<&PassEntry<'a>>> {
        let mut m = std::collections::BTreeMap::<usize, Vec<&PassEntry<'a>>>::new();
        for e in &self.entries {
            if let Some(d) = e.draw {
                m.entry(d).or_default().push(e);
            }
        }
        m
    }
}

pub fn model_materials<'a>(m: &Model, libs: &[&'a Library], variant: u8) -> ModelMaterials<'a> {
    let mut used = vec![false; m.draws.len()];
    let entries = m
        .members()
        .map(|(pass_key, e)| {
            let node = m.node_offs.iter().position(|&o| o == e.node);
            let draw = node.and_then(|n| m.nodes.get(n)).and_then(|n| n.draw);
            if let Some(u) = draw.and_then(|d| used.get_mut(d)) {
                *u = true;
            }
            PassEntry { pass_key, node, draw, decl: e.decl, material_key: e.material, material: resolve(libs, e.material, variant) }
        })
        .collect();
    let unreferenced_draws = used.iter().enumerate().filter(|(_, u)| !**u).map(|(i, _)| i).collect();
    ModelMaterials { entries, unreferenced_draws }
}
