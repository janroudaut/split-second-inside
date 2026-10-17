use roxmltree::{Document, Node};

use crate::bytes::{FormatError, err};
use crate::mixer::num;

/// `Audio/Tonic/_CarTypeSpecific/Engine_States.xml`: the audio state machine and its tuning values.
#[derive(Debug, Clone, PartialEq)]
pub struct EngineStates {
    pub file_version: String,
    pub states: Vec<AudioState>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AudioState {
    pub name: String,
    pub priority: f32,
    /// Present on sub-states only.
    pub is_and_state: Option<bool>,
    pub sub_states: Vec<AudioState>,
    pub float_parameters: Vec<FloatParameter>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct FloatParameter {
    pub name: String,
    pub value: f32,
}

/// The file contains `--` inside a comment, which XML forbids (the original parser tolerates it).
fn strip_comments(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(a) = rest.find("<!--") {
        out.push_str(&rest[..a]);
        match rest[a..].find("-->") {
            Some(b) => rest = &rest[a + b + 3..],
            None => return out,
        }
    }
    out.push_str(rest);
    out
}

fn state(n: Node) -> Result<AudioState, FormatError> {
    let mut s = AudioState {
        name: n.tag_name().name().to_string(),
        priority: num(n, "Priority")?,
        is_and_state: n.attribute("IsANDState").map(|_| num(n, "IsANDState").map(|v| v != 0.0)).transpose()?,
        sub_states: Vec::new(),
        float_parameters: Vec::new(),
    };
    for c in n.children().filter(Node::is_element) {
        match c.tag_name().name() {
            "SubStates" => s.sub_states = c.children().filter(Node::is_element).map(state).collect::<Result<_, _>>()?,
            "FloatParameters" => {
                for p in c.children().filter(Node::is_element) {
                    s.float_parameters.push(FloatParameter { name: p.tag_name().name().to_string(), value: num(p, "Value")? });
                }
            }
            other => return err(format!("unexpected <{other}> in state {}", s.name)),
        }
    }
    Ok(s)
}

impl EngineStates {
    pub fn parse(xml: &str) -> Result<Self, FormatError> {
        let clean = strip_comments(xml);
        let doc = Document::parse(&clean).map_err(|e| FormatError(e.to_string()))?;
        let root = doc.root_element();
        let Some(states) = root.children().find(|c| c.has_tag_name("AudioStates")) else {
            return err("missing <AudioStates>");
        };
        Ok(EngineStates {
            file_version: root.attribute("FileVersion").unwrap_or_default().to_string(),
            states: states.children().filter(Node::is_element).map(state).collect::<Result<_, _>>()?,
        })
    }
}
