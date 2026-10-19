//! Sounds of the world around the car: the swoosh boxes of the level files and the front-end and HUD events (docs/42 section 7.6).
use crate::feed::{name_id, EventCue};

pub const SWOOSH_EVENTS: [&str; 5] = [
    "Swooshes/Swooshes/OVERHEAD_GANTRY",
    "Swooshes/Swooshes/OVERHEAD_LIGHT",
    "Swooshes/Swooshes/OVERHEAD_MEDIUM",
    "Swooshes/Swooshes/OVERHEAD_HEAVY",
    "Swooshes/Swooshes/OVERHEAD_SIGN",
];

/// `Audio/Swoosh/Swoosh Box/Velocity Range` (`0x8590b0`): the car's speed in m/s mapped to the event's `velocity` parameter.
pub const VELOCITY_RANGE: (f32, f32) = (24.0, 45.7);

/// One `AudioSwoosh` of `audio/locales/<level>/<level>_audio_swooshes.xml`.
#[derive(Clone, Debug, PartialEq)]
pub struct SwooshBox {
    pub event: String,
    pub inner: f32,
    pub outer: f32,
    pub volume: f32,
    pub trigger: bool,
    /// Three axes (rows, their length is the box size) and the origin.
    pub axes: [[f32; 3]; 3],
    pub origin: [f32; 3],
}

fn attr<'a>(tag: &'a str, k: &str) -> Option<&'a str> {
    let key = format!(" {k}=\"");
    let at = tag.find(&key)? + key.len();
    tag[at..].split('"').next()
}

/// The boxes of a level file; comments are skipped, a malformed box is dropped.
pub fn parse_swooshes(xml: &str) -> Vec<SwooshBox> {
    let mut clean = String::new();
    let mut rest = xml;
    while let Some(a) = rest.find("<!--") {
        clean.push_str(&rest[..a]);
        rest = rest[a..].split_once("-->").map_or("", |x| x.1);
    }
    clean.push_str(rest);
    clean
        .split("<AudioSwoosh")
        .skip(1)
        .filter_map(|t| {
            let t = t.split('>').next()?;
            let t = format!(" {t}");
            let f = |k: &str| attr(&t, k)?.parse::<f32>().ok();
            let m: Vec<f32> = attr(&t, "transform")?.split(',').filter_map(|v| v.trim().parse().ok()).collect();
            if m.len() != 12 {
                return None;
            }
            Some(SwooshBox {
                event: attr(&t, "fmod_event_name")?.to_owned(),
                inner: f("inner_radius")?,
                outer: f("outer_radius")?,
                volume: f("volume")?,
                trigger: attr(&t, "trigger_fmod_event") == Some("true"),
                axes: [[m[0], m[1], m[2]], [m[3], m[4], m[5]], [m[6], m[7], m[8]]],
                origin: [m[9], m[10], m[11]],
            })
        })
        .collect()
}

impl SwooshBox {
    /// Distance from `p` to the box, the unit cube centred on the origin mapped by the axes **[inf]**.
    pub fn distance(&self, p: [f32; 3]) -> f32 {
        let d = [p[0] - self.origin[0], p[1] - self.origin[1], p[2] - self.origin[2]];
        let mut q = [0.0f32; 3];
        for a in &self.axes {
            let len2 = a[0] * a[0] + a[1] * a[1] + a[2] * a[2];
            if len2 < 1e-12 {
                continue;
            }
            let c = ((d[0] * a[0] + d[1] * a[1] + d[2] * a[2]) / len2).clamp(-0.5, 0.5);
            q = [q[0] + c * a[0], q[1] + c * a[1], q[2] + c * a[2]];
        }
        let r = [d[0] - q[0], d[1] - q[1], d[2] - q[2]];
        (r[0] * r[0] + r[1] * r[1] + r[2] * r[2]).sqrt()
    }
}

/// Starts a box's event when the car comes within its inner radius and re-arms beyond its outer radius **[inf]**.
#[derive(Clone, Debug, Default)]
pub struct SwooshTracker {
    pub boxes: Vec<SwooshBox>,
    inside: Vec<bool>,
}

impl SwooshTracker {
    pub fn new(boxes: Vec<SwooshBox>) -> Self {
        let inside = vec![false; boxes.len()];
        SwooshTracker { boxes, inside }
    }

    /// `speed` in m/s.
    pub fn update(&mut self, car: [f32; 3], speed: f32) -> Vec<EventCue> {
        let velocity = ((speed - VELOCITY_RANGE.0) / (VELOCITY_RANGE.1 - VELOCITY_RANGE.0)).clamp(0.0, 1.0);
        let mut cues = Vec::new();
        for (b, inside) in self.boxes.iter().zip(self.inside.iter_mut()) {
            let d = b.distance(car);
            if *inside {
                *inside = d <= b.outer;
            } else if d <= b.inner {
                *inside = true;
                if b.trigger && SWOOSH_EVENTS.contains(&b.event.as_str()) {
                    cues.push(EventCue { path_id: name_id(&b.event), param: velocity, volume: b.volume, pos: b.origin, inner: b.inner, outer: b.outer });
                }
            }
        }
        cues
    }
}

/// The 37 `Menu/<group>/<event>` names in the strings of the executable that exist in the `Menu` project (15 other candidates do not).
pub const MENU_EVENTS: [&str; 37] = [
    "Menu/Elimination/counter",
    "Menu/Elimination/danger",
    "Menu/Elimination/eliminated",
    "Menu/Elimination/warning_beep1",
    "Menu/Elimination/warning_beep2",
    "Menu/Elimination/warning_beep3",
    "Menu/HUD/FinalLap",
    "Menu/HUD/MULTIPLIER_ADD",
    "Menu/HUD/MULTIPLIER_LOST",
    "Menu/HUD/Nem_Sudden_Death",
    "Menu/HUD/POWERBAR_STEP_1",
    "Menu/HUD/POWERBAR_STEP_2",
    "Menu/HUD/POWERBAR_STEP_3",
    "Menu/HUD/POWERBAR_TRIGGER_BIG",
    "Menu/HUD/POWERBAR_TRIGGER_SMALL",
    "Menu/HUD/SCOREBAR_STEP_1",
    "Menu/HUD/SCOREBAR_STEP_2",
    "Menu/HUD/SCOREBAR_STEP_3",
    "Menu/Loading_loop/BuildUp",
    "Menu/Loading_loop/Load_loop",
    "Menu/Menu/Donk",
    "Menu/Menu/Locked",
    "Menu/Menu/Menu_down",
    "Menu/Menu/Menu_left",
    "Menu/Menu/Menu_right",
    "Menu/Menu/Menu_up",
    "Menu/Menu/Pause",
    "Menu/Menu/PromptBack",
    "Menu/Menu/PromptConfirm",
    "Menu/Menu/PromptSelect",
    "Menu/Menu/ResumeRace",
    "Menu/Menu/Select_Muscle",
    "Menu/Menu/Static",
    "Menu/Menu/Test_tone",
    "Menu/Menu/ingame_CarSelect_LR",
    "Menu/Menu/score_add",
    "Menu/Menu/score_tally",
];

/// Every event path the feed can name, for the director's id table.
pub fn known_paths() -> impl Iterator<Item = &'static str> {
    SWOOSH_EVENTS.into_iter().chain(MENU_EVENTS)
}

#[cfg(test)]
mod tests {
    use super::*;

    const XML: &str = r#"<Root><!-- <AudioSwoosh fmod_event_name="x"/> -->
<AudioSwoosh id="1" label="a" fmod_event_name="Swooshes/Swooshes/OVERHEAD_LIGHT" inner_radius="10.0" outer_radius="12.0" volume="0.5" trigger_fmod_event="true" transform="1,0,0,0,1,0,0,0,10,100,0,0"/>
<AudioSwoosh id="2" label="b" fmod_event_name="" inner_radius="1" outer_radius="2" volume="1" trigger_fmod_event="true" transform="1,0,0,0,1,0,0,0,1,0,0,0"/></Root>"#;

    #[test]
    fn parses_boxes_and_skips_comments() {
        let b = parse_swooshes(XML);
        assert_eq!(b.len(), 2);
        assert_eq!((b[0].event.as_str(), b[0].volume, b[0].origin, b[0].axes[2]), ("Swooshes/Swooshes/OVERHEAD_LIGHT", 0.5, [100.0, 0.0, 0.0], [0.0, 0.0, 10.0]));
    }

    #[test]
    fn distance_is_to_the_oriented_box() {
        let b = &parse_swooshes(XML)[0];
        assert!((b.distance([100.0, 0.0, 5.0]) - 0.0).abs() < 1e-5);
        assert!((b.distance([100.0, 0.0, 9.0]) - 4.0).abs() < 1e-5);
        assert!((b.distance([100.5, 0.0, 0.0]) - 0.0).abs() < 1e-5);
        assert!((b.distance([103.0, 0.0, 0.0]) - 2.5).abs() < 1e-5);
    }

    #[test]
    fn fires_once_per_approach_and_rearms_beyond_the_outer_radius() {
        let mut t = SwooshTracker::new(vec![parse_swooshes(XML).remove(0)]);
        assert!(t.update([0.0, 0.0, 0.0], 40.0).is_empty());
        let c = t.update([95.0, 0.0, 0.0], 35.0);
        assert_eq!(c.len(), 1);
        assert!((c[0].param - (35.0 - 24.0) / 21.7).abs() < 1e-5 && c[0].volume == 0.5 && c[0].path_id == name_id(SWOOSH_EVENTS[1]));
        assert!(t.update([100.0, 0.0, 0.0], 35.0).is_empty());
        assert!(t.update([112.0, 0.0, 0.0], 35.0).is_empty());
        assert!(t.update([30.0, 0.0, 0.0], 35.0).is_empty());
        assert_eq!(t.update([95.0, 0.0, 0.0], 5.0)[0].param, 0.0);
    }
}
