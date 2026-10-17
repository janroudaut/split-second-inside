//! Aerodynamic force `0x8d3000` (component at vehicle `+0x598`, settings `AeroDynamics`).
//! The curve results are accelerations in mph per second; `0xba7b7c` (0.44694445, the inverse of the mph
//! constant) converts them to m/s^2.

use crate::catchup::Catchup;
use crate::settings::AeroDynamics;

const MPS_PER_MPH: f32 = 0.446944445;

/// Force handed to the motion object (`motion::apply_force`). In the major-air state (`veh+0x186c == 4`) it is the
/// downforce curve along rotation column 1; otherwise it is the drag curve along rotation column 2, with the
/// catch-up top-speed delta added to the speed when `catchup_enabled`.
pub fn force(cfg: &AeroDynamics, catchup: &Catchup, catchup_enabled: bool, speed_mph: f32, major_air: bool, mass: f32, col1: [f32; 4], col2: [f32; 4]) -> [f32; 4] {
    let (a, axis) = if major_air {
        (cfg.speed_to_downforce_acceleration_curve.eval(speed_mph), col1)
    } else {
        let s = if catchup_enabled { catchup.top_speed_delta + speed_mph } else { speed_mph };
        (cfg.speed_to_linear_drag_curve.eval(s), col2)
    };
    let k = -(a * MPS_PER_MPH);
    let s = mass * k;
    [axis[0] * s, axis[1] * s, axis[2] * s, axis[3] * s]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::curve::Curve;

    fn cfg() -> AeroDynamics {
        AeroDynamics {
            // eval(50) = (0 + (1 - 0) * 50 * (1/100)) * 10 = 5
            speed_to_linear_drag_curve: Curve::new(vec![0.0, 1.0], 100.0, 10.0),
            // constant 2 * scale 3 = 6
            speed_to_downforce_acceleration_curve: Curve::new(vec![2.0, 2.0], 100.0, 3.0),
        }
    }

    #[test]
    fn drag_opposes_the_forward_axis() {
        // a = 5 mph/s -> 5 * 0.446944445 = 2.2347222 m/s^2; mass 1000 -> 2234.7222 along -col2
        let f = force(&cfg(), &Catchup::default(), false, 50.0, false, 1000.0, [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0]);
        assert!((f[2] + 2234.7222).abs() < 0.01 && f[0] == 0.0 && f[1] == 0.0, "{f:?}");
    }

    #[test]
    fn catch_up_shifts_the_speed_seen_by_the_drag_curve() {
        // top speed delta 10 -> eval(60) = 6 -> 6 * 0.446944445 * 1000 = 2681.6667
        let c = Catchup { top_speed_delta: 10.0, ..Catchup::default() };
        let f = force(&cfg(), &c, true, 50.0, false, 1000.0, [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0]);
        assert!((f[2] + 2681.6667).abs() < 0.01, "{f:?}");
    }

    #[test]
    fn major_air_uses_the_downforce_curve_along_column_1() {
        // a = 6 -> 6 * 0.446944445 * 1000 = 2681.6667 along -col1
        let f = force(&cfg(), &Catchup::default(), true, 50.0, true, 1000.0, [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0]);
        assert!((f[1] + 2681.6667).abs() < 0.01 && f[2] == 0.0, "{f:?}");
    }
}
