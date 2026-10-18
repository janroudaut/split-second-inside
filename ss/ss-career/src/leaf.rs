//! Typed fields of a leaf (docs/49 section 3): `u32 name hash | value`, the value size set by the serialiser call that wrote it.
//!
//! ```text
//! f32 / i32 / u32  4 bytes LE        i16  2 bytes        bool  1 byte
//! string           u16 length | bytes
//! blob32           32 bytes          blob8  8 bytes (track record slots)     blob100  100 flag bytes
//! ```
//! A hash with no kind ends the scan; the rest of the leaf stays opaque.
use std::collections::HashMap;

use crate::bin::Node;
use crate::hash::crc;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    F32,
    Bool,
    I32,
    U32,
    I16,
    Str,
    Blob32,
    Blob8,
    /// 100 flag bytes (`DecalAnchoviesPC/Unlocked`).
    Blob100,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    F32(f32),
    Bool(bool),
    I32(i32),
    U32(u32),
    I16(i16),
    Str(String),
    Bytes(Vec<u8>),
}

impl Value {
    pub fn int(&self) -> Option<i32> {
        match self {
            Value::I32(v) => Some(*v),
            Value::I16(v) => Some(*v as i32),
            Value::U32(v) => Some(*v as i32),
            _ => None,
        }
    }
    pub fn float(&self) -> Option<f32> {
        if let Value::F32(v) = self { Some(*v) } else { None }
    }
    pub fn flag(&self) -> Option<bool> {
        if let Value::Bool(v) = self { Some(*v) } else { None }
    }
}

const FLOATS: &[&str] = &["FileVersion", "Version", "ControlsVersionNumber", "AudioVolume", "MusicVolume", "Brightness", "RaceDCB", "ChopperDCB", "NemesisDCB", "TimeTrialDCB", "Time"];
const BOOLS: &[&str] = &[
    "VibrationEnabled", "SplitScreenVertically", "HasPlayedTutorial", "HasPureSave", "ShownUnlockedAnim", "PlayedComingUpMovie", "RaceStartedMarker",
    "ESPF_UNLOCKED_QUICK_PLAY_TRACK", "ESPF_UNLOCKED_QUICK_PLAY_GAME_MODE", "ShownSeasonModeTutorialVideo", "ShownHelicopterRevengeTutorialVideo",
    "ShownHelicopterSurvivalTutorialVideo", "ShownDemolitionTutorialVideo", "ShownEliminationTutorialVideo", "ShownNemesisTutorialVide", "ShownTimeTrialTutorialVideo",
];
const UINTS: &[&str] = &["CurrentEpisode", "HudSlowMoFlags", "NumDisconnects", "MaxElements", "Elements", "Size", "ControllersMap", "FavouriteVehicle0", "FavouriteVehicle1", "FavouriteVehicle2"];
/// The 25 counters of `GameProgression/Total` and `/Best`; the first seven are also the per-episode `Episode` node.
pub const STATS: [&str; 25] = [
    "PowerplaysTriggered", "Crashes", "RouteChangersTriggered", "DistanceDriven", "NearMisses", "AirTime", "RivalsWrecked", "TotalDrift", "BestDrift", "TrucksPassed", "SuddenDeathTime",
    "TruckCombo", "ChopperWavesPassed", "ChopperPerfectWaves", "AirStrikeCombo", "MissilesReturned", "EliminationSurvived", "PlayTimeRace", "PlayTimeElimination", "PlayTimeSurvival",
    "PlayTimeAirStrike", "PlayTimeAirRevenge", "PlayTimeTimeTrial", "PlayTimeTotal", "TimeSpentWatchingYourselfGetWrecked",
];
const INTS: &[&str] = &["OptionVersionNumber", "Difficulty", "GfxQuality", "NumTakedownsTrigged", "PlayOrder", "Position", "Score", "PaletteIndex", "RaceForm", "RaceFormGuide", "playerIndex", "championshipPoints"];

/// The kinds of every field name the serialisers use, keyed by hash.
pub fn kinds() -> HashMap<u32, Kind> {
    let mut m = HashMap::new();
    let mut put = |names: &mut dyn Iterator<Item = String>, k: Kind| {
        for n in names {
            m.insert(crc(&n), k);
        }
    };
    put(&mut FLOATS.iter().map(|s| s.to_string()), Kind::F32);
    put(&mut BOOLS.iter().map(|s| s.to_string()), Kind::Bool);
    put(&mut (0..16).map(|i| format!("Unlock{i:02}")), Kind::Bool);
    put(&mut UINTS.iter().map(|s| s.to_string()), Kind::U32);
    put(&mut STATS.iter().chain(INTS).map(|s| s.to_string()), Kind::I32);
    put(&mut (0..5).map(|i| format!("mLastEventsFinishingPositions[{i}]")), Kind::I32);
    put(&mut (0..15).map(|i| format!("reminder{i}")), Kind::I32);
    put(&mut (0..12).map(|i| format!("episode{i}")), Kind::I16);
    put(&mut ["Control Variation", "RVLogin", "RVPassword"].iter().map(|s| s.to_string()), Kind::Str);
    put(&mut std::iter::once("TakedownsTriggered".to_string()), Kind::Blob32);
    put(&mut std::iter::once("Unlocked".to_string()), Kind::Blob100);
    put(&mut (0..100).flat_map(|i| [format!("LH{i}"), format!("RS{i}")]), Kind::Blob8);
    m
}

/// One field found in a leaf: `at..end` are the value bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Field {
    pub hash: u32,
    pub kind: Kind,
    pub at: usize,
    pub end: usize,
}

/// Fields from the start of `bytes` while their hashes have a kind; the second result is where the scan stopped.
pub fn scan(bytes: &[u8], kind_of: &dyn Fn(u32) -> Option<Kind>) -> (Vec<Field>, usize) {
    let (mut out, mut k) = (Vec::new(), 0);
    while k + 4 <= bytes.len() {
        let hash = u32::from_le_bytes(bytes[k..k + 4].try_into().unwrap());
        let Some(kind) = kind_of(hash) else { break };
        let at = k + 4;
        let len = match kind {
            Kind::F32 | Kind::I32 | Kind::U32 => 4,
            Kind::I16 => 2,
            Kind::Bool => 1,
            Kind::Blob32 => 32,
            Kind::Blob8 => 8,
            Kind::Blob100 => 100,
            Kind::Str => match bytes.get(at..at + 2) {
                Some(l) => 2 + u16::from_le_bytes([l[0], l[1]]) as usize,
                None => break,
            },
        };
        if at + len > bytes.len() {
            break;
        }
        out.push(Field { hash, kind, at, end: at + len });
        k = at + len;
    }
    (out, k)
}

impl Field {
    pub fn value(&self, b: &[u8]) -> Value {
        let v = &b[self.at..self.end];
        match self.kind {
            Kind::F32 => Value::F32(f32::from_le_bytes(v.try_into().unwrap())),
            Kind::I32 => Value::I32(i32::from_le_bytes(v.try_into().unwrap())),
            Kind::U32 => Value::U32(u32::from_le_bytes(v.try_into().unwrap())),
            Kind::I16 => Value::I16(i16::from_le_bytes(v.try_into().unwrap())),
            Kind::Bool => Value::Bool(v[0] != 0),
            Kind::Str => Value::Str(v[2..].iter().map(|&c| c as char).collect()),
            Kind::Blob32 | Kind::Blob8 | Kind::Blob100 => Value::Bytes(v.to_vec()),
        }
    }
}

/// All fields of a node's own leaves, in file order. `bools`: every entry is a named flag (quick-play lists).
pub struct Fields(pub Vec<(u32, Value)>);

impl Fields {
    pub fn of(node: &Node, kinds: &HashMap<u32, Kind>, bools: bool) -> Fields {
        let kind_of = |h: u32| if bools { Some(Kind::Bool) } else { kinds.get(&h).copied() };
        Fields(node.leaves().flat_map(|l| scan(l, &kind_of).0.into_iter().map(|f| (f.hash, f.value(l))).collect::<Vec<_>>()).collect())
    }

    pub fn get(&self, name: &str) -> Option<&Value> {
        let h = crc(name);
        self.0.iter().find(|(k, _)| *k == h).map(|(_, v)| v)
    }

    pub fn int(&self, name: &str) -> Option<i32> {
        self.get(name).and_then(Value::int)
    }

    pub fn float(&self, name: &str) -> Option<f32> {
        self.get(name).and_then(Value::float)
    }

    pub fn flag(&self, name: &str) -> Option<bool> {
        self.get(name).and_then(Value::flag)
    }
}

/// Appends `hash | value` to a leaf (used by the tests to build trees).
pub fn put(out: &mut Vec<u8>, name: &str, v: &Value) {
    out.extend_from_slice(&crc(name).to_le_bytes());
    match v {
        Value::F32(x) => out.extend_from_slice(&x.to_le_bytes()),
        Value::I32(x) => out.extend_from_slice(&x.to_le_bytes()),
        Value::U32(x) => out.extend_from_slice(&x.to_le_bytes()),
        Value::I16(x) => out.extend_from_slice(&x.to_le_bytes()),
        Value::Bool(x) => out.push(*x as u8),
        Value::Str(s) => {
            out.extend_from_slice(&(s.len() as u16).to_le_bytes());
            out.extend(s.chars().map(|c| c as u32 as u8));
        }
        Value::Bytes(b) => out.extend_from_slice(b),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scan_reads_each_kind_and_stops_at_an_unknown_hash() {
        let mut b = Vec::new();
        put(&mut b, "Version", &Value::F32(1.5));
        put(&mut b, "Control Variation", &Value::Str("Config A".into()));
        put(&mut b, "episode3", &Value::I16(-2));
        put(&mut b, "VibrationEnabled", &Value::Bool(true));
        let n = b.len();
        b.extend_from_slice(&[1, 2, 3, 4, 9, 9]);
        let (f, stop) = scan(&b, &|h| kinds().get(&h).copied());
        assert_eq!((f.len(), stop), (4, n));
        assert_eq!(f[1].value(&b), Value::Str("Config A".into()));
        assert_eq!(f[2].value(&b).int(), Some(-2));
    }

    #[test]
    fn kinds_cover_the_names() {
        let k = kinds();
        assert_eq!(k[&crc("Position")], Kind::I32);
        assert_eq!(k[&crc("Time")], Kind::F32);
        assert_eq!(k[&crc("LH99")], Kind::Blob8);
        assert_eq!(k[&crc("Unlock15")], Kind::Bool);
    }
}
