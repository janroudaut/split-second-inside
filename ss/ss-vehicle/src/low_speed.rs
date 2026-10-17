//! `0x8d2360` + `0x8d21b0`: low-speed block at vehicle `+0x83c` ("fake wheel spin" added to the wheels at crawl speed).
//! Constants are the initial values of unregistered globals `0xd48ce8..0xd48d04`.

const SPIN_RATE: f32 = 40.0; // 0xd48ce8
const SPIN_LIMIT: f32 = 40.0; // 0xd48cec
const SPIN_BASE: f32 = 0.7; // 0xd48cf0
const SPEED_RANGE: f32 = 15.0; // 0xd48cf4
const DECAY_RATE: f32 = 30.0; // 0xd48cf8
const SECOND_MAX: f32 = 20.0; // 0xd48cfc
const SECOND_HIGH: f32 = 20.0; // 0xd48d00
const SECOND_LOW: f32 = -20.0; // 0xd48d04

/// Fields `+0x04` `spin`, `+0x08` `extra`, `+0x0c` `second` (all cleared by `0x8d2190`). `extra` (vehicle `+0x844`) has
/// no other store in `.text`: it stays 0 in the original **[obs]**, the field is kept for the sum's operand order.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct LowSpeed {
    pub spin: f32,
    pub extra: f32,
    pub second: f32,
}

pub struct Inputs {
    /// `veh+0x17fc`-derived speed in mph (the local `speed_mph` of the update)
    pub speed_mph: f32,
    /// gas pedal, the float at `+0x38` of the object passed as second argument (the input state at `+0x500`)
    pub gas: f32,
    /// engine `+0x280` (rear) and `+0x284` (front) wheel power
    pub rear_power: f32,
    pub front_power: f32,
    /// `veh+0x1854 < 4`
    pub wheel_off_ground: bool,
    /// `veh+0x54c`
    pub flag_54c: bool,
    pub dt: f32,
}

/// Values written to the per-wheel field `+0x84`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WheelSpin {
    pub rear: f32,
    pub front: f32,
}

fn abs(x: f32) -> f32 {
    if 0.0 > x { -0.0 - x } else { x }
}

impl LowSpeed {
    /// `0x8d21b0`
    fn spin_step(&mut self, i: &Inputs) {
        let s = i.speed_mph;
        if 0.25 > abs(s) && 0.000001 >= abs(i.gas) {
            self.spin *= 0.9;
            if 0.1 > abs(self.spin) {
                self.spin = 0.0;
            }
            return;
        }
        let t = s / SPEED_RANGE;
        let c = if t > 0.0 { t } else { 0.0 };
        let c = if 1.0 > c { c } else { 1.0 };
        let c2 = c * c;
        let limit = (1.0 - c2) * SPIN_LIMIT;
        let f = (1.0 - SPIN_BASE) * c2 + SPIN_BASE;
        let mut x = -1.0;
        if s > 0.0 && SPEED_RANGE > s && !i.flag_54c {
            x = if i.gas > f { (i.gas - f) / f } else { -0.0 - (1.0 - i.gas / f) };
            if -1.0 > x {
                x = -1.0;
            } else if x > 1.0 {
                x = 1.0;
            }
        }
        let v = SPIN_RATE * x * i.dt + self.spin;
        self.spin = if 0.0 > v { 0.0 } else if v > limit { limit } else { v };
    }

    pub fn update(&mut self, i: &Inputs) -> WheelSpin {
        self.spin_step(i);
        if i.wheel_off_ground {
            let v = (SECOND_HIGH - SECOND_LOW) * i.gas + SECOND_LOW;
            let v = v * i.dt + self.second;
            self.second = if 0.0 > v { 0.0 } else if v > SECOND_MAX { SECOND_MAX } else { v };
        } else {
            let v = self.second - DECAY_RATE * i.dt;
            self.second = if 0.0 > v { 0.0 } else { v };
        }
        let sum = self.extra + self.spin + self.second;
        WheelSpin {
            rear: sum * i.rear_power,
            front: if i.rear_power > 0.05 { 0.0 } else { sum * i.front_power },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn inputs() -> Inputs {
        Inputs { speed_mph: 7.5, gas: 1.0, rear_power: 0.5, front_power: 0.25, wheel_off_ground: false, flag_54c: false, dt: 0.1 }
    }

    #[test]
    fn spin_grows_at_crawl_speed_with_full_gas() {
        // t = 7.5/15 = 0.5, c2 = 0.25, limit = 0.75 * 40 = 30, f = 0.3 * 0.25 + 0.7 = 0.775
        // x = (1 - 0.775) / 0.775 = 0.290323; spin = 40 * 0.290323 * 0.1 = 1.161290
        // rear = 1.161290 * 0.5 (rear power 0.5 > 0.05 -> front = 0)
        let mut l = LowSpeed::default();
        let w = l.update(&inputs());
        assert!((l.spin - 1.16129).abs() < 1e-4);
        assert!((w.rear - 0.580645).abs() < 1e-4 && w.front == 0.0);
    }

    #[test]
    fn standing_with_no_gas_decays_then_snaps_to_zero() {
        // |s| < 0.25 and |gas| <= 1e-6: 5 * 0.9 = 4.5, then 0.1 * 0.9 = 0.09 < 0.1 -> 0
        let mut l = LowSpeed { spin: 5.0, ..Default::default() };
        let mut i = inputs();
        i.speed_mph = 0.0;
        i.gas = 0.0;
        l.update(&i);
        assert_eq!(l.spin, 4.5);
        l.spin = 0.1;
        l.update(&i);
        assert_eq!(l.spin, 0.0);
    }

    #[test]
    fn second_term_ramps_in_the_air_and_decays_on_the_ground() {
        // in the air, gas 1: (20 - -20) * 1 + -20 = 20; * 0.1 = 2
        let mut l = LowSpeed::default();
        let mut i = inputs();
        i.wheel_off_ground = true;
        l.update(&i);
        assert!((l.second - 2.0).abs() < 1e-6);
        // on the ground: 2 - 30 * 0.1 = -1 -> 0
        i.wheel_off_ground = false;
        l.update(&i);
        assert_eq!(l.second, 0.0);
    }

    #[test]
    fn front_wheels_get_the_spin_when_rear_power_is_low() {
        let mut l = LowSpeed { extra: 2.0, ..Default::default() };
        let mut i = inputs();
        i.rear_power = 0.05;
        i.speed_mph = 0.0;
        i.gas = 0.0;
        let w = l.update(&i);
        assert_eq!((w.rear, w.front), (0.1, 0.5));
    }
}
