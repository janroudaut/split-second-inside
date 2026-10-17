//! Where each piece of level data lives (docs/34 section 2).
//!
//! The exe mounts the level archive as `environment|` and the powerplay archives as `powerplays|`; a path is hashed
//! (`h*31 + c`) after lower-casing. Every rule below is a format string of the exe (address in the comment) whose
//! arguments were measured: `Event/%s/TrackLogic/%s` is filled with the literal `RACING` (0xba9a68) and the subtrack
//! letter. Each rule is also checked against the real archives by `specs/checks/check_level_crate.py`.
use ssark::hash_path;

/// Subtrack letters that can occur in a path (the light-rig data names A to H).
pub const SUBTRACKS: [char; 8] = ['a', 'b', 'c', 'd', 'e', 'f', 'g', 'h'];

pub fn hash(path: &str) -> u32 {
    hash_path(&path.to_ascii_lowercase())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mount {
    /// `<level>.ark`
    Level,
    /// Every `*powerplays.ark`; the nem_* levels have none of their own.
    Powerplays,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LevelFile {
    /// 0xc191e8: `sectors/<level>.sectorinfo`
    SectorInfo,
    /// 0xbcaeac: `Physics/%s.hkColl`
    Collision,
    /// 0xbcae44: `Physics/%s.hkRBXs` (respot boxes)
    RespotBoxes,
    /// 0xbcae00: `Subtracks/%s/tl.hkColl`
    TrackCollision(char),
    /// 0xbcae64: `Subtracks/%s/%s.hkPPs` (powerplay bodies, triggers phantoms, area of effect)
    PowerplayBodies(char),
    /// 0xbcae88: `Subtracks/%s/%s.hkRBs` (dynamic props)
    RigidBodies(char),
    /// 0xc650b4: `Subtracks/%s/%s.entities`
    Entities(char),
    /// 0xbb8c74: `Subtracks/%s/%s.triggers`
    Triggers(char),
    /// 0xc1902c: `Subtracks/%s/SectorVisibility.xml`
    SectorVisibility(char),
    /// Authoring file `Subtracks/%s/tl.xml`; no string of the exe names it.
    TlInstances(char),
    /// 0xbb46b0..0xbb46ec: `Event/RACING/TrackLogic/%s/Track.{lip,linkorigins,checkpoints,logicinfo,nis}`
    TrackLip(char),
    TrackLinkOrigins(char),
    TrackCheckpoints(char),
    TrackLogicInfo(char),
    TrackNis(char),
    /// 0xbb6038: `LightRigs/%s/%s.gbx`
    LightRig(String),
    /// 0xc17f2c: `%s.highlighttags`
    HighlightTags,
    /// 0xc17e5c: `moving_assets.xml`
    MovingAssets,
    /// 0xc19000: `Params/CityLOD.params`
    CityLod,
    /// 0xbb90ec: `powerplays|Environments/Levels/<level>/<level>_powerplayInfo.dat`
    PowerplayInfo,
    /// 0xbcbc70: `powerplays|Environments/Levels/%s/Subtracks/%s/%s.powerplays`
    PowerplayList(char),
    /// 0xbd41c0: `powerplays|Environments/Levels/%s/%s_collision_tl.xml`
    PowerplayCollisionTl,
    /// `powerplays|Environments/Levels/%s/moving_assets.xml`
    PowerplayMovingAssets,
}

impl LevelFile {
    pub fn mount(&self) -> Mount {
        use LevelFile::*;
        match self {
            PowerplayInfo | PowerplayList(_) | PowerplayCollisionTl | PowerplayMovingAssets => Mount::Powerplays,
            _ => Mount::Level,
        }
    }

    pub fn path(&self, level: &str) -> String {
        use LevelFile::*;
        let l = level;
        match self {
            SectorInfo => format!("sectors/{l}.sectorinfo"),
            Collision => format!("physics/{l}.hkcoll"),
            RespotBoxes => format!("physics/{l}.hkrbxs"),
            TrackCollision(s) => format!("subtracks/{s}/tl.hkcoll"),
            PowerplayBodies(s) => format!("subtracks/{s}/{l}.hkpps"),
            RigidBodies(s) => format!("subtracks/{s}/{l}.hkrbs"),
            Entities(s) => format!("subtracks/{s}/{l}.entities"),
            Triggers(s) => format!("subtracks/{s}/{l}.triggers"),
            SectorVisibility(s) => format!("subtracks/{s}/sectorvisibility.xml"),
            TlInstances(s) => format!("subtracks/{s}/tl.xml"),
            TrackLip(s) => format!("event/racing/tracklogic/{s}/track.lip"),
            TrackLinkOrigins(s) => format!("event/racing/tracklogic/{s}/track.linkorigins"),
            TrackCheckpoints(s) => format!("event/racing/tracklogic/{s}/track.checkpoints"),
            TrackLogicInfo(s) => format!("event/racing/tracklogic/{s}/track.logicinfo"),
            TrackNis(s) => format!("event/racing/tracklogic/{s}/track.nis"),
            LightRig(r) => format!("lightrigs/{r}/{r}.gbx"),
            HighlightTags => format!("{l}.highlighttags"),
            MovingAssets => "moving_assets.xml".into(),
            CityLod => "params/citylod.params".into(),
            PowerplayInfo => format!("environments/levels/{l}/{l}_powerplayinfo.dat"),
            PowerplayList(s) => format!("environments/levels/{l}/subtracks/{s}/{l}.powerplays"),
            PowerplayCollisionTl => format!("environments/levels/{l}/{l}_collision_tl.xml"),
            PowerplayMovingAssets => format!("environments/levels/{l}/moving_assets.xml"),
        }
    }

    pub fn hash(&self, level: &str) -> u32 {
        hash(&self.path(level))
    }
}

/// `<level>.streamtex.NNN` of the stream archive: the streamed textures indexed by the sector info resource table.
pub fn stream_texture_path(level: &str, index: u32) -> String {
    format!("{level}.streamtex.{index:03}")
}

/// Timeline names in `.powerplays` files are Windows paths; archive paths are lower-case with `/`.
pub fn normalize(p: &str) -> String {
    p.replace('\\', "/").to_ascii_lowercase()
}

/// Archive path of a model named by its authored stem (`Powerplays\\Animations\\docks\\X\\Y` or `<dir><name>`): lower case, `/`, `.model`.
pub fn model_path(stem: &str) -> String {
    format!("{}.model", normalize(stem))
}

/// `resident` file `environments/subtracklightrigs.txt`: `level:SUB:rig` lines.
pub fn parse_subtrack_rigs(text: &str) -> Vec<(String, char, String)> {
    text.lines()
        .filter_map(|l| {
            let mut it = l.trim().split(':');
            let (lv, s, r) = (it.next()?, it.next()?, it.next()?);
            if it.next().is_some() || lv.is_empty() || r.trim().is_empty() {
                return None;
            }
            Some((lv.trim().to_ascii_lowercase(), s.trim().chars().next()?.to_ascii_lowercase(), r.trim().to_ascii_lowercase()))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_are_lower_case_and_relative() {
        assert_eq!(LevelFile::TrackLip('a').path("docks"), "event/racing/tracklogic/a/track.lip");
        assert_eq!(LevelFile::Entities('c').path("docks"), "subtracks/c/docks.entities");
        assert_eq!(hash("Subtracks/A/Docks.entities"), hash("subtracks/a/docks.entities"));
        assert_eq!(stream_texture_path("docks", 7), "docks.streamtex.007");
    }

    #[test]
    fn rigs_file() {
        let v = parse_subtrack_rigs("docks:A:midday\n\nPowerplant:B:twilight_02\njunk\n");
        assert_eq!(v, vec![("docks".into(), 'a', "midday".into()), ("powerplant".into(), 'b', "twilight_02".into())]);
    }
}

/// CRC-32 with initial value 0xffffffff and no final xor: the hash of the exe's `idCRC` / name fields (docs/review/07 section 3.2).
pub fn crc32(s: &[u8]) -> u32 {
    const T: [u32; 256] = {
        let mut t = [0u32; 256];
        let mut i = 0;
        while i < 256 {
            let mut x = i as u32;
            let mut k = 0;
            while k < 8 {
                x = if x & 1 != 0 { (x >> 1) ^ 0xedb8_8320 } else { x >> 1 };
                k += 1;
            }
            t[i] = x;
            i += 1;
        }
        t
    };
    s.iter().fold(0xffff_ffffu32, |c, &b| T[((c ^ b as u32) & 0xff) as usize] ^ (c >> 8))
}

#[cfg(test)]
mod crc_tests {
    use super::crc32;

    #[test]
    fn matches_trigger_id_crc() {
        assert_eq!(crc32(b"1224070717.3"), 0x466d_dd8c);
        assert_eq!(crc32(b"123456789") ^ 0xffff_ffff, 0xcbf4_3926);
    }
}
