//! Weight transfer: the update `0x8cf4f0` (component at vehicle `+0xa0`, settings `WeightTransfer`) and its
//! sensitivity helper `0x8cf1b0`. It turns the acceleration of the body into a load for each of the four wheels.
//!
//! ```text
//! +0x10..+0x1c  previous linear velocity (x y z w)
//! +0x20  load wheel 0     +0x24  load wheel 1      (front wheels, wheel indices 0 and 1 of 0x8bd830)
//! +0x28  load wheel 2     +0x2c  load wheel 3      (rear wheels)
//! +0x40  sensitivity in use          +0x44  sensitivity accumulator
//! +0x48  lateral acceleration        +0x4c  longitudinal acceleration (signed, along rotation column 2)
//! +0x50  lateral term                +0x54  longitudinal term
//! +0x58  time without full brake     +0x5c  sensitivity locked (byte)
//! ```

use crate::settings::WeightTransfer as Cfg;

const GRAVITY: f32 = 9.81;
const INV_GRAVITY: f32 = 0.101936795;
/// `.data` constants `0xd48af4` and `0xd48af0`, literal `0xc372b0`.
const STEER_BRAKE_THRESHOLD: f32 = 0.8;
const LOCK_MAX_TIME: f32 = 0.02;
const LOCK_EPSILON: f32 = 0.000001;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WeightTransfer {
    pub previous_velocity: [f32; 4],
    pub loads: [f32; 4],
    pub sensitivity: f32,
    pub accumulator: f32,
    pub lateral_acceleration: f32,
    pub longitudinal_acceleration: f32,
    pub lateral_term: f32,
    pub longitudinal_term: f32,
    pub brake_free_time: f32,
    pub locked: bool,
}

/// Values the update reads outside the component.
pub struct Inputs {
    pub velocity: [f32; 4],
    /// rotation columns 0 and 2 of the body (`+0xe0`, `+0x100`), x y z
    pub col0: [f32; 3],
    pub col2: [f32; 3],
    /// 1 / inverse mass of the motion object
    pub mass: f32,
    /// steering input (`veh+0x500`), brake input (`veh+0x538`), time the steering kept its sign (`veh+0x514`)
    pub steering: f32,
    pub brake: f32,
    pub steering_same_sign_time: f32,
    /// `veh+0x4f0`, `veh+0x4f4`: wheelbase and track
    pub wheelbase: f32,
    pub track: f32,
    /// the float argument `[ebp+0x18]`: `-veh[0x14c]` when that is positive, else 0 (`0x8c1ca4`)
    pub gate: f32,
    pub dt: f32,
}

impl WeightTransfer {
    /// `0x8cf1b0`
    pub fn update_sensitivity(&mut self, cfg: &Cfg, i: &Inputs) {
        let s = if 0.0 > i.steering { -0.0 - i.steering } else { i.steering };
        let x = s * i.brake;
        if x > STEER_BRAKE_THRESHOLD {
            let mut v = (x - STEER_BRAKE_THRESHOLD) / STEER_BRAKE_THRESHOLD * cfg.long_decel_sensitivity_from_steering * i.dt + self.accumulator;
            if 0.1 > i.steering_same_sign_time {
                v *= 0.5;
            }
            self.accumulator = v;
        } else {
            let r = x / STEER_BRAKE_THRESHOLD;
            self.accumulator = (1.0 - r) * cfg.long_decel_sensitivity_from_no_steering * i.dt + self.accumulator;
        }
        if cfg.min_long_sensitivity > self.accumulator {
            self.accumulator = cfg.min_long_sensitivity;
        } else if self.accumulator > cfg.max_long_sensitivity {
            self.accumulator = cfg.max_long_sensitivity;
        }
        if i.brake >= 1.0 {
            self.brake_free_time = 0.0;
        } else {
            self.brake_free_time += i.dt;
        }
        if i.gate > 0.1 {
            if !self.locked {
                self.sensitivity = cfg.min_long_sensitivity;
                self.locked = !(0.0 < i.brake) && LOCK_MAX_TIME > self.brake_free_time;
            } else {
                let d = self.accumulator - cfg.min_long_sensitivity;
                let d = if 0.0 > d { -0.0 - d } else { d };
                self.sensitivity = self.accumulator;
                self.locked = d > LOCK_EPSILON;
            }
        } else {
            self.locked = false;
            self.sensitivity = cfg.min_long_sensitivity;
        }
    }

    /// `0x8cf4f0`
    pub fn update(&mut self, cfg: &Cfg, i: &Inputs) {
        self.update_sensitivity(cfg, i);
        let idt = 1.0 / i.dt;
        let v = i.velocity;
        let p = self.previous_velocity;
        let (dx, dy, dz) = (v[0] - p[0], v[1] - p[1], v[2] - p[2]);

        let d_long = (i.col2[0] * dx + i.col2[2] * dz) + i.col2[1] * dy;
        let (lx, ly, lz) = (i.col2[0] * d_long, i.col2[1] * d_long, i.col2[2] * d_long);
        let mag = ((lx * lx + lz * lz) + ly * ly).sqrt() * idt;
        let a_long = if 0.0 <= d_long { 1.0 } else { -1.0 } * mag;

        let d_lat = (i.col0[0] * dx + i.col0[2] * dz) + i.col0[1] * dy;
        let (tx, ty, tz) = (i.col0[0] * d_lat, i.col0[1] * d_lat, i.col0[2] * d_lat);
        let mag = ((tx * tx + tz * tz) + ty * ty).sqrt() * idt;
        let a_lat = if 0.0 <= d_lat { 1.0 } else { -1.0 } * mag;

        self.longitudinal_acceleration = a_long;
        self.lateral_acceleration = a_lat;
        self.lateral_term = cfg.lat_sensitivity * a_lat;
        self.longitudinal_term = if a_long > 0.0 { cfg.long_accel_sensitivity } else { self.sensitivity } * a_long;

        let weight = i.mass * GRAVITY;
        let m = weight * INV_GRAVITY;
        let fl = m * self.longitudinal_term;
        let ft = m * self.lateral_term;
        let il = 1.0 / i.wheelbase;
        let hb = i.wheelbase * 0.5;
        let ht = i.track * 0.5;
        let (yo, zo) = (cfg.weight_transfer_yoffset, cfg.weight_transfer_zoffset);

        let rear = (hb - zo) * weight;
        let front = (hb + zo) * weight;
        let d_rear = (((zo + hb) + (hb - zo)) * ht) * weight;
        let d_front = (((hb - zo) + (zo + hb)) * ht) * weight;
        let q_rear = (yo * ft) / d_rear;
        let q_front = (yo * ft) / d_front;
        let v_rear = (fl * yo + rear) * 0.5;
        let v_front = (front - fl * yo) * 0.5;
        let pos = |x: f32| if x > 0.0 { x } else { 0.0 };
        self.loads = [pos((il - q_front) * v_front), pos((q_front + il) * v_front), pos((il - q_rear) * v_rear), pos((q_rear + il) * v_rear)];
        self.previous_velocity = v;
    }
}


#[cfg(test)]
mod tests {
    use super::*;

    fn cfg() -> Cfg {
        Cfg {
            min_long_sensitivity: 1.0,
            max_long_sensitivity: 5.0,
            long_decel_sensitivity_from_steering: 30.0,
            long_decel_sensitivity_from_no_steering: -5.0,
            long_accel_sensitivity: 2.0,
            lat_sensitivity: 1.0,
            weight_transfer_yoffset: 0.5,
            weight_transfer_zoffset: 0.0,
        }
    }

    fn inputs() -> Inputs {
        Inputs {
            velocity: [0.0, 0.0, 10.0, 0.0],
            col0: [1.0, 0.0, 0.0],
            col2: [0.0, 0.0, 1.0],
            mass: 1000.0,
            steering: 0.0,
            brake: 0.0,
            steering_same_sign_time: 0.0,
            wheelbase: 2.0,
            track: 1.0,
            gate: 1.0,
            dt: 0.5,
        }
    }

    #[test]
    fn at_rest_the_static_split_is_even() {
        // v = prev = 0 -> no acceleration. W = 1000 * 9.81 = 9810, L = 2 (hb = 1), T = 1 (ht = 0.5), z offset 0:
        // d = (1 + 1) * 0.5 * 9810 = 9810, q = 0, v = (0 + 1 * 9810) / 2 = 4905, 1/L = 0.5 -> every wheel 0.5 * 4905 = 2452.5
        let mut w = WeightTransfer::default();
        let mut i = inputs();
        i.velocity = [0.0; 4];
        w.update(&cfg(), &i);
        for l in w.loads {
            assert!((l - 2452.5).abs() < 0.01, "{l}");
        }
        assert_eq!(w.longitudinal_acceleration, 0.0);
    }

    #[test]
    fn forward_acceleration_moves_load_to_the_rear() {
        // dv = (0, 0, 10) over dt = 0.5 -> a_long = 10 * 2 = 20 (col2 = z): term = long_accel_sensitivity 2 * 20 = 40
        // m = 9810 * 0.101936795 = 1000, Fl = 40000, v_rear = (40000 * 0.5 + 9810) / 2 = 14905,
        // v_front = (9810 - 20000) / 2 = -5095; rear wheels 0.5 * 14905 = 7452.5; front wheels are clamped to 0
        let mut w = WeightTransfer::default();
        w.update(&cfg(), &inputs());
        assert!((w.longitudinal_acceleration - 20.0).abs() < 1e-4);
        assert!((w.longitudinal_term - 40.0).abs() < 1e-3);
        assert_eq!(&w.loads[..2], &[0.0, 0.0]);
        assert!((w.loads[2] - 7452.5).abs() < 0.5 && (w.loads[3] - 7452.5).abs() < 0.5, "{:?}", w.loads);
        assert_eq!(w.previous_velocity, [0.0, 0.0, 10.0, 0.0]);
    }

    #[test]
    fn sensitivity_accumulator_follows_steering_brake() {
        // steering 1, brake 1: x = 1 > 0.8 -> (1 - 0.8) / 0.8 * 30 * dt(0.5) = 3.75, + 0 = 3.75;
        // the steering changed sign less than 0.1 s ago -> halved to 1.875, inside [1, 5]
        let mut w = WeightTransfer::default();
        let mut i = inputs();
        i.steering = 1.0;
        i.brake = 1.0;
        w.update_sensitivity(&cfg(), &i);
        assert!((w.accumulator - 1.875).abs() < 1e-5);
        // no steering, no brake: x = 0 -> (1 - 0) * -5 * 0.5 = -2.5 + 1.875 = -0.625 -> clamped to min 1.0
        i.steering = 0.0;
        i.brake = 0.0;
        i.steering_same_sign_time = 1.0;
        w.update_sensitivity(&cfg(), &i);
        assert_eq!(w.accumulator, 1.0);
    }

    #[test]
    fn lock_starts_with_no_brake_and_a_recent_full_brake() {
        let mut w = WeightTransfer::default();
        let mut i = inputs();
        i.brake = 0.0;
        w.update_sensitivity(&cfg(), &i);
        // brake_free_time = dt = 0.5 >= 0.02 -> not locked
        assert!(!w.locked);
        i.dt = 0.01;
        w.brake_free_time = 0.0;
        w.update_sensitivity(&cfg(), &i);
        assert!(w.locked);
    }
}
