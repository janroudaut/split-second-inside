//! Career and profile (docs/49): the original `.sav` tree (import only), the season data of `ui/logic/season.xml`, the progression rules
//! read in the exe, and the port's own text profile behind a [`Storage`]. Pure logic: every entry point takes bytes or text, nothing here
//! touches the filesystem, and the original save folder is never a destination.
#![forbid(unsafe_code)]

pub mod bin;
pub mod career;
pub mod data;
pub mod finish;
pub mod hash;
pub mod leaf;
pub mod original;
pub mod profile;
pub mod records;
pub mod screens;

pub use finish::{BoardResult, Played, Row, Standing, Summary};
pub use career::{Career, EventState, Outcome, Reward};
pub use data::{Catalog, Criterion, Event, EventKind, Season};
pub use profile::{EpisodeProgress, EventResult, Profile};
pub use records::{Boards, Records};
pub use ss_settings::Storage;
