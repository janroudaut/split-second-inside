//! The `RaceSetup` text files (`gamelogic/gamemodes/<name>.params`, docs/51 section 2): a `Setup` is the flat table of their groups, `Rules` the
//! fields the ported modes read.
use crate::rank::{Key, Order};
use std::collections::HashMap;

/// `RaceSetup/Game Mode/Type`: the enum table at `0xd36a68` (`Race`, `Elimination`, `Time Trial`, `Survival`, `Air Strike`, `Air Revenge`, `Other`), index = value.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Kind {
    Race,
    Elimination,
    TimeTrial,
    Survival,
    AirStrike,
    AirRevenge,
    Other,
}

/// What the port does with a mode (docs/51 section 1): `Partial` is rules ported and tested headless, not yet wired to the menu, HUD and effects.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Playable,
    Partial,
    Absent,
}

impl Kind {
    pub const ALL: [Kind; 7] = [Kind::Race, Kind::Elimination, Kind::TimeTrial, Kind::Survival, Kind::AirStrike, Kind::AirRevenge, Kind::Other];

    pub fn parse(s: &str) -> Option<Kind> {
        Some(match s {
            "Race" => Kind::Race,
            "Elimination" => Kind::Elimination,
            "Time Trial" => Kind::TimeTrial,
            "Survival" => Kind::Survival,
            "Air Strike" => Kind::AirStrike,
            "Air Revenge" => Kind::AirRevenge,
            "Other" => Kind::Other,
            _ => return None,
        })
    }

    pub fn index(self) -> usize {
        Self::ALL.iter().position(|&k| k == self).unwrap_or(0)
    }

    /// Kind of a season `GameMode` name, read from the file `gamelogic/gamemodes/<name>.params` the exe loads for it. The static table is the same
    /// answer for the eight names of the season (checked against the files by `tests/real_data.rs`).
    pub fn of_season_mode(game_mode: &str) -> Option<Kind> {
        Some(match game_mode {
            "QuickRace" | "ChampRace" | "FinalChampRace" => Kind::Race,
            "Elimination" => Kind::Elimination,
            "TimeTrial" => Kind::TimeTrial,
            "Nemesis" => Kind::Survival,
            "HelicopterSurvival" => Kind::AirStrike,
            "HelicopterRevenge" => Kind::AirRevenge,
            _ => return None,
        })
    }

    pub fn status(self) -> Status {
        match self {
            Kind::Race => Status::Playable,
            Kind::Elimination | Kind::TimeTrial | Kind::Survival | Kind::AirStrike | Kind::AirRevenge => Status::Partial,
            _ => Status::Absent,
        }
    }
}

/// Resource path of the setup file of a game mode.
pub fn file_of(game_mode: &str) -> String {
    format!("gamelogic/gamemodes/{}.params", game_mode.to_ascii_lowercase())
}

/// A parsed setup file: `(group, key)` to value, the group without its `/RaceSetup/` prefix, quotes and ranges removed.
#[derive(Clone, Debug, Default)]
pub struct Setup {
    map: HashMap<(String, String), String>,
}

fn value(raw: &str) -> String {
    let v = raw.trim().trim_end_matches(';').trim();
    if let Some(rest) = v.strip_prefix('\'') {
        return rest.split('\'').next().unwrap_or("").to_string();
    }
    v.split(" (").next().unwrap_or(v).trim().to_string()
}

impl Setup {
    pub fn parse(text: &str) -> Setup {
        let mut map = HashMap::new();
        let mut group = String::new();
        for line in text.lines() {
            if let Some(g) = line.strip_prefix('/') {
                let g = g.trim_end().trim_end_matches(':');
                group = g.strip_prefix("RaceSetup/").unwrap_or(g).to_string();
            } else if let Some(rest) = line.strip_prefix('\t') {
                let split = if rest.starts_with('\'') { rest[1..].find("' = ").map(|i| (&rest[..i + 2], &rest[i + 5..])) } else { rest.split_once(" = ") };
                let Some((k, v)) = split else { continue };
                map.insert((group.clone(), k.trim().trim_matches('\'').to_string()), value(v));
            }
        }
        Setup { map }
    }

    pub fn get(&self, group: &str, key: &str) -> Option<&str> {
        self.map.get(&(group.to_string(), key.to_string())).map(String::as_str)
    }

    pub fn flag(&self, group: &str, key: &str) -> bool {
        self.get(group, key) == Some("true")
    }

    pub fn num(&self, group: &str, key: &str) -> Option<f32> {
        self.get(group, key)?.parse().ok()
    }

    /// A `[ a b c ]` value as numbers.
    pub fn list(&self, group: &str, key: &str) -> Vec<f32> {
        self.get(group, key).map(|v| v.trim_matches(|c| c == '[' || c == ']').split_whitespace().filter_map(|x| x.parse().ok()).collect()).unwrap_or_default()
    }

    pub fn len(&self) -> usize {
        self.map.len()
    }

    pub fn is_empty(&self) -> bool {
        self.map.is_empty()
    }

    pub fn kind(&self) -> Option<Kind> {
        Kind::parse(self.get("Game Mode", "Type")?)
    }
}

/// The fields of a setup that the ported modes read.
#[derive(Clone, Debug, PartialEq)]
pub struct Rules {
    pub kind: Kind,
    /// `Override Default Number of Laps` and `Number of Laps`.
    pub laps: Option<u32>,
    pub max_players: u32,
    pub fill_with_dummies: bool,
    pub end_on_laps: bool,
    pub end_on_elimination: bool,
    pub end_on_last_players: bool,
    /// `Num Players To End Race`: the race ends for the rest when at most this many racers have not finished.
    pub players_to_end: u32,
    /// `Wait Time Before Ending Game`; a value of 0 or less finishes at once.
    pub wait_before_end: f32,
    pub keys: Vec<(Key, Order)>,
    pub hardcore_powerplays: bool,
    pub self_firing_powerplays: bool,
    pub triggered_powerplays: bool,
    pub lap_time_goals: bool,
}

impl Rules {
    pub fn from_setup(s: &Setup) -> Option<Rules> {
        let keys = (0..6)
            .filter_map(|i| {
                let g = format!("Logic/Ranking/Ranking {i}");
                let key = Key::parse(s.get(&g, "Rank By")?)?;
                let order = if s.get(&g, "Sort By") == Some("Highest First") { Order::HighestFirst } else { Order::LowestFirst };
                Some((key, order))
            })
            .collect();
        Some(Rules {
            kind: s.kind()?,
            laps: s.flag("Logic/Laps", "Override Default Number of Laps").then(|| s.num("Logic/Laps", "Number of Laps").map_or(3, |n| n as u32)),
            max_players: s.num("Players", "Max players").map_or(8, |n| n as u32),
            fill_with_dummies: s.flag("Players", "Fill remaining slots with dummy players"),
            end_on_laps: s.flag("Logic/EndGame", "End Condition Laps"),
            end_on_elimination: s.flag("Logic/EndGame", "End Condition Elimination"),
            end_on_last_players: s.flag("Logic/EndGame", "End Condition Last x Num Player"),
            players_to_end: s.num("Logic/EndGame", "Num Players To End Race").map_or(1, |n| n as u32),
            wait_before_end: s.num("Logic/EndGame", "Wait Time Before Ending Game").unwrap_or(-1.0),
            keys,
            hardcore_powerplays: s.flag("Logic/SelfFiringPowerPlay", "Use Hardcore Powerplays"),
            self_firing_powerplays: s.flag("Logic/SelfFiringPowerPlay", "Enabled"),
            triggered_powerplays: s.flag("Logic/TriggeredPowerPlay", "Enabled"),
            lap_time_goals: s.flag("LapTimeGoals", "Goals Enabled"),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEXT: &str = "!directory: /RaceSetup\n\n/RaceSetup/Game Mode:\n\tType = Elimination;\n\n/RaceSetup/Logic/Laps:\n\t'Number of Laps' = 8 (1, 2048);\n\t'Override Default Number of Laps' = true;\n\n/RaceSetup/Logic/Ranking/Ranking 0:\n\t'Rank By' = Disqualified;\n\t'Sort By' = 'Lowest First';\n\n/RaceSetup/Logic/Ranking/Ranking 1:\n\t'Rank By' = 'Distance Raced';\n\t'Sort By' = 'Highest First';\n\n/RaceSetup/Logic/Ranking/Ranking 2:\n\t'Rank By' = None;\n";

    #[test]
    fn groups_keys_values_and_ranges_are_read() {
        let s = Setup::parse(TEXT);
        assert_eq!(s.kind(), Some(Kind::Elimination));
        assert_eq!(s.num("Logic/Laps", "Number of Laps"), Some(8.0));
        let r = Rules::from_setup(&s).unwrap();
        assert_eq!(r.laps, Some(8));
        assert_eq!(r.keys, vec![(Key::Disqualified, Order::LowestFirst), (Key::DistanceRaced, Order::HighestFirst)]);
    }

    #[test]
    fn the_enum_index_is_the_table_order() {
        let names = ["Race", "Elimination", "Time Trial", "Survival", "Air Strike", "Air Revenge", "Other"];
        for (i, n) in names.iter().enumerate() {
            assert_eq!(Kind::parse(n).unwrap().index(), i);
        }
    }
}
