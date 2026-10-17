use crate::action::Action;
use crate::reader::{FormatError, Reader, err};
use crate::tags::{ExporterInfo, ExternalImage, Font3, Tag, tags};
use crate::types::Rect;

/// ```text
/// byte 0   1   2   3   4          8
///      +---+---+---+---+----------+------------------------------------------
///      | G | F | X | 8 | file len | RECT frame size, u16 frame rate (8.8), u16 frame count, tags...
///      +---+---+---+---+----------+------------------------------------------
/// tag header: u16 = (code << 6) | len; len == 63 -> u32 length follows
/// ```
#[derive(Debug, Clone, PartialEq)]
pub struct GfxFile {
    pub version: u8,
    pub frame_size: Rect,
    pub frame_rate: f32,
    pub frame_count: u16,
    pub tags: Vec<Tag>,
}

/// Where an action block sits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlockKind {
    DoAction,
    DoInitAction,
    ClipAction,
    ButtonAction,
}

impl GfxFile {
    pub fn parse(d: &[u8]) -> Result<Self, FormatError> {
        let mut r = Reader::new(d);
        if r.raw(3)? != b"GFX" {
            return err("not a GFX file");
        }
        let version = r.u8()?;
        if r.u32()? as usize != d.len() {
            return err("GFX length field differs from the file size");
        }
        let frame_size = Rect::read(&mut r)?;
        let rate = r.u16()?;
        let frame_count = r.u16()?;
        Ok(GfxFile { version, frame_size, frame_rate: rate as f32 / 256.0, frame_count, tags: tags(&d[r.p..])? })
    }

    /// Visits every tag, descending into sprites.
    pub fn walk<'a>(&'a self, f: &mut impl FnMut(&'a Tag)) {
        fn go<'a>(ts: &'a [Tag], f: &mut impl FnMut(&'a Tag)) {
            for t in ts {
                f(t);
                if let Tag::DefineSprite(s) = t {
                    go(&s.tags, f);
                }
            }
        }
        go(&self.tags, f);
    }

    /// Every action block of the movie: frame scripts, init scripts, clip and button handlers.
    pub fn action_blocks(&self) -> Vec<(BlockKind, &[Action])> {
        let mut out = Vec::new();
        self.walk(&mut |t| match t {
            Tag::DoAction(a) => out.push((BlockKind::DoAction, a.as_slice())),
            Tag::DoInitAction { actions, .. } => out.push((BlockKind::DoInitAction, actions.as_slice())),
            Tag::PlaceObject(p) => out.extend(p.clip_actions.iter().map(|c| (BlockKind::ClipAction, c.actions.as_slice()))),
            Tag::DefineButton2(b) => out.extend(b.cond_actions.iter().map(|c| (BlockKind::ButtonAction, c.actions.as_slice()))),
            _ => {}
        });
        out
    }

    pub fn exporter_info(&self) -> Option<&ExporterInfo> {
        self.tags.iter().find_map(|t| if let Tag::ExporterInfo(e) = t { Some(e) } else { None })
    }

    pub fn external_images(&self) -> impl Iterator<Item = &ExternalImage> {
        self.tags.iter().filter_map(|t| if let Tag::ExternalImage(e) = t { Some(e) } else { None })
    }

    /// Symbols the movie exports: (character id, linkage name).
    pub fn exports(&self) -> impl Iterator<Item = &(u16, String)> {
        self.tags.iter().filter_map(|t| if let Tag::ExportAssets(a) = t { Some(a) } else { None }).flatten()
    }

    /// Symbols imported from other movies: (url, character id, linkage name).
    pub fn imports(&self) -> impl Iterator<Item = (&str, u16, &str)> {
        self.tags.iter().filter_map(|t| if let Tag::ImportAssets2 { url, assets } = t { Some((url, assets)) } else { None }).flat_map(
            |(u, a)| a.iter().map(move |(id, n)| (u.as_str(), *id, n.as_str())),
        )
    }

    pub fn fonts(&self) -> impl Iterator<Item = &Font3> {
        self.tags.iter().filter_map(|t| if let Tag::DefineFont3(f) = t { Some(f) } else { None })
    }
}
