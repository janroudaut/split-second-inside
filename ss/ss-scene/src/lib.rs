//! Scene renderer: level geometry, materials, shaders and the render-state tables of the exe put together in the
//! original pass order (docs/37). Pure wgpu, no I/O; the caller hands over parsed models and streams.
#![forbid(unsafe_code)]

pub mod effects;
pub mod flare;
pub mod graph;
pub mod lighting;
pub mod particles;
pub mod pipeline;
pub mod scene;
pub mod shadow;
pub mod state;
pub mod texture;
pub mod visibility;

pub use scene::{Camera, ModelTag, Scene, Targets, TierRule};
pub use state::{Pass, Tweaks};
pub use texture::TextureLoader;
