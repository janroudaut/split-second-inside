//! The settings screen as data: rows, cursor and keys, independent of how it is drawn (docs/47 section 5.3).
use ss_display::{AdapterDesc, Caps, Pref, RateSetting, offered_rates};

use crate::model::{Settings, TouchMode};
use crate::pads::{Action, Learner, PadInfo, RawEvent};
use crate::storage::Storage;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Up,
    Down,
    Left,
    Right,
    Accept,
    Back,
}

/// What the host knows: monitor and card capabilities, adapters, resolutions, connected pads.
#[derive(Clone, Debug, Default)]
pub struct Env {
    pub caps: Caps,
    pub adapters: Vec<AdapterDesc>,
    pub resolutions: Vec<(u32, u32)>,
    pub pads: Vec<PadInfo>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub label: String,
    pub value: String,
    pub selected: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Page {
    Main,
    Pads,
    Pad(usize),
}

pub struct SettingsScreen {
    pub settings: Settings,
    env: Env,
    page: Page,
    cursor: usize,
    learn: Option<(String, Learner)>,
    dirty: bool,
    closed: bool,
}

fn hz(h: f64) -> String {
    if (h - h.round()).abs() < 0.005 { format!("{} Hz", h.round()) } else { format!("{h:.2} Hz") }
}

pub fn rate_label(r: RateSetting) -> String {
    match r {
        RateSetting::Original30 => "30 Hz (original)".into(),
        RateSetting::Fixed(h) => hz(h),
        RateSetting::MatchMonitor => "match monitor".into(),
        RateSetting::Uncapped => "uncapped".into(),
    }
}

/// Choices of the rate row: the original 30, the rates `offered_rates` exposes, then the two open-ended settings.
fn rate_choices(caps: &Caps, current: RateSetting) -> Vec<RateSetting> {
    let mut v = vec![RateSetting::Original30];
    v.extend(offered_rates(caps).into_iter().filter(|&h| h != 30.0).map(RateSetting::Fixed));
    v.extend([RateSetting::MatchMonitor, RateSetting::Uncapped]);
    if !v.iter().any(|c| same_rate(*c, current)) {
        v.insert(1, current);
    }
    v
}

fn same_rate(a: RateSetting, b: RateSetting) -> bool {
    match (a, b) {
        (RateSetting::Fixed(x), RateSetting::Fixed(y)) => (x - y).abs() < 0.05,
        (RateSetting::Fixed(x), RateSetting::Original30) | (RateSetting::Original30, RateSetting::Fixed(x)) => (x - 30.0).abs() < 0.05,
        _ => a == b,
    }
}

fn adapter_choices(env: &Env, current: &Pref) -> Vec<Pref> {
    let mut v = vec![Pref::Auto];
    v.extend(env.adapters.iter().map(|a| Pref::Name(a.name.clone())));
    if !v.contains(current) {
        v.insert(1, current.clone());
    }
    v
}

fn resolution_choices(env: &Env, cur: (u32, u32)) -> Vec<(u32, u32)> {
    let mut v = vec![(0, 0)];
    v.extend(env.resolutions.iter().copied());
    if !v.contains(&cur) {
        v.insert(1, cur);
    }
    v
}

fn cycle<T: Clone + PartialEq>(list: &[T], cur: &T, dir: i32) -> T {
    let i = list.iter().position(|x| x == cur).unwrap_or(0) as i32;
    list[(i + dir).rem_euclid(list.len() as i32) as usize].clone()
}

fn step_f(v: f32, dir: i32, step: f32, lo: f32, hi: f32) -> f32 {
    (((v + dir as f32 * step) * 100.0).round() / 100.0).clamp(lo, hi)
}

impl SettingsScreen {
    pub fn new(settings: Settings, env: Env) -> SettingsScreen {
        SettingsScreen { settings, env, page: Page::Main, cursor: 0, learn: None, dirty: false, closed: false }
    }

    pub fn closed(&self) -> bool {
        self.closed
    }

    /// True once a value changed; the host then stores [`SettingsScreen::settings`].
    pub fn dirty(&self) -> bool {
        self.dirty
    }

    pub fn title(&self) -> String {
        match self.page {
            Page::Main => "Settings".into(),
            Page::Pads => "Controllers".into(),
            Page::Pad(i) => self.env.pads.get(i).map_or("Controller".into(), |p| p.name.clone()),
        }
    }

    pub fn learning(&self) -> Option<(Action, (usize, usize))> {
        self.learn.as_ref().and_then(|(_, l)| l.current().map(|a| (a, l.progress())))
    }

    pub fn rows(&self) -> Vec<Row> {
        let s = &self.settings;
        let list: Vec<(String, String)> = match self.page {
            Page::Main => {
                let (w, h) = (s.display.width, s.display.height);
                vec![
                    ("Fullscreen".into(), on_off(s.display.fullscreen)),
                    ("Resolution".into(), if w == 0 { "window size".into() } else { format!("{w} x {h}") }),
                    ("Display rate".into(), rate_label(s.display.rate)),
                    ("Graphics adapter".into(), match &s.display.adapter {
                        Pref::Auto => "automatic (discrete first)".into(),
                        Pref::Name(n) => n.clone(),
                        Pref::Index(i) => format!("index {i}"),
                    }),
                    ("Touch controller".into(), s.touch.mode.name().into()),
                    ("Touch size".into(), format!("{:.0} %", s.touch.scale * 100.0)),
                    ("Touch opacity".into(), format!("{:.0} %", s.touch.opacity * 100.0)),
                    ("Touch left-handed".into(), on_off(s.touch.left_handed)),
                    ("Touch vibration".into(), on_off(s.touch.haptics)),
                    ("Controllers".into(), format!("{} detected", self.env.pads.len())),
                    ("Back".into(), String::new()),
                ]
            }
            Page::Pads => {
                let mut v: Vec<_> = self.env.pads.iter().map(|p| (p.name.clone(), self.pad_state(p))).collect();
                v.push(("Back".into(), String::new()));
                v
            }
            Page::Pad(i) => {
                let learning = self.learning();
                let mut v = vec![(
                    "Rebind every action".into(),
                    learning.map_or(String::new(), |(a, (n, t))| format!("press a control for {} ({}/{}); Enter skips, Esc cancels", a.label(), n + 1, t)),
                )];
                v.push(("Reset to default".into(), String::new()));
                if let Some(p) = self.env.pads.get(i) {
                    let prof = s.bindings_for(&p.key());
                    for a in Action::ALL {
                        v.push((a.label().into(), format!("{} source(s)", prof.get(a).len())));
                    }
                }
                v.push(("Back".into(), String::new()));
                v
            }
        };
        list.into_iter().enumerate().map(|(i, (label, value))| Row { label, value, selected: i == self.cursor }).collect()
    }

    fn pad_state(&self, p: &PadInfo) -> String {
        match (self.settings.profile(&p.key()).is_some(), p.standard) {
            (true, _) => "custom bindings".into(),
            (false, true) => "default bindings".into(),
            (false, false) => "unknown layout: rebind it".into(),
        }
    }

    fn len(&self) -> usize {
        self.rows().len()
    }

    /// Raw control event of a pad or the keyboard; consumed only while a rebind is running.
    pub fn raw(&mut self, e: &RawEvent) {
        let done = match &mut self.learn {
            Some((_, l)) => {
                l.feed(e);
                l.current().is_none()
            }
            None => return,
        };
        if done {
            self.finish_learn();
        }
    }

    fn finish_learn(&mut self) {
        if let Some((key, l)) = self.learn.take() {
            self.settings.set_profile(&key, l.finish());
            self.dirty = true;
        }
    }

    pub fn key(&mut self, k: Key) {
        if self.learn.is_some() {
            match k {
                Key::Back => self.learn = None,
                Key::Accept => {
                    let done = self.learn.as_mut().is_some_and(|(_, l)| {
                        l.skip();
                        l.current().is_none()
                    });
                    if done {
                        self.finish_learn();
                    }
                }
                _ => {}
            }
            return;
        }
        let n = self.len();
        match k {
            Key::Up => self.cursor = (self.cursor + n - 1) % n,
            Key::Down => self.cursor = (self.cursor + 1) % n,
            Key::Back => self.back(),
            Key::Left => self.change(-1),
            Key::Right => self.change(1),
            Key::Accept => self.accept(),
        }
    }

    fn back(&mut self) {
        match self.page {
            Page::Main => self.closed = true,
            Page::Pads => (self.page, self.cursor) = (Page::Main, 9),
            Page::Pad(i) => (self.page, self.cursor) = (Page::Pads, i),
        }
    }

    fn accept(&mut self) {
        let last = self.len() - 1;
        match self.page {
            Page::Main if self.cursor == last => self.closed = true,
            Page::Main if self.cursor == 9 => (self.page, self.cursor) = (Page::Pads, 0),
            Page::Main if matches!(self.cursor, 0 | 7 | 8) => self.change(1),
            Page::Main => {}
            Page::Pads if self.cursor == last => (self.page, self.cursor) = (Page::Main, 9),
            Page::Pads => (self.page, self.cursor) = (Page::Pad(self.cursor), 0),
            Page::Pad(_) if self.cursor == last => self.back(),
            Page::Pad(i) => {
                let Some(p) = self.env.pads.get(i) else { return };
                match self.cursor {
                    0 => self.learn = Some((p.key(), Learner::new(p.id, &p.name, &Action::ALL))),
                    1 => {
                        self.settings.clear_profile(&p.key());
                        self.dirty = true;
                    }
                    _ => {}
                }
            }
        }
    }

    fn change(&mut self, dir: i32) {
        if self.page != Page::Main {
            return;
        }
        let (s, env) = (&mut self.settings, &self.env);
        match self.cursor {
            0 => s.display.fullscreen = !s.display.fullscreen,
            1 => {
                let (w, h) = cycle(&resolution_choices(env, (s.display.width, s.display.height)), &(s.display.width, s.display.height), dir);
                (s.display.width, s.display.height) = (w, h);
            }
            2 => {
                let c = rate_choices(&env.caps, s.display.rate);
                let i = c.iter().position(|r| same_rate(*r, s.display.rate)).unwrap_or(0) as i32;
                s.display.rate = c[(i + dir).rem_euclid(c.len() as i32) as usize];
            }
            3 => s.display.adapter = cycle(&adapter_choices(env, &s.display.adapter), &s.display.adapter, dir),
            4 => s.touch.mode = cycle(&TouchMode::ALL, &s.touch.mode, dir),
            5 => s.touch.scale = step_f(s.touch.scale, dir, 0.1, 0.5, 2.0),
            6 => s.touch.opacity = step_f(s.touch.opacity, dir, 0.1, 0.1, 1.0),
            7 => s.touch.left_handed = !s.touch.left_handed,
            8 => s.touch.haptics = !s.touch.haptics,
            _ => return,
        }
        self.dirty = true;
    }

    /// Stores the settings when something changed.
    pub fn save(&mut self, storage: &mut dyn Storage) -> Result<(), String> {
        if !self.dirty {
            return Ok(());
        }
        storage.store(&self.settings.to_text())?;
        self.dirty = false;
        Ok(())
    }
}

fn on_off(b: bool) -> String {
    if b { "on" } else { "off" }.into()
}

pub fn load(storage: &dyn Storage) -> (Settings, Vec<String>) {
    storage.load().map_or((Settings::default(), Vec::new()), |t| Settings::parse(&t))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pads::Raw;
    use crate::storage::MemoryStorage;
    use ss_display::{Api, Kind};

    fn env() -> Env {
        Env {
            caps: Caps { monitor_mhz: Some(143_900), variable_refresh: false, modes: vec![] },
            adapters: vec![
                AdapterDesc { name: "Intel Iris Xe".into(), vendor: 0x8086, kind: Kind::Integrated, api: Api::Vulkan, driver: String::new(), surface_ok: true },
                AdapterDesc { name: "NVIDIA RTX".into(), vendor: 0x10de, kind: Kind::Discrete, api: Api::Vulkan, driver: String::new(), surface_ok: true },
            ],
            resolutions: vec![(1280, 720), (1920, 1080), (2560, 1440)],
            pads: vec![
                PadInfo { id: 0, name: "Xbox 360 Controller".into(), vendor: 0x45e, product: 0x28e, standard: true },
                PadInfo { id: 1, name: "Mystery Wheel".into(), vendor: 0, product: 0, standard: false },
            ],
        }
    }

    fn press(s: &mut SettingsScreen, keys: &[Key]) {
        for &k in keys {
            s.key(k);
        }
    }

    #[test]
    fn display_rate_cycles_through_what_the_monitor_offers() {
        let mut s = SettingsScreen::new(Settings::default(), env());
        press(&mut s, &[Key::Down, Key::Down]);
        assert_eq!(s.rows()[2].value, "30 Hz (original)");
        let mut seen = Vec::new();
        for _ in 0..8 {
            s.key(Key::Right);
            seen.push(s.rows()[2].value.clone());
        }
        // 60, 120, 143.90 (the monitor, 144 is not above it), then the open-ended ones, then the wrap to 30
        assert_eq!(seen[..5], ["60 Hz", "120 Hz", "143.90 Hz", "match monitor", "uncapped"]);
        assert_eq!(seen[5], "30 Hz (original)");
        assert!(s.dirty());
    }

    #[test]
    fn adapter_and_resolution_and_fullscreen() {
        let mut s = SettingsScreen::new(Settings::default(), env());
        press(&mut s, &[Key::Accept]);
        assert!(s.settings.display.fullscreen);
        press(&mut s, &[Key::Down, Key::Left]);
        assert_eq!((s.settings.display.width, s.settings.display.height), (0, 0), "from 1280x720 one step left is the window size");
        s.key(Key::Right);
        s.key(Key::Right);
        assert_eq!((s.settings.display.width, s.settings.display.height), (1920, 1080));
        press(&mut s, &[Key::Down, Key::Down, Key::Right, Key::Right]);
        assert_eq!(s.settings.display.adapter, Pref::Name("NVIDIA RTX".into()));
    }

    #[test]
    fn touch_options_clamp() {
        let mut s = SettingsScreen::new(Settings::default(), env());
        for _ in 0..4 {
            s.key(Key::Down);
        }
        s.key(Key::Right);
        assert_eq!(s.settings.touch.mode, TouchMode::On);
        s.key(Key::Left);
        s.key(Key::Left);
        assert_eq!(s.settings.touch.mode, TouchMode::Off, "wraps");
        s.key(Key::Down);
        for _ in 0..30 {
            s.key(Key::Right);
        }
        assert_eq!(s.settings.touch.scale, 2.0);
        for _ in 0..30 {
            s.key(Key::Left);
        }
        assert_eq!(s.settings.touch.scale, 0.5);
    }

    #[test]
    fn rebinding_an_unknown_wheel_by_raw_code_and_saving() {
        let mut s = SettingsScreen::new(Settings::default(), env());
        s.cursor = 9;
        press(&mut s, &[Key::Accept]);
        assert_eq!(s.rows()[1].value, "unknown layout: rebind it");
        press(&mut s, &[Key::Down, Key::Accept, Key::Accept]);
        let (a, (n, total)) = s.learning().expect("learning");
        assert_eq!((a, n, total), (Action::Throttle, 0, 15));
        s.raw(&RawEvent { pad: 1, control: Raw::Axis(4), value: -1.0 });
        s.raw(&RawEvent { pad: 1, control: Raw::Axis(4), value: 1.0 });
        assert_eq!(s.learning().map(|l| l.0), Some(Action::Brake));
        s.key(Key::Back);
        assert!(s.learning().is_none());
        assert!(s.settings.profile("name:mystery wheel").is_none(), "cancel keeps nothing");
        press(&mut s, &[Key::Accept]);
        for _ in 0..15 {
            s.key(Key::Accept);
        }
        assert!(s.learning().is_none());
        assert!(s.settings.profile("name:mystery wheel").is_some());
        let mut st = MemoryStorage::default();
        s.save(&mut st).unwrap();
        let (back, warn) = load(&st);
        assert!(warn.is_empty());
        assert_eq!(back, s.settings);
    }

    #[test]
    fn back_walks_out_and_close_is_reported() {
        let mut s = SettingsScreen::new(Settings::default(), env());
        s.cursor = 9;
        press(&mut s, &[Key::Accept, Key::Accept]);
        assert_eq!(s.title(), "Xbox 360 Controller");
        press(&mut s, &[Key::Back, Key::Back]);
        assert_eq!(s.title(), "Settings");
        assert!(!s.closed());
        s.key(Key::Back);
        assert!(s.closed());
    }

    #[test]
    fn save_skips_when_nothing_changed() {
        let mut s = SettingsScreen::new(Settings::default(), env());
        let mut st = MemoryStorage::default();
        s.save(&mut st).unwrap();
        assert!(st.load().is_none());
    }
}
