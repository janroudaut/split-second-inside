//! The Direct3D 9 state sets of the passes (docs/35 section 6) as typed values, and their conversion to wgpu.
//! Values and guards the exe reads from a global at run time take the initial value of that global (`.data`, or 0 for the
//! BSS tweak variables that no data file sets): [`FLAG_DEFAULTS`] and [`Tweaks`].
use crate::graph::Phase;
use wgpu::{BlendComponent, BlendFactor, BlendOperation, BlendState, ColorWrites, CompareFunction, Face, FrontFace};

/// The passes a draw can belong to; keys of the other six registered passes (`unlit`, `ss_water`, `default`,
/// `alpha_motion`, `opaque_far`, `lightprepass`) are never submitted by the scene renderer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Pass {
    PreZed,
    Opaque,
    DecalAlphaBlend,
    DecalAdd,
    DecalMul,
    DecalAlphaTest,
    OpaqueBackdrop,
    AlphaTest,
    Skydome,
    PoshAlpha,
    Alpha,
    Corona,
    ShadowOpaque,
    ShadowAlphaTest,
    OpaqueReflection,
    AlphaTestReflection,
    /// The reflection-map render of `0x7a2ed0` draws the models of `ReflectionMap/*` with four more variants: `opaque` (the near group of the
    /// environment) and `opaque_far` (the far group), `skydome` and `default` (the sun and light sprites); see [`Pass::from_key_reflection`].
    OpaqueNearReflection,
    OpaqueFarReflection,
    SkyReflection,
    SpriteReflection,
    /// The `ss_water` key, which has no state setter in the exe (docs/35): the state-cache defaults, no blend (the shader composes with the scene copy `water_scene_copy`).
    Water,
}

impl Pass {
    pub const ALL: [Pass; 16] = [
        Pass::PreZed,
        Pass::Opaque,
        Pass::DecalAlphaBlend,
        Pass::DecalAdd,
        Pass::DecalMul,
        Pass::DecalAlphaTest,
        Pass::OpaqueBackdrop,
        Pass::AlphaTest,
        Pass::Skydome,
        Pass::PoshAlpha,
        Pass::Alpha,
        Pass::Corona,
        Pass::ShadowOpaque,
        Pass::ShadowAlphaTest,
        Pass::OpaqueReflection,
        Pass::AlphaTestReflection,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Pass::PreZed => "pre_zed",
            Pass::Opaque => "opaque",
            Pass::DecalAlphaBlend => "decal_alphablend",
            Pass::DecalAdd => "decal_add",
            Pass::DecalMul => "decal_mul",
            Pass::DecalAlphaTest => "decal_alphatest",
            Pass::OpaqueBackdrop => "opaquebackdrop",
            Pass::AlphaTest => "alphatest",
            Pass::Skydome => "skydome",
            Pass::PoshAlpha => "posh_alpha",
            Pass::Alpha => "alpha",
            Pass::Corona => "corona",
            Pass::ShadowOpaque => "shadow_opaque",
            Pass::ShadowAlphaTest => "shadow_alphatest",
            Pass::OpaqueReflection => "opaque_reflection",
            Pass::AlphaTestReflection => "alphatest_reflection",
            Pass::OpaqueNearReflection => "opaque",
            Pass::OpaqueFarReflection => "opaque_far",
            Pass::SkyReflection => "skydome",
            Pass::SpriteReflection => "default",
            Pass::Water => "ss_water",
        }
    }

    /// The pass of a draw of a reflection-map model (docs/40 section 18): the keys of those models are `opaque`, `opaque_far`, `skydome` and `default`.
    pub fn from_key_reflection(key: u32) -> Option<Pass> {
        [Pass::OpaqueNearReflection, Pass::OpaqueFarReflection, Pass::SkyReflection, Pass::SpriteReflection].into_iter().find(|p| ss_materials::passes::pass_key(p.name()) == key)
    }

    pub fn from_key(key: u32) -> Option<Pass> {
        Pass::ALL.into_iter().find(|p| ss_materials::passes::pass_key(p.name()) == key)
    }

    pub fn phase(self) -> Phase {
        match self {
            Pass::Alpha | Pass::Corona | Pass::Water => Phase::Forward,
            Pass::ShadowOpaque | Pass::ShadowAlphaTest => Phase::Shadow,
            Pass::OpaqueReflection | Pass::AlphaTestReflection => Phase::PlanarReflection,
            Pass::OpaqueNearReflection | Pass::OpaqueFarReflection | Pass::SkyReflection | Pass::SpriteReflection => Phase::Reflection,
            _ => Phase::GBuffer,
        }
    }

    /// Draw order inside the G-buffer phase and then the forward phase (docs/35 section 5; the decal sub-passes run in the
    /// order of `0x78bd26..0x78be57`).
    pub fn order(self) -> usize {
        Pass::ALL.iter().position(|p| *p == self).unwrap_or(self as usize)
    }

    /// Whether the scene renderer submits the pass at all: `pre_zed` lives behind `[0xd71550]` ("Rendering/Render Sector Pre-Z").
    pub fn drawn(self, t: &Tweaks) -> bool {
        self != Pass::PreZed || t.pre_z
    }

    pub fn state(self) -> PassState {
        self.state_with(&Tweaks::default())
    }

    pub fn state_with(self, t: &Tweaks) -> PassState {
        let base = PassState::BASELINE;
        let decal = |src, dst| PassState {
            depth_write: false,
            blend: Some(D3dBlend { src, dst, op: ADD, alpha: None }),
            masks: [7, 0, 7],
            depth_bias: Some((-1.0e-4, 0.0)),
            ..base
        };
        match self {
            Pass::PreZed => PassState { masks: [0; 3], depth_bias: Some((1.0e-6, 0.0)), ..base },
            Pass::Opaque | Pass::OpaqueBackdrop => base,
            Pass::AlphaTest if t.alpha_test => PassState { masks: [7, 0xf, 0xf], alpha_test: Some(127), ..base },
            Pass::AlphaTest => base,
            Pass::DecalAlphaBlend => decal(SRCALPHA, INVSRCALPHA),
            Pass::DecalAdd => decal(ONE, ONE),
            Pass::DecalMul => decal(ZERO, SRCCOLOR),
            Pass::DecalAlphaTest => PassState { blend: None, ..decal(ONE, ZERO) },
            Pass::Skydome => PassState { depth_write: false, ..base },
            Pass::Water => PassState { masks: [7, 0, 0], ..base },
            Pass::PoshAlpha => PassState {
                blend: Some(D3dBlend { src: SRCALPHA, dst: INVSRCALPHA, op: ADD, alpha: Some((ONE, ZERO, ADD)) }),
                masks: [0xf, 0xf, 7],
                ..base
            },
            Pass::Alpha => PassState {
                depth_write: false,
                blend: Some(D3dBlend { src: SRCALPHA, dst: INVSRCALPHA, op: ADD, alpha: None }),
                masks: [7, 0, 0],
                ..base
            },
            Pass::Corona => PassState {
                depth_write: false,
                blend: Some(D3dBlend { src: SRCALPHA, dst: ONE, op: ADD, alpha: None }),
                masks: [7, 0, 0],
                ..base
            },
            Pass::ShadowOpaque | Pass::ShadowAlphaTest => PassState { masks: [7, 0, 0], depth_bias: Some((0.0, SHADOW_SLOPE_BIAS)), ..base },
            // The planar reflection is drawn through a mirrored camera, which reverses the winding: the cull mode is flipped.
            Pass::OpaqueReflection | Pass::AlphaTestReflection => PassState { cull: 2, masks: [7, 0, 0], ..base },
            // `0x7a2ed0`: no cull choice is made here (the exe flips the cull mode with the disk, the quads are drawn two-sided), alpha is written
            // (the shaders output the HDR scale in it); the sky and the sprites do not write depth, the sprites blend colour by alpha and add alpha.
            Pass::OpaqueNearReflection | Pass::OpaqueFarReflection => PassState { cull: 1, masks: [0xf, 0, 0], ..base },
            Pass::SkyReflection => PassState { cull: 1, depth_write: false, masks: [0xf, 0, 0], ..base },
            Pass::SpriteReflection => PassState {
                cull: 1,
                depth_write: false,
                blend: Some(D3dBlend { src: SRCALPHA, dst: INVSRCALPHA, op: ADD, alpha: Some((ONE, ONE, ADD)) }),
                masks: [0xf, 0, 0],
                ..base
            },
        }
    }
}

/// `SLOPESCALEDEPTHBIAS` of the shadow caster passes: `slope0/1/2` of the `ps3` group of `Lighting/sun shadow/single player` (2.5 in 41 of the 43 rig files;
/// the constant part `bias0/1/2` differs per cascade and is applied on the receiver side, `shadow::constants`).
pub const SHADOW_SLOPE_BIAS: f32 = 2.5;

/// The tweak variables that switch whole blocks of the scene renderer; both are BSS booleans of the exe, so off unless set.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Tweaks {
    /// `[0xd71550]` "Rendering/Render Sector Pre-Z": the `pre_zed` draw of `0x4b6300`.
    pub pre_z: bool,
    /// `[0xd71560]` "Lighting/AlphaTest/a;Enabled": the fixed-function alpha test of `0x4b6e50`. Every `alphatest` pixel shader
    /// discards by itself (`texkill`), so the test only repeats it.
    pub alpha_test: bool,
}

/// Initial value of each flag that guards a state write or a pass block (`.data` value, or 0 in BSS).
pub const FLAG_DEFAULTS: [(u32, u8); 11] = [
    (0xd71550, 0),
    (0xd71560, 0),
    (0xd71578, 0),
    (0xd11720, 1),
    (0xd3689c, 1),
    (0xd36884, 1),
    (0xd3688c, 1),
    (0xd36894, 1),
    (0xd0e53c, 1),
    (0xd0e54c, 1),
    (0xd11758, 1),
];

/// Evaluates the flag clauses of a guard string of the pass tables (`cmp byte ptr [0x...], 0 ; je && ...`: the write runs when
/// no jump is taken) with [`FLAG_DEFAULTS`]. Clauses on registers or fields (the decal mode, the draw's blend index) are
/// left to the caller; `None` when the guard has no flag clause.
pub fn guard_passes(guard: &str) -> Option<bool> {
    let mut all = None;
    for clause in guard.split(" && ") {
        let Some((cmp, jump)) = clause.split_once(" ; ") else { continue };
        let Some(addr) = cmp.strip_prefix("cmp byte ptr [0x").and_then(|c| c.split_once("], 0")) else { continue };
        let Some(addr) = u32::from_str_radix(addr.0, 16).ok() else { continue };
        let Some(v) = FLAG_DEFAULTS.iter().find(|(a, _)| *a == addr).map(|x| x.1) else { continue };
        let pass = match jump {
            "je" => v != 0,
            _ => v == 0,
        };
        all = Some(all.unwrap_or(true) && pass);
    }
    all
}

pub const ZERO: u32 = 1;
pub const ONE: u32 = 2;
pub const SRCCOLOR: u32 = 3;
pub const SRCALPHA: u32 = 5;
pub const INVSRCALPHA: u32 = 6;
pub const ADD: u32 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct D3dBlend {
    pub src: u32,
    pub dst: u32,
    pub op: u32,
    /// Separate alpha factors and operation (`SEPARATEALPHABLENDENABLE`).
    pub alpha: Option<(u32, u32, u32)>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PassState {
    pub depth_test: bool,
    pub depth_write: bool,
    /// `D3DCMP_*`.
    pub depth_func: u32,
    /// `D3DCULL_*`: 1 none, 2 clockwise, 3 counter-clockwise.
    pub cull: u32,
    pub blend: Option<D3dBlend>,
    /// `ALPHAFUNC` GREATER against this `ALPHAREF`.
    pub alpha_test: Option<u8>,
    /// `COLORWRITEENABLE`, `1`, `2` of the targets of the phase (bits r, g, b, a).
    pub masks: [u8; 3],
    /// `DEPTHBIAS` (depth units) and `SLOPESCALEDEPTHBIAS`.
    pub depth_bias: Option<(f32, f32)>,
}

impl PassState {
    /// The baseline of `0x50a830` with the three G-buffer masks `0x4b8870` sets (all channels on).
    pub const BASELINE: PassState = PassState {
        depth_test: true,
        depth_write: true,
        depth_func: 4,
        cull: 3,
        blend: None,
        alpha_test: None,
        masks: [0xf; 3],
        depth_bias: None,
    };
}

pub fn compare(f: u32) -> CompareFunction {
    match f {
        1 => CompareFunction::Never,
        2 => CompareFunction::Less,
        3 => CompareFunction::Equal,
        4 => CompareFunction::LessEqual,
        5 => CompareFunction::Greater,
        6 => CompareFunction::NotEqual,
        7 => CompareFunction::GreaterEqual,
        _ => CompareFunction::Always,
    }
}

pub fn blend_factor(f: u32) -> BlendFactor {
    match f {
        1 => BlendFactor::Zero,
        2 => BlendFactor::One,
        3 => BlendFactor::Src,
        4 => BlendFactor::OneMinusSrc,
        5 => BlendFactor::SrcAlpha,
        6 => BlendFactor::OneMinusSrcAlpha,
        7 => BlendFactor::DstAlpha,
        8 => BlendFactor::OneMinusDstAlpha,
        9 => BlendFactor::Dst,
        10 => BlendFactor::OneMinusDst,
        11 => BlendFactor::SrcAlphaSaturated,
        _ => BlendFactor::One,
    }
}

pub fn blend_op(o: u32) -> BlendOperation {
    match o {
        2 => BlendOperation::Subtract,
        3 => BlendOperation::ReverseSubtract,
        4 => BlendOperation::Min,
        5 => BlendOperation::Max,
        _ => BlendOperation::Add,
    }
}

impl D3dBlend {
    pub fn to_wgpu(self) -> BlendState {
        let color = BlendComponent { src_factor: blend_factor(self.src), dst_factor: blend_factor(self.dst), operation: blend_op(self.op) };
        let alpha = match self.alpha {
            Some((s, d, o)) => BlendComponent { src_factor: blend_factor(s), dst_factor: blend_factor(d), operation: blend_op(o) },
            None => color,
        };
        BlendState { color, alpha }
    }
}

impl PassState {
    /// D3D9 winds front faces clockwise; `CULL_CCW` (3) removes the back faces.
    pub fn cull_face(&self) -> (FrontFace, Option<Face>) {
        match self.cull {
            1 => (FrontFace::Cw, None),
            2 => (FrontFace::Cw, Some(Face::Front)),
            _ => (FrontFace::Cw, Some(Face::Back)),
        }
    }

    /// Constant bias in units of a 24-bit depth buffer.
    pub fn bias(&self) -> (i32, f32) {
        self.depth_bias.map_or((0, 0.0), |(b, s)| ((b * 16_777_216.0).round() as i32, s))
    }

    /// Write mask of target `i` limited to the outputs the pixel shader writes (WebGPU rejects a mask on an unwritten one).
    pub fn write_mask(&self, i: usize, shader_writes: bool) -> ColorWrites {
        if !shader_writes {
            return ColorWrites::empty();
        }
        ColorWrites::from_bits_truncate(u32::from(self.masks[i.min(2)]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ss_materials::render_state::{pass, rs, Value};

    fn written(name: &str, state: u16) -> Vec<u32> {
        pass(name).unwrap().variants.iter().flat_map(|v| v.definite.iter().chain(v.guarded)).filter(|w| w.state == state).filter_map(|w| match w.value {
            Value::Const(c) => Some(c),
            Value::Dyn(_) => None,
        }).collect()
    }

    #[test]
    fn every_drawn_pass_has_a_key_and_the_others_are_not_drawn() {
        for p in Pass::ALL {
            assert_eq!(Pass::from_key(ss_materials::passes::pass_key(p.name())), Some(p));
        }
        for n in ["unlit", "ss_water", "default", "alpha_motion", "opaque_far", "lightprepass"] {
            assert_eq!(Pass::from_key(ss_materials::passes::pass_key(n)), None);
        }
    }

    #[test]
    fn the_water_pass_has_no_setter_so_it_keeps_the_baseline_blend() {
        assert_eq!(ss_materials::passes::pass_key(Pass::Water.name()), ss_materials::passes::pass_key("ss_water"));
        assert!(pass("ss_water").is_none_or(|p| p.variants.iter().all(|v| v.definite.is_empty() && v.guarded.is_empty())));
        assert_eq!(Pass::Water.state().blend, None);
        assert_eq!(Pass::Water.phase(), Phase::Forward);
    }

    #[test]
    fn blend_factors_equal_the_exe_tables() {
        for p in [Pass::DecalAlphaBlend, Pass::DecalAdd, Pass::DecalMul, Pass::Alpha, Pass::Corona, Pass::PoshAlpha] {
            let b = p.state().blend.unwrap();
            assert!(written(p.name(), rs::SRCBLEND).contains(&b.src), "{} src", p.name());
            assert!(written(p.name(), rs::DESTBLEND).contains(&b.dst), "{} dst", p.name());
        }
        let posh = Pass::PoshAlpha.state().blend.unwrap().alpha.unwrap();
        assert!(written("posh_alpha", rs::SRCBLENDALPHA).contains(&posh.0) && written("posh_alpha", rs::DESTBLENDALPHA).contains(&posh.1));
    }

    #[test]
    fn depth_writes_follow_the_tables() {
        let decal_z: Vec<_> = ss_materials::render_state::writes_of(0x78bc20).filter(|w| w.state == rs::ZWRITEENABLE).map(|w| w.value).collect();
        assert!(decal_z.contains(&Value::Const(0)));
        assert!(!Pass::DecalAlphaBlend.state().depth_write);
        for p in [Pass::Alpha, Pass::Corona] {
            assert!(!p.state().depth_write);
            assert!(written(p.name(), rs::ZWRITEENABLE).contains(&0), "{}", p.name());
        }
        assert!(Pass::Opaque.state().depth_write && Pass::Opaque.state().depth_func == 4);
        assert_eq!(Pass::PreZed.state().masks, [0; 3]);
    }

    #[test]
    fn guards_at_their_defaults_decide_which_writes_run() {
        // alpha test: the block of 0x4b6e50 is skipped while [0xd71560] is 0, so the pass is the baseline
        let at: Vec<_> = pass("alphatest").unwrap().variants.iter().flat_map(|v| v.guarded).filter(|w| w.state == rs::ALPHATESTENABLE).collect();
        assert!(!at.is_empty() && at.iter().all(|w| guard_passes(w.guard) == Some(false)));
        assert_eq!(Pass::AlphaTest.state(), PassState::BASELINE);
        assert_eq!(Pass::AlphaTest.state_with(&Tweaks { alpha_test: true, ..Default::default() }).alpha_test, Some(127));
        // pre-z: [0xd71550] is 0, the whole draw is skipped
        assert!(!Pass::PreZed.drawn(&Tweaks::default()) && Pass::PreZed.drawn(&Tweaks { pre_z: true, ..Default::default() }));
        assert!(Pass::ALL.iter().filter(|p| **p != Pass::PreZed).all(|p| p.drawn(&Tweaks::default())));
        // decals: all four toggles and the section flag are 1, [0xd71578] is 0: the blend writes run
        for (p, src) in [(Pass::DecalAlphaBlend, SRCALPHA), (Pass::DecalAdd, ONE), (Pass::DecalMul, ZERO)] {
            let w: Vec<_> = pass(p.name()).unwrap().variants.iter().flat_map(|v| v.guarded).filter(|w| w.state == rs::SRCBLEND).collect();
            let ran: Vec<_> = w.iter().filter(|w| guard_passes(w.guard) == Some(true)).collect();
            assert!(ran.iter().any(|w| w.value == Value::Const(src)), "{}", p.name());
            assert_eq!(p.state().blend.unwrap().src, src);
        }
        assert_eq!(guard_passes("cmp eax, 1 ; je"), None);
    }

    #[test]
    fn conversions() {
        assert_eq!(blend_factor(SRCALPHA), BlendFactor::SrcAlpha);
        assert_eq!(blend_factor(SRCCOLOR), BlendFactor::Src);
        assert_eq!(compare(4), CompareFunction::LessEqual);
        assert_eq!(PassState::BASELINE.cull_face(), (FrontFace::Cw, Some(Face::Back)));
        assert_eq!(Pass::DecalAdd.state().bias(), (-1678, 0.0));
        assert_eq!(Pass::PreZed.state().bias().0, 17);
        assert_eq!(Pass::Opaque.state().write_mask(1, false), ColorWrites::empty());
        assert_eq!(Pass::Opaque.state().write_mask(1, true), ColorWrites::all());
    }
}
