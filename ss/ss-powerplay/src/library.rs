//! Static data of one subtrack: triggers, powerplay definitions, every timeline reachable from them, and the animated systems of its `hkPPs` file.
use crate::anim::{self, Pack};
use ss_level::description::LevelArchives;
use ss_level::names::{self, LevelFile, Mount};
use ss_level::powerplay::{self, PowerplayDef, Timeline};
use ss_level::triggers::{self, Trigger};
use std::collections::HashMap;

#[derive(Debug, Default)]
pub struct Library {
    pub level: String,
    pub subtrack: char,
    pub triggers: Vec<Trigger>,
    pub defs: Vec<PowerplayDef>,
    /// Timelines by normalised path (`powerplays/timelines/.../x_t.xml`).
    pub timelines: HashMap<String, Timeline>,
    pub pack: Pack,
    /// Trigger phantoms and areas of effect of the `hkPPs` file.
    pub parts: ss_level::collision::PowerplayParts,
    /// Rigid bodies of the `hkPPs` file with their shapes (`ss-physics`), matched to the animated bodies by name and position.
    pub bodies: Vec<ss_driving::props::PropBody>,
    /// First clip of each system of `pack`, decoded.
    pub splines: Vec<Option<crate::spline::Spline>>,
    /// Timeline paths named but absent from every powerplay archive.
    pub missing: Vec<String>,
}

pub fn timeline_path(authored: &str) -> String {
    let p = names::normalize(authored);
    if p.ends_with(".xml") { p } else { format!("{p}.xml") }
}

impl Library {
    pub fn build(a: &LevelArchives, subtrack: char) -> Result<Library, String> {
        let mut lib = Library { level: a.name.to_owned(), subtrack, ..Default::default() };
        if let Some(b) = a.file(&LevelFile::Triggers(subtrack)) {
            lib.triggers = triggers::parse(&b).map_err(|e| e.to_string())?;
        }
        if let Some(b) = a.file(&LevelFile::PowerplayList(subtrack)) {
            lib.defs = powerplay::parse_definitions(&b).map_err(|e| e.to_string())?;
        }
        if let Some(b) = a.file(&LevelFile::PowerplayBodies(subtrack)) {
            lib.pack = anim::read(&b).map_err(|e| e.to_string())?;
            lib.bodies = ss_driving::props::parse_bodies_meshes(&b).map_err(|e| e.0.to_string())?;
            lib.parts = ss_level::collision::powerplay_parts(&b).map_err(|e| e.to_string())?;
        }
        lib.splines = lib.pack.systems.iter().map(|s| s.clips.first().and_then(|c| c.decode().ok())).collect();
        let mut todo: Vec<String> = lib.defs.iter().flat_map(|d| d.timelines.iter().map(|t| timeline_path(&t.name))).collect();
        while let Some(p) = todo.pop() {
            if lib.timelines.contains_key(&p) || lib.missing.contains(&p) {
                continue;
            }
            match a.by_path(Mount::Powerplays, &p) {
                Some(b) => {
                    let tl = powerplay::parse_timeline(&b).map_err(|e| format!("{p}: {e}"))?;
                    todo.extend(tl.effects.iter().filter(|e| e.kind == 4).map(|e| timeline_path(&e.name)));
                    lib.timelines.insert(p, tl);
                }
                None => lib.missing.push(p),
            }
        }
        lib.missing.sort();
        Ok(lib)
    }

    /// Animated system of a model archive path (`powerplays/animations/.../x.model`).
    pub fn system_for_model(&self, path: &str) -> Option<usize> {
        let key = path.strip_suffix(".model").unwrap_or(path);
        self.pack.systems.iter().position(|s| s.key() == key && !s.clips.is_empty())
    }

    /// Animated system of a timeline entry name (`Powerplays\Animations\...`): the first one of the file with that key.
    pub fn system_for(&self, entry_name: &str) -> Option<usize> {
        let key = names::normalize(entry_name);
        self.pack.systems.iter().position(|s| s.key() == key && !s.clips.is_empty())
    }
}
