//! Engine sound: a gear table gives the engine speed (RPM) from the car speed, an event maps RPM and load to the
//! pitch and volume of one looped recording.
//!
//! The gear table is the `NormalDriving` setting set of `Audio/Tonic/_CartypeSpecific/*_States.xml`:
//! gear n covers `SpeedLow..SpeedHigh` mph and sweeps `RpmLowEntry..RpmHighExit`. The original steps through
//! the gears with randomised timers (a `Tonic` granular synthesiser, not decoded); here the RPM is a pure
//! function of speed, which is [inf] and loses the gear-change timing.
use crate::event::{Binding, Curve, EventDef, EventInstance, ParamDef, Target};
use crate::mixer::{Mixer, VoiceId, VoiceParams};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Gear {
    pub rpm_low_entry: f32,
    pub rpm_high_exit: f32,
    pub speed_low: f32,
    pub speed_high: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct GearTable {
    pub gears: Vec<Gear>,
    pub idle_rpm: f32,
    pub limiter_rpm: f32,
    /// Maximum RPM change per second (`SettingsBlipRpmSpeed`).
    pub slew_rpm_per_s: f32,
}

impl GearTable {
    /// `get` looks a setting up by name (later files of the bundle override earlier ones).
    pub fn from_settings(get: impl Fn(&str) -> Option<f32>) -> Option<Self> {
        let n = get("SettingGearCount")? as usize;
        let gears = (1..=n)
            .map(|i| {
                Some(Gear {
                    rpm_low_entry: get(&format!("SettingGear_{i}_RpmLowEntry"))?,
                    rpm_high_exit: get(&format!("SettingGear_{i}_RpmHighExit"))?,
                    speed_low: get(&format!("SettingGear_{i}_SpeedLow"))?,
                    speed_high: get(&format!("SettingGear_{i}_SpeedHigh"))?,
                })
            })
            .collect::<Option<Vec<_>>>()?;
        let idle_rpm = gears.first()?.rpm_low_entry;
        Some(GearTable {
            gears,
            idle_rpm,
            limiter_rpm: get("SettingsRevLimiterActivateRpm").unwrap_or(6000.0),
            slew_rpm_per_s: get("SettingsBlipRpmSpeed").unwrap_or(6000.0),
        })
    }

    /// Index of the gear whose speed range holds `mph`; the last gear above its range.
    pub fn gear_for(&self, mph: f32) -> usize {
        self.gears.iter().position(|g| mph < g.speed_high).unwrap_or(self.gears.len() - 1)
    }

    pub fn target_rpm(&self, mph: f32) -> f32 {
        let g = &self.gears[self.gear_for(mph)];
        let t = ((mph - g.speed_low) / (g.speed_high - g.speed_low).max(1e-6)).clamp(0.0, 1.0);
        (g.rpm_low_entry + (g.rpm_high_exit - g.rpm_low_entry) * t).min(self.limiter_rpm)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EngineState {
    pub rpm: f32,
    pub gear: usize,
    pub load: f32,
}

pub struct EngineModel {
    pub table: GearTable,
    pub state: EngineState,
}

impl EngineModel {
    pub fn new(table: GearTable) -> Self {
        let state = EngineState { rpm: table.idle_rpm, gear: 0, load: 0.0 };
        EngineModel { table, state }
    }

    /// Advances by `dt` seconds. The RPM follows its target at the table's slew rate; the load follows the throttle.
    pub fn update(&mut self, speed_mph: f32, throttle: f32, dt: f32) -> EngineState {
        let target = self.table.target_rpm(speed_mph.abs());
        let max = self.table.slew_rpm_per_s * dt;
        self.state.rpm += (target - self.state.rpm).clamp(-max, max);
        self.state.gear = self.table.gear_for(speed_mph.abs());
        self.state.load += (throttle.clamp(0.0, 1.0) - self.state.load) * (1.0 - (-8.0 * dt).exp());
        self.state
    }
}

/// How the recording is played: it was captured at `ref_rpm`, pitch follows RPM linearly inside `[min_pitch, max_pitch]`.
#[derive(Clone, Copy, Debug)]
pub struct EngineVoiceMap {
    pub ref_rpm: f32,
    pub idle_rpm: f32,
    pub max_rpm: f32,
    pub min_pitch: f32,
    pub max_pitch: f32,
    /// Volume at zero load and at full load (multiplied by a 0.6..1 rise over the RPM range).
    pub off_load_gain: f32,
    pub full_load_gain: f32,
}

pub fn engine_event(m: &EngineVoiceMap) -> EventDef {
    let ratio = |rpm: f32| (rpm / m.ref_rpm).clamp(m.min_pitch, m.max_pitch);
    EventDef {
        name: "engine".into(),
        params: vec![
            ParamDef { name: "rpm".into(), min: 0.0, max: m.max_rpm, init: m.idle_rpm },
            ParamDef { name: "load".into(), min: 0.0, max: 1.0, init: 0.0 },
        ],
        bindings: vec![
            Binding { param: 0, target: Target::Pitch, curve: Curve(vec![(m.idle_rpm, ratio(m.idle_rpm)), (m.max_rpm, ratio(m.max_rpm))]) },
            Binding { param: 0, target: Target::Volume, curve: Curve(vec![(m.idle_rpm, 0.6), (m.max_rpm, 1.0)]) },
            Binding { param: 1, target: Target::Volume, curve: Curve(vec![(0.0, m.off_load_gain), (1.0, m.full_load_gain)]) },
        ],
    }
}

/// One looped voice driven by the engine event.
pub struct EngineSound {
    pub model: EngineModel,
    pub event: EventInstance,
    pub voice: VoiceId,
    pub pan: f32,
}

impl EngineSound {
    pub fn new(model: EngineModel, map: &EngineVoiceMap, voice: VoiceId) -> Self {
        EngineSound { model, event: EventInstance::new(engine_event(map)), voice, pan: 0.0 }
    }

    /// Feed from the vehicle state, once per audio block or game tick.
    pub fn update(&mut self, mixer: &mut Mixer, speed_mph: f32, throttle: f32, dt: f32) -> EngineState {
        let s = self.model.update(speed_mph, throttle, dt);
        self.event.set("rpm", s.rpm);
        self.event.set("load", s.load);
        mixer.set(self.voice, VoiceParams { gain: self.event.volume(), pan: self.pan, pitch: self.event.pitch() });
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn table() -> GearTable {
        let g = |lo, hi, sl, sh| Gear { rpm_low_entry: lo, rpm_high_exit: hi, speed_low: sl, speed_high: sh };
        GearTable { gears: vec![g(1000.0, 5950.0, 0.0, 40.0), g(4100.0, 5900.0, 40.0, 80.0)], idle_rpm: 1000.0, limiter_rpm: 6000.0, slew_rpm_per_s: 6000.0 }
    }

    #[test]
    fn rpm_sweeps_and_drops_at_the_shift() {
        let t = table();
        assert_eq!(t.target_rpm(0.0), 1000.0);
        assert!((t.target_rpm(20.0) - 3475.0).abs() < 1e-3);
        assert!(t.target_rpm(39.9) > 5900.0 && (t.target_rpm(40.1) - 4100.0).abs() < 10.0);
        assert_eq!(t.target_rpm(500.0), 5900.0);
    }

    #[test]
    fn slew_limits_the_rpm_rate() {
        let mut m = EngineModel::new(table());
        let s = m.update(40.5, 1.0, 0.1);
        assert!((s.rpm - 1600.0).abs() < 1e-3, "{}", s.rpm);
    }

    #[test]
    fn settings_lookup() {
        let get = |n: &str| match n {
            "SettingGearCount" => Some(1.0),
            "SettingGear_1_RpmLowEntry" => Some(900.0),
            "SettingGear_1_RpmHighExit" => Some(5000.0),
            "SettingGear_1_SpeedLow" => Some(0.0),
            "SettingGear_1_SpeedHigh" => Some(50.0),
            _ => None,
        };
        let t = GearTable::from_settings(get).unwrap();
        assert_eq!((t.idle_rpm, t.limiter_rpm, t.gears.len()), (900.0, 6000.0, 1));
    }
}
