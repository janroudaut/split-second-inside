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
    /// `+0x18d0 + 4k` clearance of wheel k under its ray
    pub clearance: [f32; 4],
}

/// One entry of the long ray job (`veh+0x190c`, built by `0x8c0bf0`): the segment and what it hit.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ClearanceRay {
    pub from: [f32; 4],
    pub to: [f32; 4],
    /// fraction of the segment at the hit, `None` for a miss
    pub hit: Option<f32>,
}

/// Length of the clearance ray (`0xc35238`), also the clearance of a wheel that found nothing.
pub const CLEARANCE_RAY_LENGTH: f32 = 50.0;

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

    /// Second half of `0x8bfd60`. `susp_hit[k]` is whether the suspension ray of wheel k hit something (clearance 0); the others
    /// use the long ray. `radius` is the wheel radius of the front and rear axle (`Suspension+0x28`). The sum is never cleared
    /// during play (only the constructors write it).
    pub fn update_clearance(&mut self, susp_hit: [bool; 4], rays: &[ClearanceRay; 4], radius: [f32; 2]) {
        for k in 0..4 {
            self.clearance[k] = if susp_hit[k] {
                0.0
            } else if let Some(f) = rays[k].hit {
                let (a, b) = (rays[k].from, rays[k].to);
                let (dy, dz, dx) = ((b[1] - a[1]) * f, (b[2] - a[2]) * f, (b[0] - a[0]) * f);
                let d = (((dy * dy) + (dz * dz)) + (dx * dx)).sqrt() - radius[k >> 1];
                self.clearance_sum = d + self.clearance_sum;
                d
            } else {
                CLEARANCE_RAY_LENGTH
            };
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
    fn clearance_matches_the_original_bytes_on_the_golden_vectors() {
        use crate::golden::{close, parse, Row};
        let rows = parse(include_str!("../../../specs/data/vehicle-golden-clearance.tsv"));
        assert!(rows.len() >= 80);
        let mut hit_cases = 0;
        for (n, r) in rows.iter().enumerate() {
            let (m, w) = (&r.inp, &r.out);
            let tm = Row::fv::<3>(m, "ftm");
            let mut g = Ground { wheels_on_ground: Row::i(m, "icount"), all_wheels_time: tm[0], air_time: tm[1], air_time_major: tm[2], clearance_sum: Row::f(m, "fsum"), ..Default::default() };
            let (h1, h2) = (Row::iv::<4>(m, "ih1"), Row::iv::<4>(m, "ih2"));
            let (fr, from, to) = (Row::fv::<4>(m, "ffr"), Row::fv::<16>(m, "ffrom"), Row::fv::<16>(m, "fto"));
            let rays: [ClearanceRay; 4] = std::array::from_fn(|k| ClearanceRay {
                from: [from[4 * k], from[4 * k + 1], from[4 * k + 2], from[4 * k + 3]],
                to: [to[4 * k], to[4 * k + 1], to[4 * k + 2], to[4 * k + 3]],
                hit: (h2[k] != 0).then_some(fr[k]),
            });
            g.update_timers(Row::f(m, "fdt"));
            g.update_clearance(h1.map(|b| b != 0), &rays, Row::fv::<2>(m, "rad"));
            let t = Row::fv::<4>(w, "otm");
            assert_eq!([g.all_wheels_time, g.air_time, g.air_time_major, g.clearance_sum], t, "case {n} timers");
            let c = Row::fv::<4>(w, "oclr");
            for k in 0..4 {
                assert!(close(g.clearance[k], c[k], 0), "case {n} clearance[{k}] {} vs {}", g.clearance[k], c[k]);
            }
            hit_cases += (0..4).filter(|&k| h1[k] == 0 && h2[k] != 0).count();
        }
        assert!(hit_cases > 60);
    }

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
