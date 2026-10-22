#![forbid(unsafe_code)]
//! First-lap vertical slice (docs/39): a level, the physics world, a driven car, a chase camera and the scene renderer,
//! from archive bytes only. The platform layer (`ss-native`) supplies the archives, the window and the GPU.

pub mod ai;
pub mod ai_vehicles;
pub mod archives;
pub mod audio;
pub mod chase;
pub mod envmap;
pub mod flare;
pub mod frontend3d;
pub mod fx;
pub mod hud;
pub mod menu;
pub mod mode;
pub mod textures;
pub mod visual;
pub mod input;
pub mod lane;
pub mod intro;
pub mod letterbox;
pub mod livery;
pub mod offscreen;
pub mod planar;
pub mod png;
pub mod post;
pub mod prof;
pub mod progress;
pub mod powerplay;
pub mod pp_race;
pub mod rig;
pub mod sectors;
pub mod replay;
pub mod race;
pub mod rewind;
pub mod session;
pub mod sim;
pub mod heli;
pub mod survival;
pub mod trucks;
pub mod wrecks;

pub use archives::Archives;
pub use sim::{Buttons, Options, Sim, Tick};
pub use session::Session;
pub use ss_camera::camera_set::PlayerCameraKind;
