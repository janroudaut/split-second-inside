//! `LevelDescription`: everything the crate decodes about one level, assembled from the level archive, its sector
//! archives and the powerplay archives. Every part is optional because levels differ (docks has four subtracks,
//! the nem_* arenas one; docks subtrack D has no AI track, no `tl` files).
use crate::collision::{self, PackSummary, PowerplayParts, PropGroup, RespotBox, WorldMesh};
use crate::entities::Entities;
use crate::highlights::{self, HighlightTag};
use crate::moving::{self, MovingNode};
use crate::names::{self, LevelFile, SUBTRACKS};
use crate::powerplay::{self, CollisionTimeline, PlacedModel, PowerplayDef, Timeline};
use crate::sectors::SectorInfo;
use crate::track::{self, Checkpoint, Lip, LogicInfo, Route};
use crate::splines::{self, Spline};
use crate::tl::{self, Instance};
use crate::triggers::{self, Trigger};
use crate::visibility::{self, Row};
use ss_assets::ark::{find, ArkSource};

/// The archives of one level. `powerplays` is the `powerplays|` mount: every `*powerplays.ark` (a name is in at most one).
pub struct LevelArchives<'a> {
    pub name: &'a str,
    pub main: &'a dyn ArkSource,
    pub stream: &'a dyn ArkSource,
    pub powerplays: Vec<&'a dyn ArkSource>,
    /// `resident.ark`, for the subtrack light-rig table; optional.
    pub resident: Option<&'a dyn ArkSource>,
}

impl LevelArchives<'_> {
    pub fn file(&self, f: &LevelFile) -> Option<Vec<u8>> {
        self.by_path(f.mount(), &f.path(self.name))
    }

    pub fn by_path(&self, mount: names::Mount, path: &str) -> Option<Vec<u8>> {
        let h = names::hash(path);
        match mount {
            names::Mount::Level => fetch(self.main, h),
            names::Mount::Powerplays => self.powerplays.iter().find_map(|a| fetch(*a, h)),
        }
    }
}

impl LevelArchives<'_> {
    /// Whether a path names an entry of the mount (no decoding).
    pub fn exists(&self, mount: names::Mount, path: &str) -> bool {
        let h = names::hash(path);
        match mount {
            names::Mount::Level => find(self.main.entries(), h).is_some_and(|e| e.stored > 0),
            names::Mount::Powerplays => self.powerplays.iter().any(|a| find(a.entries(), h).is_some_and(|e| e.stored > 0)),
        }
    }
}

pub fn fetch(a: &dyn ArkSource, hash: u32) -> Option<Vec<u8>> {
    find(a.entries(), hash).filter(|e| e.stored > 0).and_then(|e| a.read(e))
}

#[derive(Debug, Clone, PartialEq)]
pub struct StreamTexture {
    pub index: u32,
    /// Hash of `<level>.streamtex.NNN`.
    pub hash: u32,
    /// Decoded size of the entry in the stream archive; `None` when the archive has no such entry.
    pub entry_size: Option<u32>,
    /// `SectorInfo::resource_sizes[index]`.
    pub pool_size: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Streaming {
    pub info: SectorInfo,
    pub textures: Vec<StreamTexture>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CollisionFile {
    pub path: String,
    pub hash: u32,
    pub bytes: usize,
    pub summary: PackSummary,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Subtrack {
    pub letter: char,
    pub entities: Option<Entities>,
    pub triggers: Vec<Trigger>,
    pub visibility: Vec<Row>,
    pub tl_instances: Vec<Instance>,
    pub definitions: Vec<PowerplayDef>,
    /// Timelines named by the definitions, parsed from the powerplay archives: `(authored name, timeline)`.
    pub timelines: Vec<(String, Timeline)>,
    /// Timeline names of the definitions that no powerplay archive holds.
    pub missing_timelines: Vec<String>,
    pub track_collision: Option<CollisionFile>,
    pub props: Vec<PropGroup>,
    pub powerplay_parts: Option<PowerplayParts>,
    pub rigid_body_file: Option<CollisionFile>,
    pub powerplay_body_file: Option<CollisionFile>,
    pub track: Option<AiTrack>,
}

/// The five `Track.*` files of a subtrack, decoded as far as `track` documents.
#[derive(Debug, Clone, PartialEq)]
pub struct AiTrack {
    pub lip: Lip,
    pub link_origins: Vec<f32>,
    pub checkpoints: Vec<Checkpoint>,
    pub logic: LogicInfo,
    pub routes: Vec<Route>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct LightRigUse {
    pub subtrack: char,
    pub rig: String,
    /// Size of `LightRigs/<rig>/<rig>.gbx` in the level archive (content not decoded), `None` when absent.
    pub gbx_bytes: Option<usize>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct LevelDescription {
    pub name: String,
    pub streaming: Option<Streaming>,
    pub subtracks: Vec<Subtrack>,
    pub world_collision: Option<CollisionFile>,
    pub world_mesh: Option<WorldMesh>,
    pub respot_boxes: Vec<RespotBox>,
    pub placed_models: Vec<PlacedModel>,
    pub moving_assets: Vec<MovingNode>,
    pub powerplay_moving_assets: Vec<MovingNode>,
    pub highlight_tags: Vec<HighlightTag>,
    pub collision_timelines: Vec<CollisionTimeline>,
    pub camera_splines: Vec<Spline>,
    pub light_rigs: Vec<LightRigUse>,
    /// Logical files looked up and not found (path, mount), for the report.
    pub absent: Vec<String>,
    /// Files found and not decodable: `(path, reason)`.
    pub failed: Vec<(String, String)>,
}

fn collision_file(a: &LevelArchives, f: LevelFile, bytes: &[u8]) -> Option<CollisionFile> {
    let path = f.path(a.name);
    Some(CollisionFile { hash: names::hash(&path), bytes: bytes.len(), summary: collision::summarize(bytes).ok()?, path })
}

impl LevelDescription {
    pub fn build(a: &LevelArchives) -> LevelDescription {
        let mut d = LevelDescription { name: a.name.to_owned(), ..Default::default() };
        let get = |d: &mut LevelDescription, f: LevelFile| {
            let r = a.file(&f);
            if r.is_none() {
                d.absent.push(f.path(a.name));
            }
            r
        };

        if let Some(b) = get(&mut d, LevelFile::SectorInfo) {
            match SectorInfo::parse(&b) {
                Ok(info) => {
                    let textures = (0..info.resource_sizes.len() as u32)
                        .map(|i| {
                            let hash = names::hash(&names::stream_texture_path(a.name, i));
                            StreamTexture { index: i, hash, entry_size: find(a.stream.entries(), hash).map(|e| e.size), pool_size: info.resource_sizes[i as usize] }
                        })
                        .collect();
                    d.streaming = Some(Streaming { info, textures });
                }
                Err(e) => d.failed.push((LevelFile::SectorInfo.path(a.name), e.to_string())),
            }
        }

        if let Some(b) = get(&mut d, LevelFile::Collision) {
            d.world_collision = collision_file(a, LevelFile::Collision, &b);
            d.world_mesh = collision::world_mesh(&b).ok().flatten();
        }
        if let Some(b) = get(&mut d, LevelFile::RespotBoxes) {
            match collision::respot_boxes(&b) {
                Ok(v) => d.respot_boxes = v,
                Err(e) => d.failed.push((LevelFile::RespotBoxes.path(a.name), e.to_string())),
            }
        }

        let note = |d: &mut LevelDescription, f: &LevelFile, r: crate::read::Result<()>| {
            if let Err(e) = r {
                d.failed.push((f.path(a.name), e.to_string()));
            }
        };
        if let Some(b) = a.file(&LevelFile::PowerplayInfo) {
            let r = powerplay::parse_info(&b).map(|v| d.placed_models = v);
            note(&mut d, &LevelFile::PowerplayInfo, r);
        }
        for (f, which) in [(LevelFile::MovingAssets, false), (LevelFile::PowerplayMovingAssets, true)] {
            if let Some(b) = a.file(&f) {
                let r = moving::parse(&b).map(|v| if which { d.powerplay_moving_assets = v } else { d.moving_assets = v });
                note(&mut d, &f, r);
            }
        }
        if let Some(b) = a.file(&LevelFile::HighlightTags) {
            let r = highlights::parse(&b).map(|v| d.highlight_tags = v);
            note(&mut d, &LevelFile::HighlightTags, r);
        }
        if let Some(b) = a.file(&LevelFile::PowerplayCollisionTl) {
            let r = powerplay::parse_collision_timelines(&b).map(|v| d.collision_timelines = v);
            note(&mut d, &LevelFile::PowerplayCollisionTl, r);
        }
        if let Some(b) = a.by_path(names::Mount::Level, "cameras/camerasplines.xml") {
            match splines::parse(&b) {
                Ok(v) => d.camera_splines = v,
                Err(e) => d.failed.push(("cameras/camerasplines.xml".into(), e.to_string())),
            }
        }

        let mut rigs = Vec::new();
        if let Some(rt) = a.resident.and_then(|r| fetch(r, names::hash("environments/subtracklightrigs.txt"))) {
            for (lv, s, rig) in names::parse_subtrack_rigs(&String::from_utf8_lossy(&rt)) {
                if lv == a.name {
                    let gbx_bytes = a.file(&LevelFile::LightRig(rig.clone())).map(|b| b.len());
                    rigs.push(LightRigUse { subtrack: s, rig, gbx_bytes });
                }
            }
        }
        d.light_rigs = rigs;

        for s in SUBTRACKS {
            let st = subtrack(a, s, &mut d);
            if let Some(st) = st {
                d.subtracks.push(st);
            }
        }
        d
    }
}

fn subtrack(a: &LevelArchives, s: char, d: &mut LevelDescription) -> Option<Subtrack> {
    let mut st = Subtrack { letter: s, ..Default::default() };
    let mut any = false;
    macro_rules! part {
        ($file:expr, $f:expr) => {{
            let f = $file;
            if let Some(b) = a.file(&f) {
                any = true;
                match $f(&b) {
                    Ok(v) => Some(v),
                    Err(e) => {
                        d.failed.push((f.path(a.name), crate::read::Error::to_string(&e)));
                        None
                    }
                }
            } else {
                None
            }
        }};
    }
    st.entities = part!(LevelFile::Entities(s), Entities::parse);
    st.triggers = part!(LevelFile::Triggers(s), triggers::parse).unwrap_or_default();
    st.visibility = part!(LevelFile::SectorVisibility(s), visibility::parse).unwrap_or_default();
    st.tl_instances = part!(LevelFile::TlInstances(s), tl::parse).unwrap_or_default();
    st.definitions = part!(LevelFile::PowerplayList(s), powerplay::parse_definitions).unwrap_or_default();
    for def in &st.definitions {
        for t in &def.timelines {
            let p = names::normalize(&t.name);
            if st.timelines.iter().any(|(n, _)| *n == t.name) || st.missing_timelines.contains(&t.name) {
                continue;
            }
            match a.by_path(names::Mount::Powerplays, &p).map(|b| powerplay::parse_timeline(&b)) {
                Some(Ok(tl)) => st.timelines.push((t.name.clone(), tl)),
                Some(Err(e)) => d.failed.push((p, e.to_string())),
                None => st.missing_timelines.push(t.name.clone()),
            }
        }
    }
    if let Some(b) = a.file(&LevelFile::TrackCollision(s)) {
        any = true;
        st.track_collision = collision_file(a, LevelFile::TrackCollision(s), &b);
    }
    if let Some(b) = a.file(&LevelFile::RigidBodies(s)) {
        any = true;
        st.rigid_body_file = collision_file(a, LevelFile::RigidBodies(s), &b);
        st.props = collision::props(&b).unwrap_or_default();
    }
    if let Some(b) = a.file(&LevelFile::PowerplayBodies(s)) {
        any = true;
        st.powerplay_body_file = collision_file(a, LevelFile::PowerplayBodies(s), &b);
        st.powerplay_parts = collision::powerplay_parts(&b).ok();
    }
    let bytes = [LevelFile::TrackLip(s), LevelFile::TrackLinkOrigins(s), LevelFile::TrackCheckpoints(s), LevelFile::TrackLogicInfo(s), LevelFile::TrackNis(s)].map(|f| a.file(&f));
    if let [Some(lip), Some(lo), Some(cp), Some(li), Some(nis)] = &bytes {
        any = true;
        let r = (|| -> crate::read::Result<AiTrack> {
            Ok(AiTrack { lip: track::parse_lip(lip)?, link_origins: track::parse_link_origins(lo)?, checkpoints: track::parse_checkpoints(cp)?, logic: track::parse_logic_info(li)?, routes: track::parse_nis(nis)? })
        })();
        match r {
            Ok(t) => st.track = Some(t),
            Err(e) => d.failed.push((format!("event/racing/tracklogic/{s}/track.*"), e.to_string())),
        }
    }
    any.then_some(st)
}
