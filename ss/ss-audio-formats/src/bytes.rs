use std::fmt;

#[derive(Debug, Clone, PartialEq)]
pub struct FormatError(pub String);

impl fmt::Display for FormatError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for FormatError {}

pub(crate) fn err<T>(msg: impl Into<String>) -> Result<T, FormatError> {
    Err(FormatError(msg.into()))
}

/// Little-endian cursor over a byte slice.
pub(crate) struct Reader<'a> {
    pub d: &'a [u8],
    pub p: usize,
}

impl<'a> Reader<'a> {
    pub fn new(d: &'a [u8]) -> Self {
        Reader { d, p: 0 }
    }

    pub fn raw(&mut self, n: usize) -> Result<&'a [u8], FormatError> {
        let end = self.p.checked_add(n).filter(|&e| e <= self.d.len());
        let Some(end) = end else {
            return err(format!("truncated: need {n} bytes at {:#x}, file has {:#x}", self.p, self.d.len()));
        };
        let s = &self.d[self.p..end];
        self.p = end;
        Ok(s)
    }

    pub fn u16(&mut self) -> Result<u16, FormatError> {
        Ok(u16::from_le_bytes(self.raw(2)?.try_into().unwrap()))
    }

    pub fn u32(&mut self) -> Result<u32, FormatError> {
        Ok(u32::from_le_bytes(self.raw(4)?.try_into().unwrap()))
    }

    pub fn i32(&mut self) -> Result<i32, FormatError> {
        Ok(self.u32()? as i32)
    }

    pub fn f32(&mut self) -> Result<f32, FormatError> {
        Ok(f32::from_bits(self.u32()?))
    }

    /// Like [`Reader::string`], but a length of 0 (no bytes, no NUL) is the empty string.
    pub fn string_or_empty(&mut self) -> Result<String, FormatError> {
        if self.d.get(self.p..self.p + 4) == Some(&[0, 0, 0, 0]) {
            self.p += 4;
            return Ok(String::new());
        }
        self.string()
    }

    /// u32 length (NUL included) followed by that many bytes, the last one NUL.
    pub fn string(&mut self) -> Result<String, FormatError> {
        let at = self.p;
        let n = self.u32()? as usize;
        if n == 0 || n > 4096 {
            return err(format!("bad string length {n} at {at:#x}"));
        }
        let b = self.raw(n)?;
        if b[n - 1] != 0 || b[..n - 1].contains(&0) {
            return err(format!("string at {at:#x} is not NUL-terminated"));
        }
        Ok(b[..n - 1].iter().map(|&c| c as char).collect())
    }
}
