#![forbid(unsafe_code)]
pub mod interp;
pub mod ir;
pub mod parse;
pub mod support;
pub mod wgsl;

pub use ir::*;
pub use parse::{ParseError, parse, scan};
