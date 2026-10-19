//! Import of an original `_<hex>.sav` (docs/49 section 3), read only. The sections and field names are those of the exe's
//! `cPlayerProfileData*::Serialise` methods; a section whose `Version` differs from the exe's constant is skipped and stays at its
//! defaults, as the exe does when it meets one.
use std::collections::HashMap;

use crate::bin::{self, Node, Tree};
use crate::hash::{crc, node};
use crate::leaf::{kinds, Fields, STATS};
use crate::profile::{EpisodeProgress, EventResult, Profile, EPISODES, EVENTS, PLAYERS};

/// The `Version` constant of each section in the exe (floats at `0xba0b20`, `0xba467c`, `0xba45d4`, `0xba3e20`, `0xba3a38`, `0xba0f48`, `0xba3b2c`).
pub const VERSIONS: [(&str, f32); 8] = [
    ("Settings", 1.0),
    ("QuickRace", 1.7),
    ("GameProgression", 2.2),
    ("SeasonMode", 1.04),
    ("Unlockables", 1.01),
    ("Garage", 1.2),
    ("Online", 1.01),
    ("TrackRecords", 1.08),
];

const TUTORIALS: [&str; 8] = [
    "ShownSeasonModeTutorialVideo", "ShownHelicopterRevengeTutorialVideo", "ShownHelicopterSurvivalTutorialVideo", "ShownDemolitionTutorialVideo",
    "ShownEliminationTutorialVideo", "ShownNemesisTutorialVide", "ShownTimeTrialTutorialVideo", "HasPlayedTutorial",
];

/// Names that hashes cannot be turned back into: vehicle ids, `<track><subtrack>` keys and game-mode names of the data files.
#[derive(Clone, Debug, Default)]
pub struct Names {
    pub cars: Vec<String>,
    pub tracks: Vec<String>,
    pub modes: Vec<String>,
}

impl Names {
    /// `<track><subtrack>` for every pair of the catalog, plus the game modes it lists.
    pub fn from_catalog(c: &crate::data::Catalog, cars: &[String]) -> Names {
        let mut tracks: Vec<String> = c.modes.iter().flat_map(|m| m.tracks.iter().map(|(t, s)| format!("{t}{s}"))).collect();
        tracks.sort();
        tracks.dedup();
        let mut modes: Vec<String> = c.modes.iter().flat_map(|m| [Some(m.name.clone()), m.split_screen.clone(), m.multiplayer.clone()]).flatten().collect();
        modes.sort();
        modes.dedup();
        Names { cars: cars.to_vec(), tracks, modes }
    }
}

pub struct Import {
    pub profile: Profile,
    pub warnings: Vec<String>,
}

fn reverse(names: &[String], f: impl Fn(&str) -> u32) -> HashMap<u32, String> {
    names.iter().map(|n| (f(n), n.clone())).collect()
}

fn label(map: &HashMap<u32, String>, h: u32) -> String {
    map.get(&h).cloned().unwrap_or_else(|| format!("#{h:08x}"))
}

/// `raw` is the file as stored on disk.
pub fn import(raw: &[u8], names: &Names) -> Result<Import, bin::Error> {
    let tree = Tree::parse(&bin::scramble(raw))?;
    let k = kinds();
    let mut warnings = Vec::new();
    let mut p = Profile::default();
    let Some(root) = tree.root() else { return Err(bin::Error::Short) };
    if root.name != crc("Root") {
        warnings.push("the top node is not `Root`".into());
    }
    let section = |name: &str, warnings: &mut Vec<String>| -> Option<(&Node, Fields)> {
        let n = root.child(node(name))?;
        let f = Fields::of(n, &k, false);
        let want = VERSIONS.iter().find(|v| v.0 == name).map_or(f.float("Version").unwrap_or(0.0), |v| v.1);
        let got = f.float("Version");
        if got != Some(want) && name != "Settings" {
            warnings.push(format!("{name}: version {got:?}, expected {want}; section skipped"));
            return None;
        }
        Some((n, f))
    };
    if let Some(s) = root.child(node("Settings")) {
        let f0 = Fields::of(s, &k, false);
        if f0.float("Version") != Some(1.0) {
            warnings.push(format!("Settings: version {:?}, expected 1; section skipped", f0.float("Version")));
        } else if let Some(inner) = s.child(node("Settings")) {
            let f = Fields::of(inner, &k, false);
            let o = &mut p.options;
            o.audio_volume = f.float("AudioVolume").unwrap_or(o.audio_volume);
            o.music_volume = f.float("MusicVolume").unwrap_or(o.music_volume);
            o.brightness = f.float("Brightness").unwrap_or(o.brightness);
            if let Some(crate::leaf::Value::Str(v)) = f.get("Control Variation") {
                o.control_variation = v.clone();
            }
            o.vibration = f.flag("VibrationEnabled").unwrap_or(o.vibration);
            o.split_screen_vertically = f.flag("SplitScreenVertically").unwrap_or(o.split_screen_vertically);
            p.difficulty = f.int("Difficulty").unwrap_or(p.difficulty);
            o.gfx_quality = f.int("GfxQuality").unwrap_or(o.gfx_quality);
        }
    }
    if let Some((_, f)) = section("QuickRace", &mut warnings) {
        for (i, r) in p.quick_race.iter_mut().enumerate() {
            *r = f.int(&format!("reminder{i}")).unwrap_or(0);
        }
    }
    if let Some((n, f)) = section("GameProgression", &mut warnings) {
        for (which, dst) in [("Total", &mut p.totals), ("Best", &mut p.best)] {
            if let Some(c) = n.child(node(which)) {
                let g = Fields::of(c, &k, false);
                for (i, s) in STATS.iter().enumerate() {
                    dst[i] = g.int(s).unwrap_or(0);
                }
            }
        }
        for (i, t) in TUTORIALS.iter().enumerate() {
            p.tutorials[i] = f.flag(t).unwrap_or(false);
        }
    }
    if let Some((n, f)) = section("SeasonMode", &mut warnings) {
        p.current_episode = match f.get("CurrentEpisode") {
            Some(crate::leaf::Value::U32(v)) => *v,
            _ => 0,
        };
        for (i, d) in ["RaceDCB", "ChopperDCB", "NemesisDCB", "TimeTrialDCB"].iter().enumerate() {
            p.dcb[i] = f.float(d).unwrap_or(0.0);
        }
        for i in 0..5 {
            p.last_positions[i] = f.int(&format!("mLastEventsFinishingPositions[{i}]")).unwrap_or(-1);
        }
        let tracks = reverse(&names.tracks, crc);
        let modes = reverse(&names.modes, crc);
        for (child, map, dst) in [("newQuickPlayTracks", &tracks, &mut p.new_tracks), ("newQuickPlayGameModes", &modes, &mut p.new_modes)] {
            if let Some(c) = n.child(node(child)) {
                for (h, v) in &Fields::of(c, &k, true).0 {
                    dst.insert(label(map, *h), v.flag().unwrap_or(false));
                }
            }
        }
        for e in 0..EPISODES {
            let Some(en) = n.child(node(&format!("Episode{e}"))) else { continue };
            let mut ep = EpisodeProgress::default();
            let ef = Fields::of(en, &k, false);
            ep.play_order = ef.int("PlayOrder").unwrap_or(-1);
            ep.played_coming_up = ef.flag("PlayedComingUpMovie").unwrap_or(false);
            for v in 0..EVENTS {
                if let Some(vn) = en.child(node(&format!("Event{v}"))) {
                    let vf = Fields::of(vn, &k, false);
                    ep.events[v] = EventResult {
                        position: vf.int("Position").unwrap_or(-1),
                        score: vf.int("Score").unwrap_or(-1),
                        time: vf.float("Time").unwrap_or(-1.0),
                        shown_unlock_anim: vf.flag("ShownUnlockedAnim").unwrap_or(false),
                    };
                }
            }
            if let Some(sn) = en.child(node("Episode")) {
                let sf = Fields::of(sn, &k, false);
                for (i, s) in STATS[..7].iter().enumerate() {
                    ep.stats[i] = sf.int(s).unwrap_or(0);
                }
            }
            p.episodes[e] = ep;
        }
        if let Some(ch) = n.child(node("championship")) {
            if let Some(t) = ch.child(node("championshipTable")) {
                for pl in 0..PLAYERS {
                    if let Some(pn) = t.child(node(&format!("player{pl}"))) {
                        let pf = Fields::of(pn, &k, false);
                        for e in 0..EPISODES {
                            p.champ_table[pl][e] = pf.int(&format!("episode{e}")).unwrap_or(-1) as i16;
                        }
                    }
                }
            }
            if let Some(l) = ch.child(node("leaderboard")) {
                p.leaderboard = (0..PLAYERS)
                    .filter_map(|i| l.child(node(&format!("index{i}"))))
                    .map(|n| {
                        let f = Fields::of(n, &k, false);
                        (f.int("playerIndex").unwrap_or(0), f.int("championshipPoints").unwrap_or(0))
                    })
                    .collect();
            }
        }
    }
    if let Some((_, f)) = section("TrackRecords", &mut warnings) {
        p.records = crate::records::from_fields(&f);
    }
    if let Some((n, _)) = section("Unlockables", &mut warnings)
        && let Some(d) = n.child(node("DLC"))
    {
        let f = Fields::of(d, &k, false);
        for i in 0..16 {
            p.dlc[i] = f.flag(&format!("Unlock{i:02}")).unwrap_or(false);
        }
    }
    if let Some((n, f)) = section("Garage", &mut warnings) {
        let cars = reverse(&names.cars, node);
        let hashes = reverse(&names.cars, crc);
        for c in n.children() {
            if let Some(v) = Fields::of(c, &k, false).int("PaletteIndex") {
                p.palettes.insert(label(&cars, c.name), v);
            }
        }
        for i in 0..3 {
            if let Some(crate::leaf::Value::U32(h)) = f.get(&format!("FavouriteVehicle{i}")) {
                p.favourites[i] = hashes.get(h).cloned();
            }
        }
    }
    if let Some(d) = root.child(node("Controls")).and_then(|c| c.child(node("DecalAnchoviesPC"))) {
        for l in d.leaves() {
            let (fs, _) = crate::leaf::scan(l, &|h| k.get(&h).copied());
            if let Some(f) = fs.iter().find(|f| f.hash == crc("Unlocked"))
                && let crate::leaf::Value::Bytes(b) = f.value(l)
            {
                p.decals = b.iter().map(|x| *x != 0).collect();
            }
        }
    }
    if let Some((n, _)) = section("Online", &mut warnings)
        && let Some(crate::leaf::Value::Str(name)) = n.child(node("RVData")).and_then(|d| Fields::of(d, &k, false).get("RVLogin").cloned())
    {
        p.name = name;
    }
    Ok(Import { profile: p, warnings })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bin::{Item, BEGIN, END};
    use crate::leaf::{put, Value};

    fn node_bytes(out: &mut Vec<u8>, name: &str, f: impl FnOnce(&mut Vec<u8>)) {
        out.extend_from_slice(&BEGIN);
        out.extend_from_slice(&node(name).to_le_bytes());
        f(out);
        out.extend_from_slice(&END);
    }

    /// A small but structurally faithful file: Root with Settings, SeasonMode (one episode, one event), Online.
    fn synthetic(season_version: f32) -> Vec<u8> {
        let mut p = vec![4, 0, 3, 0];
        node_bytes(&mut p, "Root", |p| {
            put(p, "FileVersion", &Value::F32(1.0));
            node_bytes(p, "Settings", |p| {
                put(p, "Version", &Value::F32(1.0));
                node_bytes(p, "Settings", |p| {
                    put(p, "AudioVolume", &Value::F32(0.4));
                    put(p, "Control Variation", &Value::Str("Config B".into()));
                    put(p, "Difficulty", &Value::I32(2));
                });
            });
            node_bytes(p, "SeasonMode", |p| {
                put(p, "Version", &Value::F32(season_version));
                put(p, "CurrentEpisode", &Value::U32(3));
                node_bytes(p, "newQuickPlayTracks", |p| {
                    put(p, "DowntownA", &Value::Bool(true));
                    put(p, "docksB", &Value::Bool(false));
                });
                node_bytes(p, "Episode2", |p| {
                    node_bytes(p, "Event1", |p| {
                        put(p, "Position", &Value::I32(0));
                        put(p, "Score", &Value::I32(4000));
                        put(p, "Time", &Value::F32(81.25));
                        put(p, "ShownUnlockedAnim", &Value::Bool(true));
                    });
                    node_bytes(p, "Episode", |p| {
                        for s in &STATS[..7] {
                            put(p, s, &Value::I32(if *s == "RivalsWrecked" { 21 } else { 0 }));
                        }
                    });
                    put(p, "PlayOrder", &Value::I32(1));
                    put(p, "PlayedComingUpMovie", &Value::Bool(true));
                });
            });
            node_bytes(p, "Online", |p| {
                put(p, "Version", &Value::F32(1.01));
                node_bytes(p, "RVData", |p| put(p, "RVLogin", &Value::Str("Jan".into())));
            });
        });
        bin::scramble(&p)
    }

    fn names() -> Names {
        Names { cars: vec!["Musclecar_01".into()], tracks: vec!["DowntownA".into(), "docksB".into()], modes: vec![] }
    }

    #[test]
    fn imports_the_sections_it_knows() {
        let imp = import(&synthetic(1.04), &names()).unwrap();
        let p = &imp.profile;
        assert!(imp.warnings.is_empty(), "{:?}", imp.warnings);
        assert_eq!((p.name.as_str(), p.difficulty, p.options.control_variation.as_str()), ("Jan", 2, "Config B"));
        assert_eq!(p.current_episode, 3);
        assert_eq!(p.new_tracks.get("DowntownA"), Some(&true));
        assert_eq!(p.new_tracks.get("docksB"), Some(&false));
        let e = &p.episodes[2];
        assert_eq!((e.play_order, e.played_coming_up, e.stats[6]), (1, true, 21));
        assert_eq!(e.events[1], EventResult { position: 0, score: 4000, time: 81.25, shown_unlock_anim: true });
        assert_eq!(p.episodes[0], EpisodeProgress::default());
    }

    #[test]
    fn a_version_mismatch_skips_the_section() {
        let imp = import(&synthetic(1.0), &names()).unwrap();
        assert_eq!(imp.profile.current_episode, 0);
        assert_eq!(imp.warnings.len(), 1);
        assert!(imp.warnings[0].starts_with("SeasonMode"));
    }

    #[test]
    fn the_parsed_tree_encodes_back_to_the_file() {
        let raw = synthetic(1.04);
        let t = Tree::parse(&bin::scramble(&raw)).unwrap();
        assert_eq!(bin::scramble(&t.encode()), raw);
        assert!(matches!(t.items[0], Item::Node(_)));
        assert!(import(&raw[..2], &names()).is_err());
    }
}
