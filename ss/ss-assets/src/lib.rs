//! Typed readers for the game data, from bytes. No I/O: callers supply archive bytes or an [`ark::ArkSource`].
#![forbid(unsafe_code)]

pub mod ark;
pub mod bcdecode;
pub mod deform;
pub mod level;
pub mod model;
pub mod params;
pub mod texture;

mod bytes;
pub use bytes::{Error, Result};
