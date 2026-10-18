//! From the track target to the driver controls: `0x524ac0` (default path, `SSAI/Driving/Use Forza-like Follow Racing Line
//! Action` = true in `.data`), built on `0x5243e0` (steering demand), `0x524870` (PI steering) and `0x524710` (throttle and brake).
//!
//! The controls record is the player-input output record itself: `cAIInputStream` slot 2 (`0xabb4c0`) copies its 0xC0 bytes
//! with `0x7cd550`. Fields written by the AI: brake `+0x10`, throttle `+0x18`, steering `+0x1c`, byte `+0xcd`.
//! The vehicle side of the record (which vehicle field each one feeds) belongs to ss-vehicle.
//!
//! The alternative path `0x525530` (flag off) is not implemented: it needs the `0xa47220` per-car tables (TODO).

use crate::tweaks_gen::{self, TweakValue};

/// `0xba0c14`: the step used by `0x524ac0`, a constant, not the frame dt.
pub const FRAME_DT: f32 = 1.0 / 30.0;

pub trait VehicleControl {
    fn set_steer(&mut self, v: f32);
    fn set_throttle(&mut self, v: f32);
    fn set_brake(&mut self, v: f32);
}

/// AI output as written to the player-input record.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Controls {
    pub brake: f32,
    pub throttle: f32,
    pub steer: f32,
    /// Byte `+0xcd`, copy of input `+0x169c`.
    pub flag_cd: bool,
}

impl VehicleControl for Controls {
    fn set_steer(&mut self, v: f32) {
        self.steer = v;
    }
    fn set_throttle(&mut self, v: f32) {
        self.throttle = v;
    }
    fn set_brake(&mut self, v: f32) {
        self.brake = v;
    }
}

impl Controls {
    pub fn apply(&self, to: &mut impl VehicleControl) {
        to.set_steer(self.steer);
        to.set_throttle(self.throttle);
        to.set_brake(self.brake);
    }
}

/// `SSAI/PIController/*` and `SSAI/DrivingControlProcessor/*`: `.data` initial values, `KI` and `KD` are BSS (0).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tweaks {
    pub kp: f32,
    pub ki: f32,
    pub kd: f32,
    pub angular_velocity_factor: f32,
    pub full_throttle_offset: f32,
    pub start_braking_offset: f32,
    pub full_braking_offset: f32,
    pub quadratic_angle: f32,
    pub steer_zero: f32,
    pub limit_steering: bool,
    pub max_steering_velocity: f32,
    pub steer_brake_sum_limit: f32,
}

fn f(path: &str) -> f32 {
    match tweaks_gen::find(path).map(|t| t.initial) {
        Some(TweakValue::Float(x)) => x,
        _ => 0.0,
    }
}

impl Default for Tweaks {
    fn default() -> Self {
        let limit = matches!(tweaks_gen::find("SSAI/PIController/Limit steering").map(|t| t.initial), Some(TweakValue::Bool(true)));
        Tweaks {
            kp: f("SSAI/PIController/Steering KP"),
            ki: 0.0,
            kd: 0.0,
            angular_velocity_factor: f("SSAI/PIController/Steering Angular Velocity Factor"),
            full_throttle_offset: f("SSAI/PIController/Speed offset for full throttle"),
            start_braking_offset: f("SSAI/PIController/Speed offset to start braking"),
            full_braking_offset: f("SSAI/PIController/Speed offset for full braking"),
            quadratic_angle: f("SSAI/PIController/Max Angle (in radians) to use Quadratic Approach"),
            steer_zero: f("SSAI/PIController/Max steer value to approximate to 0"),
            limit_steering: limit,
            max_steering_velocity: f(
                "SSAI/PIController/Max steering velocity, that is, how much can you turn the steering wheel per sec",
            ),
            steer_brake_sum_limit: f("SSAI/PIController/Limit of the sum of steer plus brake when not drifting"),
        }
    }
}

/// Fields of the AI input record read by the control chain (offsets of the record in parentheses).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct DriveInput {
    /// `+0x04`
    pub dt: f32,
    /// `+0x08`, `+0x10`
    pub pos: [f32; 2],
    /// Forward vector, `+0x38` (x) and `+0x40` (z).
    pub heading: [f32; 2],
    /// `+0x1634`: angular velocity about the up axis.
    pub yaw_rate: f32,
    /// `+0x15f8`: speed, always >= 0.
    pub speed: f32,
    /// `+0x1648`: forward component, positive when moving forward.
    pub forward: f32,
    /// `+0x160c`: speed limit.
    pub speed_limit: f32,
    /// `+0x169e`: the car is a human's (taken over by the AI).
    pub is_human: bool,
    /// `+0x169c`
    pub flag_169c: bool,
}

/// Target record (`cAIPlayerOutput`-side struct read through `0x519b50`).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct DriveTarget {
    /// `+0x04`, `+0x0c`
    pub pos: [f32; 2],
    /// `+0x14`
    pub dest_speed: f32,
    /// `+0xba`, `+0xbc`, `+0xc0`: when set, (throttle, brake) are taken as given and the steering is not rate-limited.
    pub controls_override: Option<(f32, f32)>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Driver {
    pub tweaks: Tweaks,
    /// Steering error history (`ctl+0x20`, 10 entries, zero at construction).
    history: [f32; 10],
    pub last_mean: f32,
    pub last_derivative: f32,
}

impl Default for Driver {
    fn default() -> Self {
        Driver { tweaks: Tweaks::default(), history: [0.0; 10], last_mean: 0.0, last_derivative: 0.0 }
    }
}

fn normalize2(v: [f32; 2]) -> [f32; 2] {
    let len = (v[0] * v[0] + v[1] * v[1]).sqrt();
    let k = if len == 0.0 { 0.0 } else { 1.0 / len };
    [v[0] * k, v[1] * k]
}

impl Driver {
    /// A driver whose steering error history holds `history` (oldest first), for the golden vectors.
    pub fn with_history(history: [f32; 10]) -> Driver {
        Driver { history, ..Driver::default() }
    }

    /// `0x5243e0`: angle between the heading and the direction to the target, as a demand in `[0, 1]`
    /// (quadratic below `quadratic_angle`, then scaled by 2/pi; targets behind count as 90 degrees).
    pub fn steering_demand(&self, i: &DriveInput, t: &DriveTarget) -> f32 {
        let to = [t.pos[0] - i.pos[0], t.pos[1] - i.pos[1]];
        if i.heading[1] * i.heading[1] + i.heading[0] * i.heading[0] <= 0.0 {
            return 0.0;
        }
        let h = normalize2(i.heading);
        if to[1] * to[1] + to[0] * to[0] <= 0.0 {
            return 0.0;
        }
        let d = normalize2(to);
        let dot = (h[0] * d[0] + h[1] * d[1]).clamp(0.0, 1.0);
        let angle = dot.acos();
        let a = if angle < self.tweaks.quadratic_angle { (1.0 / self.tweaks.quadratic_angle) * angle * angle } else { angle };
        (a * 0.636_619_75_f32).clamp(0.0, 1.0)
    }

    /// `0x524710`: (throttle, brake) from the speed error. `target_speed` is `min(dest_speed, speed_limit)`; at the limit
    /// or with an error above the full-throttle offset the pedal is fully on.
    pub fn pedals(&self, i: &DriveInput, t: &DriveTarget) -> (f32, f32) {
        if let Some(p) = t.controls_override {
            return p;
        }
        let tw = &self.tweaks;
        let target = if i.speed_limit > t.dest_speed { t.dest_speed } else { i.speed_limit };
        let signed = if i.speed <= 0.01 {
            0.0
        } else if i.forward > 0.0 {
            i.speed
        } else {
            -i.speed
        };
        let e = target - signed;
        if target == i.speed_limit || e >= tw.full_throttle_offset {
            (1.0, 0.0)
        } else if e >= tw.start_braking_offset {
            ((e - tw.start_braking_offset) / (tw.full_throttle_offset - tw.start_braking_offset), 0.0)
        } else if e > tw.full_braking_offset {
            (0.0, 1.0 - (e - tw.full_braking_offset) / (tw.start_braking_offset - tw.full_braking_offset))
        } else {
            (0.0, 1.0)
        }
    }

    /// `0x524870`: PI steering in `[-1, 1]`, dead zone below `steer_zero`; the error is signed by the side of the target.
    pub fn pi_steer(&mut self, i: &DriveInput, t: &DriveTarget, demand: f32) -> f32 {
        let tw = &self.tweaks;
        let cross = (t.pos[1] - i.pos[1]) * i.heading[0] - i.heading[1] * (t.pos[0] - i.pos[0]);
        let err = if cross < 0.0 { -demand } else { demand };
        let mut sum = 0.0_f32;
        for h in &self.history {
            sum += *h;
        }
        let mean = sum / self.history.len() as f32;
        let old = self.history[5];
        let deriv = err - old;
        let mut out = i.yaw_rate * i.dt * tw.angular_velocity_factor + tw.ki * mean + tw.kp * err + tw.kd * deriv;
        out = out.clamp(-1.0, 1.0);
        self.history.copy_within(1.., 0);
        self.history[9] = err;
        self.last_mean = mean;
        self.last_derivative = deriv;
        if out.abs() < tw.steer_zero { 0.0 } else { out }
    }

    /// `0x524ac0`: one control step. `prev_steer` is the previous output steering (`+0x1c` before the record is cleared).
    pub fn drive(&mut self, i: &DriveInput, t: &DriveTarget, prev_steer: f32) -> Controls {
        let demand = self.steering_demand(i, t);
        let (throttle, mut brake) = self.pedals(i, t);
        let mut steer = self.pi_steer(i, t, demand);
        if t.controls_override.is_none() && !i.is_human {
            let tw = &self.tweaks;
            if tw.limit_steering {
                let m = tw.max_steering_velocity * FRAME_DT;
                steer = (steer - prev_steer).clamp(-0.0 - m, m) + prev_steer;
            }
            let sum = brake.abs() + steer.abs();
            if tw.steer_brake_sum_limit < sum {
                let k = tw.steer_brake_sum_limit / sum;
                steer *= k;
                brake *= k;
            }
        }
        Controls { brake, throttle, steer, flag_cd: i.flag_169c }
    }
}
