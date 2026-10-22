//! Front-end of the original game (docs/47): localised strings (`DICT`), texture banks with real pixels, the screen graph and
//! menu input mapping of the exe, and the movies of the title and main menu drawn on the `ss-hud` CPU canvas.
#![forbid(unsafe_code)]

pub mod bank;
pub mod credits;
pub mod dict;
pub mod flow;
pub mod map;
pub mod menu;
pub mod prerace;
pub mod raceend;
pub mod results;
pub mod screens;

pub use bank::Bank;
pub use dict::Dict;
