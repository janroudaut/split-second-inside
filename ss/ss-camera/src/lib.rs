#![forbid(unsafe_code)]
//! Camera system as pure math and data (no I/O): camera state, Tripod behaviors, blenders, director plans.
//! Specification: `docs/27-camera-crate.md`; checks: `specs/checks/check_camera_crate.py`.

pub mod behaviors;
pub mod blender;
pub mod bonnet;
pub mod bonnet_params;
pub mod bumper;
pub mod bumper_params;
pub mod cam_common;
pub mod camera;
pub mod camera_set;
pub mod chase;
pub mod chase_events;
pub mod chase_params;
pub mod chase_world;
pub mod curve;
pub mod director;
pub mod layers;
pub mod math;
pub mod noise;
pub mod params_gen;
pub mod params_text;
pub mod rig;
pub mod seq;
pub mod spline;
pub mod subject;
pub mod takedown;

pub use camera::Camera;
pub use curve::Curve;

/// A tweak-variable value as written in the `.params` files.
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Float(f64),
    Int(i64),
    Bool(bool),
    Str(String),
    List(Vec<f32>),
}
