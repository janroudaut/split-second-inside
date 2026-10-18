//! The rewind system on the player's car (docs/26 section 2, docs/13, docs/review/07): one `VehicleRewind` subsystem under the
//! `Manager`, recorded after every physics substep and restored before it, with the offsets, clamps and hand-back timers of the original.
use ss_driving::car::Car;
use ss_physics::{Quat, Tf, World, V3};
use ss_rewind::handback::HandBack;
use ss_rewind::manager::{Manager, Subsystem};
use ss_rewind::rule::{rewind_frames, Reference, EVENT_SEQUENCE_CLAMP};
use ss_rewind::vehicle::{VehicleFrame, VehicleRewind};
use std::sync::{Arc, Mutex};

/// The rewind button replays this many seconds before now: the offset of the "from current time" mode, negative = into the past **[inf]**.
pub const BUTTON_OFFSET_S: f32 = -3.0;
pub const SLOT: usize = 0;
/// Flag word of an occupied slot **[inf]**.
pub const PRESENT: u32 = 1;

type Shared = Arc<Mutex<VehicleRewind>>;

struct Handle(Shared);

impl Handle {
    fn with<R>(&self, f: impl FnOnce(&mut VehicleRewind) -> R) -> R {
        f(&mut self.0.lock().unwrap_or_else(|e| e.into_inner()))
    }
}

impl Subsystem for Handle {
    fn reset_for_recording(&mut self) {
        self.with(|v| v.reset_for_recording())
    }
    fn resume_recording(&mut self) {
        self.with(|v| v.resume_recording())
    }
    fn reset_for_playing_back(&mut self, n: u32) {
        self.with(|v| v.reset_for_playing_back(n))
    }
}

/// What a tick did to the rewind state, for the caller (camera cut, race clock).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Step {
    pub started: bool,
    pub ended: bool,
    pub replaying: bool,
}

pub struct CarRewind {
    pub manager: Manager,
    history: Shared,
    pub hand_back: HandBack,
    /// Camera mode id of the player: 5 (takedown) selects the long hand-back **[inf]**, anything else the generic one.
    pub camera_mode: u32,
    /// Seconds of AI control left after a replay.
    pub hand_back_left: f32,
    /// Frame index and car state right after the last restore, before the physics step.
    pub restored: Option<(u32, VehicleFrame)>,
}

impl Default for CarRewind {
    fn default() -> Self {
        let history = Shared::default();
        let mut manager = Manager::default();
        manager.register(Box::new(Handle(history.clone())));
        CarRewind { manager, history, hand_back: HandBack::default(), camera_mode: 0, hand_back_left: 0.0, restored: None }
    }
}

/// The car in the format of the original's frame: the rigid body position and orientation (the body, not the origin of the model, so a
/// restore returns the same bits).
pub fn capture(world: &World, car: &Car) -> VehicleFrame {
    let b = world.body(car.body);
    let mut f = VehicleFrame::default();
    f.pos[SLOT] = [b.tf.pos.x, b.tf.pos.y, b.tf.pos.z];
    f.quat[SLOT] = [b.tf.rot.x, b.tf.rot.y, b.tf.rot.z, b.tf.rot.w];
    f.flags[SLOT] = PRESENT;
    f
}

impl CarRewind {
    pub fn replaying(&self) -> bool {
        self.manager.replaying()
    }

    /// Frame `i` of the history (oldest first).
    pub fn frame(&self, i: u32) -> Option<VehicleFrame> {
        self.history.lock().ok()?.frame(i).copied()
    }

    /// Asks for the replay of the last `-BUTTON_OFFSET_S` seconds (`0xa9b4b0`: offset x 62.5 truncated, dead zone 10, clamp 180 for a
    /// non-takedown sequence). Returns the frames granted; 0 = nothing to replay.
    pub fn request(&mut self) -> u32 {
        if self.manager.replaying() {
            return 0;
        }
        let last = self.manager.last_frame() as i32;
        match rewind_frames(last, BUTTON_OFFSET_S, Reference::Now(last), EVENT_SEQUENCE_CLAMP) {
            Some(n) => self.manager.request_playback(n),
            None => 0,
        }
    }

    /// One physics substep in the original's order (`Manager::substep` with the three phases inlined, as they all borrow the world):
    /// count, restore if replaying, physics, record if recording. `physics` is the world step and the car update.
    pub fn substep(&mut self, world: &mut World, car: &mut Car, physics: impl FnOnce(&mut World, &mut Car)) -> Step {
        let before = self.manager.replaying();
        self.manager.update(1);
        let replaying = self.manager.replaying();
        self.manager.count_frame();
        self.restored = None;
        if let Some(i) = self.manager.step_playback() {
            let first = !before;
            if let Some(frame) = self.frame(i) {
                let velocity = if first { self.history.lock().ok().and_then(|h| h.velocity(i)).map(|v| v[SLOT]) } else { None };
                restore(world, car, &frame, velocity);
                self.restored = Some((i, capture(world, car)));
            }
        }
        physics(world, car);
        if !replaying {
            let frame = capture(world, car);
            self.history.lock().unwrap_or_else(|e| e.into_inner()).record(frame, &[]);
        }
        let ended = replaying && !self.manager.replaying();
        if ended {
            self.hand_back_left = self.hand_back.timer(self.camera_mode);
        }
        Step { started: replaying && !before, ended, replaying }
    }
}

/// `0x7ccdc0`: position and orientation from the frame; on the first frame of a replay the linear velocity is the finite difference to
/// the next frame (`velocity`) and the angular velocity is cleared.
pub fn restore(world: &mut World, car: &Car, f: &VehicleFrame, velocity: Option<[f32; 3]>) {
    let [x, y, z] = f.pos[SLOT];
    let [qx, qy, qz, qw] = f.quat[SLOT];
    world.set_transform(car.body, Tf { pos: V3 { x, y, z }, rot: Quat { x: qx, y: qy, z: qz, w: qw } });
    if let Some([vx, vy, vz]) = velocity {
        world.set_velocity(car.body, V3 { x: vx, y: vy, z: vz }, V3::ZERO);
    }
}
