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

/// Little-endian byte cursor with an MSB-first bit cursor on top (SWF packs records with both).
pub(crate) struct Reader<'a> {
    pub d: &'a [u8],
    pub p: usize,
    bit: u8,
}

impl<'a> Reader<'a> {
    pub fn new(d: &'a [u8]) -> Self {
        Reader { d, p: 0, bit: 0 }
    }

    pub fn remaining(&self) -> usize {
        self.d.len() - self.p
    }

    pub fn align(&mut self) {
        if self.bit != 0 {
            self.bit = 0;
            self.p += 1;
        }
    }

    pub fn raw(&mut self, n: usize) -> Result<&'a [u8], FormatError> {
        self.align();
        match self.p.checked_add(n).filter(|&e| e <= self.d.len()) {
            Some(e) => {
                let s = &self.d[self.p..e];
                self.p = e;
                Ok(s)
            }
            None => err(format!("truncated: need {n} bytes at {:#x} of {:#x}", self.p, self.d.len())),
        }
    }

    pub fn u8(&mut self) -> Result<u8, FormatError> {
        Ok(self.raw(1)?[0])
    }
    pub fn u16(&mut self) -> Result<u16, FormatError> {
        Ok(u16::from_le_bytes(self.raw(2)?.try_into().unwrap()))
    }
    pub fn i16(&mut self) -> Result<i16, FormatError> {
        Ok(self.u16()? as i16)
    }
    pub fn u32(&mut self) -> Result<u32, FormatError> {
        Ok(u32::from_le_bytes(self.raw(4)?.try_into().unwrap()))
    }
    pub fn f32(&mut self) -> Result<f32, FormatError> {
        Ok(f32::from_bits(self.u32()?))
    }

    /// NUL-terminated string; bytes are mapped one to one to chars.
    pub fn cstr(&mut self) -> Result<String, FormatError> {
        self.align();
        let Some(n) = self.d[self.p..].iter().position(|&c| c == 0) else {
            return err(format!("unterminated string at {:#x}", self.p));
        };
        let s = self.d[self.p..self.p + n].iter().map(|&c| c as char).collect();
        self.p += n + 1;
        Ok(s)
    }

    /// Length byte then that many bytes (GFx tags).
    pub fn pstr(&mut self) -> Result<String, FormatError> {
        let n = self.u8()? as usize;
        Ok(self.raw(n)?.iter().map(|&c| c as char).collect())
    }

    pub fn bits(&mut self, n: u32) -> Result<u32, FormatError> {
        let mut v = 0u32;
        for _ in 0..n {
            let Some(&b) = self.d.get(self.p) else { return err("truncated in a bit field") };
            v = (v << 1) | ((b >> (7 - self.bit)) & 1) as u32;
            self.bit += 1;
            if self.bit == 8 {
                self.bit = 0;
                self.p += 1;
            }
        }
        Ok(v)
    }

    pub fn flag(&mut self) -> Result<bool, FormatError> {
        Ok(self.bits(1)? != 0)
    }

    pub fn sbits(&mut self, n: u32) -> Result<i32, FormatError> {
        if n == 0 {
            return Ok(0);
        }
        let v = self.bits(n)?;
        Ok(((v << (32 - n)) as i32) >> (32 - n))
    }
}
