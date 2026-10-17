use crate::action::{Action, disassemble};
use crate::reader::{FormatError, Reader, err};
use crate::shape::{DefineShape, ShapeRecord, define_shape, glyph};
use crate::types::{ColorTransform, Matrix, Rect, Rgba};

/// Tag codes used by the shipped movies (SWF 8 plus the GFx 1000+ range).
pub mod code {
    pub const END: u16 = 0;
    pub const SHOW_FRAME: u16 = 1;
    pub const DEFINE_SHAPE: u16 = 2;
    pub const SET_BACKGROUND_COLOR: u16 = 9;
    pub const DO_ACTION: u16 = 12;
    pub const START_SOUND: u16 = 15;
    pub const DEFINE_SHAPE2: u16 = 22;
    pub const PLACE_OBJECT2: u16 = 26;
    pub const REMOVE_OBJECT2: u16 = 28;
    pub const DEFINE_SHAPE3: u16 = 32;
    pub const DEFINE_BUTTON2: u16 = 34;
    pub const DEFINE_EDIT_TEXT: u16 = 37;
    pub const DEFINE_SPRITE: u16 = 39;
    pub const FRAME_LABEL: u16 = 43;
    pub const DEFINE_MORPH_SHAPE: u16 = 46;
    pub const SOUND_STREAM_HEAD2: u16 = 45;
    pub const EXPORT_ASSETS: u16 = 56;
    pub const DO_INIT_ACTION: u16 = 59;
    pub const FILE_ATTRIBUTES: u16 = 69;
    pub const PLACE_OBJECT3: u16 = 70;
    pub const IMPORT_ASSETS2: u16 = 71;
    pub const CSM_TEXT_SETTINGS: u16 = 74;
    pub const DEFINE_FONT3: u16 = 75;
    pub const METADATA: u16 = 77;
    pub const DEFINE_SHAPE4: u16 = 83;
    pub const GFX_EXPORTER_INFO: u16 = 1000;
    pub const GFX_EXTERNAL_IMAGE: u16 = 1001;
}

#[derive(Debug, Clone, PartialEq)]
pub enum Tag {
    End,
    ShowFrame,
    SetBackgroundColor(Rgba),
    FileAttributes(u32),
    Metadata(String),
    DefineShape(DefineShape),
    /// Header only: the fill/line/edge arrays of morph shapes are kept raw.
    DefineMorphShape { id: u16, start_bounds: Rect, end_bounds: Rect, rest: Vec<u8> },
    DefineEditText(EditText),
    DefineSprite(Sprite),
    DefineButton2(Button2),
    DefineFont3(Font3),
    CsmTextSettings { id: u16, flags: u8, thickness: f32, sharpness: f32 },
    PlaceObject(Place),
    RemoveObject2 { depth: u16 },
    FrameLabel { label: String, anchor: bool },
    ExportAssets(Vec<(u16, String)>),
    ImportAssets2 { url: String, assets: Vec<(u16, String)> },
    DoAction(Vec<Action>),
    DoInitAction { sprite_id: u16, actions: Vec<Action> },
    StartSound(Vec<u8>),
    SoundStreamHead2(Vec<u8>),
    ExporterInfo(ExporterInfo),
    ExternalImage(ExternalImage),
    Unknown { code: u16, data: Vec<u8> },
}

/// GFx 2.x exporter record (tag 1000).
#[derive(Debug, Clone, PartialEq)]
pub struct ExporterInfo {
    pub version: u16,
    pub flags: u32,
    pub bitmap_format: u16,
    pub prefix: String,
    pub movie_name: String,
}

/// A bitmap left outside the movie (tag 1001); `file_name` is a `.tga` in every shipped movie.
#[derive(Debug, Clone, PartialEq)]
pub struct ExternalImage {
    pub id: u16,
    pub format: u16,
    pub width: u16,
    pub height: u16,
    pub name: String,
    pub file_name: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Sprite {
    pub id: u16,
    pub frame_count: u16,
    pub tags: Vec<Tag>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct EditText {
    pub id: u16,
    pub bounds: Rect,
    /// First flag byte (HasText 0x80, WordWrap, Multiline, Password, ReadOnly, HasTextColor, HasMaxLength, HasFont 0x01)
    /// and second (HasFontClass 0x80, AutoSize, HasLayout, NoSelect, Border, WasStatic, HTML 0x02, UseOutlines 0x01).
    pub flags: (u8, u8),
    pub font_id: Option<u16>,
    pub font_class: Option<String>,
    pub font_height: Option<u16>,
    pub color: Option<Rgba>,
    pub max_length: Option<u16>,
    /// (align, left margin, right margin, indent, leading)
    pub layout: Option<(u8, u16, u16, u16, i16)>,
    pub variable: String,
    pub text: Option<String>,
}

impl EditText {
    pub fn is_html(&self) -> bool {
        self.flags.1 & 2 != 0
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Filter {
    pub kind: u8,
    pub data: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ClipAction {
    pub event_flags: u32,
    pub key_code: Option<u8>,
    pub actions: Vec<Action>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Place {
    /// 2 for PlaceObject2, 3 for PlaceObject3.
    pub version: u8,
    pub is_move: bool,
    pub depth: u16,
    pub class_name: Option<String>,
    pub character: Option<u16>,
    pub matrix: Option<Matrix>,
    pub color_transform: Option<ColorTransform>,
    pub ratio: Option<u16>,
    pub name: Option<String>,
    pub clip_depth: Option<u16>,
    pub filters: Vec<Filter>,
    pub blend_mode: Option<u8>,
    pub cache_as_bitmap: Option<u8>,
    pub clip_actions: Vec<ClipAction>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ButtonRecord {
    /// StateUp 1, Over 2, Down 4, HitTest 8, HasFilterList 0x10, HasBlendMode 0x20.
    pub states: u8,
    pub character: u16,
    pub depth: u16,
    pub matrix: Matrix,
    pub color_transform: ColorTransform,
    pub filters: Vec<Filter>,
    pub blend_mode: Option<u8>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ButtonCondAction {
    /// Idle/over/down transitions in bits 0..8, key code in bits 9..15.
    pub conditions: u16,
    pub actions: Vec<Action>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Button2 {
    pub id: u16,
    pub track_as_menu: bool,
    pub records: Vec<ButtonRecord>,
    pub cond_actions: Vec<ButtonCondAction>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Font3 {
    pub id: u16,
    /// HasLayout 0x80, ShiftJIS 0x40, SmallText 0x20, ANSI 0x10, WideOffsets 8, WideCodes 4, Italic 2, Bold 1.
    pub flags: u8,
    pub language: u8,
    pub name: String,
    pub glyphs: Vec<Vec<ShapeRecord>>,
    pub codes: Vec<u16>,
    /// (ascent, descent, leading, advances, bounds, kerning (left, right, adjust))
    pub layout: Option<FontLayout>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct FontLayout {
    pub ascent: i16,
    pub descent: i16,
    pub leading: i16,
    pub advances: Vec<i16>,
    pub bounds: Vec<Rect>,
    pub kerning: Vec<(u16, u16, i16)>,
}

fn filters(r: &mut Reader) -> Result<Vec<Filter>, FormatError> {
    let n = r.u8()?;
    let mut out = Vec::new();
    for _ in 0..n {
        let kind = r.u8()?;
        let len = match kind {
            0 => 23,
            1 => 9,
            2 => 15,
            3 => 27,
            4 | 7 => {
                let c = r.d.get(r.p).copied().ok_or_else(|| FormatError("truncated filter".into()))? as usize;
                1 + 5 * c + 19
            }
            5 => {
                let (x, y) = (r.d.get(r.p).copied().unwrap_or(0) as usize, r.d.get(r.p + 1).copied().unwrap_or(0) as usize);
                2 + 8 + 4 * x * y + 4 + 1
            }
            6 => 80,
            k => return err(format!("filter type {k}")),
        };
        out.push(Filter { kind, data: r.raw(len)?.to_vec() });
    }
    Ok(out)
}

fn clip_actions(r: &mut Reader) -> Result<Vec<ClipAction>, FormatError> {
    r.u16()?;
    r.u32()?;
    let mut out = Vec::new();
    loop {
        let event_flags = r.u32()?;
        if event_flags == 0 {
            return Ok(out);
        }
        let size = r.u32()? as usize;
        let mut body = Reader::new(r.raw(size)?);
        let key_code = if event_flags & 0x20000 != 0 { Some(body.u8()?) } else { None };
        out.push(ClipAction { event_flags, key_code, actions: disassemble(&body.d[body.p..])? });
    }
}

fn place(r: &mut Reader, version: u8) -> Result<Place, FormatError> {
    let flags = r.u8()?;
    let flags2 = if version == 3 { r.u8()? } else { 0 };
    let depth = r.u16()?;
    let class_name = if version == 3 && (flags2 & 8 != 0 || (flags2 & 0x10 != 0 && flags & 2 != 0)) { Some(r.cstr()?) } else { None };
    let character = if flags & 2 != 0 { Some(r.u16()?) } else { None };
    let matrix = if flags & 4 != 0 { Some(Matrix::read(r)?) } else { None };
    let color_transform = if flags & 8 != 0 { Some(ColorTransform::read(r, true)?) } else { None };
    let ratio = if flags & 0x10 != 0 { Some(r.u16()?) } else { None };
    let name = if flags & 0x20 != 0 { Some(r.cstr()?) } else { None };
    let clip_depth = if flags & 0x40 != 0 { Some(r.u16()?) } else { None };
    let filters = if flags2 & 1 != 0 { filters(r)? } else { Vec::new() };
    let blend_mode = if flags2 & 2 != 0 { Some(r.u8()?) } else { None };
    let cache_as_bitmap = if flags2 & 4 != 0 { Some(r.u8()?) } else { None };
    let clip_actions = if flags & 0x80 != 0 { clip_actions(r)? } else { Vec::new() };
    Ok(Place {
        version,
        is_move: flags & 1 != 0,
        depth,
        class_name,
        character,
        matrix,
        color_transform,
        ratio,
        name,
        clip_depth,
        filters,
        blend_mode,
        cache_as_bitmap,
        clip_actions,
    })
}

fn button2(r: &mut Reader) -> Result<Button2, FormatError> {
    let id = r.u16()?;
    let track_as_menu = r.u8()? & 1 != 0;
    let action_offset = r.u16()? as usize;
    let actions_at = r.p - 2 + action_offset;
    let mut records = Vec::new();
    loop {
        let states = r.u8()?;
        if states == 0 {
            break;
        }
        let character = r.u16()?;
        let depth = r.u16()?;
        let matrix = Matrix::read(r)?;
        let color_transform = ColorTransform::read(r, true)?;
        let filters = if states & 0x10 != 0 { filters(r)? } else { Vec::new() };
        let blend_mode = if states & 0x20 != 0 { Some(r.u8()?) } else { None };
        records.push(ButtonRecord { states, character, depth, matrix, color_transform, filters, blend_mode });
    }
    let mut cond_actions = Vec::new();
    if action_offset != 0 {
        if r.p != actions_at {
            return err("button action offset does not point after the records");
        }
        loop {
            let size = r.u16()? as usize;
            let conditions = r.u16()?;
            let body = if size == 0 { r.raw(r.remaining())? } else { r.raw(size - 4)? };
            cond_actions.push(ButtonCondAction { conditions, actions: disassemble(body)? });
            if size == 0 {
                break;
            }
        }
    }
    Ok(Button2 { id, track_as_menu, records, cond_actions })
}

fn font3(r: &mut Reader) -> Result<Font3, FormatError> {
    let id = r.u16()?;
    let flags = r.u8()?;
    let language = r.u8()?;
    let name = r.pstr()?;
    let n = r.u16()? as usize;
    let wide_offsets = flags & 8 != 0;
    let wide_codes = flags & 4 != 0;
    let table_start = r.p;
    let mut offsets = Vec::with_capacity(n);
    for _ in 0..n {
        offsets.push(if wide_offsets { r.u32()? as usize } else { r.u16()? as usize });
    }
    let code_table = if wide_offsets { r.u32()? as usize } else { r.u16()? as usize };
    let mut glyphs = Vec::with_capacity(n);
    for i in 0..n {
        let end = if i + 1 < n { offsets[i + 1] } else { code_table };
        let (a, b) = (table_start + offsets[i], table_start + end);
        if a > b || b > r.d.len() {
            return err(format!("font glyph {i}: offsets {a:#x}..{b:#x}"));
        }
        glyphs.push(glyph(&mut Reader::new(&r.d[a..b]))?);
    }
    r.p = table_start + code_table;
    let mut codes = Vec::with_capacity(n);
    for _ in 0..n {
        codes.push(if wide_codes { r.u16()? } else { r.u8()? as u16 });
    }
    // Fonts without glyphs (kerning-only stubs) carry a layout block although HasLayout is clear.
    let layout = if flags & 0x80 != 0 || r.remaining() > 0 {
        let (ascent, descent, leading) = (r.i16()?, r.i16()?, r.i16()?);
        let advances = (0..n).map(|_| r.i16()).collect::<Result<_, _>>()?;
        let bounds = (0..n).map(|_| Rect::read(r)).collect::<Result<_, _>>()?;
        let mut kerning = Vec::new();
        for _ in 0..r.u16()? {
            let (a, b) = if wide_codes { (r.u16()?, r.u16()?) } else { (r.u8()? as u16, r.u8()? as u16) };
            kerning.push((a, b, r.i16()?));
        }
        Some(FontLayout { ascent, descent, leading, advances, bounds, kerning })
    } else {
        None
    };
    Ok(Font3 { id, flags, language, name, glyphs, codes, layout })
}

fn edit_text(r: &mut Reader) -> Result<EditText, FormatError> {
    let id = r.u16()?;
    let bounds = Rect::read(r)?;
    let (f1, f2) = (r.u8()?, r.u8()?);
    let font_id = if f1 & 1 != 0 { Some(r.u16()?) } else { None };
    let font_class = if f2 & 0x80 != 0 { Some(r.cstr()?) } else { None };
    let font_height = if f1 & 1 != 0 || f2 & 0x80 != 0 { Some(r.u16()?) } else { None };
    let color = if f1 & 4 != 0 { Some(Rgba::read(r, true)?) } else { None };
    let max_length = if f1 & 2 != 0 { Some(r.u16()?) } else { None };
    let layout = if f2 & 0x20 != 0 { Some((r.u8()?, r.u16()?, r.u16()?, r.u16()?, r.i16()?)) } else { None };
    let variable = r.cstr()?;
    let text = if f1 & 0x80 != 0 { Some(r.cstr()?) } else { None };
    Ok(EditText { id, bounds, flags: (f1, f2), font_id, font_class, font_height, color, max_length, layout, variable, text })
}

fn assets(r: &mut Reader) -> Result<Vec<(u16, String)>, FormatError> {
    let n = r.u16()?;
    (0..n).map(|_| Ok((r.u16()?, r.cstr()?))).collect()
}

fn typed(code: u16, d: &[u8]) -> Result<Tag, FormatError> {
    use code::*;
    let mut r = Reader::new(d);
    let r = &mut r;
    let tag = match code {
        END => Tag::End,
        SHOW_FRAME => Tag::ShowFrame,
        SET_BACKGROUND_COLOR => Tag::SetBackgroundColor(Rgba::read(r, false)?),
        FILE_ATTRIBUTES => Tag::FileAttributes(r.u32()?),
        METADATA => Tag::Metadata(r.cstr()?),
        DEFINE_SHAPE => Tag::DefineShape(define_shape(r, 1)?),
        DEFINE_SHAPE2 => Tag::DefineShape(define_shape(r, 2)?),
        DEFINE_SHAPE3 => Tag::DefineShape(define_shape(r, 3)?),
        DEFINE_SHAPE4 => Tag::DefineShape(define_shape(r, 4)?),
        DEFINE_MORPH_SHAPE => {
            let id = r.u16()?;
            let (start_bounds, end_bounds) = (Rect::read(r)?, Rect::read(r)?);
            let rest = r.raw(r.remaining())?.to_vec();
            Tag::DefineMorphShape { id, start_bounds, end_bounds, rest }
        }
        DEFINE_EDIT_TEXT => Tag::DefineEditText(edit_text(r)?),
        DEFINE_SPRITE => {
            let id = r.u16()?;
            let frame_count = r.u16()?;
            let inner = tags(&d[r.p..])?;
            r.p = d.len();
            Tag::DefineSprite(Sprite { id, frame_count, tags: inner })
        }
        DEFINE_BUTTON2 => Tag::DefineButton2(button2(r)?),
        DEFINE_FONT3 => Tag::DefineFont3(font3(r)?),
        CSM_TEXT_SETTINGS => {
            let id = r.u16()?;
            let flags = r.u8()?;
            let (thickness, sharpness) = (r.f32()?, r.f32()?);
            r.u8()?;
            Tag::CsmTextSettings { id, flags, thickness, sharpness }
        }
        PLACE_OBJECT2 => Tag::PlaceObject(place(r, 2)?),
        PLACE_OBJECT3 => Tag::PlaceObject(place(r, 3)?),
        REMOVE_OBJECT2 => Tag::RemoveObject2 { depth: r.u16()? },
        FRAME_LABEL => {
            let label = r.cstr()?;
            Tag::FrameLabel { label, anchor: r.remaining() == 1 && r.u8()? == 1 }
        }
        EXPORT_ASSETS => Tag::ExportAssets(assets(r)?),
        IMPORT_ASSETS2 => {
            let url = r.cstr()?;
            if r.u16()? != 1 {
                return err("ImportAssets2 reserved bytes are not 01 00");
            }
            Tag::ImportAssets2 { url, assets: assets(r)? }
        }
        DO_ACTION => return Ok(Tag::DoAction(disassemble(d)?)),
        DO_INIT_ACTION => return Ok(Tag::DoInitAction { sprite_id: r.u16()?, actions: disassemble(&d[2..])? }),
        START_SOUND => return Ok(Tag::StartSound(d.to_vec())),
        SOUND_STREAM_HEAD2 => return Ok(Tag::SoundStreamHead2(d.to_vec())),
        GFX_EXPORTER_INFO => {
            let version = r.u16()?;
            let flags = r.u32()?;
            let bitmap_format = r.u16()?;
            Tag::ExporterInfo(ExporterInfo { version, flags, bitmap_format, prefix: r.pstr()?, movie_name: r.pstr()? })
        }
        GFX_EXTERNAL_IMAGE => Tag::ExternalImage(ExternalImage {
            id: r.u16()?,
            format: r.u16()?,
            width: r.u16()?,
            height: r.u16()?,
            name: r.pstr()?,
            file_name: r.pstr()?,
        }),
        _ => return Ok(Tag::Unknown { code, data: d.to_vec() }),
    };
    r.align();
    if r.remaining() != 0 {
        return err(format!("tag {code}: {} unread bytes", r.remaining()));
    }
    Ok(tag)
}

/// Reads tags up to and including `End` and requires the buffer to end there.
pub(crate) fn tags(d: &[u8]) -> Result<Vec<Tag>, FormatError> {
    let mut r = Reader::new(d);
    let mut out = Vec::new();
    loop {
        let h = r.u16()?;
        let code = h >> 6;
        let mut len = (h & 63) as usize;
        if len == 63 {
            len = r.u32()? as usize;
        }
        let body = r.raw(len)?;
        out.push(typed(code, body).map_err(|e| FormatError(format!("tag {code} at {:#x}: {e}", r.p - len)))?);
        if code == 0 {
            break;
        }
    }
    if r.remaining() != 0 {
        return err(format!("{} bytes after the End tag", r.remaining()));
    }
    Ok(out)
}
