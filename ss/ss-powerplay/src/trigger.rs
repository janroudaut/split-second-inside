//! Trigger volumes: the phantom boxes of the `hkPPs` file and the `EnableTrigger` / `DisableTrigger` events (docs/46 section 5).
//! What a car in a volume does next is [`crate::decision`].
use crate::library::Library;
use crate::runner::Event;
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

/// A driver as the powerplay system sees it.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Vehicle {
    /// Slot of the driver (the player is a human slot; the exe holds 8).
    pub index: usize,
    pub position: [f32; 3],
    pub player: bool,
    /// Power bar of the driver on the scale of [`crate::decision::COST`].
    pub power: f32,
    /// Level 1 and level 2/3 trigger buttons (`cPowerplayInput` bytes `0xf` and `0x10` of `0x435280`).
    pub l1: bool,
    pub l2: bool,
    /// Speed in m/s (the length of the velocity `0x448fe0` reads at `+0x14` of the driver's component).
    pub speed: f32,
    /// Distance covered in the race, to tell who is ahead (`+0x24` of the driver's race state **[inf]**); `None` when unknown.
    pub progress: Option<f32>,
    /// AI drivers: skill (`[0, 1]`), fraction of the race run and the race being over for the driver (`docs/46` section 5.12).
    pub skill: f32,
    pub race_fraction: f32,
    pub finished: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Fired {
    pub trigger: usize,
    pub def: usize,
    pub instance: usize,
}

pub struct Triggers {
    pub phantoms: Vec<Phantom>,
    pub enabled: Vec<bool>,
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
        Triggers { phantoms, enabled: lib.triggers.iter().map(|t| t.enabled).collect() }
    }

    /// Triggers whose phantom box holds the point.
    pub fn overlapping(&self, p: [f32; 3]) -> std::collections::BTreeSet<usize> {
        self.phantoms.iter().filter(|ph| ph.contains(p)).map(|ph| ph.trigger).collect()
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
