//! ActionScript 1/2 virtual machine for the Scaleform GFx movies: values, stack machine, timelines,
//! event handlers and a host interface. No rendering.
#![forbid(unsafe_code)]

#[cfg(test)]
mod asm;
mod builtins;
mod clip;
mod def;
mod host;
mod interp;
mod render;
mod runner;
#[cfg(test)]
mod tests;
mod value;
mod vm;

pub use clip::Kind;
pub use render::{Node, NodeKind};
pub use host::{Arg, Event, Host, Metrics, Recorder};
pub use runner::{Run, run, scenario};
pub use value::{ClipId, ObjId, Value, num_to_string, str_to_num};
pub use vm::{Vm, VmError};
