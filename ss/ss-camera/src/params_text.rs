//! Reader for the `.params` text serialisation (docs/19, check_params_format.py), reduced to what the cameras need.
//!
//! ```text
//! !directory: /CameraDirector/CameraModes/CrashMode      root line (one or more per file)
//! /Root/Group/Path:                                       group header
//! <TAB>'1b; Time To Cut' = 0.3 (0.0, 30.0);               entry: 'order; name' = value (min, max);
//! ```

use crate::Value;

#[derive(Debug, Clone, PartialEq)]
pub struct Group {
    pub path: String,
    pub entries: Vec<(String, Value)>,
}

impl Group {
    pub fn get(&self, name: &str) -> Option<&Value> {
        self.entries.iter().find(|(n, _)| n == name).map(|(_, v)| v)
    }
}

pub fn parse_value(text: &str) -> Value {
    let t = text.trim();
    if t == "true" || t == "false" {
        return Value::Bool(t == "true");
    }
    if let Some(inner) = t.strip_prefix('[').and_then(|r| r.strip_suffix(']')) {
        return Value::List(inner.split_whitespace().filter_map(|x| x.parse().ok()).collect());
    }
    if let Ok(i) = t.parse::<i64>() {
        return Value::Int(i);
    }
    if let Ok(f) = t.parse::<f64>() {
        return Value::Float(f);
    }
    Value::Str(t.trim_matches('\'').to_string())
}

fn strip_range(body: &str) -> &str {
    match body.rfind(" (") {
        Some(i) if body.ends_with(')') => &body[..i],
        _ => body,
    }
}

pub fn parse(text: &str) -> Vec<Group> {
    let mut groups: Vec<Group> = Vec::new();
    for line in text.lines().map(|l| l.trim_end_matches('\r')) {
        if line.starts_with('!') || line.is_empty() {
            continue;
        }
        if let Some(rest) = line.strip_prefix('\t') {
            let (Some(g), Some((name, body))) = (groups.last_mut(), rest.trim_end_matches(';').split_once(" = ")) else { continue };
            let name = name.trim_matches('\'');
            let name = match name.split_once(';') {
                Some((p, n)) if p.chars().next().is_some_and(|c| c.is_ascii_digit()) => n.strip_prefix(' ').unwrap_or(n),
                _ => name,
            };
            g.entries.push((name.to_string(), parse_value(strip_range(body))));
        } else if let Some(path) = line.strip_suffix(':') {
            groups.push(Group { path: path.to_string(), entries: Vec::new() });
        }
    }
    groups
}
