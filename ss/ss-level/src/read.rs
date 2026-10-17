//! Little cursor over a byte slice; every read is bounds-checked and returns `Err` instead of panicking.
use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error {
    pub what: &'static str,
    pub at: usize,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} @{:#x}", self.what, self.at)
    }
}

impl std::error::Error for Error {}

pub type Result<T> = std::result::Result<T, Error>;

pub fn err<T>(what: &'static str, at: usize) -> Result<T> {
    Err(Error { what, at })
}

pub struct Reader<'a> {
    pub d: &'a [u8],
    pub at: usize,
}

impl<'a> Reader<'a> {
    pub fn new(d: &'a [u8]) -> Self {
        Reader { d, at: 0 }
    }

    pub fn bytes(&mut self, n: usize) -> Result<&'a [u8]> {
        let end = self.at.checked_add(n).filter(|&e| e <= self.d.len());
        let Some(end) = end else { return err("read past end", self.at) };
        let s = &self.d[self.at..end];
        self.at = end;
        Ok(s)
    }

    pub fn u32(&mut self) -> Result<u32> {
        self.bytes(4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    pub fn f32(&mut self) -> Result<f32> {
        self.u32().map(f32::from_bits)
    }

    pub fn f32_be(&mut self) -> Result<f32> {
        self.bytes(4).map(|b| f32::from_bits(u32::from_be_bytes([b[0], b[1], b[2], b[3]])))
    }

    pub fn u32_be(&mut self) -> Result<u32> {
        self.bytes(4).map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
    }

    /// NUL-terminated string (lossy), the NUL consumed.
    pub fn cstr(&mut self) -> Result<String> {
        let rest = &self.d[self.at.min(self.d.len())..];
        let Some(n) = rest.iter().position(|&c| c == 0) else { return err("unterminated string", self.at) };
        self.at += n + 1;
        Ok(String::from_utf8_lossy(&rest[..n]).into_owned())
    }

    pub fn f32s<const N: usize>(&mut self) -> Result<[f32; N]> {
        let mut o = [0f32; N];
        for v in &mut o {
            *v = self.f32()?;
        }
        Ok(o)
    }

    pub fn done(&self) -> bool {
        self.at == self.d.len()
    }
}

/// Count that must fit in the bytes left (each element at least `min` bytes): guards `Vec::with_capacity` on corrupt input.
pub fn count(r: &Reader, n: u32, min: usize) -> Result<usize> {
    let n = n as usize;
    if n.checked_mul(min).is_none_or(|b| b > r.d.len().saturating_sub(r.at)) { err("count exceeds data", r.at) } else { Ok(n) }
}
