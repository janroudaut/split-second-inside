//! `RDHS`: shader schemas (docs/17 section 4, docs/33).
//!
//! ```text
//!  "RDHS" | 6 | nblocks
//!  block  str name | "BRDH" | 4 x group A B C D | 4 x sampler list S1..S4 | nin x input | "ERDH" | 2 x ("SRDS" 0 "ERDS")
//!  group  n | nvec | n x (register, count, str name)
//!  list   n | n x (slot, str name)
//!  input  str name | fmt | D3DDECLUSAGE | usage index
//!  "DNE\0"
//! ```
use crate::reader::Rd;
use ss_assets::{Error, Result};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub register: u32,
    pub count: u32,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Input {
    pub name: String,
    pub fmt: u32,
    pub usage: u32,
    pub index: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Block {
    pub name: String,
    /// Groups A, B (vertex stage) and C, D (pixel stage) as far as measured; IRDS groups 0 and 1 equal B and D.
    pub groups: [Vec<Entry>; 4],
    pub samplers: [Vec<(u32, String)>; 4],
    pub inputs: Vec<Input>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rdhs {
    pub blocks: Vec<Block>,
}

fn group(r: &mut Rd) -> Result<Vec<Entry>> {
    let (n, nvec) = (r.u32()?, r.u32()?);
    let mut v = Vec::new();
    let mut total = 0;
    for _ in 0..n {
        let (register, count) = (r.u32()?, r.u32()?);
        total += count;
        v.push(Entry { register, count, name: r.str()? });
    }
    if total != nvec {
        return Err(Error { what: "group nvec", at: r.p });
    }
    Ok(v)
}

fn list(r: &mut Rd) -> Result<Vec<(u32, String)>> {
    let n = r.u32()?;
    (0..n).map(|_| Ok((r.u32()?, r.str()?))).collect()
}

fn block(r: &mut Rd) -> Result<Block> {
    let name = r.str()?;
    r.tag(b"BRDH")?;
    let groups = [group(r)?, group(r)?, group(r)?, group(r)?];
    let samplers = [list(r)?, list(r)?, list(r)?, list(r)?];
    let n = r.u32()?;
    let inputs = (0..n)
        .map(|_| Ok(Input { name: r.str()?, fmt: r.u32()?, usage: r.u32()?, index: r.u32()? }))
        .collect::<Result<_>>()?;
    r.tag(b"ERDH")?;
    for _ in 0..2 {
        r.tag(b"SRDS")?;
        if r.u32()? != 0 {
            return Err(Error { what: "SRDS not empty", at: r.p });
        }
        r.tag(b"ERDS")?;
    }
    Ok(Block { name, groups, samplers, inputs })
}

impl Rdhs {
    pub fn parse(d: &[u8]) -> Result<Rdhs> {
        let mut r = Rd::new(d);
        r.tag(b"RDHS")?;
        r.u32()?;
        let n = r.u32()?;
        let blocks = (0..n).map(|_| block(&mut r)).collect::<Result<_>>()?;
        r.tag(b"DNE\0")?;
        if !r.eof() {
            return Err(Error { what: "trailing bytes", at: r.p });
        }
        Ok(Rdhs { blocks })
    }
}
