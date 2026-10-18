//! Driving model of Split/Second, transcribed from the executable (see docs/review/06b-vehicle-update.md).
//!
//! Pure functions and plain state: no I/O, no allocation outside the curve samples. Every function names the
//! executable address it transcribes; arithmetic keeps the operand order of the original so that the
//! single-precision results match (Direct3D 9 runs the process with the x87 unit in 24-bit precision).
#![forbid(unsafe_code)]

pub mod aero;
pub mod area_effect;
pub mod body_roll;
pub mod brake;
pub mod catchup;
pub mod chassis_callback;
pub mod chassis_filter;
pub mod chassis_response;
pub mod collision;
pub mod contact;
pub mod crash_classify;
pub mod crash_ctx;
pub mod crash_machine;
pub mod crash_registry;
pub mod crash_roll;
pub mod crash_state;
pub mod crash_step;
pub mod drift;
pub mod dicking_about;
pub mod draft;
pub mod drive;
pub mod engine;
pub mod curve;
pub mod gates;
#[cfg(test)]
mod golden;
pub mod greased_wall;
pub mod ground;
pub mod handling;
pub mod high_speed;
pub mod hung_up;
pub mod in_air;
pub mod interface;
pub mod input_timer;
pub mod kinematics;
pub mod low_speed;
pub mod motion;
pub mod nemesis;
pub mod params;
pub mod proximity;
pub mod rest;
pub mod settings;
pub mod sim;
pub mod snapshot;
pub mod spring;
pub mod steering;
pub mod suspension;
pub mod truck;
pub mod tyre;
pub mod weight_transfer;
pub mod wheel;
pub mod x87;

pub use curve::Curve;
pub use params::Params;
pub use settings::VehicleSettings;
