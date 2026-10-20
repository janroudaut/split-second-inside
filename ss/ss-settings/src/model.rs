//! The settings record and its file format.
//!
//! ```text
//! [meta]
//! format = 1
//! [display]
//! fullscreen = false
//! width = 1280                  # 0 = the window's own size
//! height = 720
//! rate = original               # original | match | uncapped | <Hz>       (ss_display::RateSetting)
//! adapter = auto                # auto | <index> | <name substring>        (ss_display::Pref)
//! [touch]
//! mode = auto                   # auto | on | off
//! scale = 1.0                   # 0.5 .. 2.0
//! opacity = 0.6                 # 0.1 .. 1.0
//! left_handed = false
//! haptics = false
//! [audio]                      # written only when on
//! limiter = false               # opt-in output limiter with DC high-pass (docs/42 section 12)
//! [pad "045e:028e"]             # vendor:product in hex, or name:<lower-case device name>
//! name = Xbox 360 Controller
//! bind.throttle = axis:5:+, btn:0
//! ```
use ss_display::{Pref, RateSetting};

use crate::ini::{Ini, quote};
#[cfg(test)]
use crate::pads::{Action, Source};
use crate::pads::Profile;

pub const FORMAT: u32 = 1;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TouchMode {
    /// Shown on coarse pointers without a gamepad (C8).
    #[default]
    Auto,
    On,
    Off,
}

impl TouchMode {
    pub const ALL: [TouchMode; 3] = [TouchMode::Auto, TouchMode::On, TouchMode::Off];

    pub fn name(self) -> &'static str {
        match self {
            TouchMode::Auto => "auto",
            TouchMode::On => "on",
            TouchMode::Off => "off",
        }
    }

    fn parse(s: &str) -> Option<TouchMode> {
        Self::ALL.into_iter().find(|m| m.name() == s)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TouchSettings {
    pub mode: TouchMode,
    pub scale: f32,
    pub opacity: f32,
    pub left_handed: bool,
    pub haptics: bool,
}

impl Default for TouchSettings {
    fn default() -> Self {
        TouchSettings { mode: TouchMode::Auto, scale: 1.0, opacity: 0.6, left_handed: false, haptics: false }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Display {
    pub fullscreen: bool,
    pub width: u32,
    pub height: u32,
    pub rate: RateSetting,
    pub adapter: Pref,
}

impl Default for Display {
    fn default() -> Self {
        Display { fullscreen: false, width: 1280, height: 720, rate: RateSetting::Original30, adapter: Pref::Auto }
    }
}

pub fn rate_name(r: RateSetting) -> String {
    match r {
        RateSetting::Original30 => "original".into(),
        RateSetting::Fixed(h) => format!("{h}"),
        RateSetting::MatchMonitor => "match".into(),
        RateSetting::Uncapped => "uncapped".into(),
    }
}

pub fn adapter_name(p: &Pref) -> String {
    match p {
        Pref::Auto => "auto".into(),
        Pref::Name(n) => n.clone(),
        Pref::Index(i) => i.to_string(),
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Settings {
    pub display: Display,
    pub touch: TouchSettings,
    pub audio_limiter: bool,
    /// Pad profiles by [`crate::PadInfo::key`]; a pad without an entry uses the default profile (C7).
    pub pads: Vec<(String, Profile)>,
}

impl Settings {
    /// Reads a settings file. Unknown sections and keys are ignored and bad values keep the default; the second value lists what
    /// was ignored, so a broken file never blocks the start-up.
    pub fn parse(text: &str) -> (Settings, Vec<String>) {
        let ini = Ini::parse(text);
        let mut warn = ini.errors.clone();
        let mut s = Settings::default();
        let meta = ini.section("meta");
        if meta.get("format").and_then(|v| v.parse::<u32>().ok()).is_some_and(|f| f > FORMAT) {
            warn.push("file written by a newer version, unknown keys are dropped on save".into());
        }
        let d = ini.section("display");
        let mut bad = |k: &str, v: &str| warn.push(format!("[display] {k} = {v}: ignored"));
        for (k, v) in &d {
            match *k {
                "fullscreen" => match v.parse() {
                    Ok(b) => s.display.fullscreen = b,
                    Err(_) => bad(k, v),
                },
                "width" => match v.parse() {
                    Ok(n) => s.display.width = n,
                    Err(_) => bad(k, v),
                },
                "height" => match v.parse() {
                    Ok(n) => s.display.height = n,
                    Err(_) => bad(k, v),
                },
                "rate" => match RateSetting::parse(v) {
                    Ok(r) => s.display.rate = r,
                    Err(_) => bad(k, v),
                },
                "adapter" => s.display.adapter = Pref::parse(v),
                _ => {}
            }
        }
        let t = ini.section("touch");
        let f = |k: &str, lo: f32, hi: f32, dflt: f32| t.get(k).and_then(|v| v.parse::<f32>().ok()).filter(|v| v.is_finite()).map_or(dflt, |v| v.clamp(lo, hi));
        s.touch = TouchSettings {
            mode: t.get("mode").and_then(|v| TouchMode::parse(v)).unwrap_or_default(),
            scale: f("scale", 0.5, 2.0, 1.0),
            opacity: f("opacity", 0.1, 1.0, 0.6),
            left_handed: t.get("left_handed").is_some_and(|v| *v == "true"),
            haptics: t.get("haptics").is_some_and(|v| *v == "true"),
        };
        s.audio_limiter = ini.section("audio").get("limiter").is_some_and(|v| *v == "true");
        for ((sec, key), kv) in &ini.sections {
            if sec == "pad" && !key.is_empty() {
                let (p, w) = Profile::from_pairs(kv);
                warn.extend(w.into_iter().map(|m| format!("[pad {key}] {m}")));
                s.pads.retain(|(k, _)| k != key);
                s.pads.push((key.clone(), p));
            }
        }
        (s, warn)
    }

    pub fn to_text(&self) -> String {
        let d = &self.display;
        let mut o = format!("# Split/Second port settings. Independent of the original config_ss.cfg and of the .sav profiles.\n[meta]\nformat = {FORMAT}\n\n");
        o += &format!("[display]\nfullscreen = {}\nwidth = {}\nheight = {}\nrate = {}\nadapter = {}\n\n", d.fullscreen, d.width, d.height, rate_name(d.rate), adapter_name(&d.adapter));
        let t = &self.touch;
        o += &format!("[touch]\nmode = {}\nscale = {}\nopacity = {}\nleft_handed = {}\nhaptics = {}\n", t.mode.name(), t.scale, t.opacity, t.left_handed, t.haptics);
        if self.audio_limiter {
            o += "\n[audio]\nlimiter = true\n";
        }
        for (key, p) in &self.pads {
            o += &format!("\n[pad \"{}\"]\n", quote(key));
            o += &p.to_text();
        }
        o
    }

    pub fn profile(&self, key: &str) -> Option<&Profile> {
        self.pads.iter().find(|(k, _)| k == key).map(|(_, p)| p)
    }

    pub fn set_profile(&mut self, key: &str, p: Profile) {
        self.pads.retain(|(k, _)| k != key);
        self.pads.push((key.to_string(), p));
    }

    pub fn clear_profile(&mut self, key: &str) {
        self.pads.retain(|(k, _)| k != key);
    }

    /// The bindings a pad uses: its learned profile, else the default one that every pad gets (C7).
    pub fn bindings_for(&self, key: &str) -> Profile {
        self.profile(key).cloned().unwrap_or_else(Profile::default_standard)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_the_original_behaviour() {
        let s = Settings::default();
        assert_eq!(s.display.rate, RateSetting::Original30);
        assert_eq!(s.display.adapter, Pref::Auto);
        assert!(!s.touch.haptics && s.touch.mode == TouchMode::Auto);
    }

    #[test]
    fn round_trip_keeps_every_field() {
        let mut s = Settings::default();
        s.display = Display { fullscreen: true, width: 2560, height: 1440, rate: RateSetting::Fixed(143.9), adapter: Pref::Name("NVIDIA".into()) };
        s.touch = TouchSettings { mode: TouchMode::On, scale: 1.5, opacity: 0.3, left_handed: true, haptics: true };
        let mut p = Profile::default_standard();
        p.name = "Wheel X".into();
        p.set(Action::Throttle, vec![Source::Axis { code: 7, positive: false, rest: 1.0 }, Source::Button(3)]);
        s.set_profile("046d:c29b", p);
        let (back, warn) = Settings::parse(&s.to_text());
        assert!(warn.is_empty(), "{warn:?}");
        assert_eq!(back, s);
    }

    #[test]
    fn broken_input_warns_and_keeps_defaults() {
        let (s, w) = Settings::parse("key = 1\n[display]\nrate = fast\nwidth = abc\nfullscreen = true\n[touch]\nscale = 99\nopacity = nan\n[pad \"x\"]\nbind.throttle = nonsense\nbind.nothing = btn:1\n");
        assert_eq!(s.display.rate, RateSetting::Original30);
        assert!(s.display.fullscreen);
        assert_eq!(s.touch.scale, 2.0);
        assert_eq!(s.touch.opacity, 0.6);
        assert!(w.len() >= 5, "{w:?}");
    }

    #[test]
    fn empty_file_is_the_default() {
        assert_eq!(Settings::parse("").0, Settings::default());
    }

    #[test]
    fn audio_limiter_is_off_by_default_written_only_when_on_and_round_trips() {
        let (s, w) = Settings::parse("[audio]\nlimiter = true\n");
        assert!(s.audio_limiter && w.is_empty());
        assert_eq!(Settings::parse(&s.to_text()).0, s);
        assert!(!Settings::default().to_text().contains("[audio]"));
        assert!(!Settings::parse("[audio]\nlimiter = maybe\n").0.audio_limiter);
    }
}
