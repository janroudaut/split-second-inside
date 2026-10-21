//! In-race HUD: executes the GFx movies with `ss-gfx-vm` and draws their display list on a CPU canvas.
#![forbid(unsafe_code)]

pub mod feed;
mod filter;
pub mod messages;
pub mod movie;
pub mod png;
pub mod raster;
mod shape;

pub use movie::{FontLib, Image, Movie, Options, Stats};
pub use raster::{Canvas, Mat};
