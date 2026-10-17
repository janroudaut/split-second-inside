//! Direct3D 9 render states set by the exe, per pass, and the vertex-declaration mapping (docs/35).
//!
//! Neither lives in the data files. The exe writes a shadow table through a cache object and flushes it before each draw;
//! `table` is extracted from the exe by `tools/render_states.py`. Values are raw D3D9 constants.

#[path = "render_state_table.rs"]
mod table;
pub use table::*;

use ss_assets::model::Decl;
use ss_shader::File as Reg;

/// `D3DRS_*` ids written by the cache (D3D9 enumeration **[inf]**); the cache holds 210 states.
pub mod rs {
    pub const ZENABLE: u16 = 7;
    pub const FILLMODE: u16 = 8;
    pub const ZWRITEENABLE: u16 = 14;
    pub const ALPHATESTENABLE: u16 = 15;
    pub const SRCBLEND: u16 = 19;
    pub const DESTBLEND: u16 = 20;
    pub const CULLMODE: u16 = 22;
    pub const ZFUNC: u16 = 23;
    pub const ALPHAREF: u16 = 24;
    pub const ALPHAFUNC: u16 = 25;
    pub const ALPHABLENDENABLE: u16 = 27;
    pub const STENCILENABLE: u16 = 52;
    pub const STENCILFAIL: u16 = 53;
    pub const STENCILZFAIL: u16 = 54;
    pub const STENCILPASS: u16 = 55;
    pub const STENCILFUNC: u16 = 56;
    pub const STENCILREF: u16 = 57;
    pub const STENCILMASK: u16 = 58;
    pub const STENCILWRITEMASK: u16 = 59;
    pub const LIGHTING: u16 = 137;
    pub const POINTSIZE: u16 = 154;
    pub const COLORWRITEENABLE: u16 = 168;
    pub const BLENDOP: u16 = 171;
    pub const SCISSORTESTENABLE: u16 = 174;
    pub const SLOPESCALEDEPTHBIAS: u16 = 175;
    pub const TWOSIDEDSTENCILMODE: u16 = 185;
    pub const CCW_STENCILFAIL: u16 = 186;
    pub const CCW_STENCILZFAIL: u16 = 187;
    pub const CCW_STENCILPASS: u16 = 188;
    pub const CCW_STENCILFUNC: u16 = 189;
    pub const COLORWRITEENABLE1: u16 = 190;
    pub const COLORWRITEENABLE2: u16 = 191;
    pub const COLORWRITEENABLE3: u16 = 192;
    pub const BLENDFACTOR: u16 = 193;
    pub const SRGBWRITEENABLE: u16 = 194;
    pub const DEPTHBIAS: u16 = 195;
    pub const SEPARATEALPHABLENDENABLE: u16 = 206;
    pub const SRCBLENDALPHA: u16 = 207;
    pub const DESTBLENDALPHA: u16 = 208;
    pub const BLENDOPALPHA: u16 = 209;

    /// Marker for a state chosen by an argument at run time (colour-write target index).
    pub const DYNAMIC: u16 = 0xffff;

    pub fn name(id: u16) -> Option<&'static str> {
        Some(match id {
            ZENABLE => "ZENABLE",
            FILLMODE => "FILLMODE",
            ZWRITEENABLE => "ZWRITEENABLE",
            ALPHATESTENABLE => "ALPHATESTENABLE",
            SRCBLEND => "SRCBLEND",
            DESTBLEND => "DESTBLEND",
            CULLMODE => "CULLMODE",
            ZFUNC => "ZFUNC",
            ALPHAREF => "ALPHAREF",
            ALPHAFUNC => "ALPHAFUNC",
            ALPHABLENDENABLE => "ALPHABLENDENABLE",
            STENCILENABLE => "STENCILENABLE",
            STENCILFAIL => "STENCILFAIL",
            STENCILZFAIL => "STENCILZFAIL",
            STENCILPASS => "STENCILPASS",
            STENCILFUNC => "STENCILFUNC",
            STENCILREF => "STENCILREF",
            STENCILMASK => "STENCILMASK",
            STENCILWRITEMASK => "STENCILWRITEMASK",
            LIGHTING => "LIGHTING",
            POINTSIZE => "POINTSIZE",
            COLORWRITEENABLE => "COLORWRITEENABLE",
            BLENDOP => "BLENDOP",
            SCISSORTESTENABLE => "SCISSORTESTENABLE",
            SLOPESCALEDEPTHBIAS => "SLOPESCALEDEPTHBIAS",
            TWOSIDEDSTENCILMODE => "TWOSIDEDSTENCILMODE",
            CCW_STENCILFAIL => "CCW_STENCILFAIL",
            CCW_STENCILZFAIL => "CCW_STENCILZFAIL",
            CCW_STENCILPASS => "CCW_STENCILPASS",
            CCW_STENCILFUNC => "CCW_STENCILFUNC",
            COLORWRITEENABLE1 => "COLORWRITEENABLE1",
            COLORWRITEENABLE2 => "COLORWRITEENABLE2",
            COLORWRITEENABLE3 => "COLORWRITEENABLE3",
            BLENDFACTOR => "BLENDFACTOR",
            SRGBWRITEENABLE => "SRGBWRITEENABLE",
            DEPTHBIAS => "DEPTHBIAS",
            SEPARATEALPHABLENDENABLE => "SEPARATEALPHABLENDENABLE",
            SRCBLENDALPHA => "SRCBLENDALPHA",
            DESTBLENDALPHA => "DESTBLENDALPHA",
            BLENDOPALPHA => "BLENDOPALPHA",
            _ => return None,
        })
    }
}

/// Raw D3D9 names for the enumerated values the exe passes (`D3DBLEND`, `D3DBLENDOP`, `D3DCMPFUNC`, `D3DCULL`, `D3DSTENCILOP`).
pub mod d3d {
    pub fn blend(v: u32) -> Option<&'static str> {
        Some(match v {
            1 => "ZERO",
            2 => "ONE",
            3 => "SRCCOLOR",
            4 => "INVSRCCOLOR",
            5 => "SRCALPHA",
            6 => "INVSRCALPHA",
            7 => "DESTALPHA",
            8 => "INVDESTALPHA",
            9 => "DESTCOLOR",
            10 => "INVDESTCOLOR",
            _ => return None,
        })
    }

    pub fn blend_op(v: u32) -> Option<&'static str> {
        Some(match v {
            1 => "ADD",
            2 => "SUBTRACT",
            3 => "REVSUBTRACT",
            4 => "MIN",
            5 => "MAX",
            _ => return None,
        })
    }

    pub fn cmp(v: u32) -> Option<&'static str> {
        Some(match v {
            1 => "NEVER",
            2 => "LESS",
            3 => "EQUAL",
            4 => "LESSEQUAL",
            5 => "GREATER",
            6 => "NOTEQUAL",
            7 => "GREATEREQUAL",
            8 => "ALWAYS",
            _ => return None,
        })
    }

    pub fn cull(v: u32) -> Option<&'static str> {
        Some(match v {
            1 => "NONE",
            2 => "CW",
            3 => "CCW",
            _ => return None,
        })
    }

    pub fn stencil_op(v: u32) -> Option<&'static str> {
        Some(match v {
            1 => "KEEP",
            2 => "ZERO",
            3 => "REPLACE",
            4 => "INCRSAT",
            5 => "DECRSAT",
            6 => "INVERT",
            7 => "INCR",
            8 => "DECR",
            _ => return None,
        })
    }
}

/// A value written to a state: a constant, or the text of what the code reads (a global, a field, a call result).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Value {
    Const(u32),
    Dyn(&'static str),
}

/// One write; `guard` is empty when unconditional, else the comparisons and jumps that skip it, outermost first, joined with ` && ` (executed when no jump is taken).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Write {
    pub state: u16,
    pub value: Value,
    pub guard: &'static str,
}

/// A pass-key use in the code: the walk root (a section of the scene renderer), the function and the call address.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Site {
    pub root: u32,
    pub function: u32,
    pub address: u32,
}

/// The writes in effect in the nearest scope at some pass-key uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Variant {
    pub definite: &'static [Write],
    pub guarded: &'static [Write],
    pub sites: &'static [Site],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PassStates {
    pub pass: &'static str,
    pub variants: &'static [Variant],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Setter {
    pub address: u32,
    pub name: &'static str,
    pub args: u8,
    pub states: &'static [u16],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Op {
    Set { setter: &'static str, state: u16, value: Value },
    Push,
    Pop,
    Undo,
    Flush,
    Call(u32),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SceneOp {
    pub address: u32,
    pub guards: &'static [&'static str],
    pub op: Op,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CodeWrite {
    pub function: u32,
    pub address: u32,
    pub setter: &'static str,
    pub state: u16,
    pub value: Value,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VendorWrite {
    pub function: u32,
    pub address: u32,
    pub state: u16,
    pub value: Value,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BuiltinDecl {
    pub function: u32,
    pub address: u32,
    /// `[stream, offset, type, usage, index]` as in a model file; `None` when the array is not static.
    pub elements: Option<&'static [[u32; 5]]>,
}

/// The state vector the exe starts from.
pub fn baseline_value(state: u16) -> Option<u32> {
    BASELINE.iter().find(|(s, _)| *s == state).map(|(_, v)| *v)
}

pub fn pass(name: &str) -> Option<&'static PassStates> {
    PASSES.iter().find(|p| p.pass == name)
}

impl Variant {
    /// The unconditional value written to `state`, if any.
    pub fn definite_value(&self, state: u16) -> Option<Value> {
        self.definite.iter().find(|w| w.state == state).map(|w| w.value)
    }
}

/// Writes of one function (a pass-independent view of the whole exe).
pub fn writes_of(function: u32) -> impl Iterator<Item = &'static CodeWrite> {
    CODE_WRITES.iter().filter(move |w| w.function == function)
}

/// `D3DDECLTYPE` values the exe can produce.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum DeclType {
    Float1 = 0,
    Float2 = 1,
    Float3 = 2,
    Float4 = 3,
    D3dColor = 4,
    Ubyte4 = 5,
    Short2 = 6,
    Short4 = 7,
    Ubyte4N = 8,
    Short2N = 9,
    Short4N = 10,
    Ushort2N = 11,
    Ushort4N = 12,
    Udec3 = 13,
    Dec3N = 14,
    Float16x2 = 15,
    Float16x4 = 16,
    Unused = 17,
}

impl DeclType {
    pub fn from_d3d(v: u8) -> DeclType {
        use DeclType::*;
        const ALL: [DeclType; 18] = [
            Float1, Float2, Float3, Float4, D3dColor, Ubyte4, Short2, Short4, Ubyte4N, Short2N, Short4N, Ushort2N, Ushort4N, Udec3, Dec3N, Float16x2,
            Float16x4, Unused,
        ];
        ALL.get(v as usize).copied().unwrap_or(Unused)
    }

    pub fn size(self) -> u32 {
        use DeclType::*;
        match self {
            Float1 | D3dColor | Ubyte4 | Short2 | Ubyte4N | Short2N | Ushort2N | Udec3 | Dec3N | Float16x2 => 4,
            Float2 | Short4 | Short4N | Ushort4N | Float16x4 => 8,
            Float3 => 12,
            Float4 => 16,
            Unused => 0,
        }
    }

    pub fn components(self) -> u32 {
        use DeclType::*;
        match self {
            Float1 => 1,
            Float2 | Short2 | Short2N | Ushort2N | Float16x2 => 2,
            Float3 | Udec3 | Dec3N => 3,
            Float4 | D3dColor | Ubyte4 | Short4 | Ubyte4N | Short4N | Ushort4N | Float16x4 => 4,
            Unused => 0,
        }
    }

    /// The wgpu vertex format with the same bytes and the same shader-side values, when one exists.
    pub fn vertex_format(self) -> Option<VertexFormat> {
        use DeclType::*;
        Some(match self {
            Float1 => VertexFormat::Float32,
            Float2 => VertexFormat::Float32x2,
            Float3 => VertexFormat::Float32x3,
            Float4 => VertexFormat::Float32x4,
            D3dColor => VertexFormat::Unorm8x4Bgra,
            Ubyte4N => VertexFormat::Unorm8x4,
            Short2N => VertexFormat::Snorm16x2,
            Short4N => VertexFormat::Snorm16x4,
            Ushort2N => VertexFormat::Unorm16x2,
            Ushort4N => VertexFormat::Unorm16x4,
            Float16x2 => VertexFormat::Float16x2,
            Float16x4 => VertexFormat::Float16x4,
            // D3D9 converts integer types to float, wgpu keeps integers; 10-10-10-2 has no equivalent.
            Ubyte4 | Short2 | Short4 | Udec3 | Dec3N | Unused => return None,
        })
    }
}

/// Names follow `wgpu::VertexFormat`; this crate has no wgpu dependency.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VertexFormat {
    Float32,
    Float32x2,
    Float32x3,
    Float32x4,
    Unorm8x4,
    Unorm8x4Bgra,
    Snorm16x2,
    Snorm16x4,
    Unorm16x2,
    Unorm16x4,
    Float16x2,
    Float16x4,
}

/// `D3DDECLUSAGE`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum DeclUsage {
    Position = 0,
    BlendWeight = 1,
    BlendIndices = 2,
    Normal = 3,
    Psize = 4,
    TexCoord = 5,
    Tangent = 6,
    Binormal = 7,
    TessFactor = 8,
    PositionT = 9,
    Color = 10,
    Fog = 11,
    Depth = 12,
    Sample = 13,
}

impl DeclUsage {
    pub fn from_d3d(v: u8) -> DeclUsage {
        use DeclUsage::*;
        const ALL: [DeclUsage; 14] = [Position, BlendWeight, BlendIndices, Normal, Psize, TexCoord, Tangent, Binormal, TessFactor, PositionT, Color, Fog, Depth, Sample];
        ALL.get(v as usize).copied().unwrap_or(Position)
    }
}

/// A `D3DVERTEXELEMENT9` as `0x507e20` builds it from a file element.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VertexElement {
    pub stream: u16,
    pub offset: u16,
    pub ty: DeclType,
    pub usage: DeclUsage,
    pub usage_index: u8,
}

/// File element type to `D3DDECLTYPE` (`0x513ea0`): identity up to 13, 14 becomes UBYTE4N, above 16 is UNUSED.
pub fn file_type_to_d3d(t: u32) -> DeclType {
    DeclType::from_d3d(FILE_TYPE.get(t as usize).copied().unwrap_or(17))
}

/// File element usage to `D3DDECLUSAGE` (`0x513da0`): identity up to 13 except 9 (POSITIONT) which becomes POSITION, above 13 is POSITION.
pub fn file_usage_to_d3d(u: u32) -> DeclUsage {
    DeclUsage::from_d3d(FILE_USAGE.get(u as usize).copied().unwrap_or(0))
}

/// The declaration the exe creates for a model's `Decl`.
pub fn vertex_elements(decl: &Decl) -> Vec<VertexElement> {
    decl.elements
        .iter()
        .map(|e| VertexElement {
            stream: e.stream as u16,
            offset: e.offset as u16,
            ty: file_type_to_d3d(e.ty),
            usage: file_usage_to_d3d(e.usage),
            usage_index: e.index as u8,
        })
        .collect()
}

/// One vertex attribute of a draw: where it sits in the vertex, and the shader input register that reads it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Attribute {
    pub shader_location: u32,
    pub offset: u32,
    pub format: VertexFormat,
}

/// A vertex declaration matched to a vertex shader's inputs by (usage, usage index), as D3D9 does.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct VertexLayout {
    pub attributes: Vec<Attribute>,
    /// Shader inputs with no element: D3D9 reads (0, 0, 0, 1); (usage, usage index, register).
    pub missing: Vec<(u8, u8, u32)>,
    /// Elements no shader input reads.
    pub unused: usize,
    /// Matched elements whose type has no wgpu equivalent (D3D9 converts integers to float).
    pub unsupported: usize,
}

/// Matches `elements` (one stream) to the input declarations of a vertex shader.
pub fn vertex_layout(elements: &[VertexElement], vs: &ss_shader::Shader) -> VertexLayout {
    let mut out = VertexLayout::default();
    let mut used = vec![false; elements.len()];
    for d in vs.decls.iter().filter(|d| d.file == Reg::Input) {
        let hit = elements.iter().position(|e| e.usage as u8 == d.usage && e.usage_index == d.usage_index);
        match hit {
            None => out.missing.push((d.usage, d.usage_index, d.index)),
            Some(i) => {
                used[i] = true;
                match elements[i].ty.vertex_format() {
                    Some(format) => out.attributes.push(Attribute { shader_location: d.index, offset: u32::from(elements[i].offset), format }),
                    None => out.unsupported += 1,
                }
            }
        }
    }
    out.unused = used.iter().filter(|u| !**u).count();
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use ss_assets::model::Element;

    #[test]
    fn baseline_is_the_forced_state_vector() {
        assert_eq!(baseline_value(rs::ZENABLE), Some(1));
        assert_eq!(baseline_value(rs::ZFUNC), Some(4));
        assert_eq!(baseline_value(rs::CULLMODE), Some(3));
        assert_eq!(baseline_value(rs::ALPHABLENDENABLE), Some(0));
        assert_eq!(baseline_value(rs::COLORWRITEENABLE), Some(7));
        assert_eq!(baseline_value(rs::STENCILMASK), Some(0xffff_ffff));
        for (s, _) in BASELINE {
            assert!(rs::name(*s).is_some(), "state {s}");
        }
    }

    #[test]
    fn every_table_state_has_a_name() {
        let named = |s: u16| s == rs::DYNAMIC || rs::name(s).is_some();
        for p in PASSES {
            for v in p.variants {
                assert!(v.definite.iter().chain(v.guarded).all(|w| named(w.state)), "{}", p.pass);
            }
        }
        assert!(CODE_WRITES.iter().all(|w| named(w.state)));
        assert!(SETTERS.iter().all(|s| s.states.iter().all(|x| named(*x))));
    }

    #[test]
    fn decals_blend_modes() {
        let p = pass("decal_add").unwrap();
        let v = p.variants.iter().find(|v| v.guarded.iter().any(|w| w.state == rs::SRCBLEND)).unwrap();
        let get = |s| v.guarded.iter().find(|w| w.state == s).map(|w| w.value);
        assert_eq!(get(rs::SRCBLEND), Some(Value::Const(2)));
        assert_eq!(get(rs::DESTBLEND), Some(Value::Const(2)));
        let m = pass("decal_mul").unwrap();
        let v = m.variants.iter().find(|v| v.guarded.iter().any(|w| w.state == rs::DESTBLEND)).unwrap();
        let get = |s| v.guarded.iter().find(|w| w.state == s).map(|w| w.value);
        assert_eq!((get(rs::SRCBLEND), get(rs::DESTBLEND)), (Some(Value::Const(1)), Some(Value::Const(3))));
    }

    #[test]
    fn corona_is_additive_without_depth_writes() {
        let p = pass("corona").unwrap();
        let v = p.variants.iter().find(|v| v.definite_value(rs::ALPHABLENDENABLE).is_some()).unwrap();
        assert_eq!(v.definite_value(rs::SRCBLEND), Some(Value::Const(5)));
        assert_eq!(v.definite_value(rs::DESTBLEND), Some(Value::Const(2)));
        assert_eq!(v.definite_value(rs::ZWRITEENABLE), Some(Value::Const(0)));
        assert_eq!(v.definite_value(rs::ZFUNC), Some(Value::Const(4)));
    }

    #[test]
    fn file_maps_follow_the_exe_tables() {
        assert_eq!(file_type_to_d3d(2), DeclType::Float3);
        assert_eq!(file_type_to_d3d(8), DeclType::Ubyte4N);
        assert_eq!(file_type_to_d3d(14), DeclType::Ubyte4N);
        assert_eq!(file_type_to_d3d(15), DeclType::Float16x2);
        assert_eq!(file_type_to_d3d(16), DeclType::Float16x4);
        assert_eq!(file_type_to_d3d(99), DeclType::Unused);
        assert_eq!(file_usage_to_d3d(5), DeclUsage::TexCoord);
        assert_eq!(file_usage_to_d3d(9), DeclUsage::Position);
        assert_eq!(file_usage_to_d3d(14), DeclUsage::Position);
    }

    #[test]
    fn model_declaration_pairs_seen_in_the_data_map_to_wgpu_formats() {
        let seen = [(0u32, 5u32), (1, 5), (2, 0), (2, 5), (3, 5), (8, 5), (15, 5), (16, 0), (16, 5)];
        for (t, u) in seen {
            let d = Decl { stride: 24, elements: vec![Element { stream: 0, offset: 0, ty: t, usage: u, index: 0 }] };
            let e = vertex_elements(&d)[0];
            assert!(e.ty.vertex_format().is_some(), "type {t}");
        }
        assert_eq!(DeclType::Float16x4.size(), 8);
        assert_eq!(DeclType::Ubyte4N.vertex_format(), Some(VertexFormat::Unorm8x4));
    }

    #[test]
    fn layout_matches_inputs_by_semantic() {
        use ss_shader::{Decl as ShaderDecl, Shader, Stage};
        let input = |index: u32, usage: u8, usage_index: u8| ShaderDecl { file: Reg::Input, index, mask: 0xf, usage, usage_index, centroid: false, sampler: None };
        let vs = Shader {
            stage: Stage::Vertex,
            major: 3,
            minor: 0,
            ctab: vec![],
            decls: vec![input(0, 0, 0), input(1, 5, 1), input(2, 5, 3)],
            def_f: vec![],
            def_i: vec![],
            def_b: vec![],
            insts: vec![],
        };
        let d = Decl {
            stride: 0,
            elements: [(0, 0, 2, 0, 0), (0, 12, 15, 5, 0), (0, 16, 8, 5, 1)]
                .map(|(stream, offset, ty, usage, index)| Element { stream, offset, ty, usage, index })
                .to_vec(),
        };
        let l = vertex_layout(&vertex_elements(&d), &vs);
        assert_eq!(
            l.attributes,
            vec![
                Attribute { shader_location: 0, offset: 0, format: VertexFormat::Float32x3 },
                Attribute { shader_location: 1, offset: 16, format: VertexFormat::Unorm8x4 },
            ]
        );
        assert_eq!((l.missing.clone(), l.unused), (vec![(5, 3, 2)], 1));
    }

    #[test]
    fn builtin_declarations_are_well_formed() {
        for b in BUILTIN_DECLS {
            if let Some(els) = b.elements {
                let mut end = 0;
                for e in els {
                    assert!(e[1] >= end, "offsets ascend in {:#x}", b.address);
                    end = e[1] + file_type_to_d3d(e[2]).size();
                }
            }
        }
    }

    #[test]
    fn gfx_blend_has_fifteen_modes() {
        assert_eq!(GFX_BLEND.len(), 15);
        assert_eq!(GFX_BLEND[3], [1, 9, 1, 7, 1]);
    }

    #[test]
    fn setters_cover_the_cache_api() {
        assert!(SETTERS.iter().any(|s| s.name == "Blend" && s.states == [rs::ALPHABLENDENABLE, rs::SRCBLEND, rs::DESTBLEND, rs::BLENDOP]));
        assert!(!SCENE.is_empty() && !CODE_WRITES.is_empty());
    }
}
