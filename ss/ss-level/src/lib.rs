#![forbid(unsafe_code)]
//! Level content and placement data from bytes (docs/34). No I/O: callers hand over archives as
//! `ss_assets::ark::ArkSource`s and files as byte slices.
//! Checks: `specs/checks/check_level_crate.py`.

pub mod collision;
pub mod description;
pub mod entities;
pub mod highlights;
pub mod moving;
pub mod names;
pub mod powerplay;
pub mod read;
pub mod sectors;
pub mod serial;
pub mod splines;
pub mod tl;
pub mod track;
pub mod triggers;
pub mod visibility;
pub mod xml;
