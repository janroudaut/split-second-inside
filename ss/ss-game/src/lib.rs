#![forbid(unsafe_code)]
//! Frame loop, game states and update schedule of docs/review/03-main-loop.md. Time is injected.

pub mod clock;
pub mod schedule;
pub mod state;
pub mod update;

pub use clock::{FrameHost, FrameLoop, FramePlan, TickOverrides};
pub use schedule::{POST_LOOP_CALLS, PostCall, PreCall, SUBSTEP_SCHEDULE, SubstepGroup};
pub use state::{BadTransition, GameState, StateEvent, StateMachine};
pub use update::{SubstepCtx, UpdateHost, run_update};
