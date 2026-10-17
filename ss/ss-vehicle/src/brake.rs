//! Brake component `0x8d4270` (vehicle `+0x15c`, settings `Brake`): brake demand and its split, the idle
//! "sticky stop", and the extra turning torque while the first pedal is held.
//!
//! State fields: `+0x04` rear share, `+0x08` front share.
//! Unit quirk of the original: the braking curve receives `|speed_mph| * 2.2374146` (speed converted a second
//! time), while the extra-torque curve receives `speed_mph` as is.

use crate::kinematics::MPH_PER_MPS;
use crate::settings::Brake as Cfg;

/// Literals `0xbc17a8` (mph) and `0xbc07ac`, `.data` constants `0xd48e0c/10/14/18`, `0xba1a80`.
const SPLIT_MIN_SPEED: f32 = 5.0;
const IDLE_INPUT: f32 = 0.01;
const YAW_RATE_FOR_FULL_SCALE: f32 = 2.0;
const STOP_DAMPING: f32 = 0.995;
const STOP_BLEND: f32 = 0.9;
const STOP_FULL_SPEED: f32 = 1.0;
const FLAG_DEMAND: f32 = 0.2;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Brake {
    pub rear: f32,
    pub front: f32,
}

pub struct Inputs {
    /// input state at vehicle `+0x500`: `[+0x00]`, `[+0x18]`, `[+0x38]`, byte `[+0x4c]`
    pub steering: f32,
    pub pedal_a: f32,
    pub pedal_b: f32,
    pub flag_4c: bool,
    /// byte `veh+0x12d`: selects `pedal_b` as the brake pedal
    pub use_pedal_b: bool,
    pub speed_mph: f32,
    pub forward_mph: f32,
    pub linear_velocity: [f32; 4],
    pub angular_velocity: [f32; 3],
    /// rotation column 1 of the body (`+0xf0`)
    pub col1: [f32; 4],
    pub dt: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Output {
    /// slot `+0x40` of the motion object
    pub set_linear_velocity: Option<[f32; 4]>,
    /// slot `+0x5c` of the motion object, with the update's `dt`
    pub torque: Option<[f32; 4]>,
}

impl Brake {
    pub fn update(&mut self, cfg: &Cfg, i: &Inputs) -> Output {
        let demand = if 0.0 > i.forward_mph && !i.use_pedal_b {
            0.0
        } else {
            let c = cfg.braking_vs_speed.eval(i.speed_mph.abs() * MPH_PER_MPS);
            if i.flag_4c {
                FLAG_DEMAND
            } else if i.use_pedal_b {
                i.pedal_b * c
            } else {
                i.pedal_a * c
            }
        };
        let steer = if 0.0 > i.steering { -0.0 - i.steering } else { i.steering };
        let mut t = steer * (1.0 - cfg.front_axle_brake_percent);
        if SPLIT_MIN_SPEED > i.speed_mph {
            t = 0.0;
        }
        self.front = (1.0 - t) * demand;
        self.rear = t * demand;

        let mut out = Output::default();
        let idle = IDLE_INPUT > i.pedal_b && IDLE_INPUT > i.pedal_a && IDLE_INPUT > steer;
        if i.flag_4c || (STOP_FULL_SPEED > i.speed_mph && idle) {
            let s = i.speed_mph / STOP_FULL_SPEED;
            let s = if 0.0 > s { 0.0 } else if s > 1.0 { 1.0 } else { s };
            let f = (STOP_BLEND - s) * STOP_DAMPING + s;
            let v = i.linear_velocity;
            let (vx, vy, vz, vw) = (v[0] * f, v[1] * f, v[2] * f, v[3] * f);
            let c = i.col1;
            let dot = (c[1] * vy + c[2] * vz) + c[0] * vx;
            let (tx, ty, tz, tw) = (vx - dot * c[0], vy - c[1] * dot, vz - c[2] * dot, vw - c[3] * dot);
            out.set_linear_velocity = Some([v[0] - tx, v[1] - ty, v[2] - tz, v[3] - tw]);
        }
        if i.pedal_a > 0.0 {
            let w = i.angular_velocity;
            let c = i.col1;
            let d = (w[2] * c[2] + w[1] * c[1]) + c[0] * w[0];
            let d = if 0.0 > d { -0.0 - d } else { d };
            let x = d / YAW_RATE_FOR_FULL_SCALE;
            let m = if x > 1.0 { 1.0 } else { x };
            let r = cfg.speed_to_extra_brake_turning_torque.eval(i.speed_mph);
            let k = -(((r * (1.0 - m)) * i.pedal_a) * i.steering);
            out.torque = Some([c[0] * k, c[1] * k, c[2] * k, c[3] * k]);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::curve::Curve;

    fn cfg() -> Cfg {
        Cfg {
            // BrakingVsSpeed = 100 everywhere (sample 1 * scale 100); the extra torque curve is 10 * scale 1000 -> 10000
            braking_vs_speed: Curve::new(vec![1.0, 1.0], 140.0, 100.0),
            front_axle_brake_percent: 0.25,
            hand_brake_accel: 250.0,
            speed_to_extra_brake_turning_torque: Curve::new(vec![10.0, 10.0], 140.0, 1000.0),
        }
    }

    fn inputs() -> Inputs {
        Inputs {
            steering: 0.5,
            pedal_a: 0.0,
            pedal_b: 1.0,
            flag_4c: false,
            use_pedal_b: true,
            speed_mph: 20.0,
            forward_mph: 20.0,
            linear_velocity: [0.0, 0.0, 9.0, 0.0],
            angular_velocity: [0.0; 3],
            col1: [0.0, 1.0, 0.0, 0.0],
            dt: 0.5,
        }
    }

    #[test]
    fn demand_is_split_by_steering() {
        // demand = pedal_b * 100 = 100; t = |0.5| * (1 - 0.25) = 0.375 (speed 20 >= 5)
        // rear = 0.375 * 100 = 37.5, front = (1 - 0.375) * 100 = 62.5
        let mut b = Brake::default();
        let o = b.update(&cfg(), &inputs());
        assert_eq!((b.rear, b.front), (37.5, 62.5));
        assert_eq!(o, Output::default());
    }

    #[test]
    fn no_split_below_5_mph_and_no_demand_when_reversing_without_the_flag() {
        let mut b = Brake::default();
        let mut i = inputs();
        i.speed_mph = 4.0;
        b.update(&cfg(), &i);
        assert_eq!((b.rear, b.front), (0.0, 100.0));
        i.forward_mph = -3.0;
        i.use_pedal_b = false;
        b.update(&cfg(), &i);
        assert_eq!((b.rear, b.front), (0.0, 0.0));
    }

    #[test]
    fn idle_and_slow_car_loses_its_horizontal_velocity() {
        // speed 0.5 mph, idle pedals and steering: s = 0.5, f = (0.9 - 0.5) * 0.995 + 0.5 = 0.898
        // v = (3, 1, 0, 0), up axis y: f*v = (2.694, 0.898, 0, 0), dot = 0.898, tangential part (2.694, 0, 0, 0)
        // new v = (3 - 2.694, 1 - 0, 0, 0) = (0.306, 1, 0, 0)
        let mut b = Brake::default();
        let mut i = inputs();
        i.steering = 0.0;
        i.pedal_b = 0.0;
        i.speed_mph = 0.5;
        i.linear_velocity = [3.0, 1.0, 0.0, 0.0];
        let v = b.update(&cfg(), &i).set_linear_velocity.unwrap();
        assert!((v[0] - 0.306).abs() < 1e-5 && (v[1] - 1.0).abs() < 1e-6 && v[2] == 0.0, "{v:?}");
    }

    #[test]
    fn pedal_a_adds_a_yaw_torque_that_fades_with_the_yaw_rate() {
        // pedal_a = 1, steering 0.5, w = (0, 1, 0): d = 1, x = 0.5, m = 0.5; r = 10 * 1000 = 10000
        // k = -(((10000 * 0.5) * 1) * 0.5) = -2500 -> torque = (0, -2500, 0, 0)
        let mut b = Brake::default();
        let mut i = inputs();
        i.pedal_a = 1.0;
        i.angular_velocity = [0.0, 1.0, 0.0];
        let t = b.update(&cfg(), &i).torque.unwrap();
        assert_eq!(t, [0.0, -2500.0, 0.0, 0.0]);
    }

    #[test]
    fn braking_curve_sees_the_speed_converted_twice() {
        // curve 0 -> 1 over 0..100, scale 1; speed 20 mph reaches the curve as 20 * 2.2374146 = 44.748292
        let mut c = cfg();
        c.braking_vs_speed = Curve::new(vec![0.0, 1.0], 100.0, 1.0);
        let mut b = Brake::default();
        let mut i = inputs();
        i.steering = 0.0;
        b.update(&c, &i);
        assert!((b.front - 0.44748292).abs() < 1e-5, "{}", b.front);
    }
}
