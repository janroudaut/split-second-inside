//! Trigger evaluation: car against the trigger phantoms of the `hkPPs` file, then the flags of the `.triggers` record (docs/46 section 6).
//!
//! The exe feeds enter/leave events of Havok phantoms (`0x544430` -> `0x79c450`) and evaluates candidates in `0x545c00`; the comparison
//! sequence of the flags and the energy cost are not traced there, the rules below are the reading of the names ([inf]).
use crate::library::Library;
use crate::runner::{Event, Runner};
use ss_level::triggers::Trigger;

#[derive(Debug, Clone, PartialEq)]
pub struct Phantom {
    pub trigger: usize,
    pub center: [f32; 3],
    /// Axes of the box in world space (`rotation[i]` is local axis i).
    pub axes: [[f32; 3]; 3],
    pub half: [f32; 3],
}

impl Phantom {
    pub fn contains(&self, p: [f32; 3]) -> bool {
        let d = [p[0] - self.center[0], p[1] - self.center[1], p[2] - self.center[2]];
        (0..3).all(|i| (d[0] * self.axes[i][0] + d[1] * self.axes[i][1] + d[2] * self.axes[i][2]).abs() <= self.half[i])
    }
}

/// Who is driving past a trigger.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Vehicle {
    pub position: [f32; 3],
    /// Unit forward vector; the exe tests a point 0.75 m ahead of a moving car (`0x545c00`, constant `0xba1058`).
    pub forward: [f32; 3],
    pub speed: f32,
    pub player: bool,
    pub last_lap: bool,
    /// Power bars of the driver (a level 2 powerplay needs 2, a level 1 needs 1).
    pub power: u32,
    /// The trigger button is held.
    pub button: bool,
}

pub const LEAD: f32 = 0.75;

#[derive(Debug, Clone, PartialEq)]
pub struct Fired {
    pub trigger: usize,
    pub def: usize,
    pub instance: usize,
}

pub struct Triggers {
    pub phantoms: Vec<Phantom>,
    pub enabled: Vec<bool>,
    used: Vec<bool>,
    def_of: Vec<Option<usize>>,
}

impl Triggers {
    pub fn new(lib: &Library) -> Triggers {
        let by_id: std::collections::HashMap<&str, usize> = lib.triggers.iter().enumerate().map(|(i, t)| (t.id.as_str(), i)).collect();
        let phantoms = lib
            .parts
            .triggers
            .iter()
            .filter_map(|t| {
                let (&trigger, b) = (by_id.get(t.event_name.as_str())?, t.body.as_ref()?);
                Some(Phantom { trigger, center: b.position, axes: b.rotation, half: b.box_half_extents? })
            })
            .collect();
        let def_of = lib.triggers.iter().map(|t| lib.defs.iter().position(|d| d.id_crc == t.powerplay_id_crc)).collect();
        Triggers { phantoms, enabled: lib.triggers.iter().map(|t| t.enabled).collect(), used: vec![false; lib.triggers.len()], def_of }
    }

    fn allowed(&self, lib: &Library, i: usize, v: &Vehicle) -> bool {
        let (t, Some(d)) = (&lib.triggers[i], self.def_of[i]) else { return false };
        let def = &lib.defs[d];
        let owner_ok = !(t.enable_for_owning_player || t.enable_for_opponents) || if v.player { t.enable_for_owning_player } else { t.enable_for_opponents };
        let power_ok = t.auto_trigger || v.power >= def.power_level.max(0) as u32;
        let go = t.auto_trigger || v.button;
        self.enabled[i] && !(t.not_active_on_last_lap && v.last_lap) && owner_ok && power_ok && go && (def.repeatable || !self.used[i])
    }

    /// Tests the vehicle against every phantom and starts the powerplays it fires.
    pub fn evaluate(&mut self, lib: &Library, runner: &mut Runner, v: &Vehicle) -> Vec<Fired> {
        let p = if v.speed != 0.0 { [v.position[0] + LEAD * v.forward[0], v.position[1] + LEAD * v.forward[1], v.position[2] + LEAD * v.forward[2]] } else { v.position };
        let mut fired = Vec::new();
        for k in 0..self.phantoms.len() {
            let i = self.phantoms[k].trigger;
            if !self.phantoms[k].contains(p) || !self.allowed(lib, i, v) {
                continue;
            }
            let (Some(d), t) = (self.def_of[i], &lib.triggers[i]) else { continue };
            let only: Vec<u32> = t.timelines.iter().map(|x| x.id_crc).collect();
            if let Some(instance) = runner.start(d, &only) {
                self.used[i] = true;
                fired.push(Fired { trigger: i, def: d, instance });
            }
        }
        fired
    }

    /// `EnableTrigger` / `DisableTrigger` events of the timelines (parameter `Trigger` = CRC of the trigger id; `0xFFFFFFFF` is the trigger that ran the timeline).
    pub fn apply(&mut self, lib: &Library, e: &Event, current: Option<usize>) {
        let Event::Script { name, params, .. } = e else { return };
        let on = match name.as_str() {
            "EnableTrigger" => true,
            "DisableTrigger" => false,
            _ => return,
        };
        let crc = params.iter().find(|p| p.0 == "Trigger").and_then(|p| u32::from_str_radix(p.1.trim_start_matches("0x"), 16).ok());
        let target = match crc {
            Some(0xffff_ffff) | None => current,
            Some(c) => lib.triggers.iter().position(|t: &Trigger| t.id_crc == c),
        };
        if let Some(i) = target {
            self.enabled[i] = on;
        }
    }
}
