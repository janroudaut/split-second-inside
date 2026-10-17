//! Named drivers (`GameLogic/AIDriversDatabase/AIDriversDatabase.params`): 28 championship rivals and 92 generic drivers.
//!
//! ```text
//! /AIDriversDatabase/<Set>/<AI_Driver_No_NN>:             DriverSkill (0.2, 0.4, 0.6 or 0.8), Name
//! /AIDriversDatabase/<Set>/<AI_Driver_No_NN>/VehicleDesc: Vehicle Name, Color Red/Green/Blue/Alpha, Number,
//!                                                         19 x "Level for Achievement NN" (all 0 in the shipped file)
//! ```
//! No consumer of `DriverSkill` was traced in the exe ([?]).

use crate::params::{self, Group, Value};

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
