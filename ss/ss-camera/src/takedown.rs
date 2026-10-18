//! The takedown director (docs/review/07 section 5): which sequence plays, how long its replay may run, and a player of its shots
//! made of the scripted cameras of the level.
//!
//! **[obs]** (structure of the code, docs/review/07): the player camera mode `0xab3c40` returns mode 5 when `0xab2c60` found an active
//! type-4 marker and the trigger flag is up; the sequence is looked up by the CRC-32 of its name (`0xa7f600`, table `0xbc53d8`, seed all
//! ones and no final inversion) in a sorted array of `(crc, entry)` pairs, first as `%s%d` (`0xc160e8`) when the count passed by the
//! hit is above one; `0xab2a20` caps the replay at `min(3.0 s, (350 - age) * dt)`. **[inf]** the count is a variant per number of
//! wrecked cars. Only the `Select By Name` shots (204 of the 333 active shots) name a camera; the style classes
//! (`Powerplay Detonation`, `Scrolling`, `Closest Trackside`, `Tumble Cam`) select among cameras by geometry **[?]** and are not played.

use std::rc::Rc;

use crate::camera::Camera;
use crate::director::{self, Rewind, Scenario, Shot, SlowMotion};
use crate::layers::StyleChoice;
use crate::rig::{Library, Rig};
use crate::subject::Subjects;

pub const MODE_ID: u32 = 5;
pub const REPLAY_CAP_SECONDS: f32 = 3.0;
pub const RECORDED_FRAMES_USED: i32 = 350;

/// Seconds of replay a takedown may use when its marker is `age_frames` old (0xab2a20).
pub fn time_budget(age_frames: i32, dt: f32) -> f32 {
    REPLAY_CAP_SECONDS.min((RECORDED_FRAMES_USED - age_frames) as f32 * dt)
}

/// CRC-32 with seed 0xffffffff and no final inversion, as the sequence table is keyed (0xa51e44 loop).
pub fn crc32(s: &str) -> u32 {
    s.bytes().fold(!0u32, |c, b| {
        let mut x = (c ^ u32::from(b)) & 0xff;
        for _ in 0..8 {
            x = if x & 1 != 0 { (x >> 1) ^ 0xedb8_8320 } else { x >> 1 };
        }
        (c >> 8) ^ x
    })
}

/// Names tried in order for a hit that wrecked `count` cars (0xa7f600).
pub fn lookup_names(name: &str, count: u32) -> Vec<String> {
    if count > 1 { vec![format!("{name}{count}"), name.to_string()] } else { vec![name.to_string()] }
}

/// Sorted `(crc, index)` pairs of the sequences of a library, looked up the way the executable does.
pub struct SequenceTable {
    pairs: Vec<(u32, usize)>,
}

impl SequenceTable {
    pub fn new(lib: &Library) -> SequenceTable {
        let mut pairs: Vec<(u32, usize)> = lib.takedown_scenarios().iter().enumerate().map(|(i, s)| (crc32(&s.name.to_ascii_lowercase()), i)).collect();
        pairs.sort();
        SequenceTable { pairs }
    }

    pub fn find(&self, name: &str, count: u32) -> Option<usize> {
        lookup_names(name, count).iter().find_map(|n| {
            let c = crc32(&n.to_ascii_lowercase());
            self.pairs.binary_search_by_key(&c, |p| p.0).ok().map(|i| self.pairs[i].1)
        })
    }
}

impl Library {
    /// Every takedown scenario of every loaded file, in load order.
    pub fn takedown_scenarios(&self) -> Vec<Scenario> {
        self.takedowns.iter().flat_map(|groups| director::build(groups).scenarios).collect()
    }
}

/// What the takedown mode reports each tick.
#[derive(Debug, Clone, PartialEq)]
pub struct Frame {
    pub camera: Camera,
    pub shot: usize,
    pub rewind: Rewind,
    pub slow_motion: SlowMotion,
}

/// Plays the shots of one scenario with the time criterion only (the other cut criteria need game state): a shot without a camera of
/// its own (a style class) or without a time cut ends the scenario's playable part.
pub struct TakedownPlayer {
    lib: Rc<Library>,
    pub scenario: Scenario,
    shot: usize,
    elapsed: f32,
    rig: Option<Rig>,
}

impl TakedownPlayer {
    pub fn new(lib: Rc<Library>, scenario: Scenario) -> TakedownPlayer {
        let mut p = TakedownPlayer { lib, scenario, shot: 0, elapsed: 0.0, rig: None };
        p.start();
        p
    }

    fn shots(&self) -> Vec<&Shot> {
        self.scenario.shots.iter().filter(|s| s.enabled).collect()
    }

    fn start(&mut self) {
        self.elapsed = 0.0;
        self.rig = self.shots().get(self.shot).and_then(|s| match s.select(0.0) {
            sel if sel.style == StyleChoice::SelectByName => self.lib.build(&sel.name),
            _ => None,
        });
    }

    /// Advances by `dt`; `None` when the scenario has no further playable shot.
    pub fn update(&mut self, dt: f32, subjects: &Subjects) -> Option<Frame> {
        let shot = (*self.shots().get(self.shot)?).clone();
        let rig = self.rig.as_mut()?;
        self.elapsed += dt;
        let camera = rig.update(dt, subjects).clone();
        let frame = Frame { camera, shot: self.shot, rewind: shot.rewind.clone(), slow_motion: shot.slow_motion.clone() };
        if shot.cut_by_time(self.elapsed) {
            self.shot += 1;
            self.start();
        }
        Some(frame)
    }
}
