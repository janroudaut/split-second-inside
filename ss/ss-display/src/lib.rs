#![forbid(unsafe_code)]
//! Display-rate policy (decision C9) and graphics-adapter ranking (decision C10). Pure: no clock, no I/O.
pub mod adapter;
pub mod rate;

pub use adapter::{AdapterDesc, Api, Choice, Kind, Pref, SelectError, listing, select};
pub use rate::{Cadence, Caps, Pacer, Pacing, Plan, PresentMode, RateSetting, Reason, offered_rates, plan, refresh_mhz_from_timestamps};
