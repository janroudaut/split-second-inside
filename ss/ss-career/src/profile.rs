//! The port's profile (docs/49 section 6): the data of the original sections that matter for the career, as plain fields, with a
//! line-based text form kept in a [`Storage`](ss_settings::Storage). `[?]` fields of the original (controls, online credentials) are not modelled.
use std::collections::BTreeMap;

use crate::records::{Records, SLOTS};

pub const EPISODES: usize = 12;
pub const EVENTS: usize = 6;
pub const PLAYERS: usize = 8;
/// Counters of `Episode` nodes, then the 25 of `GameProgression`.
pub const EPISODE_STATS: usize = 7;
pub const TOTAL_STATS: usize = 25;
pub const FORMAT: u32 = 1;

#[derive(Clone, Debug, PartialEq)]
pub struct EventResult {
    /// 0-based finishing position, -1 when never finished.
    pub position: i32,
    pub score: i32,
    pub time: f32,
    pub shown_unlock_anim: bool,
}

impl Default for EventResult {
    fn default() -> Self {
        EventResult { position: -1, score: -1, time: -1.0, shown_unlock_anim: false }
    }
}

/// The state label of an event tile of the season menu (`0x4dd040`: `locked`, `gold`, `new`, `unlocked`). The original picks `gold` for a first place (`[event + 0xf0] == 0`),
/// the game has no medal by lap time (docs/51 section 5.1).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tile {
    Locked,
    Gold,
    New,
    Unlocked,
}

impl EventResult {
    /// `locked` is the event's lock flag (`0x7794b0`, `[event + 0x138]`). The extra `locked` shown for an unplayed event whose flags `+0x139` / `+0x140` say so (`0x47a6f0`) is not modelled.
    pub fn tile(&self, locked: bool) -> Tile {
        match (locked, self.position) {
            (true, _) => Tile::Locked,
            (_, 0) => Tile::Gold,
            (_, -1) => Tile::New,
            _ => Tile::Unlocked,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct EpisodeProgress {
    pub events: Vec<EventResult>,
    pub stats: [i32; EPISODE_STATS],
    /// -1 until the episode is started; the Nth episode started has order N.
    pub play_order: i32,
    pub played_coming_up: bool,
}

impl Default for EpisodeProgress {
    fn default() -> Self {
        EpisodeProgress { events: vec![EventResult::default(); EVENTS], stats: [0; EPISODE_STATS], play_order: -1, played_coming_up: false }
    }
}

/// The original's `Settings` section (kept for import; the port's own options live in `ss-settings`).
#[derive(Clone, Debug, PartialEq)]
pub struct Options {
    pub audio_volume: f32,
    pub music_volume: f32,
    pub brightness: f32,
    pub control_variation: String,
    pub vibration: bool,
    pub split_screen_vertically: bool,
    pub gfx_quality: i32,
}

impl Default for Options {
    fn default() -> Self {
        Options { audio_volume: 0.75, music_volume: 0.75, brightness: 0.5, control_variation: "Controller Config A".into(), vibration: true, split_screen_vertically: true, gfx_quality: 2 }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Profile {
    pub name: String,
    /// `Settings/Difficulty`; the sample holds 1. The mapping to `gamelogic/difficultymodifiers/*.params` is not read.
    pub difficulty: i32,
    pub options: Options,
    pub current_episode: u32,
    /// Race, helicopter, nemesis and time-trial DCB (dynamic difficulty) of `SeasonMode`.
    pub dcb: [f32; 4],
    pub last_positions: [i32; 5],
    pub episodes: Vec<EpisodeProgress>,
    /// `championshipTable/player<N>/episode<M>`: championship points per driver and episode, -1 when not earned.
    pub champ_table: Vec<[i16; EPISODES]>,
    /// (driver index, points), best first.
    pub leaderboard: Vec<(i32, i32)>,
    pub totals: [i32; TOTAL_STATS],
    pub best: [i32; TOTAL_STATS],
    /// The seven `Shown...TutorialVideo` flags in file order, then `HasPlayedTutorial`.
    pub tutorials: [bool; 8],
    pub dlc: [bool; 16],
    /// `Controls/DecalAnchoviesPC/Unlocked`: the 100 livery decals earned through the achievements (docs/49 section 5).
    pub decals: Vec<bool>,
    /// Quick-play "new" markers by `<track><subtrack>` and by game mode name as the original writes them.
    pub new_tracks: BTreeMap<String, bool>,
    pub new_modes: BTreeMap<String, bool>,
    /// `QuickRace/reminder0..14`: the quick-play screen's remembered choices.
    pub quick_race: [i32; 15],
    pub favourites: [Option<String>; 3],
    pub palettes: BTreeMap<String, i32>,
    /// `TrackRecords`: best score per leaderboard (docs/49 section 5c).
    pub records: Records,
}

impl Default for Profile {
    fn default() -> Self {
        Profile {
            name: String::new(),
            difficulty: 1,
            options: Options::default(),
            current_episode: 0,
            dcb: [0.0; 4],
            last_positions: [-1; 5],
            episodes: vec![EpisodeProgress::default(); EPISODES],
            champ_table: vec![[-1; EPISODES]; PLAYERS],
            leaderboard: (0..PLAYERS as i32).map(|i| (i, 0)).collect(),
            totals: [0; TOTAL_STATS],
            best: [0; TOTAL_STATS],
            tutorials: [false; 8],
            dlc: [false; 16],
            decals: vec![false; 100],
            new_tracks: BTreeMap::new(),
            new_modes: BTreeMap::new(),
            quick_race: [0; 15],
            favourites: [None, None, None],
            palettes: BTreeMap::new(),
            records: Records::default(),
        }
    }
}

fn nums<T: std::str::FromStr>(v: &str) -> Vec<T> {
    v.split_whitespace().filter_map(|t| t.parse().ok()).collect()
}

fn fill<T: Copy>(dst: &mut [T], src: &[T]) {
    for (d, s) in dst.iter_mut().zip(src) {
        *d = *s;
    }
}

fn flags(v: &str) -> Vec<bool> {
    v.split_whitespace().map(|t| t == "1" || t == "true").collect()
}

fn join<T: ToString>(v: &[T]) -> String {
    v.iter().map(T::to_string).collect::<Vec<_>>().join(" ")
}

fn bits(v: &[bool]) -> String {
    v.iter().map(|b| if *b { "1" } else { "0" }).collect::<Vec<_>>().join(" ")
}

impl Profile {
    pub fn named(name: &str) -> Profile {
        Profile { name: name.to_string(), ..Profile::default() }
    }

    pub fn to_text(&self) -> String {
        let mut s = format!("[profile]\nformat = {FORMAT}\nname = {}\ndifficulty = {}\n", self.name, self.difficulty);
        let o = &self.options;
        s += &format!("audio_volume = {}\nmusic_volume = {}\nbrightness = {}\ncontrol_variation = {}\nvibration = {}\nsplit_vertical = {}\ngfx_quality = {}\n", o.audio_volume, o.music_volume, o.brightness, o.control_variation, o.vibration, o.split_screen_vertically, o.gfx_quality);
        s += &format!("[season]\ncurrent_episode = {}\ndcb = {}\nlast_positions = {}\n", self.current_episode, join(&self.dcb), join(&self.last_positions));
        for (i, e) in self.episodes.iter().enumerate() {
            s += &format!("[episode {i}]\nplay_order = {}\ncoming_up = {}\nstats = {}\n", e.play_order, e.played_coming_up, join(&e.stats));
            for r in &e.events {
                s += &format!("event = {} {} {} {}\n", r.position, r.score, r.time, r.shown_unlock_anim as u8);
            }
        }
        s += "[championship]\n";
        for (i, row) in self.champ_table.iter().enumerate() {
            s += &format!("player {i} = {}\n", join(row));
        }
        s += &format!("leaderboard = {}\n", self.leaderboard.iter().map(|(a, b)| format!("{a} {b}")).collect::<Vec<_>>().join(" "));
        s += &format!("[stats]\ntotals = {}\nbest = {}\ntutorials = {}\ndlc = {}\ndecals = {}\n", join(&self.totals), join(&self.best), bits(&self.tutorials), bits(&self.dlc), bits(&self.decals));
        s += &format!("[quick play]\nreminders = {}\n", join(&self.quick_race));
        for (k, v) in &self.new_tracks {
            s += &format!("track {k} = {}\n", *v as u8);
        }
        for (k, v) in &self.new_modes {
            s += &format!("mode {k} = {}\n", *v as u8);
        }
        s += "[garage]\n";
        for (i, f) in self.favourites.iter().enumerate() {
            if let Some(f) = f {
                s += &format!("favourite {i} = {f}\n");
            }
        }
        for (k, v) in &self.palettes {
            s += &format!("palette {k} = {v}\n");
        }
        s += "[records]\n";
        for (i, (lh, rs)) in self.records.saved().iter().enumerate().filter(|(_, s)| **s != (0, 0)) {
            s += &format!("slot {i} = {lh:016x} {rs:016x}\n");
        }
        s
    }

    /// Tolerant like `Settings::parse`: unknown or malformed lines are skipped and reported.
    pub fn parse(text: &str) -> (Profile, Vec<String>) {
        let (mut p, mut warn) = (Profile::default(), Vec::new());
        let (mut section, mut ep, mut ev) = (String::new(), 0usize, 0usize);
        for (n, line) in text.lines().enumerate() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
                continue;
            }
            if let Some(h) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
                section = h.to_string();
                ev = 0;
                if let Some(i) = h.strip_prefix("episode ").and_then(|i| i.parse::<usize>().ok()) {
                    ep = i;
                }
                continue;
            }
            let Some((k, v)) = line.split_once('=') else {
                warn.push(format!("line {}: not key = value", n + 1));
                continue;
            };
            let (k, v) = (k.trim(), v.trim());
            let mut ok = true;
            match (section.as_str(), k) {
                ("profile", "format") => {
                    if v.parse() != Ok(FORMAT) {
                        warn.push(format!("profile format {v}, expected {FORMAT}"));
                    }
                }
                ("profile", "name") => p.name = v.to_string(),
                ("profile", "difficulty") => ok = v.parse().map(|x| p.difficulty = x).is_ok(),
                ("profile", "audio_volume") => ok = v.parse().map(|x| p.options.audio_volume = x).is_ok(),
                ("profile", "music_volume") => ok = v.parse().map(|x| p.options.music_volume = x).is_ok(),
                ("profile", "brightness") => ok = v.parse().map(|x| p.options.brightness = x).is_ok(),
                ("profile", "control_variation") => p.options.control_variation = v.to_string(),
                ("profile", "vibration") => p.options.vibration = v == "true",
                ("profile", "split_vertical") => p.options.split_screen_vertically = v == "true",
                ("profile", "gfx_quality") => ok = v.parse().map(|x| p.options.gfx_quality = x).is_ok(),
                ("season", "current_episode") => ok = v.parse().map(|x| p.current_episode = x).is_ok(),
                ("season", "dcb") => fill(&mut p.dcb, &nums::<f32>(v)),
                ("season", "last_positions") => fill(&mut p.last_positions, &nums::<i32>(v)),
                (s, k) if s.starts_with("episode ") => {
                    let Some(e) = p.episodes.get_mut(ep) else {
                        warn.push(format!("line {}: episode {ep} out of range", n + 1));
                        continue;
                    };
                    match k {
                        "play_order" => ok = v.parse().map(|x| e.play_order = x).is_ok(),
                        "coming_up" => e.played_coming_up = v == "true",
                        "stats" => fill(&mut e.stats, &nums::<i32>(v)),
                        "event" => {
                            let t: Vec<&str> = v.split_whitespace().collect();
                            match (t.first().and_then(|x| x.parse().ok()), t.get(1).and_then(|x| x.parse().ok()), t.get(2).and_then(|x| x.parse().ok()), t.get(3)) {
                                (Some(position), Some(score), Some(time), Some(a)) if ev < EVENTS => {
                                    e.events[ev] = EventResult { position, score, time, shown_unlock_anim: *a == "1" };
                                    ev += 1;
                                }
                                _ => ok = false,
                            }
                        }
                        _ => ok = false,
                    }
                }
                ("championship", "leaderboard") => {
                    let v = nums::<i32>(v);
                    p.leaderboard = v.chunks_exact(2).map(|c| (c[0], c[1])).collect();
                }
                ("championship", k) if k.starts_with("player ") => match k[7..].parse::<usize>() {
                    Ok(i) if i < PLAYERS => fill(&mut p.champ_table[i], &nums::<i16>(v)),
                    _ => ok = false,
                },
                ("stats", "totals") => fill(&mut p.totals, &nums::<i32>(v)),
                ("stats", "best") => fill(&mut p.best, &nums::<i32>(v)),
                ("stats", "tutorials") => fill(&mut p.tutorials, &flags(v)),
                ("stats", "dlc") => fill(&mut p.dlc, &flags(v)),
                ("stats", "decals") => fill(&mut p.decals, &flags(v)),
                ("quick play", "reminders") => fill(&mut p.quick_race, &nums::<i32>(v)),
                ("quick play", k) => match k.split_once(' ') {
                    Some(("track", t)) => {
                        p.new_tracks.insert(t.to_string(), v == "1");
                    }
                    Some(("mode", m)) => {
                        p.new_modes.insert(m.to_string(), v == "1");
                    }
                    _ => ok = false,
                },
                ("garage", k) => match k.split_once(' ') {
                    Some(("favourite", i)) => match i.parse::<usize>() {
                        Ok(i) if i < 3 => p.favourites[i] = Some(v.to_string()),
                        _ => ok = false,
                    },
                    Some(("palette", c)) => ok = v.parse().map(|x| {
                        p.palettes.insert(c.to_string(), x);
                    }).is_ok(),
                    _ => ok = false,
                },
                ("records", k) => match (k.strip_prefix("slot ").and_then(|i| i.parse::<usize>().ok()), v.split_once(' ')) {
                    (Some(i), Some((a, b))) if i < SLOTS => match (u64::from_str_radix(a, 16), u64::from_str_radix(b.trim(), 16)) {
                        (Ok(a), Ok(b)) => p.records.slots[i] = (a, b),
                        _ => ok = false,
                    },
                    _ => ok = false,
                },
                _ => ok = false,
            }
            if !ok {
                warn.push(format!("line {}: ignored `{line}`", n + 1));
            }
        }
        (p, warn)
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_tile_is_gold_for_a_first_place_and_new_before_any_finish() {
        let r = |position| EventResult { position, ..EventResult::default() };
        assert_eq!([r(0).tile(false), r(-1).tile(false), r(3).tile(false), r(0).tile(true)], [Tile::Gold, Tile::New, Tile::Unlocked, Tile::Locked]);
    }

    use super::*;

    #[test]
    fn text_round_trips_every_field() {
        let mut p = Profile::named("Jan");
        p.difficulty = 2;
        p.options.audio_volume = 0.3;
        p.dcb = [0.55, 0.5, 0.25, 0.75];
        p.episodes[3].play_order = 1;
        p.episodes[3].played_coming_up = true;
        p.episodes[3].stats[6] = 21;
        p.episodes[3].events[5] = EventResult { position: 1, score: 1234, time: 98.5, shown_unlock_anim: true };
        p.champ_table[0][3] = 7;
        p.leaderboard[0] = (0, 7);
        p.totals[24] = 99;
        p.best[0] = 5;
        p.tutorials[7] = true;
        p.dlc[15] = true;
        p.decals[99] = true;
        p.new_tracks.insert("DowntownA".into(), true);
        p.new_modes.insert("QuickRace".into(), false);
        p.quick_race[14] = 3;
        p.favourites[1] = Some("truck_03".into());
        p.palettes.insert("musclecar_01".into(), 4);
        p.records.slots[0] = (0x51F0_EA61, 99_991_000);
        p.records.slots[99] = (0x7 << 32 | 0x1234, u64::MAX);
        let (q, warn) = Profile::parse(&p.to_text());
        assert!(warn.is_empty(), "{warn:?}");
        assert_eq!(q, p);
    }

    #[test]
    fn broken_lines_are_reported_not_fatal() {
        let (p, warn) = Profile::parse("[profile]\nname = A\ndifficulty = x\nnonsense\n[episode 99]\nplay_order = 1\n[bogus]\nk = v\n");
        assert_eq!(p.name, "A");
        assert_eq!(p.difficulty, 1);
        assert_eq!(warn.len(), 4, "{warn:?}");
    }
}
