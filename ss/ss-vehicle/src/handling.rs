//! `0x8d1ce0`: the per-wheel handling modifier (`veh+0x7a4 + 4k`), the friction of the surface under the wheel.
//!
//! The surface slot is the first word of the surface-material record of the hit triangle's material type
//! ([`crate::suspension::SURFACE_OF_MATERIAL`]); slot `i` is the settings group named `SURFACE_NAMES[i]` (the registrar `0x8dd3a0`
//! walks the name table `0xd3c258`). The acceleration/slow-down box state machines (`0x8d1700`, `0x8d1b10`, reached when the
//! holder's current-box word `+0x24` is not -1) are not ported; the word keeps its constructor value -1.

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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grounded_wheels_read_their_surface_slot() {
        let mut cfg = HandlingModifiers::default();
        cfg.friction = std::array::from_fn(|i| 0.1 * i as f32);
        assert_eq!(modifiers(&cfg, [0, 4, 11, 4], [true, true, false, true]), [0.0, 0.4, 0.0, 0.4]);
    }
}
