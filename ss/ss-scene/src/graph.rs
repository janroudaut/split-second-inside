//! The frame as the scene renderer `0x4b7bb0` runs it, and the render targets of the deferred pipeline (docs/35 sections 5
//! and 11, docs/37). Addresses are the exe's; `specs/checks/check_scene_renderer.py` re-reads every one of them.
use wgpu::TextureFormat;

/// Stages of the scene renderer in call order: (call site in `0x4b7bb0`, callee, stage).
pub const FRAME: [(u32, u32, Stage); 12] = [
    (0x4b7c5a, 0x50e8d0, Stage::BeginFrame),
    (0x4b7e5c, 0x4b8870, Stage::GbufferBegin),
    (0x4b7ed4, 0x4b6300, Stage::OpaqueSection),
    (0x4b7ee7, 0x4b6e50, Stage::AlphaTest),
    (0x4b8304, 0x78ba90, Stage::Skydome),
    (0x4b8310, 0x4b71b0, Stage::PoshAlpha),
    (0x4b836b, 0x4b89c0, Stage::GbufferEnd),
    (0x4b83a7, 0x88c180, Stage::Lighting),
    (0x4b8433, 0x4b7340, Stage::Alpha),
    (0x4b84f0, 0x4b6840, Stage::Corona),
    (0x4b85b5, 0x48e570, Stage::PostChain),
    (0x4b8686, 0x50e400, Stage::Present),
];

/// Pass-key uses inside the opaque section `0x4b6300`: (call site, callee, pass).
pub const OPAQUE_SECTION: [(u32, u32, &str); 3] =
    [(0x4b6376, 0x78bb40, "pre_zed"), (0x4b664f, 0x78bc20, "decals"), (0x4b6682, 0x78b550, "opaquebackdrop")];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    BeginFrame,
    GbufferBegin,
    /// Pre-z, opaque, the four decal sub-passes and the backdrop, per view.
    OpaqueSection,
    AlphaTest,
    Skydome,
    PoshAlpha,
    GbufferEnd,
    Lighting,
    Alpha,
    Corona,
    PostChain,
    Present,
}

/// Targets a draw writes to. Colour formats are those of the render-graph builders `0xb21610` (G-buffer), `0xb217c0`
/// (`lighting`), `0xb20790` (reflections); the format switch is `0x9fb8e0` (code 9 is `A8R8G8B8`, 0x13 `A16B16G16R16F`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Phase {
    /// `GBuffer_RT`: `g_color_0..2` and `g_depth`.
    GBuffer,
    /// The `lighting` output `color` (full size, half-float) and the scene depth: `alpha`, `corona`.
    Forward,
    /// A shadow map: depth plus the dummy colour target of the `DepthMap*_Color` entries.
    Shadow,
    /// `reflection1/2`: colour (default code 9) and depth.
    Reflection,
    /// `planar_reflection_color/_depth` (`0xb209d0`): a quarter-size `A16B16G16R16F` colour (code 0x13) and depth.
    PlanarReflection,
}

pub const GBUFFER_FORMAT: TextureFormat = TextureFormat::Rgba8Unorm;
pub const HDR_FORMAT: TextureFormat = TextureFormat::Rgba16Float;
/// `D24S8`; the exe uses the probed depth-texture format (INTZ and the like) when the device has one.
pub const DEPTH_FORMAT: TextureFormat = TextureFormat::Depth24PlusStencil8;

impl Phase {
    pub fn colour_formats(self) -> &'static [TextureFormat] {
        match self {
            Phase::GBuffer => &[GBUFFER_FORMAT; 3],
            Phase::Forward | Phase::PlanarReflection => &[HDR_FORMAT],
            Phase::Shadow | Phase::Reflection => &[GBUFFER_FORMAT],
        }
    }
}

/// What each channel of the three G-buffer targets holds, from the five debug toggles of `0x4b8870` (named
/// `Lighting/Debug/GBuffer/a..e`): the toggle clears the listed write-mask bits. `[target][r, g, b, a]` **[inf]** for the
/// meaning, **[obs]** for the grouping.
pub const CHANNELS: [[&str; 4]; 3] = [
    ["albedo.r", "albedo.g", "albedo.b", "unlit"],
    ["normal.x", "normal.y", "normal.z", "unlit"],
    ["unlit", "specular", "motion.x", "motion.y"],
];

/// The write masks `0x4b8870` leaves on the three targets, given the five toggles (albedo, unlit, normal, motion blur,
/// specular) as "writes disabled" flags. Bit order r, g, b, a.
pub fn gbuffer_write_masks(disable: [bool; 5]) -> [[bool; 4]; 3] {
    let mut m = [[true; 4]; 3];
    if disable[0] {
        m[0][..3].fill(false);
    }
    if disable[1] {
        m[0][3] = false;
        m[1][3] = false;
        m[2][0] = false;
    }
    if disable[2] {
        m[1][..3].fill(false);
    }
    if disable[3] {
        m[2][2] = false;
        m[2][3] = false;
    }
    if disable[4] {
        m[2][1] = false;
    }
    m
}

/// Normalised viewport `[x, y, w, h]` of view `index` out of `views` (1..=4), as `0x7943e0` computes it; `vertical` is
/// the byte at `+4` of the layout record (side-by-side instead of stacked).
pub fn viewport(views: u32, vertical: bool, index: u32) -> [f32; 4] {
    const H: f32 = 0.5;
    match (views, vertical, index) {
        (2, false, 0) => [0.0, 0.0, 1.0, H],
        (2, false, _) => [0.0, H, 1.0, H],
        (2, true, 0) => [0.0, 0.0, H, 1.0],
        (2, true, _) => [H, 0.0, H, 1.0],
        (3, false, 0) => [0.0, 0.0, 1.0, H],
        (3, false, 1) => [0.0, H, H, H],
        (3, false, _) => [H, H, H, H],
        (3, true, 0) => [0.0, 0.0, H, 1.0],
        (3, true, 1) => [H, 0.0, H, H],
        (3, true, _) => [H, H, H, H],
        (4, _, 0) => [0.0, 0.0, H, H],
        (4, _, 1) => [H, 0.0, H, H],
        (4, _, 2) => [0.0, H, H, H],
        (4, _, _) => [H, H, H, H],
        _ => [0.0, 0.0, 1.0, 1.0],
    }
}

/// Pixel rectangle of a normalised viewport on a target (`0x50db90` rounds each product to the nearest integer).
pub fn viewport_pixels(v: [f32; 4], width: u32, height: u32) -> [u32; 4] {
    let (w, h) = (width as f32, height as f32);
    [(v[0] * w).round() as u32, (v[1] * h).round() as u32, (v[2] * w).round() as u32, (v[3] * h).round() as u32]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn viewports_tile_the_target() {
        for views in 1..=4u32 {
            for vertical in [false, true] {
                let mut cover = [[0u8; 8]; 8];
                for i in 0..views {
                    let v = viewport(views, vertical, i);
                    for y in (v[1] * 8.0) as usize..((v[1] + v[3]) * 8.0) as usize {
                        for x in (v[0] * 8.0) as usize..((v[0] + v[2]) * 8.0) as usize {
                            cover[y][x] += 1;
                        }
                    }
                }
                let flat: Vec<u8> = cover.iter().flatten().copied().collect();
                assert!(flat.iter().all(|&c| c <= 1), "{views} {vertical}: overlap");
                if views != 3 {
                    assert!(flat.iter().all(|&c| c == 1), "{views} {vertical}: gap");
                }
            }
        }
        assert_eq!(viewport_pixels(viewport(2, false, 1), 1280, 720), [0, 360, 1280, 360]);
    }

    #[test]
    fn debug_toggles_clear_the_listed_channels() {
        let all = gbuffer_write_masks([false; 5]);
        assert!(all.iter().flatten().all(|&b| b));
        let m = gbuffer_write_masks([true, false, false, false, false]);
        assert_eq!(m[0], [false, false, false, true]);
        let m = gbuffer_write_masks([false, true, false, false, false]);
        assert_eq!((m[0][3], m[1][3], m[2][0]), (false, false, false));
        let m = gbuffer_write_masks([true; 5]);
        assert_eq!(m.iter().flatten().filter(|&&b| b).count(), 0);
    }

    #[test]
    fn frame_stages_are_in_call_order() {
        assert!(FRAME.windows(2).all(|w| w[0].0 < w[1].0));
        assert!(OPAQUE_SECTION.windows(2).all(|w| w[0].0 < w[1].0));
    }
}
