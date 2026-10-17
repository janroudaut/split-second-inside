//! `0x8d0290` -> `0x8cfe60(this = veh+0x580, vehicle, dt)`: the "greased wall" assist. A nearly stopped car with steering and throttle
//! held, no brake and a recent hit (`veh+0x1c` positive) on four wheels gets a torque about the ground normal that turns it away from
//! the wall: `G * (TorqueMagnitude * 150000) * sign(-steer)` over `dt`. Settings: `Chassis/GreasedWall/{MaxSpeed, MinSteer, MinThrottle,
//! TorqueMagnitude}` (`+0xc8..+0xd4`).

use crate::interface::RigidBodyCommands;
use crate::kinematics::MPH_PER_MPS;
use crate::settings::Chassis;

const TORQUE_SCALE: f32 = 150000.0; // 0xc0e218

pub struct GreasedWallInputs {
    /// `veh+0x17fc`, m/s
    pub speed: f32,
    /// input state `+0x00`, `+0x38`, `+0x18`
    pub steer: f32,
    pub gas: f32,
    pub brake: f32,
    /// `veh+0x1c`
    pub counter: i32,
    pub wheels_on_ground: u32,
    /// ground normal `veh+0x1834..` (row 1 of the snapshot frame)
    pub ground_normal: [f32; 3],
    pub dt: f32,
}

fn abs(x: f32) -> f32 {
    if 0.0 > x { -0.0 - x } else { x }
}

/// The torque handed to motion slot `+0x5c`, or `None` when the assist is idle.
pub fn update(cfg: &Chassis, i: &GreasedWallInputs, body: &mut impl RigidBodyCommands) -> Option<[f32; 4]> {
    let mph = i.speed * MPH_PER_MPS;
    if !(cfg.max_speed > mph) || !(abs(i.steer) > cfg.min_steer) || !(abs(i.gas) > cfg.min_throttle) || i.brake != 0.0 || i.counter <= 0 || i.wheels_on_ground != 4 {
        return None;
    }
    let s = cfg.torque_magnitude * TORQUE_SCALE;
    let sign = if 0.0 > -0.0 - i.steer { -1.0 } else { 1.0 };
    let g = i.ground_normal;
    let t = [(g[0] * s) * sign, (g[1] * s) * sign, (g[2] * s) * sign, 0.0];
    body.apply_torque(i.dt, t);
    Some(t)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::golden::{close, parse, Row};
    use crate::interface::SimpleBody;

    #[test]
    fn matches_the_original_bytes_on_the_golden_vectors() {
        let rows = parse(include_str!("../../../specs/data/vehicle-golden-greasedwall.tsv"));
        assert!(rows.len() >= 100);
        let mut fired = 0;
        for (n, r) in rows.iter().enumerate() {
            let (m, w) = (&r.inp, &r.out);
            let cols = Row::fv::<12>(m, "fcols");
            let mut body = SimpleBody {
                inverse_mass: Row::f(m, "finvm"),
                inverse_inertia: Row::fv::<3>(m, "finvi"),
                columns: [[cols[0], cols[1], cols[2], cols[3]], [cols[4], cols[5], cols[6], cols[7]], [cols[8], cols[9], cols[10], cols[11]]],
                ..Default::default()
            };
            let cfg = Chassis {
                max_speed: Row::f(m, "mx"),
                min_steer: Row::f(m, "mst"),
                min_throttle: Row::f(m, "mth"),
                torque_magnitude: Row::f(m, "tq"),
                ..Default::default()
            };
            let fr = Row::fv::<9>(m, "fframe");
            let i = GreasedWallInputs {
                speed: Row::f(m, "fspeed"),
                steer: Row::f(m, "fsteer"),
                gas: Row::f(m, "fgas"),
                brake: Row::f(m, "fbrake"),
                counter: Row::i(m, "icnt") as i32,
                wheels_on_ground: Row::i(m, "iwheels"),
                ground_normal: [fr[3], fr[4], fr[5]],
                dt: Row::f(m, "fdt"),
            };
            let t = update(&cfg, &i, &mut body);
            for (j, (a, b)) in body.angular.iter().zip(Row::fv::<4>(w, "oang")).enumerate() {
                assert!(close(*a, b, 0), "case {n} angular[{j}] {a} vs {b}");
            }
            assert_eq!(t.is_some(), Row::i(w, "owake") > 0, "case {n} fired");
            fired += t.is_some() as u32;
        }
        assert!(fired > 5, "coverage {fired}");
    }
}
