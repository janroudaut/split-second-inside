//! `.params` text dump (`/Vehicles/Config/<car>` sections) as a [`Params`] source.
use std::collections::HashMap;

use ss_vehicle::Params;

pub struct TextParams {
    groups: HashMap<String, Vec<(String, String)>>,
}

fn strip(key: &str) -> &str {
    match key.split_once(';') {
        Some((n, rest)) if n.len() == 3 && n.bytes().all(|b| b.is_ascii_digit()) => rest,
        _ => key,
    }
}

fn number(v: &str) -> Option<f32> {
    match v {
        "true" => Some(1.0),
        "false" => Some(0.0),
        _ => v.parse().ok(),
    }
}

impl TextParams {
    pub fn parse(text: &str) -> Option<TextParams> {
        if !text.starts_with("!directory: /Vehicles/Config") {
            return None;
        }
        let mut groups: HashMap<String, Vec<(String, String)>> = HashMap::new();
        let mut cur = String::new();
        for line in text.lines() {
            if let Some(path) = line.strip_prefix("/Vehicles/Config/") {
                let path = path.strip_suffix(':').unwrap_or(path);
                cur = path.split_once('/').map(|x| x.1).unwrap_or("").to_string();
            } else if let Some(rest) = line.strip_prefix("\t'") {
                let (key, rest) = rest.split_once("' = ")?;
                let value = rest.rsplit_once(" (").map_or(rest.trim_end_matches(';'), |x| x.0);
                groups.entry(cur.clone()).or_default().push((key.to_string(), value.to_string()));
            }
        }
        Some(TextParams { groups })
    }

    fn find(&self, group: &str, name: &str) -> Option<&str> {
        let list = self.groups.get(group)?;
        let exact = strip(name) != name;
        list.iter().find(|(k, _)| if exact { k == name } else { strip(k) == name }).map(|(_, v)| v.as_str())
    }
}

impl Params for TextParams {
    fn float(&self, group: &str, name: &str) -> Option<f32> {
        number(self.find(group, name)?)
    }
    fn array(&self, group: &str, name: &str) -> Option<Vec<f32>> {
        let v = self.find(group, name)?.trim().strip_prefix('[')?.strip_suffix(']')?;
        v.split_whitespace().map(|t| t.parse().ok()).collect()
    }
    fn vec3(&self, group: &str, stem: &str) -> Option<[f32; 3]> {
        Some([self.float(group, &format!("{stem}.x"))?, self.float(group, &format!("{stem}.y"))?, self.float(group, &format!("{stem}.z"))?])
    }
    fn materials(&self, name: &str) -> Option<[f32; 12]> {
        let mut names: Vec<&String> = self.groups.keys().filter(|g| g.starts_with("HandlingModifiers/SurfaceMaterials/")).collect();
        names.sort();
        if names.len() != 12 {
            return None;
        }
        let mut out = [0.0; 12];
        for (slot, g) in names.iter().enumerate() {
            out[slot] = self.float(g, name)?;
        }
        Some(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_floats_arrays_and_vectors() {
        let t = "!directory: /Vehicles/Config/X\n\n/Vehicles/Config/X/Chassis:\n\t'000;Mass' = 1200.0 (1.0, 4000.0);\n\t'COM.x' = 0.0 (-2.0, 2.0);\n\t'COM.y' = 0.2 (-2.0, 2.0);\n\t'COM.z' = 0.5 (-2.0, 2.0);\n\t'Curve' = [ 0.0 1.0 ] (0.0, 1.0);\n";
        let p = TextParams::parse(t).unwrap();
        assert_eq!(p.float("Chassis", "Mass"), Some(1200.0));
        assert_eq!(p.vec3("Chassis", "COM"), Some([0.0, 0.2, 0.5]));
        assert_eq!(p.array("Chassis", "Curve"), Some(vec![0.0, 1.0]));
        assert!(TextParams::parse("other").is_none());
    }
}
