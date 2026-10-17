use crate::reader::{FormatError, Reader, err};
use crate::types::{Matrix, Rect, Rgba};

#[derive(Debug, Clone, PartialEq)]
pub struct GradientStop {
    pub ratio: u8,
    pub color: Rgba,
}

#[derive(Debug, Clone, PartialEq)]
pub enum FillStyle {
    Solid(Rgba),
    LinearGradient { matrix: Matrix, stops: Vec<GradientStop> },
    RadialGradient { matrix: Matrix, stops: Vec<GradientStop> },
    FocalGradient { matrix: Matrix, stops: Vec<GradientStop>, focal_point: f32 },
    /// `smoothed`/`repeating` follow the four bitmap fill types 0x40..0x43.
    Bitmap { bitmap_id: u16, matrix: Matrix, repeating: bool, smoothed: bool },
}

#[derive(Debug, Clone, PartialEq)]
pub struct LineStyle {
    pub width: u16,
    pub color: Rgba,
    /// DefineShape4 only: flags word (join, cap, no-scale, pixel hinting...) and miter limit.
    pub style2: Option<(u16, Option<f32>)>,
    pub fill: Option<FillStyle>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ShapeRecord {
    StyleChange {
        move_to: Option<(i32, i32)>,
        fill0: Option<u32>,
        fill1: Option<u32>,
        line: Option<u32>,
        new_styles: Option<Styles>,
    },
    Line { dx: i32, dy: i32 },
    Curve { cx: i32, cy: i32, ax: i32, ay: i32 },
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Styles {
    pub fills: Vec<FillStyle>,
    pub lines: Vec<LineStyle>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Shape {
    pub styles: Styles,
    pub records: Vec<ShapeRecord>,
}

fn gradient(r: &mut Reader, alpha: bool, focal: bool) -> Result<(Matrix, Vec<GradientStop>, f32), FormatError> {
    let m = Matrix::read(r)?;
    r.align();
    let _spread_interp = r.bits(4)?;
    let n = r.bits(4)?;
    let mut stops = Vec::new();
    for _ in 0..n {
        stops.push(GradientStop { ratio: r.u8()?, color: Rgba::read(r, alpha)? });
    }
    let fp = if focal { r.i16()? as f32 / 256.0 } else { 0.0 };
    Ok((m, stops, fp))
}

pub(crate) fn fill_style(r: &mut Reader, alpha: bool) -> Result<FillStyle, FormatError> {
    Ok(match r.u8()? {
        0x00 => FillStyle::Solid(Rgba::read(r, alpha)?),
        0x10 => {
            let (matrix, stops, _) = gradient(r, alpha, false)?;
            FillStyle::LinearGradient { matrix, stops }
        }
        0x12 => {
            let (matrix, stops, _) = gradient(r, alpha, false)?;
            FillStyle::RadialGradient { matrix, stops }
        }
        0x13 => {
            let (matrix, stops, focal_point) = gradient(r, alpha, true)?;
            FillStyle::FocalGradient { matrix, stops, focal_point }
        }
        t @ 0x40..=0x43 => {
            let bitmap_id = r.u16()?;
            let matrix = Matrix::read(r)?;
            FillStyle::Bitmap { bitmap_id, matrix, repeating: t & 1 == 0, smoothed: t < 0x42 }
        }
        t => return err(format!("fill style type {t:#x}")),
    })
}

fn count(r: &mut Reader, allow_ext: bool) -> Result<usize, FormatError> {
    let n = r.u8()? as usize;
    Ok(if n == 0xff && allow_ext { r.u16()? as usize } else { n })
}

/// `shape_version` is 1..=4 (DefineShape .. DefineShape4).
pub(crate) fn styles(r: &mut Reader, shape_version: u8) -> Result<Styles, FormatError> {
    let alpha = shape_version >= 3;
    let mut s = Styles::default();
    for _ in 0..count(r, shape_version >= 2)? {
        s.fills.push(fill_style(r, alpha)?);
    }
    for _ in 0..count(r, shape_version >= 2)? {
        s.lines.push(if shape_version == 4 {
            let width = r.u16()?;
            let flags = r.u16()?;
            // join style (bits 4-5) == 2 is miter and carries a limit; bit 3 is "has fill"
            let miter = if (flags >> 4) & 3 == 2 { Some(r.u16()? as f32 / 256.0) } else { None };
            if flags & 8 != 0 {
                LineStyle { width, color: Rgba::default(), style2: Some((flags, miter)), fill: Some(fill_style(r, true)?) }
            } else {
                LineStyle { width, color: Rgba::read(r, true)?, style2: Some((flags, miter)), fill: None }
            }
        } else {
            LineStyle { width: r.u16()?, color: Rgba::read(r, alpha)?, style2: None, fill: None }
        });
    }
    Ok(s)
}

/// Shape records after the style arrays; `styled` is false for font glyphs (no style change may add styles then).
pub(crate) fn records(r: &mut Reader, mut fill_bits: u32, mut line_bits: u32, shape_version: u8) -> Result<Vec<ShapeRecord>, FormatError> {
    let mut out = Vec::new();
    loop {
        if !r.flag()? {
            let flags = r.bits(5)?;
            if flags == 0 {
                break;
            }
            let move_to = if flags & 1 != 0 {
                let n = r.bits(5)?;
                Some((r.sbits(n)?, r.sbits(n)?))
            } else {
                None
            };
            let fill0 = if flags & 2 != 0 { Some(r.bits(fill_bits)?) } else { None };
            let fill1 = if flags & 4 != 0 { Some(r.bits(fill_bits)?) } else { None };
            let line = if flags & 8 != 0 { Some(r.bits(line_bits)?) } else { None };
            let new_styles = if flags & 16 != 0 {
                let s = styles(r, shape_version)?;
                fill_bits = r.bits(4)?;
                line_bits = r.bits(4)?;
                Some(s)
            } else {
                None
            };
            out.push(ShapeRecord::StyleChange { move_to, fill0, fill1, line, new_styles });
        } else if r.flag()? {
            let n = r.bits(4)? + 2;
            let (dx, dy) = if r.flag()? {
                (r.sbits(n)?, r.sbits(n)?)
            } else if r.flag()? {
                (0, r.sbits(n)?)
            } else {
                (r.sbits(n)?, 0)
            };
            out.push(ShapeRecord::Line { dx, dy });
        } else {
            let n = r.bits(4)? + 2;
            out.push(ShapeRecord::Curve { cx: r.sbits(n)?, cy: r.sbits(n)?, ax: r.sbits(n)?, ay: r.sbits(n)? });
        }
    }
    r.align();
    Ok(out)
}

pub(crate) fn shape_with_styles(r: &mut Reader, shape_version: u8) -> Result<Shape, FormatError> {
    let styles = styles(r, shape_version)?;
    let fill_bits = r.bits(4)?;
    let line_bits = r.bits(4)?;
    let records = records(r, fill_bits, line_bits, shape_version)?;
    Ok(Shape { styles, records })
}

/// Glyph outline: style bit widths then records.
pub(crate) fn glyph(r: &mut Reader) -> Result<Vec<ShapeRecord>, FormatError> {
    let fill_bits = r.bits(4)?;
    let line_bits = r.bits(4)?;
    records(r, fill_bits, line_bits, 1)
}

#[derive(Debug, Clone, PartialEq)]
pub struct DefineShape {
    pub version: u8,
    pub id: u16,
    pub bounds: Rect,
    /// DefineShape4: edge bounds and the flags byte (uses fill-winding, non-scaling, scaling strokes).
    pub edge_bounds: Option<(Rect, u8)>,
    pub shape: Shape,
}

pub(crate) fn define_shape(r: &mut Reader, version: u8) -> Result<DefineShape, FormatError> {
    let id = r.u16()?;
    let bounds = Rect::read(r)?;
    let edge_bounds = if version == 4 {
        let e = Rect::read(r)?;
        Some((e, r.u8()?))
    } else {
        None
    };
    Ok(DefineShape { version, id, bounds, edge_bounds, shape: shape_with_styles(r, version)? })
}
