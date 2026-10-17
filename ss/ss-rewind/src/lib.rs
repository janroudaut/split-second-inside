#![forbid(unsafe_code)]
//! The `RewindTime` system of docs/13 and docs/review/07: rings, subsystem interface, central machine, rewind rule.

pub mod handback;
pub mod manager;
pub mod ring;
pub mod rule;
pub mod vehicle;

pub use manager::{FrameHistory, Manager, Mode, Subsystem};
pub use ring::Ring;
