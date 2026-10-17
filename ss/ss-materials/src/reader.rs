use ss_assets::{Error, Result};

pub(crate) struct Rd<'a> {
    pub d: &'a [u8],
    pub p: usize,
}

fn err<T>(what: &'static str, at: usize) -> Result<T> {
    Err(Error { what, at })
}

impl<'a> Rd<'a> {
    pub fn new(d: &'a [u8]) -> Self {
        Rd { d, p: 0 }
    }

    pub fn eof(&self) -> bool {
        self.p >= self.d.len()
    }

    pub fn take(&mut self, n: usize) -> Result<&'a [u8]> {
        let end = self.p.checked_add(n).filter(|&e| e <= self.d.len());
        let Some(end) = end else { return err("read past end", self.p) };
        let b = &self.d[self.p..end];
        self.p = end;
        Ok(b)
    }

    pub fn u32(&mut self) -> Result<u32> {
        let b = self.take(4)?;
        Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    pub fn f32(&mut self) -> Result<f32> {
        self.u32().map(f32::from_bits)
    }

    pub fn tag(&mut self, t: &[u8; 4]) -> Result<()> {
        let at = self.p;
        if self.take(4)? == t { Ok(()) } else { err("tag", at) }
    }

    /// `u32 length` (NUL included), bytes, `length % 4` zero bytes.
    pub fn str(&mut self) -> Result<String> {
        let at = self.p;
        let n = self.u32()? as usize;
        if !(1..=4096).contains(&n) {
            return err("string length", at);
        }
        let b = self.take(n + n % 4)?;
        if b[n - 1] != 0 || b[n..].iter().any(|&c| c != 0) {
            return err("string terminator", at);
        }
        Ok(b[..n - 1].iter().map(|&c| c as char).collect())
    }
}
