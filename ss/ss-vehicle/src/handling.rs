//! `0x8d1ce0`: the per-wheel handling modifier (`veh+0x7a4 + 4k`), the friction of the surface under the wheel.
//!
//! The surface slot is the first word of the surface-material record of the hit triangle's material type
//! ([`crate::suspension::SURFACE_OF_MATERIAL`]); slot `i` is the settings group named `SURFACE_NAMES[i]` (the registrar `0x8dd3a0`
//! walks the name table `0xd3c258`). The acceleration/slow-down box push (`0x8d1700`, reached when the holder's current-box word `+0x24`
//! is not -1) is [`box_push`]. The word is set by the trigger-volume callbacks `0x8d1810` / `0x8d1870` ([`CurrentBox`]) and the per-wheel
//! surface re-sample `0x8d1b10` ([`resample`], after the world's ray casts against the box volume) runs only while a box is active: with no
//! trigger volumes in the level data the word keeps its constructor value -1.

use crate::settings::HandlingModifiers;

/// `HandlingModifiers/SurfaceMaterials/<name>` in slot order (strings at `0xc1b214..`).
pub const SURFACE_NAMES: [&str; 12] = [
    "HANDLING_TRACK",
    "HANDLING_WETTRACK",
    "HANDLING_CONCRETE",
    "HANDLING_WETCONCRETE",
    "HANDLING_DIRT",
    "HANDLING_SAND",
    "HANDLING_METAL",
    "HANDLING_WET_METAL",
    "HANDLING_COBBLES",
    "HANDLING_WOOD",
    "HANDLING_WATER",
    "HANDLING_NOT_DRIVEABLE",
];

/// Friction of the surface under each grounded wheel, 0 for a wheel in the air.
pub fn modifiers(cfg: &HandlingModifiers, surface: [i32; 4], grounded: [bool; 4]) -> [f32; 4] {
    std::array::from_fn(|k| if grounded[k] { cfg.friction.get(surface[k] as usize).copied().unwrap_or(0.0) } else { 0.0 })
}

/// The holder fields `0x8d1700` reads: `+0x30` the box kind (0 slow-down, otherwise acceleration), `+0x34` the speed limit (mph) the box
/// acts above (slow-down) or below (acceleration), `+0x38` the minimum speed of an acceleration box, `+0x3c` a rate override (0: the tweak).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct BoxState {
    pub kind: i32,
    pub limit_mph: f32,
    pub min_mph: f32,
    pub rate: f32,
}

/// The data of a handling-box trigger the enter callback copies (`obj+8` -> kind, `+0xc` limit, `+0x10` minimum, `+0x14` rate).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct BoxData {
    pub kind: i32,
    pub limit_mph: f32,
    pub min_mph: f32,
    pub rate: f32,
}

/// The holder's current-box word `+0x24` (-1: none) with the copy `0x8d1810` makes when a car enters a box trigger `id` and `0x8d1870`
/// undoes when it leaves that same trigger. A second box entered while one is active is ignored.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CurrentBox {
    pub id: i32,
    pub state: BoxState,
}

impl Default for CurrentBox {
    fn default() -> Self {
        Self { id: -1, state: BoxState::default() }
    }
}

impl CurrentBox {
    pub fn enter(&mut self, id: i32, d: &BoxData) {
        if self.id == -1 {
            self.id = id;
            self.state = BoxState { kind: d.kind, limit_mph: d.limit_mph, min_mph: d.min_mph, rate: d.rate };
        }
    }
    pub fn leave(&mut self, id: i32) {
        if self.id == id {
            self.id = -1;
        }
    }
}

/// `0x8d1b10`, after its ray casts: for each wheel whose ray hit the box volume, the flag `holder+0x14+4k` is 1 and the friction
/// `holder+4+4k` is re-read from the surface slot of the hit material (0 for a wheel in the air); a wheel whose ray missed keeps the value
/// `0x8d1ce0` just wrote and its flag is 0.
pub fn resample(cfg: &HandlingModifiers, hit_material: [Option<u32>; 4], grounded: [bool; 4], friction: &mut [f32; 4]) -> [f32; 4] {
    let mut flags = [0.0; 4];
    for k in 0..4 {
        if let Some(m) = hit_material[k] {
            flags[k] = 1.0;
            let surface = crate::suspension::SURFACE_OF_MATERIAL.get(m as usize).copied().unwrap_or(-1);
            friction[k] = if grounded[k] { cfg.friction.get(surface as usize).copied().unwrap_or(0.0) } else { 0.0 };
        }
    }
    flags
}

/// `0x8d1700(veh, arg, dt)`: a push along the body's forward axis, `-(rate speed)` in a slow-down box (the car is slowed in proportion to
/// its speed) and `rate arg speed` in an acceleration box (`arg` clamped to >= 0), through the force-and-spin routine `0x8bdef0`.
pub fn box_push<B: crate::interface::CarBody>(b: &BoxState, cfg: &HandlingModifiers, speed: f32, arg: f32, dt: f32, body: &mut B) {
    let mph = speed * crate::kinematics::MPH_PER_MPS;
    let mag = if b.kind == 0 {
        if b.limit_mph >= mph {
            return;
        }
        let rate = if b.rate == 0.0 { cfg.deceleration_rate } else { b.rate };
        -0.0 - (rate * mph)
    } else {
        if mph >= b.limit_mph || b.min_mph > mph {
            return;
        }
        let arg = if 0.0 > arg { 0.0 } else { arg };
        let rate = if b.rate == 0.0 { cfg.acceleration_rate } else { b.rate };
        (rate * arg) * mph
    };
    let f = body.rotation_columns()[2];
    body.force_and_spin([f[0] * mag, f[1] * mag, f[2] * mag, f[3] * mag], dt);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn box_enter_and_leave_follow_the_trigger_id() {
        let mut c = CurrentBox::default();
        let d = BoxData { kind: 1, limit_mph: 80.0, min_mph: 20.0, rate: 0.0 };
        c.enter(5, &d);
        c.enter(6, &BoxData::default());
        assert_eq!((c.id, c.state.limit_mph), (5, 80.0));
        c.leave(6);
        assert_eq!(c.id, 5);
        c.leave(5);
        assert_eq!(c.id, -1);
    }

    #[test]
    fn resample_sets_flags_and_reads_the_surface_friction_of_grounded_wheels() {
        let mut cfg = HandlingModifiers::default();
        cfg.friction[4] = 0.6;
        let mut fr = [1.0; 4];
        let flags = resample(&cfg, [Some(10), None, Some(10), Some(10)], [true, true, false, true], &mut fr);
        assert_eq!(flags, [1.0, 0.0, 1.0, 1.0]);
        assert_eq!(fr, [0.6, 1.0, 0.0, 0.6]);
    }
    use crate::golden::{parse, Row};
    use crate::interface::{RigidBodyView, SimpleBody};

    #[test]
    fn box_push_replays_the_original() {
        let rows = parse(include_str!("../../../specs/data/vehicle-golden-boxpush.tsv"));
        let (mut pushed, mut idle) = (0, 0);
        for (i, r) in rows.iter().enumerate() {
            let (m, w) = (&r.inp, &r.out);
            let h = Row::fv::<3>(m, "fh");
            let c = Row::fv::<2>(m, "fcfg");
            let mut cfg = HandlingModifiers::default();
            cfg.deceleration_rate = c[0];
            cfg.acceleration_rate = c[1];
            let st = BoxState { kind: Row::i(m, "ikind") as i32, limit_mph: h[0], min_mph: h[1], rate: h[2] };
            let f = Row::fv::<12>(m, "frows");
            let mut body = SimpleBody::default();
            body.columns = [[f[0], f[1], f[2], f[3]], [f[4], f[5], f[6], f[7]], [f[8], f[9], f[10], f[11]]];
            body.inverse_mass = Row::f(m, "finvm");
            body.velocity = Row::fv::<4>(m, "fvel");
            box_push(&st, &cfg, Row::f(m, "fspeed"), Row::f(m, "farg"), Row::f(m, "fdt"), &mut body);
            assert_eq!(body.linear_velocity().map(f32::to_bits), Row::fv::<4>(w, "ovel").map(f32::to_bits), "row {i}");
            if body.velocity != Row::fv::<4>(m, "fvel") { pushed += 1 } else { idle += 1 }
        }
        assert!(pushed > 40 && idle > 40, "coverage {pushed} {idle}");
    }

    #[test]
    fn grounded_wheels_read_their_surface_slot() {
        let mut cfg = HandlingModifiers::default();
        cfg.friction = std::array::from_fn(|i| 0.1 * i as f32);
        assert_eq!(modifiers(&cfg, [0, 4, 11, 4], [true, true, false, true]), [0.0, 0.4, 0.0, 0.4]);
    }
}
