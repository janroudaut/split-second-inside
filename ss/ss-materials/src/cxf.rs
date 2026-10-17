//! `CXF`: shader library, one entry per shader name (docs/33).
//!
//! ```text
//!  "CXF\0" | 2 | word2 | nblocks
//!  block  str name ("0x%08x", digit 0..4 = device variant)
//!         vertex stage | pixel stage
//!  stage  nconst | nconst x (str name, kind, register, count) | size | D3D9 SM3 bytecode (CTAB inside)
//!         kind 2 = float4 constant, 3 = sampler
//!  "DNE\0"
//! ```
use crate::reader::Rd;
use ss_assets::{Error, Result};
use std::ops::Range;

pub const FLOAT4: u32 = 2;
pub const SAMPLER: u32 = 3;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Const {
    pub name: String,
    pub kind: u32,
    pub register: u32,
    pub count: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stage {
    pub consts: Vec<Const>,
    /// Bytecode range inside the file, see [`Cxf::code`].
    pub code: Range<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Block {
    pub name: String,
    pub vs: Stage,
    pub ps: Stage,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cxf {
    data: Vec<u8>,
    /// Header word 2, meaning unknown.
    pub word2: u32,
    pub blocks: Vec<Block>,
}

fn stage(r: &mut Rd) -> Result<Stage> {
    let n = r.u32()?;
    let mut consts = Vec::new();
    for _ in 0..n {
        consts.push(Const { name: r.str()?, kind: r.u32()?, register: r.u32()?, count: r.u32()? });
    }
    let size = r.u32()? as usize;
    let start = r.p;
    r.take(size)?;
    Ok(Stage { consts, code: start..r.p })
}

impl Cxf {
    pub fn parse(data: Vec<u8>) -> Result<Cxf> {
        let mut r = Rd::new(&data);
        r.tag(b"CXF\0")?;
        if r.u32()? != 2 {
            return Err(Error { what: "version", at: 4 });
        }
        let word2 = r.u32()?;
        let n = r.u32()?;
        let mut blocks = Vec::new();
        for _ in 0..n {
            blocks.push(Block { name: r.str()?, vs: stage(&mut r)?, ps: stage(&mut r)? });
        }
        r.tag(b"DNE\0")?;
        if !r.eof() {
            return Err(Error { what: "trailing bytes", at: r.p });
        }
        Ok(Cxf { data, word2, blocks })
    }

    pub fn code(&self, s: &Stage) -> &[u8] {
        &self.data[s.code.clone()]
    }

    pub fn len(&self) -> usize {
        self.data.len()
    }

    pub fn is_empty(&self) -> bool {
        self.data.is_empty()
    }
}
