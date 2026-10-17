//! Small predicates of the update that read per-wheel flags and the area-of-effect timer.

/// `0x8d1890`: false when an enabled wheel has a value under 0.2 or any wheel stands on surface type 11.
/// `enabled` = bytes `veh+0x18a6..`, `values` = floats at `handling_modifiers+4..`, `surface` = ints at `veh+0x18f0`.
pub fn wheels_usable(enabled: [bool; 4], values: [f32; 4], surface: [i32; 4]) -> bool {
    for k in 0..4 {
        if enabled[k] && 0.2 > values[k] {
            return false;
        }
        if surface[k] == 0xb {
            return false;
        }
    }
    true
}

/// `0x8d12d0`: the area-of-effect drift-speed-maintain factor, 1 while the effect timer (`+0x2c`) is not positive.
pub fn area_speed_maintain(forced_drift_speed_maintain: f32, timer: f32) -> f32 {
    if timer > 0.0 { forced_drift_speed_maintain } else { 1.0 }
}

/// `0x8d0ea0`
pub fn area_active(timer: f32) -> bool {
    timer > 0.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wheel_gate() {
        let ok = [true; 4];
        assert!(wheels_usable(ok, [0.5; 4], [0; 4]));
        assert!(!wheels_usable(ok, [0.5, 0.5, 0.1, 0.5], [0; 4]));
        assert!(wheels_usable([true, true, false, true], [0.5, 0.5, 0.1, 0.5], [0; 4]));
        assert!(!wheels_usable(ok, [0.5; 4], [0, 0, 0xb, 0]));
    }

    #[test]
    fn area_factor() {
        assert_eq!(area_speed_maintain(0.4, 1.0), 0.4);
        assert_eq!(area_speed_maintain(0.4, 0.0), 1.0);
        assert!(area_active(0.01) && !area_active(0.0));
    }
}
