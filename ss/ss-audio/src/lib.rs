//! Playback core of the port: mixing, 3D positioning, the event/parameter model and the engine
//! sound. No I/O; the output device sits behind [`backend::AudioBackend`].
#![forbid(unsafe_code)]

pub mod backend;
pub mod engine;
pub mod event;
pub mod mixer;
pub mod spatial;
pub mod wav;
