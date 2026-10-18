//! Texture banks (`.textures`, `SXET`) as straight-alpha RGBA images addressed by the stem of a movie's `ExternalImage` file.
//!
//! The container name of a texture is `<stem>_DXT5`, `<stem>_DXT1` or `<stem>_RAW`; a movie names `<stem>.tga`. Only banks whose
//! images are embedded carry pixels (the `FE_*` banks); the HUD bank is "doubled" and holds 1 x 1 stubs (docs/47 section 4).
use std::collections::HashMap;

use ss_assets::bcdecode;
use ss_assets::texture::{streamtex_images, Dds, Dim, PixelFormat, Sxet};
use ss_hud::Image;

#[derive(Default)]
pub struct Bank {
    images: HashMap<String, Image>,
    /// Entries seen without usable pixels (1 x 1 stubs, streamed halves, undecodable formats).
    pub skipped: usize,
}

fn stem(name: &str) -> String {
    let l = name.to_ascii_lowercase();
    for suffix in ["_dxt5", "_dxt4", "_dxt3", "_dxt1", "_raw"] {
        if let Some(s) = l.strip_suffix(suffix) {
            return s.to_string();
        }
    }
    l
}

/// Mip 0 of a 2D DDS as straight RGBA8.
pub fn decode_dds(d: &Dds<'_>) -> Option<Image> {
    let (w, h) = (d.width as usize, d.height as usize);
    let top = d.subresource(0, 0)?;
    let mut rgba = match d.format {
        PixelFormat::Bgra8 => top.chunks_exact(4).flat_map(|p| [p[2], p[1], p[0], p[3]]).collect(),
        f => bcdecode::decode(f, d.width, d.height, top)?,
    };
    if d.premultiplied {
        for p in rgba.chunks_exact_mut(4) {
            let a = u32::from(p[3]);
            if a != 0 && a != 255 {
                for c in &mut p[..3] {
                    *c = (u32::from(*c) * 255 / a).min(255) as u8;
                }
            }
        }
    }
    (rgba.len() == w * h * 4).then_some(Image { w, h, rgba })
}

impl Bank {
    /// Adds every embedded image of a container that has a name tail.
    pub fn add_sxet(&mut self, bytes: &[u8]) -> Option<usize> {
        self.add_sxet_streamed(bytes, None)
    }

    /// Like [`Bank::add_sxet`]; `streamtex` is the container's `.streamtex` entry (docs/47 section 5), which replaces the 1 x 1 stub of a
    /// resident doubled container by the full image of the same name.
    pub fn add_sxet_streamed(&mut self, bytes: &[u8], streamtex: Option<&[u8]>) -> Option<usize> {
        let s = Sxet::parse(bytes).ok()?;
        let full = streamtex.filter(|_| s.has_streamtex_halves()).and_then(|d| streamtex_images(d).ok().map(|r| (d, r)));
        let mut added = 0;
        for (i, (_, name)) in s.names.iter().enumerate() {
            let dds = match &full {
                Some((d, r)) => r.get(i).and_then(|r| Dds::parse(&d[r.clone()]).ok()),
                None => s.dds(bytes, i).ok().filter(|d| d.width * d.height > 1),
            };
            let img = dds.filter(|d| d.dim == Dim::D2).and_then(|d| decode_dds(&d));
            match img {
                Some(img) => {
                    self.images.insert(stem(name), img);
                    added += 1;
                }
                None => self.skipped += 1,
            }
        }
        Some(added)
    }

    pub fn get(&self, stem: &str) -> Option<&Image> {
        self.images.get(&stem.to_ascii_lowercase())
    }

    pub fn len(&self) -> usize {
        self.images.len()
    }

    pub fn is_empty(&self) -> bool {
        self.images.is_empty()
    }

    /// Insert for tests and callers that decode elsewhere.
    pub fn insert(&mut self, name: &str, img: Image) {
        self.images.insert(stem(name), img);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stems_drop_the_format_suffix() {
        assert_eq!(stem("FE_cornerBracketSmall_DXT5"), "fe_cornerbracketsmall");
        assert_eq!(stem("FE_episode_barsheen_RAW"), "fe_episode_barsheen");
        assert_eq!(stem("plain"), "plain");
    }

    #[test]
    fn lookup_ignores_case() {
        let mut b = Bank::default();
        b.insert("Foo_DXT1", Image { w: 1, h: 1, rgba: vec![1, 2, 3, 4] });
        assert!(b.get("FOO").is_some());
    }
}
