//! The vehicle of each AI car (docs/44 section 5h): `AssignAIVehicles` (`0x517e90`) draws named drivers from `aidriversdatabase.params` by the skill level of their
//! vehicle, and each vehicle runs the physics file its `AIPhysicsFile` names in `vehicles/vehicledatabase.xml`.
use crate::archives::entry;
use ss_assets::ark::ArkSource;
use ss_ai::drivers::{self, Driver};
use ss_driving::car::CarSpec;
use ss_driving::params_text::TextParams;

/// A row of the vehicle database (`0x7faca0` reads the attributes; `PlayerSkillLevel` is `+0x19c` of the record).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Vehicle {
    pub id: String,
    pub ai_physics: String,
    pub skill_level: f32,
}

fn attr(row: &str, name: &str) -> Option<String> {
    row.split(&format!(" {name}=\"")).nth(1)?.split('"').next().map(str::to_owned)
}

pub fn parse_database(xml: &str) -> Vec<Vehicle> {
    xml.lines()
        .filter(|l| l.trim_start().starts_with("<Car "))
        .filter_map(|l| Some(Vehicle { id: attr(l, "ID")?, ai_physics: attr(l, "AIPhysicsFile")?, skill_level: attr(l, "PlayerSkillLevel")?.parse().ok()? }))
        .collect()
}

fn database(resident: &dyn ArkSource) -> Vec<Vehicle> {
    entry(resident, "vehicles/vehicledatabase.xml").map(|b| parse_database(&String::from_utf8_lossy(&b))).unwrap_or_default()
}

fn level_of(db: &[Vehicle], id: &str) -> f32 {
    db.iter().find(|v| v.id.eq_ignore_ascii_case(id)).map_or(0.0, |v| v.skill_level)
}

/// The vehicle ids of the AI slots of a race, in slot order (fewer than `count` when the database holds too few candidates; those slots keep the player's car).
///
/// `champion` is a `ChampRace` or `FinalChampRace` event; `min_vehicle_skill` the episode's `Min Vehicle Skill` and `dcb` the profile's race DCB
/// (`ui/logic/seasondcbinfo.params`, `RaceDCB`); `seed` is `drivers::GENERIC_SEED` when the original's clock seed is not wanted.
pub fn roster(resident: &dyn ArkSource, champion: bool, human_car: &str, min_vehicle_skill: f32, dcb: f32, count: usize, seed: u32) -> Vec<String> {
    let (Some(text), vehicles) = (entry(resident, "gamelogic/aidriversdatabase/aidriversdatabase.params"), database(resident)) else { return Vec::new() };
    let drivers: Vec<Driver> = drivers::parse(&text.iter().map(|&c| c as char).collect::<String>());
    let target = level_of(&vehicles, human_car).max(min_vehicle_skill);
    let picks = drivers::pick(&drivers, &|v| level_of(&vehicles, v), champion, target, dcb, seed);
    picks.into_iter().take(count).map(|i| drivers[i].vehicle.clone()).collect()
}

/// The car spec of the AI physics file of vehicle `id`, and the file's name.
pub fn ai_spec(resident: &dyn ArkSource, id: &str) -> Option<(CarSpec, String)> {
    let v = database(resident).into_iter().find(|v| v.id.eq_ignore_ascii_case(id))?;
    let file = v.ai_physics.to_ascii_lowercase();
    let cfg = entry(resident, &format!("vehicles/handling/configs/{file}.params"))?;
    let params = TextParams::parse(&String::from_utf8_lossy(&cfg))?;
    let rdata = entry(resident, &format!("vehicles/handling/configs/{file}.rdata"));
    Some((CarSpec::from_params(&params, rdata.as_deref()), file))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_row_gives_its_physics_file_and_level() {
        let xml = "<Root>\n <Car ID=\"Musclecar_03\" ModelFile=\"Musclecar_03\" HumanPhysicsFile=\"Musclecar_03\" AIPhysicsFile=\"AIMusclecar_01b\" PlayerSkillLevel=\"0.25\" Region=\"Euro\"/>\n</Root>";
        assert_eq!(parse_database(xml), vec![Vehicle { id: "Musclecar_03".into(), ai_physics: "AIMusclecar_01b".into(), skill_level: 0.25 }]);
        assert_eq!(level_of(&parse_database(xml), "musclecar_03"), 0.25);
        assert_eq!(level_of(&[], "x"), 0.0);
    }
}
