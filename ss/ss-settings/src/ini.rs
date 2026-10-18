//! Minimal INI: `[section]` or `[section "name"]`, `key = value`, `#` and `;` comment lines. No escapes; values are trimmed.
use std::collections::BTreeMap;

#[derive(Debug, Default, PartialEq)]
pub struct Ini {
    /// (section, name) to ordered key/value pairs; `name` is empty for plain sections.
    pub sections: Vec<((String, String), Vec<(String, String)>)>,
    pub errors: Vec<String>,
}

impl Ini {
    pub fn parse(text: &str) -> Ini {
        let mut ini = Ini::default();
        for (n, raw) in text.lines().enumerate() {
            let line = raw.trim();
            if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
                continue;
            }
            if let Some(h) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
                let (s, name) = match h.split_once(' ') {
                    Some((s, rest)) => (s.trim(), rest.trim().trim_matches('"')),
                    None => (h.trim(), ""),
                };
                ini.sections.push(((s.to_string(), name.to_string()), Vec::new()));
            } else if let Some((k, v)) = line.split_once('=') {
                match ini.sections.last_mut() {
                    Some(s) => s.1.push((k.trim().to_string(), v.trim().to_string())),
                    None => ini.errors.push(format!("line {}: key outside a section", n + 1)),
                }
            } else {
                ini.errors.push(format!("line {}: not a section or key", n + 1));
            }
        }
        ini
    }

    pub fn section(&self, name: &str) -> BTreeMap<&str, &str> {
        self.sections.iter().filter(|s| s.0.0 == name && s.0.1.is_empty()).flat_map(|s| s.1.iter()).map(|(k, v)| (k.as_str(), v.as_str())).collect()
    }
}

pub fn quote(name: &str) -> String {
    name.replace(['"', '\n', '\r'], "'")
}
