//! Named drivers (`GameLogic/AIDriversDatabase/AIDriversDatabase.params`): 28 championship rivals and 92 generic drivers.
//!
//! ```text
//! /AIDriversDatabase/<Set>/<AI_Driver_No_NN>:             DriverSkill (0.2, 0.4, 0.6 or 0.8), Name
//! /AIDriversDatabase/<Set>/<AI_Driver_No_NN>/VehicleDesc: Vehicle Name, Color Red/Green/Blue/Alpha, Number,
//!                                                         19 x "Level for Achievement NN" (all 0 in the shipped file)
//! ```
//! `DriverSkill` has no reader in the vehicle assignment `0x517e90`: it keys on the `PlayerSkillLevel` of the driver's vehicle ([`pick`]).

use crate::params::{self, Group, Value};
use crate::planner::Rng;

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Driver {
    pub set: String,
    pub id: String,
    pub name: String,
    pub skill: f32,
    pub vehicle: String,
    pub color: [f32; 4],
    pub number: i32,
    pub achievement_levels: Vec<i32>,
}

pub fn parse(text: &str) -> Vec<Driver> {
    let p = params::parse(text);
    let mut out: Vec<Driver> = Vec::new();
    let slot = |out: &mut Vec<Driver>, set: &str, id: &str| -> usize {
        if let Some(i) = out.iter().position(|d| d.set == set && d.id == id) {
            return i;
        }
        out.push(Driver { set: set.into(), id: id.into(), ..Driver::default() });
        out.len() - 1
    };
    for g in &p.groups {
        let parts: Vec<&str> = g.path.trim_start_matches('/').split('/').collect();
        match parts.as_slice() {
            ["AIDriversDatabase", set, id] => {
                let i = slot(&mut out, set, id);
                out[i].skill = g.float("DriverSkill").unwrap_or(0.0);
                if let Some(Value::Str(n)) = g.get("Name") {
                    out[i].name = n.clone();
                }
            }
            ["AIDriversDatabase", set, id, "VehicleDesc"] => {
                let i = slot(&mut out, set, id);
                fill_vehicle(&mut out[i], g);
            }
            _ => {}
        }
    }
    out
}

fn fill_vehicle(d: &mut Driver, g: &Group) {
    if let Some(Value::Str(v)) = g.get("Vehicle Name") {
        d.vehicle = v.clone();
    }
    for (k, n) in ["Color Red", "Color Green", "Color Blue", "Color Alpha"].iter().enumerate() {
        d.color[k] = g.float(n).unwrap_or(0.0);
    }
    if let Some(Value::Int(n)) = g.get("Number") {
        d.number = *n as i32;
    }
    d.achievement_levels = g
        .entries
        .iter()
        .filter(|e| e.name.starts_with("Level for Achievement"))
        .filter_map(|e| if let Value::Int(n) = e.value { Some(n as i32) } else { None })
        .collect();
}

/// Drivers a race setup takes from a database (`0x517280`, `0x5170a0`: eight).
pub const MAX_PICKS: usize = 8;
/// `0xbac270`: a generic driver is a candidate when its vehicle's skill level is within this of the target.
const GENERIC_WINDOW: f32 = 0.15;
/// `VehicleSelection/Multiply factor to player DCB to get ideal range` (`0xd16de4`) and `Additive factor ...` (`0xd16dec`), registered by `0xb662d0`.
const IDEAL_MULTIPLY: f32 = 0.25;
const IDEAL_ADD: f32 = 0.01;
/// `0xbc07b0`, `0xbc07ac`: a championship rival is a candidate when `level - target` is strictly between these.
const RIVAL_BELOW: f32 = -0.19;
const RIVAL_ABOVE: f32 = 0.01;
/// Seed of the generic pick in the branch the exe takes when the setup byte `+0x9b2` is set (`0x517280`: `mov edi, 0x29a`); the other branches read the clock
/// (`GetTickCount`, `0xb9b168`) or the session's.
pub const GENERIC_SEED: u32 = 0x29a;

fn number(id: &str) -> u32 {
    id.rsplit('_').next().and_then(|n| n.parse().ok()).unwrap_or(0)
}

/// The drivers `AssignAIVehicles` (`0x517e90`) hands to the AI slots, as indices into `db`, in slot order (at most [`MAX_PICKS`]).
///
/// `level_of` is the `PlayerSkillLevel` of a vehicle name (`0x516d90`, `+0x19c` of its vehicle record; 0 for an unknown name). `target` is the larger of the player's
/// vehicle level and the episode's `Min Vehicle Skill` (`0x517fa0`); `offset` is the DCB term (`0x517fe2` ff.). A driver counts when it has a name and a vehicle.
/// - `champion`: the rivals (`ChampRace.params`, `FinalChampRace.params`; `0x5170a0`) whose vehicle level is within (-0.19, 0.01) of the target; the draw starts from the
///   engine's default seed, whatever `seed` is.
/// - otherwise the generic drivers (`0x517280`) within 0.15 of the target, those inside `[ideal - 0.15, ideal]` first, `ideal = 0.25 * offset + 0.01 + target`.
///
/// Each pick is `index(n)` of the engine's generator (`0x576500`) over what is left, removed from it; the database is read in the order of the driver numbers.
pub fn pick(db: &[Driver], level_of: &dyn Fn(&str) -> f32, champion: bool, target: f32, offset: f32, seed: u32) -> Vec<usize> {
    let mut order: Vec<usize> = (0..db.len()).filter(|&i| (db[i].set == "ChampionshipDrivers") == champion && !db[i].name.is_empty() && !db[i].vehicle.is_empty()).collect();
    order.sort_by_key(|&i| number(&db[i].id));
    let (mut first, mut rest) = (Vec::new(), Vec::new());
    if champion {
        rest = order.into_iter().filter(|&i| {
            let d = level_of(&db[i].vehicle) - target;
            RIVAL_BELOW < d && d < RIVAL_ABOVE
        }).collect();
    } else {
        let hi = IDEAL_MULTIPLY * offset + IDEAL_ADD + target;
        let lo = hi - GENERIC_WINDOW;
        for i in order {
            let s = level_of(&db[i].vehicle);
            if (s - target).abs() < GENERIC_WINDOW {
                if s < lo || hi < s { rest.push(i) } else { first.push(i) }
            }
        }
    }
    let mut rng = Rng { state: if champion { Rng::default().state } else { seed }, ..Rng::default() };
    let mut out = Vec::new();
    while out.len() < MAX_PICKS {
        let pool = if first.is_empty() { &mut rest } else { &mut first };
        if pool.is_empty() {
            break;
        }
        let k = rng.index(pool.len());
        out.push(pool.remove(k));
    }
    out
}

#[cfg(test)]
mod pick_tests {
    use super::*;

    fn driver(set: &str, n: u32, vehicle: &str) -> Driver {
        Driver { set: set.into(), id: format!("AI_Driver_No_{n:02}"), name: format!("D{n}"), vehicle: vehicle.into(), ..Driver::default() }
    }

    fn level(v: &str) -> f32 {
        match v { "A" => 0.2, "B" => 0.4, "C" => 0.6, "D" => 0.8, _ => 0.0 }
    }

    fn db() -> Vec<Driver> {
        let mut d = Vec::new();
        for (n, v) in ["A", "B", "B", "C", "C", "C", "D", "D", "B", "C", "A", "C"].iter().enumerate() {
            d.push(driver("GenericDrivers", n as u32 + 1, v));
        }
        for (n, v) in ["A", "B", "C", "D"].iter().enumerate() {
            d.push(driver("ChampionshipDrivers", n as u32 + 1, v));
        }
        d
    }

    #[test]
    fn generic_picks_stay_in_the_window_and_the_ideal_range_goes_first() {
        let d = db();
        // target 0.5, offset 0: window (0.35, 0.65) holds levels 0.4 and 0.6; ideal range [0.36, 0.51] holds 0.4 only: the B drivers lead.
        let p = pick(&d, &level, false, 0.5, 0.0, GENERIC_SEED);
        assert_eq!(p.len(), 8);
        assert!(p.iter().all(|&i| matches!(d[i].vehicle.as_str(), "B" | "C")));
        let b = d.iter().filter(|x| x.set == "GenericDrivers" && x.vehicle == "B").count();
        assert!(p[..b].iter().all(|&i| d[i].vehicle == "B") && p[b..].iter().all(|&i| d[i].vehicle == "C"));
        assert_eq!(p, pick(&d, &level, false, 0.5, 0.0, GENERIC_SEED), "same seed, same pick");
        assert_ne!(p, pick(&d, &level, false, 0.5, 0.0, 7), "another seed, another order");
    }

    #[test]
    fn no_driver_inside_the_window_gives_no_pick() {
        assert!(pick(&db(), &level, false, 1.5, 0.0, GENERIC_SEED).is_empty());
    }

    #[test]
    fn rivals_sit_just_below_the_target_and_ignore_the_seed() {
        let d = db();
        // target 0.6: levels in (0.41, 0.61) -> C only.
        let p = pick(&d, &level, true, 0.6, 0.0, 1);
        assert_eq!(p.len(), 1);
        assert_eq!(d[p[0]].vehicle, "C");
        assert_eq!(pick(&d, &level, true, 0.6, 0.0, 99), p);
        assert!(pick(&d, &level, true, 0.2, 0.0, 1).iter().all(|&i| d[i].vehicle == "A"));
    }
}
