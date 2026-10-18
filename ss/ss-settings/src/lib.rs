//! Port settings (docs/47 section 5): display rate and adapter (decisions C9, C10), resolution, touch controller (C8) and the
//! pad bindings of every connected device (C7), persisted in `split-second-port.ini` through a [`Storage`]. Pure logic, no
//! I/O in the library target of wasm32; the original `config_ss.cfg` and the `.sav` profiles are never read or written here.
#![forbid(unsafe_code)]

mod ini;
pub mod model;
pub mod pads;
pub mod screen;
pub mod storage;

pub use model::{Display, Settings, TouchMode, TouchSettings};
pub use pads::{Action, Learner, PadInfo, PadTracker, Profile, RawEvent, Source};
pub use screen::{Env, Key, Row, SettingsScreen};
pub use storage::{MemoryStorage, Storage};
