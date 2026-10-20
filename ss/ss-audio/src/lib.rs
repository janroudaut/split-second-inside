//! Playback core of the port: mixing, 3D positioning, the event/parameter model, the engine sound and the
//! game-facing director ([`game::GameAudio`], docs/42 section 5). No device access; the output device sits
//! behind [`backend::AudioBackend`].
#![forbid(unsafe_code)]

pub mod ai_engine;
pub mod backend;
pub mod bank;
pub mod carfx;
pub mod engine;
pub mod events;
pub mod event;
pub mod feed;
pub mod fevplay;
pub mod game;
pub mod grain;
pub mod limiter;
pub mod mixer;
pub mod movie;
pub mod music;
pub mod spatial;
pub mod state;
pub mod synth;
pub mod tonic_dsp;
pub mod tyre;
pub mod voice3d;
pub mod world;
pub mod wav;
