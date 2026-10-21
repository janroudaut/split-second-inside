#![forbid(unsafe_code)]
//! AI of Split/Second as pure logic: manager update order, driver construction, difficulty data, rubber banding, control
//! output. No I/O (parameter files arrive as `&str`), no dependency on the vehicle or physics crates.
//! Specification: `docs/30-ai-crate.md`; checks: `specs/checks/check_ai_crate.py`.

pub mod actions;
pub mod control;
pub mod curvature;
pub mod curve;
pub mod dcb;
pub mod difficulty;
pub mod difficulty_gen;
pub mod drivers;
pub mod lane;
pub mod locate;
pub mod manager;
pub mod obstacle;
pub mod params;
pub mod planner;
pub mod percar;
pub mod percar_gen;
pub mod player;
pub mod queue;
pub mod racing;
pub mod respot;
pub mod skill;
pub mod tweaks_gen;

pub use curve::Curve;
pub use params::Value;
