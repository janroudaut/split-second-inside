use ss_assets::ark::{find, ArkSource};
use ss_level::names::hash;

/// The archives of one level, in lookup order of the original mounts.
pub struct Archives<'a> {
    pub resident: &'a dyn ArkSource,
    pub main: &'a dyn ArkSource,
    pub statics: &'a dyn ArkSource,
    pub stream: &'a dyn ArkSource,
}

/// Decoded entry `path` of `a` (a non-empty entry).
pub fn entry(a: &dyn ArkSource, path: &str) -> Option<Vec<u8>> {
    find(a.entries(), hash(path)).filter(|e| e.stored > 0).and_then(|e| a.read(e))
}
