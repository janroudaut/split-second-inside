//! The career data files (docs/49 section 5): `ui/logic/season.xml`, `ui/logic/trackfiltration.xml`, `ui/logic/seasondcbinfo.params`.
//! The XML is read as the exe reads it: attributes only, the comments are the designers' notes and are stale.

/// Attributes of a tag, in order: `Name="v"`; blanks around `=` are accepted (`Credits ="100"` occurs).
fn attrs(tag: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let b = tag.as_bytes();
    let mut i = tag.find(char::is_whitespace).unwrap_or(tag.len());
    while i < b.len() {
        while i < b.len() && !(b[i].is_ascii_alphanumeric() || b[i] == b'_') {
            i += 1;
        }
        let k = i;
        while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == b'_') {
            i += 1;
        }
        let key = &tag[k..i];
        while i < b.len() && b[i].is_ascii_whitespace() {
            i += 1;
        }
        if key.is_empty() || b.get(i) != Some(&b'=') {
            continue;
        }
        i += 1;
        while i < b.len() && b[i].is_ascii_whitespace() {
            i += 1;
        }
        if b.get(i) != Some(&b'"') {
            continue;
        }
        let v = i + 1;
        let Some(len) = tag[v..].find('"') else { break };
        out.push((key.to_string(), tag[v..v + len].to_string()));
        i = v + len + 1;
    }
    out
}

type Attrs = Vec<(String, String)>;

/// `(name, attributes, closing, self_closing)` of every tag; comments and declarations are skipped.
fn tags(xml: &str) -> Vec<(String, Attrs, bool, bool)> {
    let mut out = Vec::new();
    let mut rest = xml;
    while let Some(p) = rest.find('<') {
        rest = &rest[p..];
        if let Some(r) = rest.strip_prefix("<!--") {
            rest = r.split_once("-->").map_or("", |x| x.1);
            continue;
        }
        let Some(e) = rest.find('>') else { break };
        let inner = &rest[1..e];
        rest = &rest[e + 1..];
        if inner.starts_with('?') || inner.starts_with('!') {
            continue;
        }
        let closing = inner.starts_with('/');
        let body = inner.trim_start_matches('/').trim_end_matches('/');
        let name = body.split_whitespace().next().unwrap_or("").to_string();
        out.push((name, attrs(body), closing, inner.ends_with('/')));
    }
    out
}

fn get<'a>(a: &'a [(String, String)], k: &str) -> Option<&'a str> {
    a.iter().find(|(n, _)| n == k).map(|(_, v)| v.as_str())
}

fn int(a: &[(String, String)], k: &str) -> i32 {
    get(a, k).and_then(|v| v.trim().parse().ok()).unwrap_or(0)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EventKind {
    Qualifier,
    Extra,
    Championship,
}

/// `UnlockCriteria Type=...`: the exe's table has nine types; the data uses two.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Criterion {
    /// Total credits at least the threshold of the episode's play order.
    Credits,
    /// A per-episode counter (`Episode` node: index in [`crate::leaf::STATS`], 0..7) at least `needed`.
    Stat { stat: usize, needed: i32 },
    /// A type this port does not know: never satisfied.
    Other(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Event {
    pub kind: EventKind,
    pub game_mode: String,
    pub track: String,
    pub sub_track: String,
    pub variation: u32,
    pub light_rig: String,
    pub criteria: Vec<Criterion>,
    pub fixed_car: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Episode {
    pub number: u32,
    pub events: Vec<Event>,
}

/// A car that unlocks at thresholds: basic cars on credits; elite cars on credits, championship points and finished episodes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CarUnlock {
    pub car: String,
    pub credits: i32,
    pub points: i32,
    pub episodes: i32,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Season {
    pub episodes: Vec<Episode>,
    pub initial_cars: Vec<String>,
    pub basic_cars: Vec<CarUnlock>,
    pub elite_cars: Vec<CarUnlock>,
    pub dlc_cars: Vec<String>,
    /// Credits needed to unlock the championship event of the Nth episode played.
    pub thresholds: Vec<i32>,
    /// Credits for finishing an event, indexed by 0-based position.
    pub credit_rewards: Vec<i32>,
    /// Championship points, indexed by 0-based position.
    pub point_rewards: Vec<i32>,
}

impl Season {
    /// Subtrack letter and `LightRigName` of event `(episode, event)`: what the exe hands to the environment loader (docs/40 section 3.1).
    pub fn rig_request(&self, (episode, event): (usize, usize)) -> Option<(char, &str)> {
        let ev = self.episodes.get(episode)?.events.get(event)?;
        Some((ev.sub_track.chars().next().unwrap_or('A'), ev.light_rig.as_str()))
    }

    pub fn parse(xml: &str) -> Season {
        let mut s = Season::default();
        let mut ctx: Vec<String> = Vec::new();
        for (name, a, closing, selfc) in tags(xml) {
            if closing {
                ctx.pop();
                continue;
            }
            let parent = ctx.last().map(String::as_str).unwrap_or("");
            match (name.as_str(), parent) {
                ("Episode", _) => s.episodes.push(Episode { number: int(&a, "Number") as u32, events: Vec::new() }),
                ("Event", "Episode") => {
                    let kind = match get(&a, "Type") {
                        Some("Extra") => EventKind::Extra,
                        Some("Championship") => EventKind::Championship,
                        _ => EventKind::Qualifier,
                    };
                    let t = |k: &str| get(&a, k).unwrap_or("").to_string();
                    let ev = Event { kind, game_mode: t("GameMode"), track: t("Track"), sub_track: t("SubTrack"), variation: int(&a, "Variation") as u32, light_rig: t("LightRigName"), criteria: Vec::new(), fixed_car: None };
                    if let Some(e) = s.episodes.last_mut() {
                        e.events.push(ev);
                    }
                }
                ("UnlockCriteria", "Event") => {
                    let c = match get(&a, "Type").unwrap_or("") {
                        "Credits" => Criterion::Credits,
                        t => match crate::leaf::STATS[..7].iter().position(|n| *n == t || n.trim_end_matches("Triggered") == t) {
                            Some(stat) => Criterion::Stat { stat, needed: int(&a, "Data") },
                            None => Criterion::Other(t.to_string()),
                        },
                    };
                    if let Some(e) = s.episodes.last_mut().and_then(|e| e.events.last_mut()) {
                        e.criteria.push(c);
                    }
                }
                ("FixedCar", "Event") => {
                    let car = get(&a, "name").or_else(|| get(&a, "Name")).map(str::to_string);
                    if let Some(e) = s.episodes.last_mut().and_then(|e| e.events.last_mut()) {
                        e.fixed_car = car;
                    }
                }
                ("Car", "InitialCars") => s.initial_cars.extend(get(&a, "Name").map(str::to_string)),
                ("Car", "UnlockableBasicCars") => s.basic_cars.push(CarUnlock { car: get(&a, "Name").unwrap_or("").into(), credits: int(&a, "Credits"), points: 0, episodes: 0 }),
                ("Car", "UnlockableEliteCars") => s.elite_cars.push(CarUnlock { car: get(&a, "Name").unwrap_or("").into(), credits: int(&a, "Credits"), points: int(&a, "ChampionshipPoints"), episodes: int(&a, "NumEpisodesThatMustBeFinished") }),
                ("Car", "UnlockableDLCCars") => s.dlc_cars.extend(get(&a, "Name").map(str::to_string)),
                ("Threshold", "ChampionshipUnlockThresholds") => s.thresholds.push(int(&a, "Credits")),
                ("Reward", "EventCreditRewards") => s.credit_rewards.push(int(&a, "Points")),
                ("Reward", "ChampionshipPointRewards") => s.point_rewards.push(int(&a, "Points")),
                _ => {}
            }
            if !selfc {
                ctx.push(name);
            }
        }
        s
    }
}

/// Vehicle ids of `vehicles/vehicledatabase.xml` in `CarSelectOrder`, as written (the save hashes them with their case).
pub fn car_ids(xml: &str) -> Vec<String> {
    let mut v: Vec<(i32, String)> = tags(xml).into_iter().filter(|t| t.0 == "Car" && !t.2).filter_map(|t| Some((int(&t.1, "CarSelectOrder").max(0), get(&t.1, "ID")?.to_string()))).collect();
    v.sort_by_key(|c| c.0);
    v.into_iter().map(|c| c.1).collect()
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GameMode {
    pub name: String,
    pub split_screen: Option<String>,
    pub multiplayer: Option<String>,
    pub tracks: Vec<(String, String)>,
}

/// What the quick-play screen offers: modes per play mode, tracks per mode.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Catalog {
    pub single_player: Vec<String>,
    pub multi_player: Vec<String>,
    pub split_screen: Vec<String>,
    pub modes: Vec<GameMode>,
}

impl Catalog {
    pub fn parse(xml: &str) -> Catalog {
        let (mut c, mut play) = (Catalog::default(), String::new());
        for (name, a, closing, _) in tags(xml) {
            if closing {
                continue;
            }
            match name.as_str() {
                "PlayMode" => play = get(&a, "Name").unwrap_or("").to_string(),
                "PlayableGameMode" => {
                    let m = get(&a, "Name").unwrap_or("").to_string();
                    match play.as_str() {
                        "SinglePlayer" => c.single_player.push(m),
                        "MultiPlayer" => c.multi_player.push(m),
                        "SplitScreen" => c.split_screen.push(m),
                        _ => {}
                    }
                }
                "GameMode" => c.modes.push(GameMode { name: get(&a, "Name").unwrap_or("").into(), split_screen: get(&a, "SplitScreenName").map(str::to_string), multiplayer: get(&a, "MultiplayerName").map(str::to_string), tracks: Vec::new() }),
                "Track" => {
                    if let Some(m) = c.modes.last_mut() {
                        m.tracks.push((get(&a, "Name").unwrap_or("").into(), get(&a, "SubTrack").unwrap_or("").into()));
                    }
                }
                _ => {}
            }
        }
        c
    }

    pub fn mode(&self, name: &str) -> Option<&GameMode> {
        self.modes.iter().find(|m| m.name.eq_ignore_ascii_case(name))
    }
}

/// `seasondcbinfo.params`: the AI skill target per episode and the minimum vehicle skill per episode.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DcbInfo {
    pub per_episode: Vec<f32>,
    pub min_vehicle_skill: Vec<f32>,
}

impl DcbInfo {
    pub fn parse(text: &str) -> DcbInfo {
        let mut d = DcbInfo::default();
        let mut section = 0;
        for l in text.lines() {
            let l = l.trim();
            if l.starts_with('/') {
                section = if l.contains("DCB Values per Episode") { 1 } else if l.contains("Min Vehicle Skill") { 2 } else { 0 };
            } else if l.starts_with('\'')
                && let Some(v) = l.split_once(" = ").and_then(|(_, r)| r.split_whitespace().next()).and_then(|v| v.parse::<f32>().ok())
            {
                match section {
                    1 => d.per_episode.push(v),
                    2 => d.min_vehicle_skill.push(v),
                    _ => {}
                }
            }
        }
        d
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const XML: &str = r#"<Root FileVersion="1.0"><!-- <Car Name="Ghost"/> -->
<InitialCars><Car Name="Musclecar_01"/><Car Name="Truck_03"/></InitialCars>
<UnlockableBasicCars><Car Name="Musclecar_03" Credits ="100"/></UnlockableBasicCars>
<UnlockableEliteCars><Car Name="Unique_02" Credits ="0" ChampionshipPoints="36" NumEpisodesThatMustBeFinished="6"/></UnlockableEliteCars>
<ChampionshipUnlockThresholds><Threshold Credits = "150"/><Threshold Credits = "335"/></ChampionshipUnlockThresholds>
<EventCreditRewards><Reward Position="1" Points="50"/><Reward Position="2" Points="40"/></EventCreditRewards>
<ChampionshipPointRewards><Reward Position="1" Points="8"/></ChampionshipPointRewards>
<Episode Number="1">
<Event Type="Qualifier" GameMode="QuickRace" Track="Downtown" SubTrack="A" Variation="1" LightRigName="midday"/>
<Event Type="Extra" GameMode="TimeTrial" Track="docks" SubTrack="B" Variation="1" LightRigName="sunrise">
  <UnlockCriteria Type="RivalsWrecked" Data="20"/><FixedCar name="Musclecar_08" /></Event>
<Event Type="Championship" GameMode="ChampRace" Track="Downtown" SubTrack="C" Variation="1" LightRigName="x"><UnlockCriteria Type="Credits"/></Event>
</Episode></Root>"#;

    #[test]
    fn season_is_read_from_attributes_and_ignores_comments() {
        let s = Season::parse(XML);
        assert_eq!(s.initial_cars, ["Musclecar_01", "Truck_03"]);
        assert_eq!(s.basic_cars[0], CarUnlock { car: "Musclecar_03".into(), credits: 100, points: 0, episodes: 0 });
        assert_eq!(s.elite_cars[0].points, 36);
        assert_eq!((s.thresholds.clone(), s.credit_rewards.clone(), s.point_rewards.clone()), (vec![150, 335], vec![50, 40], vec![8]));
        let e = &s.episodes[0];
        assert_eq!(e.events.len(), 3);
        assert_eq!(e.events[1].criteria, [Criterion::Stat { stat: 6, needed: 20 }]);
        assert_eq!(e.events[1].fixed_car.as_deref(), Some("Musclecar_08"));
        assert_eq!(e.events[2].kind, EventKind::Championship);
        assert_eq!(e.events[2].criteria, [Criterion::Credits]);
    }

    #[test]
    fn catalog_lists_modes_and_tracks() {
        let c = Catalog::parse(r#"<PlayModes><PlayMode Name="SinglePlayer"><PlayableGameMode Name="QuickRace"/></PlayMode></PlayModes>
<GameModes><GameMode Name="QuickRace"><Tracks><Track Name="Downtown" SubTrack="A"/><Track Name="docks" SubTrack="B"/></Tracks></GameMode>
<GameMode Name="Nemesis" SplitScreenName="NemesisSplitScreen" MultiplayerName="NemesisMulti"><Tracks><Track Name="nem_storm" SubTrack="A"/></Tracks></GameMode></GameModes>"#);
        assert_eq!(c.single_player, ["QuickRace"]);
        assert_eq!(c.mode("quickrace").unwrap().tracks, [("Downtown".into(), "A".into()), ("docks".into(), "B".into())]);
        assert_eq!(c.mode("Nemesis").unwrap().multiplayer.as_deref(), Some("NemesisMulti"));
    }

    #[test]
    fn car_ids_follow_the_select_order() {
        assert_eq!(car_ids(r#"<Root><Car ID="B" CarSelectOrder="9"/><Car ID="A" CarSelectOrder="1"/></Root>"#), ["A", "B"]);
    }

    #[test]
    fn dcb_values_follow_the_sections() {
        let d = DcbInfo::parse("/Season/DCB Info/DCB Values per Episode:\n\t'000;Episode 0' = 0.55 (0.0, 1.0);\n\n/Season/DCB Info/Min Vehicle Skill:\n\t'000;Episode 1' = 0.2 (0.0, 1.0);\n");
        assert_eq!((d.per_episode, d.min_vehicle_skill), (vec![0.55], vec![0.2]));
    }
}
