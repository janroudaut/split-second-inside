//! Collision and physics packfiles of a level (Havok 5.5 `.w57`, read with the `hkx` crate): what each file holds,
//! not the geometry. The exe's loader is 0x53d910 (strings 0xbcad5c..0xbcaeac).
//!
//! | File | Content (classes of the data section) |
//! |---|---|
//! | `Physics/<level>.hkColl` | `hkpExtendedMeshShape` + `hkpMoppBvTreeShape` of the whole track, `cHavokMeshMaterial` x N |
//! | `Subtracks/<s>/tl.hkColl` | same layout for the track-level geometry of a subtrack |
//! | `Physics/<level>.hkRBXs` | `HavokRespotBoxExportUserData` x N: boxes where a wrecked car is put back |
//! | `Subtracks/<s>/<level>.hkRBs` | `SingleBody_UD` / `CompoundBody_UD`: dynamic props by instance name |
//! | `Subtracks/<s>/<level>.hkPPs` | animated bodies, trigger phantoms, areas of effect of the powerplays |
use crate::read::{Error, Result};
use hkx::{Packfile, Reflection, Value};
use std::collections::BTreeMap;

fn bad(what: &'static str) -> Error {
    Error { what, at: 0 }
}

fn pack(d: &[u8]) -> Result<Packfile<'_>> {
    Packfile::parse(d).map_err(|_| bad("not a readable Havok packfile"))
}

#[derive(Debug, Clone, PartialEq)]
pub struct PackSummary {
    pub user_tag: u32,
    pub contents_version: String,
    pub root: String,
    /// Objects of the data section by class name (the types section is not counted).
    pub classes: BTreeMap<String, usize>,
}

pub fn summarize(d: &[u8]) -> Result<PackSummary> {
    let pf = pack(d)?;
    let mut classes = BTreeMap::new();
    for o in pf.objects.iter().filter(|o| o.at.section == 2) {
        *classes.entry(o.class.clone()).or_default() += 1;
    }
    Ok(PackSummary { user_tag: pf.header.user_tag, contents_version: pf.header.contents_version.clone(), root: pf.contents().map(|o| o.class.clone()).unwrap_or_default(), classes })
}

#[derive(Debug, Clone, PartialEq)]
pub struct WorldMesh {
    pub aabb_center: [f32; 3],
    pub aabb_half_extents: [f32; 3],
    pub subparts: usize,
    pub triangles: u64,
    pub vertices: u64,
    pub materials: usize,
}

fn floats(v: Option<&Value>) -> Option<&[f32]> {
    match v {
        Some(Value::Floats(f)) => Some(f),
        _ => None,
    }
}

fn int(v: Option<&Value>) -> Option<i64> {
    match v {
        Some(Value::Int(i)) => Some(*i),
        _ => None,
    }
}

fn text(v: Option<&Value>) -> String {
    match v {
        Some(Value::Str(Some(s))) => s.clone(),
        _ => String::new(),
    }
}

/// The `hkpExtendedMeshShape` of a `hkColl` file; `None` when the file has none.
pub fn world_mesh(d: &[u8]) -> Result<Option<WorldMesh>> {
    let pf = pack(d)?;
    let refl = Reflection::from_packfile(&pf).map_err(|_| bad("no reflection data"))?;
    let Some(o) = pf.objects.iter().find(|o| o.class == "hkpExtendedMeshShape") else { return Ok(None) };
    let v = refl.decode_object(&pf, o.at, "hkpExtendedMeshShape").map_err(|_| bad("undecodable mesh shape"))?;
    let (Some(c), Some(h)) = (floats(v.field("aabbCenter")), floats(v.field("aabbHalfExtents"))) else { return Err(bad("mesh without box")) };
    let (mut tri, mut vert, mut n) = (0u64, 0u64, 0usize);
    if let Some(Value::Array(sub)) = v.field("trianglesSubparts") {
        n = sub.len();
        for s in sub {
            tri += int(s.field("numTriangleShapes")).unwrap_or(0).max(0) as u64;
            vert += int(s.field("numVertices")).unwrap_or(0).max(0) as u64;
        }
    }
    let materials = pf.objects.iter().filter(|o| o.class == "cHavokMeshMaterial").count();
    if c.len() < 3 || h.len() < 3 {
        return Err(bad("short vector"));
    }
    Ok(Some(WorldMesh { aabb_center: [c[0], c[1], c[2]], aabb_half_extents: [h[0], h[1], h[2]], subparts: n, triangles: tri, vertices: vert, materials }))
}

/// Pose of a rigid body: column-major 4x4 `transform` of its motion state, and its box half extents when the shape is a box.
#[derive(Debug, Clone, PartialEq)]
pub struct BodyPose {
    pub name: String,
    pub position: [f32; 3],
    /// Rows of the 3x3 rotation (the Havok transform stores the axes as the first three columns of four floats).
    pub rotation: [[f32; 3]; 3],
    /// Class of the shape, seen through a `hkpBvShape` wrapper to its bounding-volume shape.
    pub shape: String,
    pub box_half_extents: Option<[f32; 3]>,
}

fn body(pf: &Packfile, refl: &Reflection, at: hkx::Ref) -> Option<BodyPose> {
    let b = refl.decode_object(pf, at, "hkpRigidBody").ok()?;
    let t = floats(b.field("motion")?.field("motionState")?.field("transform"))?;
    if t.len() < 16 {
        return None;
    }
    let (shape, half) = match b.field("collidable").and_then(|c| c.field("shape")) {
        Some(Value::Ptr(Some(r))) => {
            let class_of = |r: &hkx::Ref| pf.objects.iter().find(|o| o.at == *r).map(|o| o.class.clone()).unwrap_or_default();
            let mut at = *r;
            let mut class = class_of(&at);
            // A bounding-volume shape wraps the box that describes the zone.
            if class == "hkpBvShape" {
                let inner = refl.decode_object(pf, at, "hkpBvShape").ok().and_then(|v| ptr(v.field("boundingVolumeShape")));
                if let Some(i) = inner {
                    at = i;
                    class = class_of(&at);
                }
            }
            let half = (class == "hkpBoxShape").then(|| refl.decode_object(pf, at, "hkpBoxShape").ok()).flatten().and_then(|s| floats(s.field("halfExtents")).map(|f| [f[0], f[1], f[2]]));
            (class, half)
        }
        _ => (String::new(), None),
    };
    Some(BodyPose { name: text(b.field("name")), position: [t[12], t[13], t[14]], rotation: [[t[0], t[1], t[2]], [t[4], t[5], t[6]], [t[8], t[9], t[10]]], shape, box_half_extents: half })
}

/// Export user data are plain structures (no vtable, so not in the object list): they hang off a `<class>Container`
/// object whose `userDatas` array holds them (inline structures or pointers). Classes with a vtable (`SingleBody_UD`...) are listed directly.
fn user_datas(pf: &Packfile, refl: &Reflection, class: &str) -> Vec<Value> {
    let direct: Vec<Value> = pf.objects.iter().filter(|o| o.class == class).filter_map(|o| refl.decode_object(pf, o.at, class).ok()).collect();
    if !direct.is_empty() {
        return direct;
    }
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

fn ptr(v: Option<&Value>) -> Option<hkx::Ref> {
    match v {
        Some(Value::Ptr(Some(r))) => Some(*r),
        _ => None,
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct RespotBox {
    pub body: BodyPose,
    pub force_crash: bool,
}

/// `hkRBXs`: the respot boxes.
pub fn respot_boxes(d: &[u8]) -> Result<Vec<RespotBox>> {
    let pf = pack(d)?;
    let refl = Reflection::from_packfile(&pf).map_err(|_| bad("no reflection data"))?;
    user_datas(&pf, &refl, "HavokRespotBoxExportUserData")
        .iter()
        .map(|u| {
            let b = ptr(u.field("rigidBody")).and_then(|r| body(&pf, &refl, r)).ok_or(bad("respot box without body"))?;
            Ok(RespotBox { body: b, force_crash: matches!(u.field("forceCrash"), Some(Value::Bool(true))) || int(u.field("forceCrash")).unwrap_or(0) != 0 })
        })
        .collect()
}

#[derive(Debug, Clone, PartialEq)]
pub struct PropGroup {
    pub instance_name: String,
    pub compound: bool,
    /// Number of bodies placed with this instance name (`bodyIds`).
    pub bodies: usize,
}

/// `hkRBs`: dynamic props.
pub fn props(d: &[u8]) -> Result<Vec<PropGroup>> {
    let pf = pack(d)?;
    let refl = Reflection::from_packfile(&pf).map_err(|_| bad("no reflection data"))?;
    let mut out = Vec::new();
    for (class, compound) in [("SingleBody_UD", false), ("CompoundBody_UD", true)] {
        for u in user_datas(&pf, &refl, class) {
            let bodies = match u.field("bodyIds") {
                Some(Value::Array(a)) => a.len(),
                _ => 0,
            };
            out.push(PropGroup { instance_name: text(u.field("instanceName")), compound, bodies });
        }
    }
    Ok(out)
}

#[derive(Debug, Clone, PartialEq)]
pub struct TriggerPhantom {
    pub event_name: String,
    pub triggered_by: String,
    pub delay: f32,
    pub body: Option<BodyPose>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AreaOfEffect {
    pub event_name: String,
    pub center_impulse: f32,
    pub boundary_impulse: f32,
    pub delay: f32,
    pub looped: bool,
    pub duration: f32,
    pub body: Option<BodyPose>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AnimatedSystem {
    pub file_name: String,
    pub event_name: String,
    pub id: u32,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct PowerplayParts {
    pub triggers: Vec<TriggerPhantom>,
    pub areas: Vec<AreaOfEffect>,
    pub systems: Vec<AnimatedSystem>,
    pub animated_bodies: usize,
    pub avoided_by_ai: usize,
}

fn real(v: Option<&Value>) -> f32 {
    match v {
        Some(Value::Real(r)) => *r,
        _ => 0.0,
    }
}

/// `hkPPs`: trigger phantoms, areas of effect and animated systems of the powerplays of a subtrack.
pub fn powerplay_parts(d: &[u8]) -> Result<PowerplayParts> {
    let pf = pack(d)?;
    let refl = Reflection::from_packfile(&pf).map_err(|_| bad("no reflection data"))?;
    let mut p = PowerplayParts::default();
    for u in user_datas(&pf, &refl, "HavokTriggerPhantomExportUserData") {
        p.triggers.push(TriggerPhantom { event_name: text(u.field("eventName")), triggered_by: text(u.field("triggeredBy")), delay: real(u.field("triggeredByDelay")), body: ptr(u.field("trigger")).and_then(|r| body(&pf, &refl, r)) });
    }
    for u in user_datas(&pf, &refl, "HavokAreaOfEffectExportUserData") {
        p.areas.push(AreaOfEffect {
            event_name: text(u.field("eventName")),
            center_impulse: real(u.field("centerImpulse")),
            boundary_impulse: real(u.field("boundaryImpulse")),
            delay: real(u.field("delay")),
            looped: matches!(u.field("looped"), Some(Value::Bool(true))),
            duration: real(u.field("duration")),
            body: ptr(u.field("area")).and_then(|r| body(&pf, &refl, r)),
        });
    }
    for u in user_datas(&pf, &refl, "HavokAnimatedSystemExportUserData") {
        p.systems.push(AnimatedSystem { file_name: text(u.field("fileName")), event_name: text(u.field("eventName")), id: int(u.field("id")).unwrap_or(0) as u32 });
    }
    for u in user_datas(&pf, &refl, "HavokAnimatedRigidBodyExportUserData") {
        p.animated_bodies += 1;
        p.avoided_by_ai += matches!(u.field("AvoidedByAI"), Some(Value::Bool(true))) as usize;
    }
    Ok(p)
}
