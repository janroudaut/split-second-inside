//! Scripted cameras of a level and the shot sequences that play them (`PowerplaySequenceDirector`: `intro_p`, `startline_p`,
//! `finishline_p`, `outro_p`, the powerplay sequences).
//!
//! ```text
//! cameras.xml                          <Camera Type="FixedToWorldCamera" Name=".." Data="<n>.params" FriendlyName="HeliIntroCam_02">
//!                                        <Behavior Type="FollowSplineBehavior" Name=".." Data="<n>.params"/> ... </Camera>
//! Cameras/Data/<n>.params              one group per data object, entries by field name (the setters of `params_gen`)
//! camerasplines.xml                    splines (see `spline`); the data refer to them by signed 32-bit id
//! /CameraDirector/PowerplaySequenceDirector/<sequence>            Sequence Length, Loop Sequence, Intro Camera, ...
//! /CameraDirector/PowerplaySequenceDirector/<sequence>/ShotN      Enabled, Start Time, Transition Length, zc; Friendly Name, ...
//! ```
//!
//! **[inf]** the behavior stack runs in file order after the base camera; a shot restarts its camera when it becomes active; a shot
//! stays up until the next enabled shot starts; the sequence ends at `Sequence Length` (or loops). Effect behaviors (vignette, depth
//! of field, blur, fade, motion blur, ...) are kept as parameters for the renderer and do not move the camera.

use std::collections::HashMap;
use std::rc::Rc;

use crate::behaviors::*;
use crate::blender;
use crate::camera::Camera;
use crate::params_gen::*;
use crate::params_text::{self, Group};
use crate::seq::*;
use crate::spline::{self, Spline};
use crate::subject::Subjects;
use crate::Value;

#[derive(Debug, Clone, PartialEq)]
pub struct CameraDef {
    pub kind: String,
    pub data: String,
    pub friendly: String,
    pub behaviors: Vec<(String, String)>,
}

fn attr<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let k = format!(" {name}=\"");
    let i = tag.find(&k)? + k.len();
    tag[i..].split('"').next()
}

/// The `<Camera>` nodes of a `cameras.xml` text, in file order.
pub fn parse_cameras_xml(text: &str) -> Vec<CameraDef> {
    let mut out: Vec<CameraDef> = Vec::new();
    for tag in text.split('<').skip(1) {
        let head = tag.split('>').next().unwrap_or("");
        if let Some(rest) = head.strip_prefix("Camera ") {
            let h = format!(" {rest}");
            out.push(CameraDef {
                kind: attr(&h, "Type").unwrap_or("").to_string(),
                data: attr(&h, "Data").unwrap_or("").to_string(),
                friendly: attr(&h, "FriendlyName").unwrap_or("").to_string(),
                behaviors: Vec::new(),
            });
        } else if let Some(rest) = head.strip_prefix("Behavior ") {
            let h = format!(" {rest}");
            if let Some(c) = out.last_mut() {
                c.behaviors.push((attr(&h, "Type").unwrap_or("").to_string(), attr(&h, "Data").unwrap_or("").to_string()));
            }
        }
    }
    out
}

/// Parameters of an effect behavior, handed to the renderer.
#[derive(Debug, Clone, PartialEq)]
pub struct Effect {
    pub kind: String,
    pub params: Vec<(String, Value)>,
}

/// A built camera: base update, behavior stack, effects.
pub struct Rig {
    pub name: String,
    pub camera: Camera,
    stack: Vec<Box<dyn Behavior>>,
    pub effects: Vec<Effect>,
    /// Behavior types the crate does not implement (the camera runs without them).
    pub skipped: Vec<String>,
}

impl Rig {
    pub fn update(&mut self, dt: f32, subjects: &Subjects) -> &Camera {
        self.camera.clip_set = false;
        for b in &mut self.stack {
            b.update_with(dt, &mut self.camera, subjects);
        }
        &self.camera
    }
}

#[derive(Default)]
pub struct Library {
    pub cameras: Vec<CameraDef>,
    data: HashMap<String, Group>,
    splines: HashMap<u32, Spline>,
    /// Sequence groups per source file: several files define the same sequence name and the cascade picks one.
    pub sequences: Vec<Vec<Group>>,
    /// `/CameraDirector/TakeDownSequences/...` groups per source file (the takedown director, `takedown.rs`).
    pub takedowns: Vec<Vec<Group>>,
}

fn configure<T: Default>(g: &Group, set: impl Fn(&mut T, &str, &Value) -> bool) -> T {
    let mut d = T::default();
    for (n, v) in &g.entries {
        set(&mut d, n, v);
    }
    d
}

impl Library {
    pub fn add_cameras_xml(&mut self, text: &str) {
        self.cameras.extend(parse_cameras_xml(text));
    }

    /// A `.params` text: `Cameras/Data/<n>.params` groups feed the cameras, `/CameraDirector/PowerplaySequenceDirector/...` the sequences.
    pub fn add_params(&mut self, text: &str) {
        let mut seqs = Vec::new();
        let mut downs = Vec::new();
        for g in params_text::parse(text) {
            if let Some(n) = g.path.strip_prefix("Cameras/Data/").or_else(|| g.path.strip_prefix("/Cameras/Data/")) {
                self.data.insert(n.to_string(), g);
            } else if g.path.contains("PowerplaySequenceDirector/") {
                seqs.push(g);
            } else if g.path.contains("/TakeDownSequences/") {
                downs.push(g);
            }
        }
        if !downs.is_empty() {
            self.takedowns.push(downs);
        }
        if !seqs.is_empty() {
            self.sequences.push(seqs);
        }
    }

    pub fn add_splines(&mut self, text: &str) {
        for s in spline::parse(text) {
            self.splines.insert(s.id, s);
        }
    }

    pub fn find(&self, friendly: &str) -> Option<&CameraDef> {
        self.cameras.iter().find(|c| c.friendly.eq_ignore_ascii_case(friendly))
    }

    fn group(&self, name: &str) -> Group {
        self.data.get(name).cloned().unwrap_or(Group { path: name.to_string(), entries: Vec::new() })
    }

    fn spline(&self, id: i32) -> Option<Spline> {
        self.splines.get(&(id as u32)).cloned()
    }

    /// Builds the camera named `friendly`; `None` when it is not in the library or its base camera is unsupported.
    pub fn build(&self, friendly: &str) -> Option<Rig> {
        let def = self.find(friendly)?;
        let g = self.group(&def.data);
        let mut stack: Vec<Box<dyn Behavior>> = Vec::new();
        match def.kind.as_str() {
            "FixedToWorldCamera" => stack.push(Box::new(FixedToWorld::new(configure(&g, |d: &mut FixedToWorldCameraData, n, v| d.set(n, v))))),
            "FixedToSubjectCamera" => stack.push(Box::new(FixedToSubject::new(configure(&g, |d: &mut FixedToSubjectCameraData, n, v| d.set(n, v))))),
            "FixedToSplineCamera" => {
                let d: FixedToSplineCameraData = configure(&g, |d: &mut FixedToSplineCameraData, n, v| d.set(n, v));
                let s = self.spline(d.spline_id)?;
                stack.push(Box::new(FixedToSpline::new(d, s)));
            }
            _ => return None,
        }
        let mut rig = Rig { name: def.friendly.clone(), camera: Camera { near: 0.2, far: 1000.0, ..Camera::default() }, stack, effects: Vec::new(), skipped: Vec::new() };
        for (ty, data) in &def.behaviors {
            let g = self.group(data);
            macro_rules! cfg {
                ($t:ty) => {
                    configure(&g, |d: &mut $t, n, v| d.set(n, v))
                };
            }
            let b: Option<Box<dyn Behavior>> = match ty.as_str() {
                "FollowSplineBehavior" => {
                    let d: FollowSplineBehaviorData = cfg!(FollowSplineBehaviorData);
                    self.spline(d.spline_id).map(|s| Box::new(FollowSpline::new(d, Box::new(s))) as Box<dyn Behavior>)
                }
                "OffsetToSubjectBehavior" => Some(Box::new(OffsetToSubject(cfg!(OffsetToSubjectBehaviorData)))),
                "LookAtBehavior" => Some(Box::new(LookAt::new(cfg!(LookAtBehaviorData)))),
                "LookAtThirdsBehavior" => Some(Box::new(LookAtThirds(cfg!(LookAtThirdsBehaviorData)))),
                "DampingBehavior" => Some(Box::new(Damping::new(cfg!(DampingBehaviorData)))),
                "ZoomLinearBehavior" => Some(Box::new(ZoomLinear { data: cfg!(ZoomLinearBehaviorData), elapsed: 0.0 })),
                "ShakeBehavior" => Some(Box::new(Shake::new(cfg!(ShakeBehaviorData)))),
                "NoisePositionBehavior" => Some(Box::new(NoisePosition { data: cfg!(NoisePositionBehaviorData), time: 0.0 })),
                "NoiseRotationBehavior" => Some(Box::new(NoiseRotation { data: cfg!(NoiseRotationBehaviorData), time: 0.0 })),
                "RollBehavior" => Some(Box::new(Roll(cfg!(RollBehaviorData)))),
                "ClipPlaneBehavior" => Some(Box::new(ClipPlane(cfg!(ClipPlaneBehaviorData)))),
                "LinearMovementBehavior" => Some(Box::new(Drift { data: cfg!(LinearMovementBehaviorData), time: 0.0 })),
                "VignetteBehavior" | "DOFBehavior" | "DOFLinearBehavior" | "BlurLinearBehavior" | "FadeLinearBehavior" | "SSMotionBlurBehavior"
                | "SSMotionBlurLinearBehavior" | "BloomBehavior" | "BloomLinearBehavior" | "ColorCubeBehavior" | "ToneMapperBehavior" | "GradientBehavior"
                | "TriggerFlashOverlayBehavior" | "HUDTextBehavior" => {
                    rig.effects.push(Effect { kind: ty.trim_end_matches("Behavior").to_string(), params: g.entries.clone() });
                    continue;
                }
                _ => None,
            };
            match b {
                Some(b) => rig.stack.push(b),
                None => rig.skipped.push(ty.clone()),
            }
        }
        Some(rig)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ShotDef {
    pub index: u32,
    pub start: f32,
    pub transition: f32,
    pub non_linear: bool,
    /// `None`: no friendly name, the shot is the player camera (the sequence blends back to it).
    pub camera: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SequenceDef {
    pub name: String,
    pub length: f32,
    pub looped: bool,
    pub shots: Vec<ShotDef>,
}

fn num(g: &Group, key: &str) -> Option<f32> {
    match g.get(key)? {
        Value::Float(f) => Some(*f as f32),
        Value::Int(i) => Some(*i as f32),
        _ => None,
    }
}

fn flag(g: &Group, key: &str) -> bool {
    matches!(g.get(key), Some(Value::Bool(true)))
}

impl Library {
    /// Every definition of `/CameraDirector/PowerplaySequenceDirector/<name>` (one per file that has it, name compared without case),
    /// shots in start-time order.
    pub fn sequence_variants(&self, name: &str) -> Vec<SequenceDef> {
        let head = format!("powerplaysequencedirector/{}", name.to_ascii_lowercase());
        let mut out = Vec::new();
        for file in &self.sequences {
            let mut def = None;
            let mut shots = Vec::new();
            for g in file {
                let p = g.path.to_ascii_lowercase();
                let Some(i) = p.find(&head) else { continue };
                let rest = &p[i + head.len()..];
                if rest.is_empty() {
                    def = Some(SequenceDef { name: name.to_string(), length: num(g, "Sequence Length").unwrap_or(0.0), looped: flag(g, "Loop Sequence"), shots: Vec::new() });
                } else if let Some(n) = rest.strip_prefix("/shot").and_then(|n| n.parse::<u32>().ok()) {
                    if !flag(g, "Enabled") {
                        continue;
                    }
                    let camera = match (flag(g, "zb; Use Friendly Name"), g.get("zc; Friendly Name")) {
                        (true, Some(Value::Str(s))) => Some(s.clone()),
                        (true, _) => continue,
                        _ => None,
                    };
                    shots.push(ShotDef { index: n, start: num(g, "Start Time").unwrap_or(0.0), transition: num(g, "Transition Length").unwrap_or(0.0), non_linear: flag(g, "Non Linear Transition"), camera });
                }
            }
            if let Some(mut def) = def {
                shots.sort_by(|a, b| a.start.total_cmp(&b.start).then(a.index.cmp(&b.index)));
                def.shots = shots;
                out.push(def);
            }
        }
        out
    }

    /// The last definition (files loaded later override earlier ones).
    pub fn sequence(&self, name: &str) -> Option<SequenceDef> {
        self.sequence_variants(name).pop()
    }
}

/// Plays a sequence: the latest shot whose start time has passed is the active camera. A shot with a transition blends from the camera
/// that was up when it started (which keeps running meanwhile); a shot without a camera is the player's camera, so a final shot with a
/// transition hands the picture back to it smoothly.
pub struct SequencePlayer {
    lib: Rc<Library>,
    pub def: SequenceDef,
    pub clock: f32,
    active: Option<usize>,
    rig: Option<Rig>,
    from: Option<Rig>,
    from_camera: Option<Camera>,
    started_at: f32,
    pub camera: Camera,
}

impl SequencePlayer {
    pub fn new(lib: Rc<Library>, def: SequenceDef) -> SequencePlayer {
        SequencePlayer { lib, def, clock: 0.0, active: None, rig: None, from: None, from_camera: None, started_at: 0.0, camera: Camera::default() }
    }

    pub fn finished(&self) -> bool {
        !self.def.looped && self.clock >= self.def.length
    }

    pub fn library(&self) -> &Library {
        &self.lib
    }

    /// Index (in `def.shots`) of the shot on screen.
    pub fn active(&self) -> Option<usize> {
        self.active
    }

    pub fn effects(&self) -> &[Effect] {
        self.rig.as_ref().map_or(&[], |r| &r.effects)
    }

    /// Advances by `dt` with the player's camera as it would be this frame; `None` once the sequence is over.
    pub fn update(&mut self, dt: f32, subjects: &Subjects, player: &Camera) -> Option<&Camera> {
        self.clock += dt;
        if self.def.looped && self.def.length > 0.0 && self.clock >= self.def.length {
            self.clock -= self.def.length;
            self.active = None;
        }
        if self.finished() {
            return None;
        }
        let want = self.def.shots.iter().rposition(|s| s.start <= self.clock);
        if want != self.active {
            self.from_camera = Some(self.camera.clone()).filter(|_| self.active.is_some());
            self.from = self.rig.take();
            self.active = want;
            self.started_at = self.clock;
            self.rig = want.and_then(|i| self.def.shots[i].camera.as_deref()).and_then(|n| self.lib.build(n));
        }
        let shot = self.active.map(|i| self.def.shots[i].clone())?;
        let cam = match self.rig.as_mut() {
            Some(r) => r.update(dt, subjects).clone(),
            None => player.clone(),
        };
        let blending = shot.transition > 0.0 && self.clock - self.started_at < shot.transition;
        self.camera = match (&mut self.from, &self.from_camera, blending) {
            (from, Some(snap), true) => {
                let before = match from {
                    Some(r) => r.update(dt, subjects).clone(),
                    None => snap.clone(),
                };
                let t = (self.clock - self.started_at) / shot.transition;
                if shot.non_linear { blender::non_linear(&before, &cam, t) } else { blender::linear(&before, &cam, t) }
            }
            _ => cam,
        };
        Some(&self.camera)
    }
}
