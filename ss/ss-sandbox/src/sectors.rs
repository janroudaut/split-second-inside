//! The sectors of a level for the scene renderer (docs/37 section 7): which static models belong to which sector, and the data of the
//! visibility rule (`ss_scene::visibility`) read from the level archive.
//!
//! The static models of a sector are named `<sector>_rig<k>l.model` (low) and `<sector>_rig<k>md.model` (mid / detail), `k` the index of
//! the light rig among the lines of the level in `environments/subtracklightrigs.txt`; the loader `0x7c6140` formats
//! `CityStatic|%s_rig%d` with the rig index at `[[0xd6f860] + 0x5f0]` and loads one rig per race.
use crate::archives::{entry, Archives};
use ss_assets::params::{parse as parse_params, Value};
use ss_level::sectors::SectorInfo;
use ss_level::visibility::{self, Lod};
use ss_scene::visibility::{LodDistances, SectorGeom, SectorMap};
use std::collections::HashMap;

/// A static model of the level and where it belongs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Member {
    pub sector: usize,
    /// The mid / detail model (`md`) rather than the low one (`l`).
    pub md: bool,
}

pub struct LevelSectors {
    pub info: SectorInfo,
    pub rig: usize,
    pub lod: LodDistances,
    /// Visibility rows by sector index (`SectorVisibility.xml` of the subtrack).
    pub rows: Vec<Vec<u8>>,
    /// Static model hash to its sector and kind, for the chosen rig.
    pub models: HashMap<u32, Member>,
}

pub fn model_name(sector: &str, rig: usize, md: bool) -> String {
    format!("{sector}_rig{rig}{}.model", if md { "md" } else { "l" })
}

/// `EnvironmentSS/LODs` of `params/citylod.params`: the draw distances and fade ranges, the executable's `.data` defaults where the file is silent.
pub fn lod_distances(level: &[u8]) -> LodDistances {
    let p = parse_params(level);
    let get = |group: &str, name: &str| {
        p.entries.iter().find(|e| e.group == group && e.name == name).and_then(|e| match e.value {
            Value::Float(v) => Some(v),
            Value::Int(v) => Some(v as f32),
            _ => None,
        })
    };
    let g = "EnvironmentSS/LODs";
    let d = LodDistances::SINGLE;
    LodDistances {
        high: get(g, "a; High LOD Draw Dist").unwrap_or(d.high),
        mid: get(g, "b; Mid LOD Draw Dist").unwrap_or(d.mid),
        low: get(g, "c; Low LOD Draw Dist").unwrap_or(d.low),
        high_fade: get(g, "e; High LOD Fade Range").unwrap_or(d.high_fade),
        low_fade: get(g, "e; Low LOD Fade Range").unwrap_or(d.low_fade),
    }
}

/// The visibility rows by sector index: 0 off, 1 low, 2 mid, 3 for what the file does not list (`0xae6a80` fills every row with 3).
pub fn rows(info: &SectorInfo, xml: &[u8]) -> Vec<Vec<u8>> {
    let n = info.sectors.len();
    let index: HashMap<u32, usize> = info.sectors.iter().enumerate().filter_map(|(i, s)| Some((s.number()?, i))).collect();
    let mut out = vec![vec![3u8; n]; n];
    for r in visibility::parse(xml).unwrap_or_default() {
        let Some(&c) = index.get(&r.sector) else { continue };
        for (t, l) in r.entries {
            if let Some(&t) = index.get(&t) {
                out[c][t] = match l {
                    Lod::Off => 0,
                    Lod::Low => 1,
                    Lod::Mid => 2,
                };
            }
        }
    }
    out
}

impl LevelSectors {
    /// Reads the sector info, the visibility rows of `subtrack` and the LOD distances of `level`; `rig` is the light-rig index.
    pub fn load(a: &Archives, level: &str, subtrack: char, rig: usize) -> Option<LevelSectors> {
        let info = SectorInfo::parse(&entry(a.main, &format!("sectors/{level}.sectorinfo"))?).ok()?;
        let rows = entry(a.main, &format!("subtracks/{}/sectorvisibility.xml", subtrack.to_ascii_lowercase())).map_or_else(Vec::new, |x| rows(&info, &x));
        let lod = entry(a.main, "params/citylod.params").map_or(LodDistances::SINGLE, |p| lod_distances(&p));
        let mut models = HashMap::new();
        for (i, s) in info.sectors.iter().enumerate() {
            let Some(item) = s.items.get(rig).filter(|it| it.n > 0) else { continue };
            for (md, present) in [(false, item.flags[0]), (true, item.flags[3])] {
                if present {
                    models.insert(ss_level::names::hash(&model_name(&s.name, rig, md)), Member { sector: i, md });
                }
            }
        }
        Some(LevelSectors { info, rig, lod, rows, models })
    }

    /// The map of the visibility rule once the model boxes are known (`boxes[sector]` = (lo, hi) of its models).
    pub fn map(&self, boxes: &[Option<([f32; 3], [f32; 3])>]) -> SectorMap {
        let sectors = self
            .info
            .sectors
            .iter()
            .enumerate()
            .map(|(i, s)| {
                let (lo, hi) = boxes.get(i).copied().flatten().unwrap_or(([f32::MAX; 3], [f32::MIN; 3]));
                SectorGeom { quad_a: s.quad_a, quad_b: s.quad_b, lo, hi }
            })
            .collect();
        SectorMap { sectors, rows: self.rows.clone(), lod: Some(self.lod) }
    }
}

/// The number of light rigs of a level (the used item slots of its sectors).
pub fn rig_count(info: &SectorInfo) -> usize {
    info.sectors.iter().map(|s| s.items.iter().rposition(|it| it.n > 0).map_or(0, |p| p + 1)).max().unwrap_or(0)
}
