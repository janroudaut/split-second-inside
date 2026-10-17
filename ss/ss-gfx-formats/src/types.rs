use crate::reader::{FormatError, Reader};

/// Twips (1/20 pixel).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Rect {
    pub xmin: i32,
    pub xmax: i32,
    pub ymin: i32,
    pub ymax: i32,
}

impl Rect {
    pub(crate) fn read(r: &mut Reader) -> Result<Rect, FormatError> {
        let n = r.bits(5)?;
        let v = Rect { xmin: r.sbits(n)?, xmax: r.sbits(n)?, ymin: r.sbits(n)?, ymax: r.sbits(n)? };
        r.align();
        Ok(v)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Rgba {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Rgba {
    pub(crate) fn read(r: &mut Reader, alpha: bool) -> Result<Rgba, FormatError> {
        Ok(Rgba { r: r.u8()?, g: r.u8()?, b: r.u8()?, a: if alpha { r.u8()? } else { 255 } })
    }
}

/// Scale and rotate-skew as 16.16 fixed point, translation in twips.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Matrix {
    pub scale: Option<(f32, f32)>,
    pub rotate_skew: Option<(f32, f32)>,
    pub translate: (i32, i32),
}

impl Matrix {
    pub(crate) fn read(r: &mut Reader) -> Result<Matrix, FormatError> {
        let fixed = |v: i32| v as f32 / 65536.0;
        let scale = if r.flag()? {
            let n = r.bits(5)?;
            Some((fixed(r.sbits(n)?), fixed(r.sbits(n)?)))
        } else {
            None
        };
        let rotate_skew = if r.flag()? {
            let n = r.bits(5)?;
            Some((fixed(r.sbits(n)?), fixed(r.sbits(n)?)))
        } else {
            None
        };
        let n = r.bits(5)?;
        let translate = (r.sbits(n)?, r.sbits(n)?);
        r.align();
        Ok(Matrix { scale, rotate_skew, translate })
    }
}

/// Multiply terms (8.8) and add terms, in R, G, B, A order; `None` when the flag is clear.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ColorTransform {
    pub mul: Option<[i32; 4]>,
    pub add: Option<[i32; 4]>,
}

impl ColorTransform {
    pub(crate) fn read(r: &mut Reader, alpha: bool) -> Result<ColorTransform, FormatError> {
        let has_add = r.flag()?;
        let has_mul = r.flag()?;
        let n = r.bits(4)?;
        let k = if alpha { 4 } else { 3 };
        let get = |r: &mut Reader, default: i32| -> Result<[i32; 4], FormatError> {
            let mut v = [default; 4];
            for x in v.iter_mut().take(k) {
                *x = r.sbits(n)?;
            }
            Ok(v)
        };
        let mul = if has_mul { Some(get(r, 256)?) } else { None };
        let add = if has_add { Some(get(r, 0)?) } else { None };
        r.align();
        Ok(ColorTransform { mul, add })
    }
}
