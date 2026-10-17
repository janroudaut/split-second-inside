//! `Subtracks/<s>/<level>.triggers` (loader 0x4cc600, fields read at 0x463a10): spheres that start powerplays.
//!
//! ```xml
//! <Trigger nameCRC id idCRC triggerType enabled autoTrigger enableForOwningPlayer enableForOpponents dontSetOwner notActiveOnLastLap>
//!   <posAndScale X Y Z W/>          centre and radius
//!   <Powerplay id idCRC><Timeline id idCRC/>...</Powerplay>
//! </Trigger>
//! ```
//! `idCRC` is `names::crc32(id)`.
use crate::read::{err, Result};
use crate::xml::{self, Node};

#[derive(Debug, Clone, PartialEq)]
pub struct TimelineRef {
    pub id: String,
    pub id_crc: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Trigger {
    pub name_crc: u32,
    pub id: String,
    pub id_crc: u32,
    pub kind: String,
    pub enabled: bool,
    pub auto_trigger: bool,
    pub enable_for_owning_player: bool,
    pub enable_for_opponents: bool,
    pub dont_set_owner: bool,
    pub not_active_on_last_lap: bool,
    pub position: [f32; 3],
    pub radius: f32,
    pub powerplay_id: String,
    pub powerplay_id_crc: u32,
    pub timelines: Vec<TimelineRef>,
}

pub fn parse(src: &[u8]) -> Result<Vec<Trigger>> {
    let root = xml::parse(src)?;
    root.children_named("Trigger").map(from_node).collect()
}

fn from_node(n: &Node) -> Result<Trigger> {
    let s = |k: &str| n.attr(k).map(str::to_owned).ok_or(crate::read::Error { what: "missing attribute", at: 0 });
    let b = |k: &str| n.bool(k).ok_or(crate::read::Error { what: "missing boolean", at: 0 });
    let pas = n.child("posAndScale").ok_or(crate::read::Error { what: "missing posAndScale", at: 0 })?;
    let pp = n.child("Powerplay");
    let (Some(x), Some(y), Some(z), Some(w)) = (pas.f32("X"), pas.f32("Y"), pas.f32("Z"), pas.f32("W")) else { return err("bad posAndScale", 0) };
    Ok(Trigger {
        name_crc: n.u32("nameCRC").ok_or(crate::read::Error { what: "missing nameCRC", at: 0 })?,
        id: s("id")?,
        id_crc: n.u32("idCRC").ok_or(crate::read::Error { what: "missing idCRC", at: 0 })?,
        kind: s("triggerType")?,
        enabled: b("enabled")?,
        auto_trigger: b("autoTrigger")?,
        enable_for_owning_player: b("enableForOwningPlayer")?,
        enable_for_opponents: b("enableForOpponents")?,
        dont_set_owner: b("dontSetOwner")?,
        not_active_on_last_lap: b("notActiveOnLastLap")?,
        position: [x, y, z],
        radius: w,
        powerplay_id: pp.and_then(|p| p.attr("id")).unwrap_or("").to_owned(),
        powerplay_id_crc: pp.and_then(|p| p.u32("idCRC")).unwrap_or(0),
        timelines: pp
            .map(|p| p.children_named("Timeline").filter_map(|t| Some(TimelineRef { id: t.attr("id")?.to_owned(), id_crc: t.u32("idCRC")? })).collect())
            .unwrap_or_default(),
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn one_trigger() {
        let x = br#"<Root><Trigger nameCRC="0x1" id="a" idCRC="0x2" triggerType="Standard" enabled="true" autoTrigger="false" enableForOwningPlayer="false" enableForOpponents="false" dontSetOwner="false" notActiveOnLastLap="true"><posAndScale X="1" Y="2" Z="3" W="4"/><Powerplay id="p" idCRC="0x3"><Timeline id="t" idCRC="0x4"/></Powerplay></Trigger></Root>"#;
        let t = super::parse(x).unwrap();
        assert_eq!((t[0].radius, t[0].timelines[0].id_crc, t[0].not_active_on_last_lap), (4.0, 4, true));
        assert!(super::parse(b"<Root><Trigger/></Root>").is_err());
    }
}
