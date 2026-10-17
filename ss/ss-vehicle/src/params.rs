//! Lookup of configuration values by name; the platform layer implements it over the parsed `.params` text files.
//!
//! `group` is the section path after `/Vehicles/Config/<car>/` (for example `Drift/Side Speed`); `name` is the
//! registered setting name, with its `NNN;` ordinal when the registry carries one. An implementation that is
//! given a name without ordinal matches the stripped file names.

use crate::curve::Curve;

pub trait Params {
    fn float(&self, group: &str, name: &str) -> Option<f32>;
    fn array(&self, group: &str, name: &str) -> Option<Vec<f32>>;
    /// `<stem>.x`, `<stem>.y`, `<stem>.z`
    fn vec3(&self, group: &str, stem: &str) -> Option<[f32; 3]>;
    /// One value per `HandlingModifiers/SurfaceMaterials/<material>` section, in slot order: slot `i` is the section
    /// [`surface_section`]`(i)` (the registrar walks the name table `0xd3c258`; the sections are not in alphabetical order).
    fn materials(&self, name: &str) -> Option<[f32; 12]>;

    /// A curve is three rows: `<name>` (samples), `<name>_<x>Max`, `<name>_<y>Scale`.
    fn curve(&self, group: &str, name: &str, x_axis: &str, y_axis: &str) -> Option<Curve> {
        let samples = self.array(group, name)?;
        let x_max = self.float(group, &format!("{name}_{x_axis}Max"))?;
        let scale = self.float(group, &format!("{name}_{y_axis}Scale"))?;
        Some(Curve::new(samples, x_max, scale))
    }
}

/// File section of surface slot `i`: the slot name lower-cased with spaces for underscores (`HANDLING_WET_METAL` is `handling wet metal`).
pub fn surface_section(i: usize) -> String {
    crate::handling::SURFACE_NAMES[i].to_lowercase().replace('_', " ")
}

/// Registry entries for which `p` has no value.
pub fn missing(p: &dyn Params) -> Vec<&'static crate::settings::Entry> {
    use crate::settings::Kind;
    crate::settings::REGISTRY
        .iter()
        .filter(|e| {
            let has = match e.kind {
                Kind::Float | Kind::Bool => p.float(e.group, e.name).is_some(),
                Kind::Vec3 => p.vec3(e.group, e.name).is_some(),
                Kind::Curve => p.array(e.group, e.name).is_some(),
            };
            let has = has || (e.group.starts_with("HandlingModifiers/SurfaceMaterials") && p.materials(e.name).is_some());
            !has
        })
        .collect()
}
