//! Ground / air state of the vehicle: timers `0x8bfd60` (first half) and the state machine at the tail of the
//! kinematics update `0x8be590` (switch on `veh+0x186c`, jump table `0x8bea44`).
//!
//! States (names from the tweaks `Vehicles/InAirState/*`): 1 on the ground, 3 airborne (minor), 4 airborne (major),
//! 2 landing; 0 and 5 are set elsewhere.

use crate::kinematics::MPH_PER_MPS;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AirTweaks {
    /// `Vehicles/InAirState/MinSpeedForAirborneMajor` (`0xd4861c`)
    pub min_speed_for_airborne_major: f32,
    /// `Vehicles/InAirState/InAirMinorToMajorTransition` (`0xd48624`)
    pub minor_to_major_transition: f32,
}

impl Default for AirTweaks {
    fn default() -> Self {
        Self { min_speed_for_airborne_major: 5.0, minor_to_major_transition: 0.2 }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Ground {
    /// `+0x186c`
    pub state: u32,
    /// `+0x1854` wheels with ground contact
    pub wheels_on_ground: u32,
    /// `+0x1890` time with the four wheels on the ground
    pub all_wheels_time: f32,
    /// `+0x1894` time without any wheel on the ground
    pub air_time: f32,
    /// `+0x1898` second air timer (reset by the state machine in state 3)
    pub air_time_major: f32,
    /// `+0x1900` sum of the wheel clearances of this update (cleared by `0x8bd0a0`)
    pub clearance_sum: f32,
    /// `+0x1904` largest clearance sum seen since the last landing
    pub clearance_peak: f32,
}

impl Ground {
    /// First half of `0x8bfd60`.
    pub fn update_timers(&mut self, dt: f32) {
        if self.wheels_on_ground > 0 {
            if self.wheels_on_ground == 4 {
                self.all_wheels_time += dt;
            } else {
                self.all_wheels_time = 0.0;
            }
            self.air_time = 0.0;
            self.air_time_major = 0.0;
        } else {
            self.air_time_major += dt;
            self.air_time += dt;
            self.all_wheels_time = 0.0;
        }
    }

    /// Tail of `0x8be590`; `speed` is the vehicle speed in m/s (`veh+0x17fc`).
    pub fn step_state(&mut self, t: &AirTweaks, speed: f32) {
        let settled = self.all_wheels_time > 0.2;
        match self.state {
            0 => {
                if settled {
                    self.state = 1;
                }
                self.leave_if_wheels_missing();
            }
            1 => {
                self.clearance_peak = 0.0;
                self.leave_if_wheels_missing();
            }
            2 => {
                if settled {
                    self.state = 1;
                }
                self.clearance_peak = 0.0;
                self.leave_if_wheels_missing();
            }
            3 => {
                if t.min_speed_for_airborne_major > speed * MPH_PER_MPS {
                    self.air_time_major = 0.0;
                } else if self.air_time_major > t.minor_to_major_transition {
                    self.state = 4;
                }
                if settled {
                    self.state = 1;
                }
            }
            4 => {
                if self.clearance_sum > self.clearance_peak {
                    self.clearance_peak = self.clearance_sum;
                }
                if self.wheels_on_ground > 0 {
                    self.state = if self.clearance_peak > 0.5 { 2 } else { 1 };
                }
            }
            _ => {}
        }
    }

    fn leave_if_wheels_missing(&mut self) {
        if self.wheels_on_ground < 4 {
            self.state = 3;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timers() {
        let mut g = Ground { wheels_on_ground: 4, ..Default::default() };
        g.update_timers(0.5);
        g.update_timers(0.25);
        assert_eq!(g.all_wheels_time, 0.75);
        g.wheels_on_ground = 3;
        g.update_timers(0.25);
        assert_eq!((g.all_wheels_time, g.air_time, g.air_time_major), (0.0, 0.0, 0.0));
        g.wheels_on_ground = 0;
        g.update_timers(0.25);
        assert_eq!((g.air_time, g.air_time_major), (0.25, 0.25));
    }

    #[test]
    fn take_off_flight_and_landing() {
        let t = AirTweaks::default();
        // on the ground (state 1) with one wheel lost -> airborne minor
        let mut g = Ground { state: 1, wheels_on_ground: 3, ..Default::default() };
        g.step_state(&t, 30.0);
        assert_eq!(g.state, 3);
        // fast enough (30 m/s = 67 mph >= 5) and the second timer past 0.2 s -> major air
        g.air_time_major = 0.25;
        g.step_state(&t, 30.0);
        assert_eq!(g.state, 4);
        // landing with a clearance sum of 0.8 > 0.5 -> state 2, then 4 wheels for > 0.2 s -> state 1
        g.wheels_on_ground = 4;
        g.clearance_sum = 0.8;
        g.step_state(&t, 30.0);
        assert_eq!((g.state, g.clearance_peak), (2, 0.8));
        g.all_wheels_time = 0.3;
        g.step_state(&t, 30.0);
        assert_eq!((g.state, g.clearance_peak), (1, 0.0));
    }

    #[test]
    fn slow_airborne_car_stays_minor() {
        // 1 m/s = 2.24 mph < 5: the second timer is cleared every update
        let mut g = Ground { state: 3, air_time_major: 5.0, ..Default::default() };
        g.step_state(&AirTweaks::default(), 1.0);
        assert_eq!((g.state, g.air_time_major), (3, 0.0));
    }
}
