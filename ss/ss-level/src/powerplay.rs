//! Powerplay data of a level: definitions per subtrack, placed models, timelines, collision timelines.
//!
//! ## `<level>.powerplays` (subtrack definitions, `powerplays|Environments/Levels/%s/Subtracks/%s/%s.powerplays`, 0xbcbc70)
//! ```xml
//! <Powerplay name NiceName Repeatable AICanTrigger RouteChanging [RouteChangerIconType] OpenShortcut TotallyUndriveable
//!            MasterMaterial PowerLevel RubberneckRestriction CrashIsMessy id idCRC contextual>
//!   <worldmtx><Row0..3/></worldmtx>
//!   <EventParams><Event idString id><Param Name Type Value/>...</Event>...</EventParams>   Route params carry the CRC of an AI-track route
//!   <Timeline name="Powerplays\Timelines\<level>\X_T.xml" id idCRC><transform>...</transform></Timeline>...
//!   <Ambient><NODE_FACTORY .../></Ambient>
//! </Powerplay>
//! ```
//! ## `<level>_powerplayInfo.dat` (0xbb90ec, loader 0x7a7ec0): placed pre/post models of the powerplays
//! ```text
//!  u32 count (LE)
//!  count x { u32 id (LE) = names::crc32(name)      u32 len (LE)    name[len] ("rca2_listing_ship3_mpr.cat")
//!            f32 x12 BIG-ENDIAN: 3x3 matrix row-major, then position
//!            u32 pre (LE, 1 = pre model "_mpr", 0 = post model "_mpo")      u32 subtrack mask (LE, bit 0 = subtrack A) }
//! ```
//! ## Timelines (`powerplays/timelines/**/X_T.xml`)
//! ```xml
//! <TimeLine TimeLine_ID TimeLine_Total_Time TimeLine_Looping TimeLine_Number_Effects>
//!   <TimeLine_Effect Effect_Name Effect_Type Effect_EventIDString Effect_EventID [...]>
//!     <Effect_Transform><Row0..3/></Effect_Transform> <Effect_Timer Timer_Start Timer_End Effect_Stretch/> [ModelOffset|Size|HalfExtents|Audio|Event...]
//! ```
use crate::moving::{self, MovingNode};
use crate::read::{count, err, Error, Reader, Result};
use crate::xml::{self, Node};

fn bad(what: &'static str) -> Error {
    Error { what, at: 0 }
}

/// Parameter types seen in the data: 1 integer, 2 float, 5 and 6 a 32-bit CRC (route, trigger, timeline, animation, powerplay).
#[derive(Debug, Clone, PartialEq)]
pub enum ParamValue {
    Int(i32),
    Float(f32),
    Hash(u32),
}

#[derive(Debug, Clone, PartialEq)]
pub struct EventParam {
    pub name: String,
    pub kind: i32,
    pub value: ParamValue,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Event {
    pub id_string: String,
    pub id: u32,
    pub params: Vec<EventParam>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TimelineUse {
    /// Windows path as authored; see `names::normalize`.
    pub name: String,
    pub id: String,
    pub id_crc: u32,
    pub transform: [[f32; 3]; 4],
}

#[derive(Debug, Clone, PartialEq)]
pub struct PowerplayDef {
    pub name: String,
    pub nice_name: String,
    pub id: String,
    pub id_crc: u32,
    pub repeatable: bool,
    pub ai_can_trigger: bool,
    pub route_changing: bool,
    pub route_changer_icon_type: Option<i32>,
    pub open_shortcut: bool,
    pub totally_undriveable: bool,
    pub master_material: i32,
    pub power_level: i32,
    pub rubberneck_restriction: i32,
    pub crash_is_messy: i32,
    pub contextual: i32,
    pub world: [[f32; 3]; 4],
    pub events: Vec<Event>,
    pub timelines: Vec<TimelineUse>,
    pub ambient: Vec<MovingNode>,
}

pub fn parse_definitions(src: &[u8]) -> Result<Vec<PowerplayDef>> {
    let root = xml::parse(src)?;
    root.children_named("Powerplay").map(def).collect()
}

fn def(n: &Node) -> Result<PowerplayDef> {
    let int = |k: &str| n.attr(k).and_then(|v| v.parse::<i32>().ok()).ok_or(bad("missing integer attribute"));
    let flag = |k: &str| n.bool(k).ok_or(bad("missing boolean attribute"));
    let mut events = Vec::new();
    for e in n.child("EventParams").into_iter().flat_map(|p| p.children_named("Event")) {
        let params = e
            .children_named("Param")
            .map(|p| {
                let kind: i32 = p.attr("Type").and_then(|v| v.parse().ok()).ok_or(bad("bad Param Type"))?;
                let value = match kind {
                    1 => ParamValue::Int(p.attr("Value").and_then(|v| v.trim().parse().ok()).ok_or(bad("bad integer Param"))?),
                    2 => ParamValue::Float(p.f32("Value").ok_or(bad("bad float Param"))?),
                    5 | 6 => ParamValue::Hash(p.u32("Value").ok_or(bad("bad hash Param"))?),
                    _ => return Err(bad("unknown Param type")),
                };
                Ok(EventParam { name: p.attr("Name").unwrap_or("").to_owned(), kind, value })
            })
            .collect::<Result<Vec<_>>>()?;
        events.push(Event { id_string: e.attr("idString").unwrap_or("").to_owned(), id: e.u32("id").ok_or(bad("bad Event id"))?, params });
    }
    let timelines = n
        .children_named("Timeline")
        .map(|t| Ok(TimelineUse { name: t.attr("name").unwrap_or("").to_owned(), id: t.attr("id").unwrap_or("").to_owned(), id_crc: t.u32("idCRC").ok_or(bad("bad Timeline idCRC"))?, transform: t.child("transform").and_then(|x| x.matrix4x3()).ok_or(bad("bad Timeline transform"))? }))
        .collect::<Result<Vec<_>>>()?;
    let ambient = match n.child("Ambient") {
        Some(a) => a.children_named("NODE_FACTORY").map(|c| moving::from_node(c, 0)).collect::<Result<Vec<_>>>()?,
        None => Vec::new(),
    };
    Ok(PowerplayDef {
        name: n.attr("name").unwrap_or("").to_owned(),
        nice_name: n.attr("NiceName").unwrap_or("").to_owned(),
        id: n.attr("id").ok_or(bad("no id"))?.to_owned(),
        id_crc: n.u32("idCRC").ok_or(bad("no idCRC"))?,
        repeatable: flag("Repeatable")?,
        ai_can_trigger: flag("AICanTrigger")?,
        route_changing: flag("RouteChanging")?,
        route_changer_icon_type: n.attr("RouteChangerIconType").and_then(|v| v.parse().ok()),
        open_shortcut: flag("OpenShortcut")?,
        totally_undriveable: flag("TotallyUndriveable")?,
        master_material: int("MasterMaterial")?,
        power_level: int("PowerLevel")?,
        rubberneck_restriction: int("RubberneckRestriction")?,
        crash_is_messy: int("CrashIsMessy")?,
        contextual: int("contextual")?,
        world: n.child("worldmtx").and_then(|x| x.matrix4x3()).ok_or(bad("no worldmtx"))?,
        events,
        timelines,
        ambient,
    })
}

#[derive(Debug, Clone, PartialEq)]
pub struct PlacedModel {
    pub id: u32,
    pub name: String,
    pub rotation: [[f32; 3]; 3],
    pub position: [f32; 3],
    /// 1 in the file for the pre-powerplay model (`_mpr`, `_pre`), 0 for the post model (`_mpo`, `post`).
    pub pre: bool,
    /// Bit i = subtrack letter `a + i`; bits of subtracks that are not shipped occur (graveyard: bit 2).
    pub subtrack_mask: u32,
}

impl Effect {
    pub fn effect_kind(&self) -> EffectKind {
        EffectKind::from_type(self.kind)
    }

    /// Archive path of the model of an animated-model entry (type 5): its `Effect_Name` is the stem.
    pub fn model_path(&self) -> Option<String> {
        (self.kind == 5).then(|| crate::names::model_path(&self.name))
    }
}

impl PlacedModel {
    /// Archive path stem of the model: the authored `.cat` name is the asset, the archive entry is `<stem>.model`
    /// under `powerplays/animations/` (not resolved, see docs/34 section 8).
    pub fn stem(&self) -> &str {
        self.name.strip_suffix(".cat").unwrap_or(&self.name)
    }

    /// Paths tried for the model: `powerplays/animations/<level>/{pre,post}/<stem>.model` (the side the `pre` flag selects)
    /// and `powerplays/animations/<level>/<stem>.model`. Only 35 of the 340 shipped records resolve under them.
    pub fn candidate_paths(&self, level: &str) -> [String; 2] {
        let side = if self.pre { "pre" } else { "post" };
        [format!("powerplays/animations/{level}/{side}/{}.model", self.stem().to_ascii_lowercase()), format!("powerplays/animations/{level}/{}.model", self.stem().to_ascii_lowercase())]
    }
}

pub fn parse_info(d: &[u8]) -> Result<Vec<PlacedModel>> {
    let mut r = Reader::new(d);
    let n = r.u32()?;
    let n = count(&r, n, 8 + 48 + 8)?;
    let mut out = Vec::with_capacity(n);
    for _ in 0..n {
        let id = r.u32()?;
        let len = r.u32()?;
        let len = count(&r, len, 1)?;
        let name = String::from_utf8_lossy(r.bytes(len)?).into_owned();
        let mut f = [0f32; 12];
        for v in &mut f {
            *v = r.f32_be()?;
        }
        let (pre, mask) = (r.u32()?, r.u32()?);
        if pre > 1 {
            return err("pre flag is not 0 or 1", r.at);
        }
        out.push(PlacedModel { id, name, rotation: [[f[0], f[1], f[2]], [f[3], f[4], f[5]], [f[6], f[7], f[8]]], position: [f[9], f[10], f[11]], pre: pre == 1, subtrack_mask: mask });
    }
    if !r.done() {
        return err("trailing bytes after the placed models", r.at);
    }
    Ok(out)
}

/// Kind of a timeline entry, named from the `Effect_Name` the data carries for it (the exe has 26 entry classes, docs/review/07 section 2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum EffectKind {
    /// 0: particle emitter, `...\Effects\Particles\<group>\X.cat`
    Particle,
    /// 1: light, `...\Effects\Lights\X.cat`
    Light,
    /// 3: geometry particle, `...\Effects\Particles\Geometry\X.cat`
    GeometryParticle,
    /// 4: nested timeline, `Powerplays\Timelines\X_T`
    Timeline,
    /// 5: animated model, `Powerplays\Animations\<level>\<powerplay>\X`
    AnimatedModel,
    /// 7: moving asset or box, `instance|box.cat` or empty name
    MovingAsset,
    /// 8: audio event, `AudioEvent '<name>'`
    Audio,
    /// 9: `AreaOfEffect`
    AreaOfEffect,
    /// 11: `ActionZone`
    ActionZone,
    /// 12: `CameraHelper`
    CameraHelper,
    /// 13: `DangerZone`
    DangerZone,
    /// 14: lens flare
    LensFlare,
    /// 15: screen particle
    ScreenParticle,
    Other(i32),
}

impl EffectKind {
    pub fn from_type(t: i32) -> EffectKind {
        match t {
            0 => EffectKind::Particle,
            1 => EffectKind::Light,
            3 => EffectKind::GeometryParticle,
            4 => EffectKind::Timeline,
            5 => EffectKind::AnimatedModel,
            7 => EffectKind::MovingAsset,
            8 => EffectKind::Audio,
            9 => EffectKind::AreaOfEffect,
            11 => EffectKind::ActionZone,
            12 => EffectKind::CameraHelper,
            13 => EffectKind::DangerZone,
            14 => EffectKind::LensFlare,
            15 => EffectKind::ScreenParticle,
            t => EffectKind::Other(t),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Effect {
    pub name: String,
    pub kind: i32,
    pub event_id_string: String,
    pub event_id: u32,
    pub transform: [[f32; 3]; 4],
    pub start: f32,
    pub end: f32,
    pub stretch: f32,
    /// Remaining attributes of the element, in file order (`loop`, `enableModelOffset`, `CameraHelperType`, ...).
    pub attrs: Vec<(String, String)>,
    /// Children other than the transform and timer: `ModelOffset`, `Size`, `HalfExtents`, `Audio`, `Event`, `Transform`.
    pub extra: Vec<Node>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Timeline {
    pub id: String,
    pub total_time: f32,
    pub looping: bool,
    pub declared_effects: u32,
    pub effects: Vec<Effect>,
}

pub fn parse_timeline(src: &[u8]) -> Result<Timeline> {
    let root = xml::parse(src)?;
    let t = root.child("TimeLine").ok_or(bad("no TimeLine element"))?;
    let effects = t
        .children_named("TimeLine_Effect")
        .map(|e| {
            let tm = e.child("Effect_Timer").ok_or(bad("no Effect_Timer"))?;
            Ok(Effect {
                name: e.attr("Effect_Name").unwrap_or("").to_owned(),
                kind: e.attr("Effect_Type").and_then(|v| v.parse().ok()).ok_or(bad("bad Effect_Type"))?,
                event_id_string: e.attr("Effect_EventIDString").unwrap_or("").to_owned(),
                event_id: e.u32("Effect_EventID").unwrap_or(0),
                transform: e.child("Effect_Transform").and_then(|x| x.matrix4x3()).ok_or(bad("no Effect_Transform"))?,
                start: tm.f32("Timer_Start").ok_or(bad("no Timer_Start"))?,
                end: tm.f32("Timer_End").ok_or(bad("no Timer_End"))?,
                stretch: tm.f32("Effect_Stretch").unwrap_or(1.0),
                attrs: e.attrs.iter().filter(|(k, _)| !matches!(k.as_str(), "Effect_Name" | "Effect_Type" | "Effect_EventIDString" | "Effect_EventID")).cloned().collect(),
                extra: e.children.iter().filter(|c| !matches!(c.name.as_str(), "Effect_Transform" | "Effect_Timer")).cloned().collect(),
            })
        })
        .collect::<Result<Vec<_>>>()?;
    Ok(Timeline {
        id: t.attr("TimeLine_ID").unwrap_or("").to_owned(),
        total_time: t.f32("TimeLine_Total_Time").ok_or(bad("no total time"))?,
        looping: t.bool("TimeLine_Looping").unwrap_or(false),
        declared_effects: t.u32("TimeLine_Number_Effects").ok_or(bad("no effect count"))?,
        effects,
    })
}

/// `<level>_collision_tl.xml` (0xbd41c0): per object name, the timelines triggered by its collisions.
#[derive(Debug, Clone, PartialEq)]
pub struct CollisionTimeline {
    pub object: String,
    pub timeline: String,
    pub activate_on_initial_collision: bool,
    pub has_fixed_position: bool,
    pub hide_component_on_break_off: bool,
    pub parent_component: i32,
    pub single_use: bool,
    pub collision_magnitude: f32,
    pub use_contact_transform: bool,
    pub transform: [[f32; 3]; 4],
}

pub fn parse_collision_timelines(src: &[u8]) -> Result<Vec<CollisionTimeline>> {
    let root = xml::parse(src)?;
    let mut out = Vec::new();
    for o in root.children_named("object") {
        for t in o.children_named("timeline") {
            out.push(CollisionTimeline {
                object: o.attr("name").unwrap_or("").to_owned(),
                timeline: t.attr("name").unwrap_or("").to_owned(),
                activate_on_initial_collision: t.bool("activateOnInitialCollision").ok_or(bad("bad flag"))?,
                has_fixed_position: t.bool("hasFixedPosition").ok_or(bad("bad flag"))?,
                hide_component_on_break_off: t.bool("hideComponentOnBreakOff").ok_or(bad("bad flag"))?,
                parent_component: t.attr("parentComponent").and_then(|v| v.parse().ok()).ok_or(bad("bad parentComponent"))?,
                single_use: t.bool("singleUse").ok_or(bad("bad flag"))?,
                collision_magnitude: t.f32("collisionMagnitude").ok_or(bad("bad magnitude"))?,
                use_contact_transform: t.bool("useContactTransform").ok_or(bad("bad flag"))?,
                transform: t.child("transform").and_then(|x| x.matrix4x3()).ok_or(bad("no transform"))?,
            });
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn info_record_layout() {
        let mut d = 1u32.to_le_bytes().to_vec();
        let name = b"a_mpo.cat";
        d.extend(crate::names::crc32(name).to_le_bytes());
        d.extend((name.len() as u32).to_le_bytes());
        d.extend(name);
        for f in [1.0f32, 0., 0., 0., 1., 0., 0., 0., 1., 5., 6., 7.] {
            d.extend(f.to_be_bytes());
        }
        d.extend([1, 0, 0, 0, 3, 0, 0, 0]);
        let m = parse_info(&d).unwrap();
        assert_eq!((m[0].stem(), m[0].pre, m[0].subtrack_mask, m[0].position), ("a_mpo", true, 3, [5.0, 6.0, 7.0]));
        assert_eq!(m[0].id, crate::names::crc32(b"a_mpo.cat"));
        for n in 0..d.len() {
            assert!(parse_info(&d[..n]).is_err());
        }
    }

    #[test]
    fn timeline_minimal() {
        let t = r#"<Root><TimeLine TimeLine_ID="" TimeLine_Total_Time="3.5" TimeLine_Looping="false" TimeLine_Number_Effects="1"><TimeLine_Effect Effect_Name="n" Effect_Type="5" Effect_EventIDString="1.2" Effect_EventID="0x10" loop="false"><ModelOffset X="0" Y="0" Z="0"/><Effect_Transform><Row0 X="1" Y="0" Z="0"/><Row1 X="0" Y="1" Z="0"/><Row2 X="0" Y="0" Z="1"/><Row3 X="1" Y="2" Z="3"/></Effect_Transform><Effect_Timer Timer_Start="0.5" Timer_End="1.5" Effect_Stretch="1"/></TimeLine_Effect></TimeLine></Root>"#;
        let tl = parse_timeline(t.as_bytes()).unwrap();
        assert_eq!((tl.effects[0].kind, tl.effects[0].event_id, tl.effects[0].end, tl.effects[0].extra.len()), (5, 16, 1.5, 1));
    }
}
