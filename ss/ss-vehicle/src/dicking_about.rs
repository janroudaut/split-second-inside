//! `0x8bf170`: the "car dicking about" push (tweaks `CarDickingAbout/{SpeedThreshold 2, SpeedIncrease 40}` and the time `2.0` at `0xd486cc`).
//! A car that is slow (under 2 mph), has one to three wheels on the ground and has been hit in the last two seconds gets a forward push of
//! `SpeedIncrease` m/s^2 for the step, unless it is in the scripted state or the race table forbids it.

use crate::interface::{RigidBodyCommands, RigidBodyView};
use crate::kinematics::MPH_PER_MPS;

pub const MAX_TIME_SINCE_HIT: f32 = 2.0; // 0xd486cc
pub const SPEED_THRESHOLD_MPH: f32 = 2.0; // 0xd486ec
pub const SPEED_INCREASE: f32 = 40.0; // 0xd486f4

pub struct DickingInputs {
    /// `veh+0x186c`
    pub ground_state: u32,
    /// `veh+0x67c == 0x1a`
    pub scripted: bool,
    /// `veh+0x188c != 0`: the game object that owns the car; the race table byte is only read when there is one
    pub has_game_object: bool,
    /// byte `[game object + slot * 0x1a00 + 0x12430]` **[?]** the meaning of the race-wide table
    pub race_table_byte: u8,
    /// `veh+0x8c`
    pub time_since_hit: f32,
    /// `veh+0x1854`
    pub wheels_on_ground: u32,
    /// `veh+0x17fc`, m/s
    pub speed: f32,
    pub dt: f32,
}

/// Whether the push was applied.
pub fn update<B: RigidBodyView + RigidBodyCommands>(i: &DickingInputs, body: &mut B) -> bool {
    let allowed = if i.ground_state == 5 || i.ground_state == 1 || i.scripted {
        false
    } else if !i.has_game_object {
        true
    } else {
        i.race_table_byte == 0
    };
    if !(MAX_TIME_SINCE_HIT > i.time_since_hit) || !allowed || i.wheels_on_ground == 0 || i.wheels_on_ground >= 4 || !(SPEED_THRESHOLD_MPH > i.speed * MPH_PER_MPS) {
        return false;
    }
    let c2 = body.rotation_columns()[2];
    let scale = body.mass() * SPEED_INCREASE;
    body.apply_force(i.dt, [c2[0] * scale, c2[1] * scale, c2[2] * scale, c2[3] * scale]);
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::golden::{close, parse, Row};
    use crate::interface::SimpleBody;

    #[test]
    fn matches_the_original_bytes_on_the_golden_vectors() {
        let rows = parse(include_str!("../../../specs/data/vehicle-golden-dicking.tsv"));
        assert!(rows.len() >= 100);
        let mut fired = 0;
        for (n, r) in rows.iter().enumerate() {
            let (m, w) = (&r.inp, &r.out);
            let cols = Row::fv::<12>(m, "fcols");
            let mut body = SimpleBody {
                inverse_mass: Row::f(m, "finvm"),
                columns: [[cols[0], cols[1], cols[2], cols[3]], [cols[4], cols[5], cols[6], cols[7]], [cols[8], cols[9], cols[10], cols[11]]],
                velocity: Row::fv::<4>(m, "fvel"),
                ..Default::default()
            };
            let did = update(
                &DickingInputs {
                    ground_state: Row::i(m, "igs"),
                    scripted: Row::i(m, "imode") == 0x1a,
                    has_game_object: Row::i(m, "itgt") != 0,
                    race_table_byte: Row::i(m, "ibyte") as u8,
                    time_since_hit: Row::f(m, "ft8c"),
                    wheels_on_ground: Row::i(m, "iwheels"),
                    speed: Row::f(m, "fspeed"),
                    dt: Row::f(m, "fdt"),
                },
                &mut body,
            );
            for (j, (a, b)) in body.velocity.iter().zip(Row::fv::<4>(w, "ovel")).enumerate() {
                assert!(close(*a, b, 0), "case {n} velocity[{j}] {a} vs {b}");
            }
            assert_eq!(did, Row::i(w, "owake") > 0, "case {n} fired");
            fired += did as u32;
        }
        assert!(fired > 5, "coverage {fired}");
    }
}
