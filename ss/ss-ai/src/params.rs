//! Reader for the `.params` text serialisation (docs/19, `check_params_format.py`).
//!
//! ```text
//! !directory: /SSAI/DifficultySetting                         root line
//! /SSAI/DifficultySetting/Drivers:                            group header
//! <TAB>'000;Player  0 Initial Distance' = 0.0 (-10000.0, 10000.0);
//! <TAB>Name = RIGG;                                           bare name, bare string value
//! <TAB>'000;Speed multiplier' = [ 0.6 0.65 ... ] (0.0, 2.0);  list
//! ```
//! Names may be quoted with `\'` escapes and carry an order prefix `NNN;` (or `NNx;`) that is dropped.

#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Float(f64),
    Int(i64),
    Bool(bool),
    Str(String),
    List(Vec<f32>),
}

impl Value {
    pub fn as_f32(&self) -> Option<f32> {
        match self {
            Value::Float(x) => Some(*x as f32),
            Value::Int(x) => Some(*x as f32),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    pub name: String,
    pub value: Value,
    pub range: Option<(f64, f64)>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Group {
    pub path: String,
    pub entries: Vec<Entry>,
}

impl Group {
    pub fn get(&self, name: &str) -> Option<&Value> {
        self.entries.iter().find(|e| e.name == name).map(|e| &e.value)
    }

    pub fn float(&self, name: &str) -> Option<f32> {
        self.get(name)?.as_f32()
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Params {
    pub roots: Vec<String>,
    pub groups: Vec<Group>,
}

impl Params {
    pub fn group(&self, path: &str) -> Option<&Group> {
        self.groups.iter().find(|g| g.path == path)
    }
}

fn parse_value(text: &str) -> Value {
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
    if let Some(inner) = t.strip_prefix('\'').and_then(|r| r.strip_suffix('\'')) {
        return Value::Str(inner.replace("\\'", "'"));
    }
    Value::Str(t.to_string())
}

fn split_range(body: &str) -> (&str, Option<(f64, f64)>) {
    if body.ends_with(')') {
        if let Some(i) = body.rfind(" (") {
            let inner = &body[i + 2..body.len() - 1];
            if let Some((a, b)) = inner.split_once(", ") {
                if let (Ok(a), Ok(b)) = (a.parse(), b.parse()) {
                    return (&body[..i], Some((a, b)));
                }
            }
        }
    }
    (body, None)
}

fn strip_order(name: &str) -> &str {
    let b = name.as_bytes();
    let digits = b.iter().take_while(|c| c.is_ascii_digit()).count();
    if digits > 0 && digits <= 3 {
        let rest = &name[digits..];
        let rest = rest.strip_prefix(|c: char| c.is_ascii_lowercase()).unwrap_or(rest);
        if let Some(r) = rest.strip_prefix(';') {
            return r;
        }
    }
    name
}

/// Splits `'quoted \' name' = value;` or `bare = value;` (the part after the leading tab, without the final `;`).
fn split_assignment(line: &str) -> Option<(String, &str)> {
    if let Some(rest) = line.strip_prefix('\'') {
        let mut name = String::new();
        let mut chars = rest.char_indices();
        while let Some((i, c)) = chars.next() {
            match c {
                '\\' => {
                    if let Some((_, n)) = chars.next() {
                        name.push(n);
                    }
                }
                '\'' => return rest[i + 1..].strip_prefix(" = ").map(|v| (name, v)),
                _ => name.push(c),
            }
        }
        None
    } else {
        line.split_once(" = ").map(|(n, v)| (n.to_string(), v))
    }
}

pub fn parse(text: &str) -> Params {
    let mut out = Params::default();
    for line in text.lines().map(|l| l.trim_end_matches('\r')) {
        if let Some(root) = line.strip_prefix("!directory:") {
            out.roots.push(root.trim().to_string());
        } else if let Some(rest) = line.strip_prefix('\t') {
            let Some(g) = out.groups.last_mut() else { continue };
            let Some((name, body)) = split_assignment(rest.trim_end().trim_end_matches(';')) else { continue };
            let (v, range) = split_range(body);
            g.entries.push(Entry { name: strip_order(&name).to_string(), value: parse_value(v), range });
        } else if let Some(path) = line.strip_suffix(':') {
            if path.starts_with('/') {
                out.groups.push(Group { path: path.to_string(), entries: Vec::new() });
            }
        }
    }
    out
}
