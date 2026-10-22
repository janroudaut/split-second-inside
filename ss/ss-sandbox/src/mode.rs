//! The game mode of a season event applied to the sandbox options (docs/51 section 4): the `Game Mode/Type` of its setup file picks the racers, the laps, the AI
//! difficulty file and, for a Time Trial, the seven generated times.
use crate::ai::AiOptions;
use crate::archives::entry;
use crate::sim::Options;
use ss_assets::ark::ArkSource;
use ss_career::data::DcbInfo;
use ss_career::{Career, Played};
use ss_modes::heli::{revenge_times, StrikeTable};
use ss_modes::setup::{file_of, Setup};
use ss_modes::survival::PlaceTables;
use ss_modes::timetrial::{ai_times, overlay_path, randomness, time_to_beat, Curve};
use ss_modes::{Kind, Rules};

fn setup(resident: &dyn ArkSource, path: &str) -> Option<Setup> {
    entry(resident, path).map(|b| Setup::parse(&String::from_utf8_lossy(&b)))
}

/// `base` with the mode of event `(episode, event)` applied; `base` itself for a quick-play start or an unreadable setup. A plain race gets its seven opponents.
/// `base.ai` is kept as the caller's (a pilot on the player's car stays), only its size and difficulty file follow the mode.
///
/// The races of the game (plain, Elimination, Time Trial) also run the crash machine and the respot of the human (`Options::wrecks`, docs/51 section 6.18); Survival and the
/// helicopter events have their own.
/// The seven drones of a Survival event (`Selection8..14` of `nemesis.params` are `DemolitionTemplate`, whose vehicle is `Musclecar_Drone`).
pub const DRONES: usize = 7;
const DRONE_VEHICLE: &str = "Musclecar_Drone";

pub fn options(resident: &dyn ArkSource, career: Option<&Career>, event: Option<(usize, usize)>, base: Options) -> Options {
    let o = apply(resident, career, event, base);
    let personal_best = career.zip(event).and_then(|(c, event)| c.stored_best(&Played { event: Some(event), track: "", subtrack: 'a', mode: "" }));
    Options { wrecks: o.race && o.survival.is_none() && o.heli.is_none(), personal_best, ..o }
}

fn apply(resident: &dyn ArkSource, career: Option<&Career>, event: Option<(usize, usize)>, base: Options) -> Options {
    let Some((career, (e, v))) = career.zip(event) else { return base };
    let Some(ev) = career.season.episodes.get(e).and_then(|x| x.events.get(v)) else { return base };
    let Some(rules) = setup(resident, &file_of(&ev.game_mode)).and_then(|s| Rules::from_setup(&s)) else { return base };
    match rules.kind {
        Kind::Race => {
            let count = rules.max_players.saturating_sub(1) as usize;
            let ai = base.ai.clone().map_or(AiOptions { count, ..AiOptions::default() }, |a| AiOptions { count, ..a });
            let ai = with_roster(resident, career, e, &ev.game_mode, &base.car, ai);
            Options { ai: Some(ai), race: true, ..base }
        }
        Kind::Elimination => {
            let count = rules.max_players.saturating_sub(1) as usize;
            let file = ss_ai::difficulty::FILES.iter().position(|f| *f == "elimination").unwrap_or(0);
            let ai = base.ai.clone().map_or(AiOptions { count, file, ..AiOptions::default() }, |a| AiOptions { count, file, ..a });
            let ai = with_roster(resident, career, e, &ev.game_mode, &base.car, ai);
            Options { ai: Some(ai), race: true, game_mode: Some(ev.game_mode.clone()), ..base }
        }
        Kind::TimeTrial => {
            let overlay = setup(resident, &overlay_path(&ev.track, &ev.sub_track, ev.variation));
            let times = overlay.as_ref().and_then(|o| {
                let skill = career.profile.dcb[3] + episode_modifier(resident, career, e);
                let mut seed = (e * 16 + v) as u32 ^ 0x5eed_1234;
                let mut rand = move || {
                    seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                    (seed >> 8) as f32 / (1u32 << 24) as f32
                };
                Some(ai_times(time_to_beat(o)?, Curve::from_overlay(o)?.eval(skill), randomness(o)?, &mut rand))
            });
            let ai = base.ai.clone().map(|a| AiOptions { count: 0, ..a });
            Options { ai, race: true, laps: rules.laps.unwrap_or(1), game_mode: Some(ev.game_mode.clone()), time_trial: times, ..base }
        }
        Kind::Survival => {
            let overlay = setup(resident, &overlay_path(&ev.track, &ev.sub_track, ev.variation));
            let Some(tables) = overlay.as_ref().and_then(PlaceTables::from_overlay) else { return base };
            let mut seed = (e * 16 + v) as u32 ^ 0x5eed_5a17;
            let mut rand = move || {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                (seed >> 8) as f32 / (1u32 << 24) as f32
            };
            let ai = AiOptions { count: DRONES, cars: vec![DRONE_VEHICLE.into(); DRONES], rubber_band: false, ..base.ai.clone().unwrap_or_default() };
            Options { ai: Some(ai), race: true, game_mode: Some(ev.game_mode.clone()), survival: Some(tables.generate(e as i32, &mut rand)), ..base }
        }
        Kind::AirStrike | Kind::AirRevenge => {
            let overlay = setup(resident, &overlay_path(&ev.track, &ev.sub_track, ev.variation));
            let mut seed = (e * 16 + v) as u32 ^ 0x5eed_a125;
            let mut rand = move || {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                (seed >> 8) as f32 / (1u32 << 24) as f32
            };
            let results = overlay.as_ref().and_then(|o| match rules.kind {
                Kind::AirStrike => Some(StrikeTable::from_overlay(o)?.generate(rand)),
                _ => revenge_times(o, career.profile.dcb[1] + episode_modifier(resident, career, e), &mut rand),
            });
            let Some(results) = results else { return base };
            let ai = base.ai.clone().map(|a| AiOptions { count: 0, ..a });
            Options { ai, race: true, game_mode: Some(ev.game_mode.clone()), heli: Some(results), ..base }
        }
        _ => base,
    }
}

/// The vehicles of the AI cars of a race (`0x517e90`, docs/44 section 5h): the drivers whose vehicle level is near the larger of the player's vehicle level and the episode's
/// `Min Vehicle Skill` (`[RaceSetup + 0x9ac]`, `0x772ad0`), the championship rivals in `ChampRace` and `FinalChampRace`. Kept as the caller's when `ai.cars` is set.
fn with_roster(resident: &dyn ArkSource, career: &Career, episode: usize, game_mode: &str, human_car: &str, ai: AiOptions) -> AiOptions {
    if !ai.cars.is_empty() {
        return ai;
    }
    let champion = file_of(game_mode).to_ascii_lowercase().ends_with("champrace.params");
    let floor = episode_table(resident, career, episode, |i| &i.min_vehicle_skill);
    let cars = crate::ai_vehicles::roster(resident, champion, human_car, floor, career.profile.dcb[0], ai.count, ss_ai::drivers::GENERIC_SEED);
    AiOptions { cars, ..ai }
}

/// `[RaceSetup + 0x9a4]` (`0x47c340` from the event's getter `0x772ac0`): the `DCB Values per Episode` entry of the episode's play order (`0x7750f0` takes the episode
/// itself when the order is unset or past the twelve), clamped to the last one (`0x772620`).
fn episode_modifier(resident: &dyn ArkSource, career: &Career, episode: usize) -> f32 {
    episode_table(resident, career, episode, |i| &i.per_episode)
}

/// `table` of `seasondcbinfo.params` at the episode's play order (`0x7750f0` and `0x775120` map the episode, `0x772620` and `0x772640` read the table).
fn episode_table(resident: &dyn ArkSource, career: &Career, episode: usize, table: fn(&DcbInfo) -> &Vec<f32>) -> f32 {
    let info = entry(resident, "ui/logic/seasondcbinfo.params").map(|b| DcbInfo::parse(&String::from_utf8_lossy(&b))).unwrap_or_default();
    let order = career.profile.episodes.get(episode).map_or(-1, |e| e.play_order);
    let at = if (0..12).contains(&order) { order as usize } else { episode };
    table(&info).get(at.min(11)).copied().unwrap_or(0.0)
}
