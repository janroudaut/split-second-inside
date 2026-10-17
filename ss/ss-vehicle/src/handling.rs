//! `0x8d1ce0`: the per-wheel handling modifier (`veh+0x7a4 + 4k`), the friction of the surface under the wheel.
//!
//! The surface slot is the first word of the surface-material record of the hit triangle's material type
//! ([`crate::suspension::SURFACE_OF_MATERIAL`]); slot `i` is the settings group named `SURFACE_NAMES[i]` (the registrar `0x8dd3a0`
//! walks the name table `0xd3c258`). The acceleration/slow-down box push (`0x8d1700`, reached when the holder's current-box word `+0x24`
//! is not -1) is [`box_push`]; the box detection that sets that word and the per-wheel surface re-sample `0x8d1b10` are not ported and the
//! word keeps its constructor value -1.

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
