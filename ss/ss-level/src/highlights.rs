//! `<level>.highlighttags` (0xc17f2c): icons placed on the map for powerplays.
use crate::read::{Error, Result};
use crate::xml;

#[derive(Debug, Clone, PartialEq)]
pub struct HighlightTag {
    pub icon: String,
    pub id: String,
    pub id_crc: u32,
    pub relative_transform: String,
    pub powerplay_id: String,
    pub powerplay_id_crc: u32,
    pub transform: [[f32; 3]; 4],
}

pub fn parse(src: &[u8]) -> Result<Vec<HighlightTag>> {
    let root = xml::parse(src)?;
    let bad = |what| Error { what, at: 0 };
    root.children_named("HighlightTag")
        .map(|t| {
            let pp = t.child("Powerplay").ok_or(bad("no Powerplay"))?;
            Ok(HighlightTag {
                icon: t.attr("icon").unwrap_or("").to_owned(),
                id: t.attr("id").ok_or(bad("no id"))?.to_owned(),
                id_crc: t.u32("idCRC").ok_or(bad("no idCRC"))?,
                relative_transform: t.attr("relative_transform").unwrap_or("").to_owned(),
                powerplay_id: pp.attr("id").unwrap_or("").to_owned(),
                powerplay_id_crc: pp.u32("idCRC").ok_or(bad("no Powerplay idCRC"))?,
                transform: t.child("transformation").and_then(|x| x.matrix4x3()).ok_or(bad("no transformation"))?,
            })
        })
        .collect()
}
