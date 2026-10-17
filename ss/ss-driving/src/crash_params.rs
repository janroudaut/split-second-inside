//! `Vehicles/CrashState/Generic.params` (text dump, hash `59d7379a`) as a [`CrashParams`] source for the mode state machine.
use std::collections::HashMap;

use ss_vehicle::crash_state::{CrashConfig, CrashParams};

const SECTION: &str = "/Vehicles/CrashState/Config/Generic/";

pub struct CrashText(HashMap<(String, String), f32>);

impl CrashText {
    /// `None` when the text is not the dump of the crash-state file.
    pub fn parse(text: &str) -> Option<CrashText> {
        if !text.contains(SECTION) {
            return None;
        }
        let mut m = HashMap::new();
        let mut group = String::new();
        for line in text.lines() {
            if let Some(p) = line.strip_prefix(SECTION) {
                group = p.trim_end_matches(':').to_string();
            } else if let Some(rest) = line.strip_prefix('\t') {
                let (key, val) = rest.split_once(" = ")?;
                let v = match val.split(" (").next()?.trim_end_matches(';') {
                    "true" => 1.0,
                    "false" => 0.0,
                    s => s.parse().ok()?,
                };
                m.insert((group.clone(), key.trim_matches('\'').to_string()), v);
            }
        }
        Some(CrashText(m))
    }

    /// The crash-state object the loader leaves: constructor defaults overridden by every registered setting of the file, and the names the file lacks.
    pub fn config(&self) -> (CrashConfig, Vec<String>) {
        let (c, missing) = CrashConfig::load(self);
        (c, missing.iter().map(|e| format!("{}/{}", e.group, e.name)).collect())
    }
}

impl CrashParams for CrashText {
    fn value(&self, group: &str, name: &str) -> Option<f32> {
        self.0.get(&(group.to_string(), name.to_string())).copied()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_numbers_and_booleans() {
        let t = format!("!directory: x\n\n{SECTION}Common:\n\t'Glancing collision minimum look-normal angle' = 12.5 (0.0, 90.0);\n\t'Flag' = true;\n");
        let p = CrashText::parse(&t).unwrap();
        assert_eq!(p.value("Common", "Glancing collision minimum look-normal angle"), Some(12.5));
        assert_eq!(p.value("Common", "Flag"), Some(1.0));
        assert!(CrashText::parse("other").is_none());
    }
}
