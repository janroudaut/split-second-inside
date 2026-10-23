#![forbid(unsafe_code)]
//! Game modes beyond the plain race (docs/51): the `RaceSetup` files of `gamelogic/gamemodes/`, the rank keys of the ranking manager and the
//! Elimination mode (`cElimination` `0x4443a0` / `0x4444f0`, `cEndGame` `0x442da0`) and the places of a Time Trial (`0x78d110`). Time is injected; nothing here draws or reads files.

pub mod barrels;
pub mod convoy;
pub mod elimination;
pub mod gameevents;
pub mod heli;
pub mod rank;
pub mod results;
pub mod run;
pub mod session;
pub mod sound;
pub mod setup;
pub mod survival;
pub mod timetrial;
pub mod wreck;
pub mod wrongway;

pub use elimination::{Config as EliminationConfig, Danger, Elimination, Racer};
pub use rank::{rank_of, Key, Order, Row};
pub use session::Session;
pub use setup::{Kind, Rules, Setup, Status};
