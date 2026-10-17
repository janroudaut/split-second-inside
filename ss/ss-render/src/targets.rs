use crate::RenderError;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Format code 9, A8R8G8B8.
    Ldr8,
    /// Format code 0x13, A16B16G16R16F.
    Hdr16,
    /// Format code 8, R32F.
    Lum32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Size {
    Full,
    /// Width and height shifted right by n, as the exe does (`shr`).
    Shr(u32),
    /// 16x16, the luminance chain.
    Fixed,
    /// 1024x32, the colour cube.
    Px,
}

impl Size {
    pub fn extent(self, w: u32, h: u32) -> (u32, u32) {
        let (w, h) = match self {
            Size::Full => (w, h),
            Size::Shr(n) => (w >> n, h >> n),
            Size::Fixed => (16, 16),
            Size::Px => (1024, 32),
        };
        // 0 is invalid for wgpu; the exe has no such guard.
        (w.max(1), h.max(1))
    }
}

/// Table of 0xae7bd0, in registration order.
pub const TABLE: [(&str, Size, Kind); 15] = [
    ("FullScreenPingPong", Size::Full, Kind::Ldr8),
    ("HalfScreenHDR", Size::Shr(1), Kind::Hdr16),
    ("HalfScreenHDR_Temp", Size::Shr(1), Kind::Hdr16),
    ("HalfScreenLDR_0", Size::Shr(1), Kind::Ldr8),
    ("HalfScreenLDR_1", Size::Shr(1), Kind::Ldr8),
    ("QuartScreenHDR", Size::Shr(2), Kind::Hdr16),
    ("QuartScreenLDR_0", Size::Shr(2), Kind::Ldr8),
    ("QuartScreenLDR_1", Size::Shr(2), Kind::Ldr8),
    ("EightScreenHDR", Size::Shr(3), Kind::Hdr16),
    ("EightScreenHDR_1", Size::Shr(3), Kind::Hdr16),
    ("AL_Zero_", Size::Fixed, Kind::Lum32),
    ("AL_One_", Size::Fixed, Kind::Lum32),
    ("AL_Two_", Size::Fixed, Kind::Lum32),
    ("LastAvgLuminance_", Size::Fixed, Kind::Lum32),
    ("ColorCubeRenderTarget", Size::Px, Kind::Ldr8),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TargetId {
    FullScreenPingPong,
    HalfHdr,
    HalfHdrTemp,
    HalfLdr0,
    HalfLdr1,
    QuartHdr,
    QuartLdr0,
    QuartLdr1,
    EightHdr,
    EightHdr1,
    AlZero,
    AlOne,
    AlTwo,
    LastAvgLuminance,
    ColorCube,
    /// Full-resolution HDR scene colour; not in the exe table, its owner is unidentified [?].
    Scene,
}

impl TargetId {
    pub const COUNT: usize = TABLE.len() + 1;

    pub fn name(self) -> &'static str {
        TABLE.get(self as usize).map_or("Scene", |r| r.0)
    }
}

/// What the device can do, probed once (the exe probes A16B16G16R16F filtering at 0x50d340).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Caps {
    pub rgba16f: bool,
    pub r32f: bool,
    pub depth: Option<wgpu::TextureFormat>,
}

/// Original probe order INTZ/RAWZ/DF24, DF16, D24S8 mapped to wgpu formats.
pub const DEPTH_PREFERENCE: [wgpu::TextureFormat; 3] =
    [wgpu::TextureFormat::Depth24Plus, wgpu::TextureFormat::Depth16Unorm, wgpu::TextureFormat::Depth24PlusStencil8];

pub fn pick_depth(supported: impl Fn(wgpu::TextureFormat) -> bool) -> Option<wgpu::TextureFormat> {
    DEPTH_PREFERENCE.into_iter().find(|&f| supported(f))
}

impl Caps {
    pub fn probe(adapter: &wgpu::Adapter) -> Self {
        use wgpu::{TextureFormatFeatureFlags as F, TextureUsages as U};
        let feat = |f| adapter.get_texture_format_features(f);
        let rt = U::RENDER_ATTACHMENT | U::TEXTURE_BINDING;
        let h = feat(wgpu::TextureFormat::Rgba16Float);
        let l = feat(wgpu::TextureFormat::R32Float);
        Self {
            rgba16f: h.allowed_usages.contains(rt) && h.flags.contains(F::FILTERABLE),
            r32f: l.allowed_usages.contains(rt),
            depth: pick_depth(|f| feat(f).allowed_usages.contains(rt)),
        }
    }
}

/// Texture format of a table target; `None` when the device cannot hold it.
/// Only EightScreenHDR_1 falls back (to 8 bits), like the exe; the other HDR targets are unconditional.
pub fn format_for(id: TargetId, caps: &Caps) -> Option<wgpu::TextureFormat> {
    use wgpu::TextureFormat as T;
    let kind = TABLE.get(id as usize).map_or(Kind::Hdr16, |r| r.2);
    match kind {
        Kind::Ldr8 => Some(T::Rgba8Unorm),
        Kind::Hdr16 if caps.rgba16f => Some(T::Rgba16Float),
        Kind::Hdr16 if id == TargetId::EightHdr1 => Some(T::Rgba8Unorm),
        Kind::Hdr16 => None,
        Kind::Lum32 => caps.r32f.then_some(T::R32Float),
    }
}

const ALL: [TargetId; TargetId::COUNT] = [
    TargetId::FullScreenPingPong,
    TargetId::HalfHdr,
    TargetId::HalfHdrTemp,
    TargetId::HalfLdr0,
    TargetId::HalfLdr1,
    TargetId::QuartHdr,
    TargetId::QuartLdr0,
    TargetId::QuartLdr1,
    TargetId::EightHdr,
    TargetId::EightHdr1,
    TargetId::AlZero,
    TargetId::AlOne,
    TargetId::AlTwo,
    TargetId::LastAvgLuminance,
    TargetId::ColorCube,
    TargetId::Scene,
];

pub struct RenderTargets {
    pub size: (u32, u32),
    pub caps: Caps,
    textures: Vec<(wgpu::Texture, wgpu::TextureView, wgpu::TextureFormat)>,
}

impl RenderTargets {
    pub fn new(device: &wgpu::Device, caps: Caps, width: u32, height: u32) -> Result<Self, RenderError> {
        let mut textures = Vec::with_capacity(TargetId::COUNT);
        for id in ALL {
            let fmt = format_for(id, &caps).ok_or_else(|| RenderError(format!("{}: format unsupported by the device", id.name())))?;
            let (w, h) = TABLE.get(id as usize).map_or((width.max(1), height.max(1)), |r| r.1.extent(width, height));
            let tex = device.create_texture(&wgpu::TextureDescriptor {
                label: Some(id.name()),
                size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: fmt,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::TEXTURE_BINDING
                    | wgpu::TextureUsages::COPY_SRC
                    | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            });
            let view = tex.create_view(&Default::default());
            textures.push((tex, view, fmt));
        }
        Ok(Self { size: (width, height), caps, textures })
    }

    pub fn texture(&self, id: TargetId) -> &wgpu::Texture {
        &self.textures[id as usize].0
    }

    pub fn view(&self, id: TargetId) -> &wgpu::TextureView {
        &self.textures[id as usize].1
    }

    pub fn format(&self, id: TargetId) -> wgpu::TextureFormat {
        self.textures[id as usize].2
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_follow_the_table() {
        for (i, id) in ALL.iter().enumerate() {
            assert_eq!(*id as usize, i);
        }
        assert_eq!(TargetId::AlOne.name(), "AL_One_");
        assert_eq!(TargetId::Scene.name(), "Scene");
        assert_eq!(TargetId::COUNT, 16);
    }

    #[test]
    fn sizes_use_integer_shifts_like_the_exe() {
        assert_eq!(Size::Shr(3).extent(1366, 768), (170, 96));
        assert_eq!(Size::Shr(1).extent(1920, 1080), (960, 540));
        assert_eq!(Size::Fixed.extent(1920, 1080), (16, 16));
        assert_eq!(Size::Shr(3).extent(4, 4), (1, 1));
    }

    #[test]
    fn only_eight_hdr_1_falls_back() {
        let none = Caps { rgba16f: false, r32f: true, depth: None };
        let all = Caps { rgba16f: true, r32f: true, depth: None };
        use wgpu::TextureFormat as T;
        assert_eq!(format_for(TargetId::EightHdr1, &none), Some(T::Rgba8Unorm));
        assert_eq!(format_for(TargetId::EightHdr1, &all), Some(T::Rgba16Float));
        for id in [TargetId::HalfHdr, TargetId::HalfHdrTemp, TargetId::QuartHdr, TargetId::EightHdr, TargetId::Scene] {
            assert_eq!(format_for(id, &none), None, "{id:?}");
            assert_eq!(format_for(id, &all), Some(T::Rgba16Float));
        }
        assert_eq!(format_for(TargetId::HalfLdr0, &none), Some(T::Rgba8Unorm));
        assert_eq!(format_for(TargetId::AlTwo, &all), Some(T::R32Float));
        assert_eq!(format_for(TargetId::AlTwo, &Caps { r32f: false, ..all }), None);
    }

    #[test]
    fn depth_probe_follows_the_original_order() {
        use wgpu::TextureFormat as T;
        assert_eq!(pick_depth(|_| true), Some(T::Depth24Plus));
        assert_eq!(pick_depth(|f| f != T::Depth24Plus), Some(T::Depth16Unorm));
        assert_eq!(pick_depth(|f| f == T::Depth24PlusStencil8), Some(T::Depth24PlusStencil8));
        assert_eq!(pick_depth(|_| false), None);
    }
}
