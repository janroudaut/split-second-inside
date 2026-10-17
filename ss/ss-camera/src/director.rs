//! The CameraDirector plan grammar (measured by `tools/cameras/build_dataset.py`, `docs/review/cameras.md`).
//!
//! ```text
//! <...>/<Scenario>/Shot1 ... ShotN            N <= 20
//!   ShotN                    Primary Camera Style, Primary Camera String, Secondary Camera Style / String,
//!                            Chance Of Using Secondary Camera (0..1), Enabled
//!   ShotN/Cut_Criteria       Cut After Specified Time, Time To Cut, Cut When Car Is Stationary,
//!                            Cut Based On Distance To Car, Min Distance
//!   ShotN/Slow_Motion_Criteria   Slow Motion From Start, Slow Motion From Major Event (Impact),
//!                            Slow Motion After Time, Time To Slow Motion Start, Time To Slow Motion End
//!   ShotN/Rewind_Time_Criteria   Use Rewind Time, Rewind Time From Current Time,
//!                            Time Offset From Major Event (Impact) (-6..6 s), Use Most Recent Rewind Time Marker
//! ```
//!
//! Unread `[?]`: how criteria combine, the direction of the distance cut, the slow-motion factor, and the exact reading
//! of `Time To Slow Motion Start/End` (start/end instants or start/duration).

use crate::Value;
use crate::layers::StyleChoice;
use crate::params_text::Group;

#[derive(Debug, Clone, PartialEq)]
pub struct StyleSelect {
    pub style: StyleChoice,
    pub name: String,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Cut {
    pub after_time: bool,
    pub time_to_cut: f32,
    pub when_stationary: bool,
    pub by_distance: bool,
    pub min_distance: f32,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct SlowMotion {
    pub from_start: bool,
    pub from_impact: bool,
    pub after_time: bool,
    pub start: f32,
    pub end: f32,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Rewind {
    pub enabled: bool,
    pub from_current_time: bool,
    pub offset_from_impact: f32,
    pub use_latest_marker: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Shot {
    pub index: u32,
    pub enabled: bool,
    pub primary: StyleSelect,
    pub secondary: StyleSelect,
    pub chance_secondary: f32,
    pub cut: Cut,
    pub slow_motion: SlowMotion,
    pub rewind: Rewind,
}

impl Shot {
    /// Primary selection, or the secondary when `roll` (uniform in [0, 1)) falls under the chance `[inf]`.
    pub fn select(&self, roll: f32) -> &StyleSelect {
        if roll < self.chance_secondary && self.secondary.style != StyleChoice::None { &self.secondary } else { &self.primary }
    }

    /// Time criterion only; the other criteria need game state not modelled here.
    pub fn cut_by_time(&self, elapsed: f32) -> bool {
        self.cut.after_time && elapsed >= self.cut.time_to_cut
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Scenario {
    /// Group path up to and excluding the shot, e.g. `/CameraDirector/CameraModes/CrashMode/Head-on`.
    pub path: String,
    pub name: String,
    pub shots: Vec<Shot>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Director {
    pub scenarios: Vec<Scenario>,
    /// Groups without shots (`Emergency Overide`, `Instant_Crush`, `RubberNeck`, ...).
    pub settings: Vec<Group>,
}

fn shot_index(comp: &str) -> Option<u32> {
    comp.strip_prefix("Shot").filter(|r| !r.is_empty() && r.bytes().all(|b| b.is_ascii_digit())).and_then(|r| r.parse().ok())
}

fn f(g: &Group, k: &str) -> f32 {
    match g.get(k) {
        Some(Value::Float(x)) => *x as f32,
        Some(Value::Int(x)) => *x as f32,
        _ => 0.0,
    }
}
fn b(g: &Group, k: &str) -> bool {
    matches!(g.get(k), Some(Value::Bool(true)))
}
fn s(g: &Group, k: &str) -> String {
    match g.get(k) {
        Some(Value::Str(x)) => x.clone(),
        _ => String::new(),
    }
}

pub fn build(groups: &[Group]) -> Director {
    let mut d = Director::default();
    for g in groups {
        let comps: Vec<&str> = g.path.split('/').collect();
        let Some(i) = comps.iter().position(|c| shot_index(c).is_some()) else {
            d.settings.push(g.clone());
            continue;
        };
        let path = comps[..i].join("/");
        let k = match d.scenarios.iter().position(|sc| sc.path == path) {
            Some(k) => k,
            None => {
                d.scenarios.push(Scenario { path, name: comps[i.saturating_sub(1)].to_string(), shots: Vec::new() });
                d.scenarios.len() - 1
            }
        };
        let idx = shot_index(comps[i]).unwrap_or(0);
        let shots = &mut d.scenarios[k].shots;
        let n = match shots.iter().position(|sh| sh.index == idx) {
            Some(n) => n,
            None => {
                shots.push(Shot {
                    index: idx,
                    enabled: false,
                    primary: StyleSelect { style: StyleChoice::None, name: String::new() },
                    secondary: StyleSelect { style: StyleChoice::None, name: String::new() },
                    chance_secondary: 0.0,
                    cut: Cut::default(),
                    slow_motion: SlowMotion::default(),
                    rewind: Rewind::default(),
                });
                shots.len() - 1
            }
        };
        let sh = &mut shots[n];
        match comps.get(i + 1).copied() {
            None => {
                sh.enabled = b(g, "Enabled");
                sh.primary = StyleSelect { style: StyleChoice::parse(&s(g, "Primary Camera Style")), name: s(g, "Primary Camera String") };
                sh.secondary = StyleSelect { style: StyleChoice::parse(&s(g, "Secondary Camera Style")), name: s(g, "Secondary Camera String") };
                sh.chance_secondary = f(g, "Chance Of Using Secondary Camera");
            }
            Some("Cut_Criteria") => {
                sh.cut = Cut {
                    after_time: b(g, "Cut After Specified Time"),
                    time_to_cut: f(g, "Time To Cut"),
                    when_stationary: b(g, "Cut When Car Is Stationary"),
                    by_distance: b(g, "Cut Based On Distance To Car"),
                    min_distance: f(g, "Min Distance"),
                }
            }
            Some("Slow_Motion_Criteria") => {
                sh.slow_motion = SlowMotion {
                    from_start: b(g, "Slow Motion From Start"),
                    from_impact: b(g, "Slow Motion From Major Event (Impact)"),
                    after_time: b(g, "Slow Motion After Time"),
                    start: f(g, "Time To Slow Motion Start"),
                    end: f(g, "Time To Slow Motion End"),
                }
            }
            Some("Rewind_Time_Criteria") => {
                sh.rewind = Rewind {
                    enabled: b(g, "Use Rewind Time"),
                    from_current_time: b(g, "Rewind Time From Current Time"),
                    offset_from_impact: f(g, "Time Offset From Major Event (Impact)"),
                    use_latest_marker: b(g, "Use Most Recent Rewind Time Marker"),
                }
            }
            Some(_) => {}
        }
    }
    d
}
