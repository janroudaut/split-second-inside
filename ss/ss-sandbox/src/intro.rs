//! The race-start cinematic (`startline_p`, docs/27 section 9): scripted cameras of the level played before the countdown, with the
//! letterbox of the original, then a cut to the chase camera.
use crate::archives::Archives;
use crate::chase::subject;
use ss_assets::ark::{sniff, Kind};
use ss_camera::rig::{Library, SequencePlayer};
use ss_camera::subject::{SubjectPose, Subjects};
use ss_camera::Camera;
use ss_driving::car::Car;
use ss_physics::World;
use std::rc::Rc;

pub const SEQUENCE: &str = "startline_p";
/// Height of each black bar as a fraction of the frame: 204 rows of 1600 measured on the original's window (docs/27 section 9).
pub const LETTERBOX: f32 = 0.1275;

/// Shots of the start sequence seen on the original (Championship race, docs/27 section 9); the files that carry it have no readable
/// names, the data of the other game modes and cars are told apart by this list.
pub const ORIGINAL_SHOTS: [&str; 4] = ["FarLookat1", "BumperShot1", "RearShot1", ""];

/// Entries (resident archive) of the camera set the Championship race of a muscle car uses on the original: the data, spline and sequence
/// files of the variant that agrees with the captured start (docs/27 section 9). The camera sets exist per vehicle class (the same
/// camera names and data names carry different values) and their folder names are not recoverable, so the set is chosen by content: the
/// rear shot low behind-left at a 49 degree field of view, the bumper shot at 71, the far shot at 24.
pub const ORIGINAL_SET: [u32; 8] = [0x328de90a, 0x565b3032, 0x944fbc22, 0x7a05d47a, 0x472e828a, 0x2c9a4ca2, 0x32e5e9ee, 0x73ba6052];

fn read_all(lib: &mut Library, src: &dyn ss_assets::ark::ArkSource, only: Option<&[u32]>) {
    for e in src.entries() {
        if only.is_some_and(|o| !o.contains(&e.hash)) || e.size > 1_000_000 {
            continue;
        }
        let Some(head) = src.head(e, 16) else { continue };
        if !matches!(sniff(&head), Kind::Params | Kind::Text) {
            continue;
        }
        let Some(bytes) = src.read(e) else { continue };
        let t = String::from_utf8_lossy(&bytes);
        if t.starts_with("<Root") && t.contains("<Camera ") {
            lib.add_cameras_xml(&t);
        } else if t.contains("<Spline ID") {
            lib.add_splines(&t);
        } else if t.starts_with("!directory:") && (t.contains("/Cameras/Data/") || t.contains("PowerplaySequenceDirector")) {
            lib.add_params(&t);
        }
    }
}

/// Every camera file of the resident archive and of the level archive: `cameras.xml` style files, `Cameras/Data` params, sequences and
/// splines. Entries have no readable names (hashes), so they are told apart by content.
pub fn library(a: &Archives) -> Library {
    let mut lib = Library::default();
    read_all(&mut lib, a.resident, None);
    read_all(&mut lib, a.resident, Some(&ORIGINAL_SET));
    read_all(&mut lib, a.main, None);
    lib
}

pub struct Intro {
    player: SequencePlayer,
    pub camera: Camera,
    pub previous: Camera,
    pub ticks: u32,
    shot: Option<usize>,
    /// Clock time at which the picture is the player's again (the last shot has no camera): the bars go away then.
    handback: f32,
}

impl Intro {
    /// Field of view in degrees of the first frame of each shot's camera in the loaded library, for the check that the chosen set
    /// is the one in force (a level file with the same data names would override it).
    pub fn shot_fovs(&self, subjects: &Subjects) -> Vec<Option<f32>> {
        self.player.def.shots.iter().map(|s| s.camera.as_deref().and_then(|n| self.player.library().build(n)).map(|mut r| r.update(0.0, subjects).fov.to_degrees())).collect()
    }

    /// The level's `startline_p`; `None` when the level has no such sequence.
    pub fn new(a: &Archives) -> Option<Intro> {
        let lib = Rc::new(library(a));
        let variants = lib.sequence_variants(SEQUENCE);
        let shots = |v: &ss_camera::rig::SequenceDef| v.shots.iter().map(|s| s.camera.clone().unwrap_or_default()).collect::<Vec<_>>();
        let def = variants.iter().find(|v| shots(v) == ORIGINAL_SHOTS).or(variants.last())?.clone();
        let ticks = (def.length * 60.0).round() as u32;
        let handback = def.shots.last().filter(|s| s.camera.is_none()).map_or(def.length, |s| s.start + s.transition);
        Some(Intro { player: SequencePlayer::new(lib, def), camera: Camera::default(), previous: Camera::default(), ticks, shot: None, handback })
    }

    /// Subject 0 is the player's car (**[inf]**: the ids 15 and the others fall back to it).
    pub fn subjects(car: &Car, world: &World) -> Subjects {
        let s = subject(car, world);
        let mut subs = Subjects::default();
        subs.set(0, SubjectPose { pos: s.pos, rot: s.rot, vel: s.vel });
        subs
    }

    /// One simulation tick; `false` once the sequence is over (the caller cuts to the chase camera).
    pub fn tick(&mut self, dt: f32, subjects: &Subjects, player: &Camera) -> bool {
        let Some(c) = self.player.update(dt, subjects, player).cloned() else { return false };
        let cut = self.shot != self.player.active();
        self.shot = self.player.active();
        self.previous = if cut { c.clone() } else { std::mem::replace(&mut self.camera, c.clone()) };
        self.camera = c;
        true
    }

    /// The letterbox is up until the picture is handed back to the player's camera.
    pub fn letterbox(&self) -> bool {
        self.player.clock < self.handback
    }

    pub fn at(&self, alpha: f32) -> Camera {
        self.previous.lerp(&self.camera, alpha)
    }
}
