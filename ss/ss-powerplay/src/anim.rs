//! Animated systems of a `<level>.hkPPs` packfile: one skeleton, its spline clips and the keyframed rigid bodies they drive (docs/46 section 3).
//!
//! `HavokAnimatedSystemExportUserData`: `fileName` (authoring path of the model), `eventName` (`<model path>_animation`), `id`,
//! `animContainer` (skeleton + animations + bindings), `boneIndices`. `HavokAnimatedRigidBodyExportUserData`: `rigidBody`,
//! `animationDataIndex`, `powerplayIndex`, `AvoidedByAI`.
use crate::spline::{Raw, Spline, Transform};
use hkx::{Packfile, Ref, Reflection, Value};

pub use crate::spline::Error;

fn bad<T>(s: &str) -> Result<T, Error> {
    Err(Error(s.to_owned()))
}

#[derive(Debug, Clone, PartialEq)]
pub struct Skeleton {
    pub name: String,
    pub parents: Vec<i16>,
    pub bones: Vec<String>,
    pub reference: Vec<Transform>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Clip {
    pub raw: Raw,
    /// `transformTrackToBoneIndices`.
    pub bone_of_track: Vec<u16>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AnimatedSystem {
    pub file_name: String,
    pub event_name: String,
    pub id: u32,
    pub bone_indices: Vec<i32>,
    pub skeleton: Option<Skeleton>,
    pub clips: Vec<Clip>,
}

impl AnimatedSystem {
    /// The model path stem the timeline entries use: `event_name` without the trailing `_animation`, lower case.
    pub fn key(&self) -> String {
        self.event_name.strip_suffix("_animation").unwrap_or(&self.event_name).to_ascii_lowercase()
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct AnimatedBody {
    pub name: String,
    /// Name of the `hkpPhysicsSystem` holding the body: the `eventName` of its animated system.
    pub system: String,
    pub animation_data_index: i64,
    pub powerplay_index: i64,
    pub avoided_by_ai: bool,
    pub position: [f32; 3],
    pub rotation: [[f32; 3]; 3],
    pub motion: String,
    pub mass_inv: f32,
}

fn int(v: Option<&Value>) -> i64 {
    match v {
        Some(Value::Int(i)) | Some(Value::Enum(i, _)) => *i,
        _ => 0,
    }
}

fn real(v: Option<&Value>) -> f32 {
    match v {
        Some(Value::Real(r)) => *r,
        _ => 0.0,
    }
}

fn text(v: Option<&Value>) -> String {
    match v {
        Some(Value::Str(Some(s))) => s.clone(),
        _ => String::new(),
    }
}

fn ptr(v: Option<&Value>) -> Option<Ref> {
    match v {
        Some(Value::Ptr(Some(r))) => Some(*r),
        _ => None,
    }
}

fn ints(v: Option<&Value>) -> Vec<i64> {
    match v {
        Some(Value::Array(a)) => a.iter().map(|x| int(Some(x))).collect(),
        _ => Vec::new(),
    }
}

fn floats(v: Option<&Value>) -> Vec<f32> {
    match v {
        Some(Value::Floats(f)) => f.clone(),
        _ => Vec::new(),
    }
}

/// User data are plain structures hanging off a `<class>Container` object (inline or by pointer).
fn user_datas(pf: &Packfile, refl: &Reflection, class: &str) -> Vec<Value> {
    let container = format!("{class}Container");
    pf.objects
        .iter()
        .filter(|o| o.class == container)
        .filter_map(|o| refl.decode_object(pf, o.at, &container).ok())
        .flat_map(|c| match c.field("userDatas") {
            Some(Value::Array(items)) => items.clone(),
            _ => Vec::new(),
        })
        .filter_map(|v| match v {
            s @ Value::Struct(..) => Some(s),
            Value::Ptr(Some(r)) => refl.decode_object(pf, r, class).ok(),
            _ => None,
        })
        .collect()
}

fn skeleton(pf: &Packfile, refl: &Reflection, at: Ref) -> Option<Skeleton> {
    let v = refl.decode_object(pf, at, "hkaSkeleton").ok()?;
    let bones = match v.field("bones") {
        Some(Value::Array(b)) => b
            .iter()
            .map(|x| match x {
                Value::Ptr(Some(r)) => refl.decode_object(pf, *r, "hkaBone").map(|v| text(v.field("name"))).unwrap_or_default(),
                v => text(v.field("name")),
            })
            .collect(),
        _ => Vec::new(),
    };
    let parents = ints(v.field("parentIndices")).into_iter().map(|p| p as i16).collect();
    let pose = match v.field("referencePose") {
        Some(Value::Array(a)) => a.iter().map(|x| floats(Some(x))).collect::<Vec<_>>(),
        _ => Vec::new(),
    };
    let reference = pose
        .iter()
        .map(|f| if f.len() >= 12 { Transform { t: [f[0], f[1], f[2]], q: [f[4], f[5], f[6], f[7]], s: [f[8], f[9], f[10]] } } else { Transform::IDENTITY })
        .collect();
    Some(Skeleton { name: text(v.field("name")), parents, bones, reference })
}

fn clip(pf: &Packfile, refl: &Reflection, anim: Ref, binding: Option<&Value>) -> Option<Clip> {
    let v = refl.decode_object(pf, anim, "hkaSplineSkeletalAnimation").ok()?;
    let data = match v.field("data") {
        Some(Value::Array(a)) => a.iter().map(|x| int(Some(x)) as u8).collect(),
        _ => return None,
    };
    let to_u32 = |k| ints(v.field(k)).into_iter().map(|x| x as u32).collect::<Vec<_>>();
    let raw = Raw {
        duration: real(v.field("duration")),
        tracks: int(v.field("numberOfTransformTracks")) as usize,
        num_frames: int(v.field("numFrames")) as usize,
        max_frames_per_block: int(v.field("maxFramesPerBlock")) as usize,
        mask_size: int(v.field("maskAndQuantizationSize")) as usize,
        block_duration: real(v.field("blockDuration")),
        frame_duration: real(v.field("frameDuration")),
        block_offsets: to_u32("blockOffsets"),
        float_block_offsets: to_u32("floatBlockOffsets"),
        data,
    };
    let bone_of_track = binding.map(|b| ints(b.field("transformTrackToBoneIndices")).into_iter().map(|x| x as u16).collect()).unwrap_or_default();
    Some(Clip { raw, bone_of_track })
}

fn system(pf: &Packfile, refl: &Reflection, u: &Value) -> AnimatedSystem {
    let mut s = AnimatedSystem {
        file_name: text(u.field("fileName")),
        event_name: text(u.field("eventName")),
        id: int(u.field("id")) as u32,
        bone_indices: ints(u.field("boneIndices")).into_iter().map(|x| x as i32).collect(),
        skeleton: None,
        clips: Vec::new(),
    };
    let Some(c) = ptr(u.field("animContainer")).and_then(|r| refl.decode_object(pf, r, "hkaAnimationContainer").ok()) else { return s };
    if let Some(Value::Array(sk)) = c.field("skeletons") {
        s.skeleton = sk.iter().find_map(|x| ptr(Some(x))).and_then(|r| skeleton(pf, refl, r));
    }
    let bindings: Vec<Value> = match c.field("bindings") {
        Some(Value::Array(b)) => b.iter().filter_map(|x| ptr(Some(x))).filter_map(|r| refl.decode_object(pf, r, "hkaAnimationBinding").ok()).collect(),
        _ => Vec::new(),
    };
    if let Some(Value::Array(an)) = c.field("animations") {
        for a in an.iter().filter_map(|x| ptr(Some(x))) {
            let b = bindings.iter().find(|b| ptr(b.field("animation")) == Some(a));
            if let Some(cl) = clip(pf, refl, a, b) {
                s.clips.push(cl);
            }
        }
    }
    s
}

fn body(pf: &Packfile, refl: &Reflection, at: Ref) -> Option<(String, [f32; 3], [[f32; 3]; 3], String, f32)> {
    let b = refl.decode_object(pf, at, "hkpRigidBody").ok()?;
    let m = b.field("motion")?;
    let t = floats(m.field("motionState")?.field("transform"));
    if t.len() < 16 {
        return None;
    }
    let kind = match m.field("type") {
        Some(Value::Enum(_, Some(n))) => n.clone(),
        _ => String::new(),
    };
    let inv = floats(m.field("inertiaAndMassInv")).get(3).copied().unwrap_or(0.0);
    Some((text(b.field("name")), [t[12], t[13], t[14]], [[t[0], t[1], t[2]], [t[4], t[5], t[6]], [t[8], t[9], t[10]]], kind, inv))
}

/// The animated systems and bodies of a `hkPPs` file.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Pack {
    pub systems: Vec<AnimatedSystem>,
    pub bodies: Vec<AnimatedBody>,
}

pub fn read(d: &[u8]) -> Result<Pack, Error> {
    let pf = Packfile::parse(d).map_err(|e| Error(e.to_string()))?;
    let refl = Reflection::from_packfile(&pf).map_err(|e| Error(e.to_string()))?;
    let systems = user_datas(&pf, &refl, "HavokAnimatedSystemExportUserData").iter().map(|u| system(&pf, &refl, u)).collect();
    let mut owner: std::collections::HashMap<Ref, String> = std::collections::HashMap::new();
    for o in pf.objects.iter().filter(|o| o.class == "hkpPhysicsSystem") {
        let Ok(v) = refl.decode_object(&pf, o.at, "hkpPhysicsSystem") else { continue };
        if let Some(Value::Array(a)) = v.field("rigidBodies") {
            for r in a.iter().filter_map(|x| ptr(Some(x))) {
                owner.insert(r, text(v.field("name")));
            }
        }
    }
    let mut bodies = Vec::new();
    for u in user_datas(&pf, &refl, "HavokAnimatedRigidBodyExportUserData") {
        let Some(rb) = ptr(u.field("rigidBody")) else { return bad("animated body without rigid body") };
        let Some((name, position, rotation, motion, mass_inv)) = body(&pf, &refl, rb) else { return bad("animated body without rigid body") };
        bodies.push(AnimatedBody {
            name,
            system: owner.get(&rb).cloned().unwrap_or_default(),
            animation_data_index: int(u.field("animationDataIndex")),
            powerplay_index: int(u.field("powerplayIndex")),
            avoided_by_ai: matches!(u.field("AvoidedByAI"), Some(Value::Bool(true))),
            position,
            rotation,
            motion,
            mass_inv,
        });
    }
    Ok(Pack { systems, bodies })
}

impl Clip {
    pub fn decode(&self) -> Result<Spline, Error> {
        Spline::parse(&self.raw)
    }
}
