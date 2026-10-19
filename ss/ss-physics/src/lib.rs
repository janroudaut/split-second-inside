//! Deterministic rigid-body world replacing the Havok 5.5 subset Split/Second uses (docs/25-physics-crate.md).
//! Pure computation: no I/O, no threads, no clock; the platform layer owns time and files.
#![forbid(unsafe_code)]
#![allow(clippy::too_many_arguments, clippy::type_complexity, clippy::should_implement_trait, clippy::needless_range_loop, clippy::ptr_arg)]

pub mod body;
pub mod broadphase;
pub mod bvh;
pub mod ccd;
pub mod config;
pub mod constraint;
pub mod contact;
pub mod exe_solve;
pub mod export;
pub mod filter;
pub mod gjk;
pub mod havok_key;
pub mod hksolve;
pub mod hksolve_joint;
pub mod island;
pub mod jacobian;
pub mod math;
pub mod motion_step;
pub mod narrow;
pub mod new_points;
pub mod poly;
pub mod query;
pub mod shape;
pub mod single_step;
pub mod solver;
pub mod solver_info;
pub mod tables;
pub mod toi;
pub mod world;

pub use body::{Body, BodyDesc, BodyId, MotionType};
pub use config::{WorldConfig, FIXED_DT, SHIPPED_GRAVITY};
pub use filter::CollisionFilter;
pub use math::{v3, Aabb, Quat, Tf, V3};
pub use shape::Shape;
pub use world::World;
