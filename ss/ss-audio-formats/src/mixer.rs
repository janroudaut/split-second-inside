use roxmltree::{Document, Node};

use crate::bytes::{FormatError, err};

/// `Audio/XML/DynamicMixer.xml`. Names keep the case of the file (`FMod_Lowpass` and `Fmod_Lowpass` both occur).
#[derive(Debug, Clone, PartialEq)]
pub struct DynamicMixer {
    pub file_version: String,
    pub master_volume: f32,
    pub master_pitch: f32,
    pub scalers: Vec<(String, f32)>,
    pub groups: Vec<MixerGroup>,
    pub default_presets: Vec<Preset>,
    pub stacks: Vec<Preset>,
    pub preset_priorities: Vec<String>,
    pub presets: Vec<Preset>,
}

/// An audio group with its DSP slot tags (`Empty`, `BlackRock_VolumeMeter`, ...), in slot order.
#[derive(Debug, Clone, PartialEq)]
pub struct MixerGroup {
    pub name: String,
    pub dsp_slots: Vec<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Priority {
    NotUsed,
    Value(i32),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Transition {
    pub time: f32,
    pub curve: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ReverbPreset {
    pub name: String,
    pub blend: f32,
}

/// A stack, a preset or a default preset: same shape, the section tells which.
#[derive(Debug, Clone, PartialEq)]
pub struct Preset {
    pub name: String,
    pub priority: Option<Priority>,
    pub transition: Option<Transition>,
    pub reverb_preset: Option<ReverbPreset>,
    pub groups: Vec<GroupModifier>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct GroupModifier {
    pub group: String,
    pub params: Vec<Modifier>,
    pub dsp: Vec<DspSlotModifier>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct DspSlotModifier {
    /// 1-based, from `Slot1`..`Slot7`.
    pub slot: u32,
    pub params: Vec<Modifier>,
}

/// Target value of one parameter with its fade times (ms) and curve exponents.
#[derive(Debug, Clone, PartialEq)]
pub struct Modifier {
    pub name: String,
    pub value: f32,
    pub fade_in_time: f32,
    pub fade_in_curve: f32,
    pub fade_out_time: f32,
    pub fade_out_curve: f32,
}

pub(crate) fn num(n: Node, attr: &str) -> Result<f32, FormatError> {
    let Some(v) = n.attribute(attr) else {
        return err(format!("<{}> has no {attr} attribute", n.tag_name().name()));
    };
    v.trim().parse().map_err(|_| FormatError(format!("<{}> {attr}=\"{v}\" is not a number", n.tag_name().name())))
}

fn modifier(n: Node) -> Result<Modifier, FormatError> {
    Ok(Modifier {
        name: n.tag_name().name().to_string(),
        value: num(n, "Value")?,
        fade_in_time: num(n, "FadeInTime")?,
        fade_in_curve: num(n, "FadeInCurve")?,
        fade_out_time: num(n, "FadeOutTime")?,
        fade_out_curve: num(n, "FadeOutCurve")?,
    })
}

fn preset(n: Node) -> Result<Preset, FormatError> {
    let mut p = Preset {
        name: n.tag_name().name().to_string(),
        priority: match n.attribute("Priority") {
            None => None,
            Some("NOTUSED") => Some(Priority::NotUsed),
            Some(v) => Some(Priority::Value(v.parse().map_err(|_| FormatError(format!("bad priority {v}")))?)),
        },
        transition: None,
        reverb_preset: None,
        groups: Vec::new(),
    };
    for c in n.children().filter(Node::is_element) {
        match c.tag_name().name() {
            "Transition" => p.transition = Some(Transition { time: num(c, "Time")?, curve: num(c, "Curve")? }),
            "ReverbPreset" => {
                p.reverb_preset = Some(ReverbPreset { name: c.attribute("Name").unwrap_or_default().to_string(), blend: num(c, "Blend")? })
            }
            "AudioGroups" => {
                for g in c.children().filter(Node::is_element) {
                    let mut m = GroupModifier { group: g.tag_name().name().to_string(), params: Vec::new(), dsp: Vec::new() };
                    for x in g.children().filter(Node::is_element) {
                        if x.tag_name().name() == "DSP" {
                            for s in x.children().filter(Node::is_element) {
                                let slot = s.tag_name().name().strip_prefix("Slot").and_then(|v| v.parse().ok());
                                let Some(slot) = slot else { return err(format!("unexpected <{}> in <DSP>", s.tag_name().name())) };
                                let params = s.children().filter(Node::is_element).map(modifier).collect::<Result<_, _>>()?;
                                m.dsp.push(DspSlotModifier { slot, params });
                            }
                        } else {
                            m.params.push(modifier(x)?);
                        }
                    }
                    p.groups.push(m);
                }
            }
            other => return err(format!("unexpected <{other}> in preset {}", p.name)),
        }
    }
    Ok(p)
}

fn child<'a, 'b>(n: Node<'a, 'b>, name: &str) -> Result<Node<'a, 'b>, FormatError> {
    n.children().find(|c| c.has_tag_name(name)).ok_or_else(|| FormatError(format!("missing <{name}>")))
}

impl DynamicMixer {
    pub fn parse(xml: &str) -> Result<Self, FormatError> {
        let doc = Document::parse(xml).map_err(|e| FormatError(e.to_string()))?;
        let root = doc.root_element();
        let global = child(root, "Global")?;
        let scalers = child(global, "Scalers")?
            .children()
            .filter(Node::is_element)
            .map(|s| Ok((s.tag_name().name().to_string(), num(s, "Value")?)))
            .collect::<Result<_, FormatError>>()?;
        let groups = child(root, "AudioGroups")?
            .children()
            .filter(Node::is_element)
            .map(|g| {
                let dsp_slots = child(g, "DSP")?.children().filter(Node::is_element).map(|s| s.tag_name().name().to_string()).collect();
                Ok(MixerGroup { name: g.tag_name().name().to_string(), dsp_slots })
            })
            .collect::<Result<_, FormatError>>()?;
        let section = |name: &str| -> Result<Vec<Preset>, FormatError> {
            child(root, name)?.children().filter(Node::is_element).map(preset).collect()
        };
        Ok(DynamicMixer {
            file_version: root.attribute("FileVersion").unwrap_or_default().to_string(),
            master_volume: num(global, "MasterVolume")?,
            master_pitch: num(global, "MasterPitch")?,
            scalers,
            groups,
            default_presets: section("DefaultPresets")?,
            stacks: section("Stacks")?,
            preset_priorities: child(root, "PresetPriorities")?
                .children()
                .filter(Node::is_element)
                .map(|n| n.tag_name().name().to_string())
                .collect(),
            presets: section("Presets")?,
        })
    }
}
