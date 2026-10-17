//! `Subtracks/<s>/SectorVisibility.xml` (loaded by the level loader 0x7c6140, string 0xc1902c).
//!
//! One element per sector `qNNN`, one attribute per other sector with the value `off`, `low` or `mid`: the level of
//! detail at which the attribute's sector is drawn from the element's sector (reading of the direction is [?]).
//! The file of end_sequence has no attribute.
use crate::read::Result;
use crate::xml;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lod {
    Off,
    Low,
    Mid,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    /// Sector number (the `NNN` of `qNNN`).
    pub sector: u32,
    /// `(other sector, level)`, `off` entries included, in file order.
    pub entries: Vec<(u32, Lod)>,
}

fn number(s: &str) -> Option<u32> {
    s.strip_prefix('q')?.parse().ok()
}

pub fn parse(src: &[u8]) -> Result<Vec<Row>> {
    let root = xml::parse(src)?;
    let bad = |what| crate::read::Error { what, at: 0 };
    root.children
        .iter()
        .map(|e| {
            let sector = number(&e.name).ok_or(bad("row name is not qNNN"))?;
            let entries = e
                .attrs
                .iter()
                .map(|(k, v)| {
                    let lod = match v.as_str() {
                        "off" => Lod::Off,
                        "low" => Lod::Low,
                        "mid" => Lod::Mid,
                        _ => return Err(bad("unknown visibility level")),
                    };
                    Ok((number(k).ok_or(bad("column name is not qNNN"))?, lod))
                })
                .collect::<Result<Vec<_>>>()?;
            Ok(Row { sector, entries })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows() {
        let r = parse(br#"<Root><q008 q143="mid" q004="off"/><q009/></Root>"#).unwrap();
        assert_eq!(r[0].entries, vec![(143, Lod::Mid), (4, Lod::Off)]);
        assert!(parse(br#"<Root><q1 q2="high"/></Root>"#).is_err());
    }
}
