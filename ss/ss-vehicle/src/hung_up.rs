//! `0x8bf2f0`: the "car hung up" timer (tweaks `CarHungUp/MaxSpeed` 5 mph and `CarHungUp/Timer` 5 s). A slow car with fewer than two
//! powered wheels on the ground, in a state other than 5, accumulates time; the flag `veh+0x18a4` is set once the time passes the limit.

use crate::kinematics::MPH_PER_MPS;

pub const MAX_SPEED_MPH: f32 = 5.0; // 0xd4862c
pub const TIMER_LIMIT: f32 = 5.0; // 0xd48634

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct HungUp {
    /// `veh+0x18a0`
    pub timer: f32,
    /// `veh+0x18a4`
    pub hung: bool,
}

pub struct HungUpInputs {
    /// `Engine+0x284`, `Engine+0x280`
    pub front_power: f32,
    pub rear_power: f32,
    pub grounded: [bool; 4],
    /// `veh+0x17fc`, m/s
    pub speed: f32,
    /// `veh+0x186c`
    pub ground_state: u32,
    /// `veh+0x18a5`, the flag argument of the update
    pub flag: bool,
    pub dt: f32,
}

impl HungUp {
    pub fn update(&mut self, i: &HungUpInputs) {
        let (front, rear) = (i.front_power > 0.0, i.rear_power > 0.0);
        let powered = (i.grounded[0] && front) as u32 + (i.grounded[1] && front) as u32 + (i.grounded[2] && rear) as u32 + (i.grounded[3] && rear) as u32;
        let mph = i.speed * MPH_PER_MPS;
        if MAX_SPEED_MPH > mph && powered < 2 && i.ground_state != 5 && i.flag {
            self.timer += i.dt;
            self.hung = self.timer > TIMER_LIMIT;
        } else {
            self.timer = 0.0;
            self.hung = false;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::golden::{parse, Row};

    #[test]
    fn matches_the_original_bytes_on_the_golden_vectors() {
        let rows = parse(include_str!("../../../specs/data/vehicle-golden-hungup.tsv"));
        assert!(rows.len() >= 80);
        let (mut hung, mut counting) = (0, 0);
        for (n, r) in rows.iter().enumerate() {
            let (m, w) = (&r.inp, &r.out);
            let mut h = HungUp { timer: Row::f(m, "ftimer"), hung: false };
            h.update(&HungUpInputs {
                front_power: Row::f(m, "ffp"),
                rear_power: Row::f(m, "frp"),
                grounded: Row::iv::<4>(m, "igr").map(|b| b != 0),
                speed: Row::f(m, "fspeed"),
                ground_state: Row::i(m, "istate"),
                flag: Row::i(m, "iflag") != 0,
                dt: Row::f(m, "fdt"),
            });
            assert_eq!(h.timer.to_bits(), Row::f(w, "otimer").to_bits(), "case {n} timer");
            assert_eq!(h.hung as u32, Row::i(w, "oflag"), "case {n} flag");
            hung += h.hung as u32;
            counting += (h.timer > 0.0) as u32;
        }
        assert!(hung > 3 && counting > 10, "coverage {hung} {counting}");
    }
}
