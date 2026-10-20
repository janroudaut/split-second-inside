//! DDS images on the GPU and the sampler states of an IRDS sampler (docs/33 section 5.2, docs/39 section 4).
use ss_assets::texture::{Dds, Dim, PixelFormat};
use wgpu::util::DeviceExt;
use ss_materials::sampler::SamplerStates;
use ss_shader::SamplerKind;

/// Source of whole DDS images (the `DDS ` magic first) by the texture hash a sampler record carries.
pub trait TextureLoader {
    fn dds(&self, hash: u32) -> Option<Vec<u8>>;
}

pub struct GpuTexture {
    pub texture: wgpu::Texture,
    pub view: wgpu::TextureView,
    pub kind: SamplerKind,
}

fn format(f: PixelFormat, srgb: bool) -> wgpu::TextureFormat {
    use wgpu::TextureFormat as T;
    match (f, srgb) {
        (PixelFormat::Bc1, false) => T::Bc1RgbaUnorm,
        (PixelFormat::Bc2, false) => T::Bc2RgbaUnorm,
        (PixelFormat::Bc3, false) => T::Bc3RgbaUnorm,
        (PixelFormat::Bgra8, false) => T::Bgra8Unorm,
        (PixelFormat::Bc1, true) => T::Bc1RgbaUnormSrgb,
        (PixelFormat::Bc2, true) => T::Bc2RgbaUnormSrgb,
        (PixelFormat::Bc3, true) => T::Bc3RgbaUnormSrgb,
        (PixelFormat::Bgra8, true) => T::Bgra8UnormSrgb,
    }
}

/// `None` when the device cannot hold the image: a compressed base level that is not a multiple of 4, or a compressed volume.
/// Without `TEXTURE_COMPRESSION_BC` the blocks are decoded on the CPU into `Rgba8Unorm` (`ss_assets::bcdecode`).
pub async fn upload(device: &wgpu::Device, queue: &wgpu::Queue, d: &Dds<'_>, srgb: bool) -> Option<GpuTexture> {
    let compressed = d.format.is_compressed();
    if compressed && (d.width % 4 != 0 || d.height % 4 != 0 || d.dim == Dim::Volume) {
        return None;
    }
    let cpu = compressed && !device.features().contains(wgpu::Features::TEXTURE_COMPRESSION_BC);
    let (dimension, view_dim, depth_or_array_layers, kind) = match d.dim {
        Dim::D2 => (wgpu::TextureDimension::D2, wgpu::TextureViewDimension::D2, 1, SamplerKind::Dim2),
        Dim::Cube => (wgpu::TextureDimension::D2, wgpu::TextureViewDimension::Cube, 6, SamplerKind::Cube),
        Dim::Volume => (wgpu::TextureDimension::D3, wgpu::TextureViewDimension::D3, d.depth, SamplerKind::Volume),
    };
    if d.mip_count > 32 - d.width.max(d.height).max(d.depth).leading_zeros() {
        return None;
    }
    let decoded = if cpu { Some(decode_all(d)?) } else { None };
    let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
    let t = device.create_texture_with_data(
        queue,
        &wgpu::TextureDescriptor {
            label: Some("dds"),
            size: wgpu::Extent3d { width: d.width, height: d.height, depth_or_array_layers },
            mip_level_count: d.mip_count,
            sample_count: 1,
            dimension,
            format: if cpu { if srgb { wgpu::TextureFormat::Rgba8UnormSrgb } else { wgpu::TextureFormat::Rgba8Unorm } } else { format(d.format, srgb) },
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        },
        wgpu::util::TextureDataOrder::LayerMajor,
        decoded.as_deref().unwrap_or(d.payload),
    );
    let view = t.create_view(&wgpu::TextureViewDescriptor { dimension: Some(view_dim), ..Default::default() });
    scope.pop().await.is_none().then_some(GpuTexture { texture: t, view, kind })
}

/// Every (layer, mip) of `d` as RGBA8, in the `LayerMajor` order of `create_texture_with_data`.
fn decode_all(d: &Dds<'_>) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    for layer in 0..d.layers() {
        for (level, m) in d.mips().iter().enumerate() {
            out.extend(ss_assets::bcdecode::decode(d.format, m.width, m.height, d.subresource(layer, level as u32)?)?);
        }
    }
    Some(out)
}

fn address(raw: u32) -> wgpu::AddressMode {
    match raw {
        2 => wgpu::AddressMode::ClampToEdge,
        _ => wgpu::AddressMode::Repeat,
    }
}

/// Sampler states of a record. WebGPU has no LOD bias; anisotropy needs linear filters everywhere. **[inf]** wrap for raw 0, clamp for 2.
pub fn sampler(device: &wgpu::Device, s: &SamplerStates) -> wgpu::Sampler {
    let linear = s.mag_filter >= 2 && s.min_filter >= 2 && s.mip_filter >= 2;
    let aniso = if linear && s.min_filter == 3 { s.max_anisotropy.clamp(1, 16) as u16 } else { 1 };
    device.create_sampler(&wgpu::SamplerDescriptor {
        address_mode_u: address(s.address[0]),
        address_mode_v: address(s.address[1]),
        address_mode_w: address(s.address[2]),
        mag_filter: if s.mag_filter >= 2 { wgpu::FilterMode::Linear } else { wgpu::FilterMode::Nearest },
        min_filter: if s.min_filter >= 2 { wgpu::FilterMode::Linear } else { wgpu::FilterMode::Nearest },
        mipmap_filter: if s.mip_filter >= 2 { wgpu::MipmapFilterMode::Linear } else { wgpu::MipmapFilterMode::Nearest },
        anisotropy_clamp: aniso,
        ..Default::default()
    })
}
