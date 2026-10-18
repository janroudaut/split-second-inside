//! Pad bindings by raw code (decision C7): every connected pad gets the default profile; a device the platform has no standard
//! layout for, or one the player wants to remap, goes through [`Learner`], which records the first control moved for each action.
use std::collections::{BTreeMap, HashMap, HashSet};

use crate::ini::quote;

/// Bindable actions: the driving controls of the sandbox and the six menu keys.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Action {
    Throttle,
    Brake,
    SteerLeft,
    SteerRight,
    Handbrake,
    Rewind,
    Respawn,
    LookBack,
    Pause,
    MenuUp,
    MenuDown,
    MenuLeft,
    MenuRight,
    MenuAccept,
    MenuBack,
}

impl Action {
    pub const ALL: [Action; 15] = [
        Action::Throttle,
        Action::Brake,
        Action::SteerLeft,
        Action::SteerRight,
        Action::Handbrake,
        Action::Rewind,
        Action::Respawn,
        Action::LookBack,
        Action::Pause,
        Action::MenuUp,
        Action::MenuDown,
        Action::MenuLeft,
        Action::MenuRight,
        Action::MenuAccept,
        Action::MenuBack,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Action::Throttle => "throttle",
            Action::Brake => "brake",
            Action::SteerLeft => "steer_left",
            Action::SteerRight => "steer_right",
            Action::Handbrake => "handbrake",
            Action::Rewind => "rewind",
            Action::Respawn => "respawn",
            Action::LookBack => "look_back",
            Action::Pause => "pause",
            Action::MenuUp => "menu_up",
            Action::MenuDown => "menu_down",
            Action::MenuLeft => "menu_left",
            Action::MenuRight => "menu_right",
            Action::MenuAccept => "menu_accept",
            Action::MenuBack => "menu_back",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Action::Throttle => "Throttle",
            Action::Brake => "Brake / reverse",
            Action::SteerLeft => "Steer left",
            Action::SteerRight => "Steer right",
            Action::Handbrake => "Handbrake",
            Action::Rewind => "Rewind",
            Action::Respawn => "Respawn",
            Action::LookBack => "Look back",
            Action::Pause => "Pause",
            Action::MenuUp => "Menu up",
            Action::MenuDown => "Menu down",
            Action::MenuLeft => "Menu left",
            Action::MenuRight => "Menu right",
            Action::MenuAccept => "Menu accept",
            Action::MenuBack => "Menu back",
        }
    }

    pub fn from_name(s: &str) -> Option<Action> {
        Action::ALL.into_iter().find(|a| a.name() == s)
    }
}

/// A control of a device. Codes are the platform's: standard-layout indices (below) or raw driver codes.
#[derive(Clone, Debug, PartialEq)]
pub enum Source {
    Button(u32),
    /// `rest` is the value at rest (a raw trigger idles at -1); the control counts in the given direction away from it.
    Axis { code: u32, positive: bool, rest: f32 },
    Key(String),
}

impl Source {
    fn to_text(&self) -> String {
        match self {
            Source::Button(c) => format!("btn:{c}"),
            Source::Axis { code, positive, rest } => {
                let sign = if *positive { '+' } else { '-' };
                if *rest == 0.0 { format!("axis:{code}:{sign}") } else { format!("axis:{code}:{sign}:{rest}") }
            }
            Source::Key(k) => format!("key:{k}"),
        }
    }

    fn parse(s: &str) -> Option<Source> {
        let mut p = s.trim().split(':');
        match p.next()? {
            "btn" => Some(Source::Button(p.next()?.parse().ok()?)),
            "axis" => {
                let code = p.next()?.parse().ok()?;
                let positive = match p.next()? {
                    "+" => true,
                    "-" => false,
                    _ => return None,
                };
                let rest = p.next().map_or(Some(0.0), |r| r.parse::<f32>().ok().filter(|v| v.is_finite()))?;
                Some(Source::Axis { code, positive, rest })
            }
            "key" => Some(Source::Key(p.next()?.to_string())),
            _ => None,
        }
    }
}

/// Codes of the standard layout (Xbox 360 order, as `ss-engine::button` and `ss-pad`); the platform adapters emit them for
/// pads they know.
pub mod std_codes {
    pub const A: u32 = 0;
    pub const B: u32 = 1;
    pub const X: u32 = 2;
    pub const Y: u32 = 3;
    pub const LB: u32 = 4;
    pub const RB: u32 = 5;
    pub const BACK: u32 = 6;
    pub const START: u32 = 7;
    pub const LS: u32 = 8;
    pub const RS: u32 = 9;
    pub const DPAD_UP: u32 = 10;
    pub const DPAD_DOWN: u32 = 11;
    pub const DPAD_LEFT: u32 = 12;
    pub const DPAD_RIGHT: u32 = 13;
    pub const LEFT_X: u32 = 0;
    pub const LEFT_Y: u32 = 1;
    pub const LEFT_TRIGGER: u32 = 4;
    pub const RIGHT_TRIGGER: u32 = 5;
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Profile {
    pub name: String,
    binds: BTreeMap<Action, Vec<Source>>,
}

impl Profile {
    /// What every pad gets until it is learned (C7): the Xbox 360 layout over the standard codes, as the sandbox reads it today.
    pub fn default_standard() -> Profile {
        use std_codes::*;
        let ax = |code, positive| Source::Axis { code, positive, rest: 0.0 };
        let mut p = Profile { name: "Standard".into(), binds: BTreeMap::new() };
        for (a, s) in [
            (Action::Throttle, vec![ax(RIGHT_TRIGGER, true), Source::Button(A)]),
            (Action::Brake, vec![ax(LEFT_TRIGGER, true), Source::Button(B)]),
            (Action::SteerLeft, vec![ax(LEFT_X, false), Source::Button(DPAD_LEFT)]),
            (Action::SteerRight, vec![ax(LEFT_X, true), Source::Button(DPAD_RIGHT)]),
            (Action::Handbrake, vec![Source::Button(X)]),
            (Action::Rewind, vec![Source::Button(Y)]),
            (Action::Respawn, vec![Source::Button(BACK)]),
            (Action::LookBack, vec![Source::Button(RS)]),
            (Action::Pause, vec![Source::Button(START)]),
            (Action::MenuUp, vec![Source::Button(DPAD_UP), ax(LEFT_Y, true)]),
            (Action::MenuDown, vec![Source::Button(DPAD_DOWN), ax(LEFT_Y, false)]),
            (Action::MenuLeft, vec![Source::Button(DPAD_LEFT), ax(LEFT_X, false)]),
            (Action::MenuRight, vec![Source::Button(DPAD_RIGHT), ax(LEFT_X, true)]),
            (Action::MenuAccept, vec![Source::Button(A)]),
            (Action::MenuBack, vec![Source::Button(B)]),
        ] {
            p.binds.insert(a, s);
        }
        p
    }

    pub fn get(&self, a: Action) -> &[Source] {
        self.binds.get(&a).map_or(&[], Vec::as_slice)
    }

    pub fn set(&mut self, a: Action, s: Vec<Source>) {
        if s.is_empty() {
            self.binds.remove(&a);
        } else {
            self.binds.insert(a, s);
        }
    }

    pub fn to_text(&self) -> String {
        let mut o = format!("name = {}\n", quote(&self.name));
        for (a, s) in &self.binds {
            o += &format!("bind.{} = {}\n", a.name(), s.iter().map(Source::to_text).collect::<Vec<_>>().join(", "));
        }
        o
    }

    pub fn from_pairs(kv: &[(String, String)]) -> (Profile, Vec<String>) {
        let mut p = Profile::default();
        let mut warn = Vec::new();
        for (k, v) in kv {
            if k == "name" {
                p.name = v.clone();
            } else if let Some(a) = k.strip_prefix("bind.") {
                let Some(action) = Action::from_name(a) else {
                    warn.push(format!("{k}: unknown action"));
                    continue;
                };
                let parsed: Option<Vec<Source>> = v.split(',').filter(|s| !s.trim().is_empty()).map(Source::parse).collect();
                match parsed {
                    Some(s) => p.set(action, s),
                    None => warn.push(format!("{k} = {v}: not a list of btn:N, axis:N:+|-[:rest] or key:NAME")),
                }
            }
        }
        (p, warn)
    }
}

/// What the platform reports about a device.
#[derive(Clone, Debug, PartialEq)]
pub struct PadInfo {
    pub id: u32,
    pub name: String,
    pub vendor: u16,
    pub product: u16,
    /// The platform knows its layout and emits the standard codes; otherwise its codes are raw and it needs learning.
    pub standard: bool,
}

impl PadInfo {
    /// Stable key of the settings file section.
    pub fn key(&self) -> String {
        if self.vendor != 0 || self.product != 0 {
            format!("{:04x}:{:04x}", self.vendor, self.product)
        } else {
            format!("name:{}", self.name.to_ascii_lowercase())
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Raw {
    Button(u32),
    Axis(u32),
    Key(String),
}

#[derive(Clone, Debug, PartialEq)]
pub struct RawEvent {
    pub pad: u32,
    pub control: Raw,
    /// Buttons 0 or 1, axes as the device reports them (about -1..1).
    pub value: f32,
}

/// Latest value of every control of every pad.
#[derive(Default)]
pub struct PadTracker {
    state: HashMap<(u32, Raw), f32>,
}

/// An analog value counts as pressed above this, the original's digital threshold (docs/18 section 8.1).
pub const PRESS: f32 = 0.5;

impl PadTracker {
    pub fn push(&mut self, e: &RawEvent) {
        self.state.insert((e.pad, e.control.clone()), e.value);
    }

    pub fn disconnect(&mut self, pad: u32) {
        self.state.retain(|(p, _), _| *p != pad);
    }

    fn value(&self, pad: u32, s: &Source) -> f32 {
        let at = |c: Raw| self.state.get(&(pad, c)).copied();
        match s {
            Source::Button(c) => at(Raw::Button(*c)).unwrap_or(0.0).clamp(0.0, 1.0),
            Source::Key(k) => at(Raw::Key(k.clone())).unwrap_or(0.0).clamp(0.0, 1.0),
            Source::Axis { code, positive, rest } => {
                let Some(v) = at(Raw::Axis(*code)) else { return 0.0 };
                let d = if *positive { v - rest } else { rest - v };
                d.clamp(0.0, 1.0)
            }
        }
    }

    /// Strongest source of the action on that pad, 0..1; no dead zone (the original applies none).
    pub fn action(&self, pad: u32, p: &Profile, a: Action) -> f32 {
        p.get(a).iter().map(|s| self.value(pad, s)).fold(0.0, f32::max)
    }

    pub fn pressed(&self, pad: u32, p: &Profile, a: Action) -> bool {
        self.action(pad, p, a) > PRESS
    }
}

/// The driving controls of one pad after its profile, for the host to turn into the game's input.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Drive {
    /// -1 left to 1 right.
    pub steer: f32,
    pub throttle: f32,
    pub brake: f32,
    pub handbrake: bool,
    pub rewind: bool,
    pub respawn: bool,
    pub look_back: bool,
    pub pause: bool,
}

impl PadTracker {
    pub fn drive(&self, pad: u32, p: &Profile) -> Drive {
        Drive {
            steer: (self.action(pad, p, Action::SteerRight) - self.action(pad, p, Action::SteerLeft)).clamp(-1.0, 1.0),
            throttle: self.action(pad, p, Action::Throttle),
            brake: self.action(pad, p, Action::Brake),
            handbrake: self.pressed(pad, p, Action::Handbrake),
            rewind: self.pressed(pad, p, Action::Rewind),
            respawn: self.pressed(pad, p, Action::Respawn),
            look_back: self.pressed(pad, p, Action::LookBack),
            pause: self.pressed(pad, p, Action::Pause),
        }
    }
}

/// Menu keys from rising edges of the six menu actions.
#[derive(Default)]
pub struct Nav {
    prev: HashMap<u32, [bool; 6]>,
}

impl Nav {
    pub fn poll(&mut self, t: &PadTracker, pad: u32, p: &Profile) -> Vec<crate::screen::Key> {
        use crate::screen::Key;
        const MAP: [(Action, Key); 6] = [
            (Action::MenuUp, Key::Up),
            (Action::MenuDown, Key::Down),
            (Action::MenuLeft, Key::Left),
            (Action::MenuRight, Key::Right),
            (Action::MenuAccept, Key::Accept),
            (Action::MenuBack, Key::Back),
        ];
        let now = MAP.map(|(a, _)| t.pressed(pad, p, a));
        let before = self.prev.insert(pad, now).unwrap_or([false; 6]);
        (0..6).filter(|&i| now[i] && !before[i]).map(|i| MAP[i].1).collect()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum LearnStatus {
    /// Waiting for a control for this action.
    Waiting(Action),
    Bound(Action, Source),
    Done,
}

/// Records, action after action, the first control the player moves on one pad.
pub struct Learner {
    pad: u32,
    queue: Vec<Action>,
    next: usize,
    profile: Profile,
    rest: HashMap<u32, f32>,
    /// Controls held when the previous action was bound; ignored until released so one press binds one action.
    held: HashSet<Raw>,
}

const MOVE: f32 = 0.6;

impl Learner {
    pub fn new(pad: u32, name: &str, actions: &[Action]) -> Learner {
        Learner { pad, queue: actions.to_vec(), next: 0, profile: Profile { name: name.into(), ..Profile::default() }, rest: HashMap::new(), held: HashSet::new() }
    }

    pub fn current(&self) -> Option<Action> {
        self.queue.get(self.next).copied()
    }

    pub fn progress(&self) -> (usize, usize) {
        (self.next, self.queue.len())
    }

    /// Leaves the current action unbound and moves on.
    pub fn skip(&mut self) {
        if self.next < self.queue.len() {
            self.next += 1;
        }
    }

    pub fn feed(&mut self, e: &RawEvent) -> LearnStatus {
        let Some(action) = self.current() else { return LearnStatus::Done };
        if e.pad != self.pad {
            return LearnStatus::Waiting(action);
        }
        let src = match &e.control {
            Raw::Axis(c) => {
                let rest = *self.rest.entry(*c).or_insert(e.value);
                let d = e.value - rest;
                if d.abs() < MOVE {
                    self.held.remove(&e.control);
                    return LearnStatus::Waiting(action);
                }
                Source::Axis { code: *c, positive: d > 0.0, rest }
            }
            _ if e.value < PRESS => {
                self.held.remove(&e.control);
                return LearnStatus::Waiting(action);
            }
            Raw::Button(c) => Source::Button(*c),
            Raw::Key(k) => Source::Key(k.clone()),
        };
        if self.held.contains(&e.control) {
            return LearnStatus::Waiting(action);
        }
        self.held.insert(e.control.clone());
        let mut list = self.profile.get(action).to_vec();
        list.push(src.clone());
        self.profile.set(action, list);
        self.next += 1;
        LearnStatus::Bound(action, src)
    }

    /// The learned profile so far.
    pub fn finish(self) -> Profile {
        self.profile
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ev(pad: u32, control: Raw, value: f32) -> RawEvent {
        RawEvent { pad, control, value }
    }

    #[test]
    fn default_profile_drives_from_standard_codes() {
        let p = Profile::default_standard();
        let mut t = PadTracker::default();
        t.push(&ev(0, Raw::Axis(std_codes::RIGHT_TRIGGER), 0.75));
        t.push(&ev(0, Raw::Axis(std_codes::LEFT_X), -0.4));
        t.push(&ev(0, Raw::Button(std_codes::B), 1.0));
        assert_eq!(t.action(0, &p, Action::Throttle), 0.75);
        assert_eq!(t.action(0, &p, Action::SteerLeft), 0.4);
        assert_eq!(t.action(0, &p, Action::SteerRight), 0.0);
        assert!(t.pressed(0, &p, Action::Brake) && t.pressed(0, &p, Action::MenuBack));
        assert!(!t.pressed(1, &p, Action::Brake), "another pad is independent");
        t.disconnect(0);
        assert_eq!(t.action(0, &p, Action::Throttle), 0.0);
    }

    #[test]
    fn learn_mode_binds_raw_codes_with_rest_values() {
        let mut l = Learner::new(3, "Odd wheel", &[Action::Throttle, Action::Brake, Action::Handbrake]);
        // a trigger that idles at -1 reports its rest first, then moves up
        assert_eq!(l.feed(&ev(3, Raw::Axis(9), -1.0)), LearnStatus::Waiting(Action::Throttle));
        assert_eq!(l.feed(&ev(3, Raw::Axis(9), -0.7)), LearnStatus::Waiting(Action::Throttle), "a small travel is below the move threshold");
        let a = l.feed(&ev(3, Raw::Axis(9), 1.0));
        assert_eq!(a, LearnStatus::Bound(Action::Throttle, Source::Axis { code: 9, positive: true, rest: -1.0 }));
        // still held: must not bind the brake
        assert_eq!(l.feed(&ev(3, Raw::Axis(9), 1.0)), LearnStatus::Waiting(Action::Brake));
        assert_eq!(l.feed(&ev(3, Raw::Button(17), 1.0)), LearnStatus::Bound(Action::Brake, Source::Button(17)));
        // another device is ignored, releases do not bind
        assert_eq!(l.feed(&ev(4, Raw::Button(2), 1.0)), LearnStatus::Waiting(Action::Handbrake));
        assert_eq!(l.feed(&ev(3, Raw::Button(17), 0.0)), LearnStatus::Waiting(Action::Handbrake));
        l.skip();
        assert_eq!(l.feed(&ev(3, Raw::Button(1), 1.0)), LearnStatus::Done);
        let p = l.finish();
        assert_eq!(p.get(Action::Handbrake), &[]);
        let mut t = PadTracker::default();
        t.push(&ev(3, Raw::Axis(9), -1.0));
        assert_eq!(t.action(3, &p, Action::Throttle), 0.0);
        t.push(&ev(3, Raw::Axis(9), 0.5));
        assert_eq!(t.action(3, &p, Action::Throttle), 1.0, "rest -1 to 0.5 is a full 1.5 travel, clamped");
    }

    #[test]
    fn drive_and_menu_edges_follow_the_profile() {
        let p = Profile::default_standard();
        let mut t = PadTracker::default();
        t.push(&ev(0, Raw::Axis(std_codes::LEFT_X), 0.9));
        t.push(&ev(0, Raw::Button(std_codes::X), 1.0));
        let d = t.drive(0, &p);
        assert_eq!((d.steer, d.handbrake, d.rewind), (0.9, true, false));
        let mut nav = Nav::default();
        assert_eq!(nav.poll(&t, 0, &p), [crate::screen::Key::Right], "stick right is a menu step once");
        assert!(nav.poll(&t, 0, &p).is_empty(), "held keys do not repeat");
        t.push(&ev(0, Raw::Button(std_codes::A), 1.0));
        assert_eq!(nav.poll(&t, 0, &p), [crate::screen::Key::Accept]);
    }

    #[test]
    fn negative_axis_direction_is_learned() {
        let mut l = Learner::new(0, "p", &[Action::SteerLeft]);
        l.feed(&ev(0, Raw::Axis(0), 0.0));
        assert_eq!(l.feed(&ev(0, Raw::Axis(0), -0.9)), LearnStatus::Bound(Action::SteerLeft, Source::Axis { code: 0, positive: false, rest: 0.0 }));
    }

    #[test]
    fn keyboard_keys_are_sources() {
        let mut p = Profile::default();
        p.set(Action::Throttle, vec![Source::Key("ArrowUp".into()), Source::Key("KeyW".into())]);
        let mut t = PadTracker::default();
        t.push(&ev(1000, Raw::Key("KeyW".into()), 1.0));
        assert!(t.pressed(1000, &p, Action::Throttle));
    }

    #[test]
    fn pad_keys_are_stable() {
        let a = PadInfo { id: 0, name: "Pad".into(), vendor: 0x45e, product: 0x28e, standard: true };
        assert_eq!(a.key(), "045e:028e");
        let b = PadInfo { id: 1, name: "Mystery Wheel".into(), vendor: 0, product: 0, standard: false };
        assert_eq!(b.key(), "name:mystery wheel");
    }

    #[test]
    fn profile_text_round_trips_and_reports_bad_lines() {
        let p = Profile::default_standard();
        let kv: Vec<(String, String)> = p.to_text().lines().filter_map(|l| l.split_once(" = ")).map(|(k, v)| (k.to_string(), v.to_string())).collect();
        let (back, w) = Profile::from_pairs(&kv);
        assert!(w.is_empty());
        assert_eq!(back, p);
        let (_, w) = Profile::from_pairs(&[("bind.throttle".into(), "axis:1:?".into()), ("bind.fly".into(), "btn:1".into())]);
        assert_eq!(w.len(), 2);
    }
}
