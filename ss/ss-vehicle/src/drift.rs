//! Drift update `0x8d4670` (component at vehicle `+0x130`, settings `Drift` `cfg+0xcc`).
//!
//! Stack arguments of the original (`ret 0x28`), traced from the call site `0x8c1d6f`: `a0` area-of-effect flag
//! (`0x8d0ea0`), `a1` area-of-effect factor (`0x8d12d0`), `a2` byte (`veh+0x67c == 0x1d && !veh+0x12d`), `a3` input
//! state (`veh+0x500`), `a4` wheel 0 (`veh+0x8e0`), `a5` vehicle, `a6` `veh+0x564`, `a7` wheels on the ground,
//! `a8` `veh+0x8c`, `a9` `dt`. The two callees `0x8d12d0` and `0x8d0ea0` end in a plain `ret`, so the six words pushed
//! before them stay on the stack and are the arguments `a2..a7` of the drift.

use crate::interface::{RigidBodyCommands, RigidBodyView};
use crate::kinematics::MPH_PER_MPS;
use crate::settings::Drift;

const MPS_PER_MPH: f32 = 0.44694445; // 0xba7b7c
const FAST_MPS: f32 = 4.469444; // 0xc3816c, 10 mph
const MAINTAIN_SPEED: f32 = 17.877777; // 0xc38168, 40 mph
const YAW_LIMIT: f32 = 1.0; // 0xd48e4c

/// Fields of the component at `veh+0x130`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct DriftState {
    /// `+0x04`, set to 1.0 at the start of every update
    pub unit: f32,
    /// `+0x08` yaw rate being driven
    pub yaw_rate: f32,
    /// `+0x0c` speed of the previous update (m/s)
    pub last_speed: f32,
    /// `+0x10`
    pub maintain_speed_gain: f32,
    /// `+0x14` signed yaw-rate change of this update
    pub yaw_change: f32,
    /// `+0x18` drifting this update
    pub active: bool,
    /// `+0x19` set when the all-wheels time passes 0.2 s while drifting
    pub entered: bool,
    /// `+0x1a` set when drifting stops with a non-negative timer
    pub left: bool,
    /// `+0x1c`, `+0x20` drift timer and its copy
    pub timer: f32,
    pub timer_copy: f32,
    /// `+0x24` absolute value of `a6`
    pub abs_a6: f32,
    /// `+0x28` rear-slip flag (or area of effect), `+0x29` yaw-and-lateral flag (or area of effect)
    pub rear_slip: bool,
    pub side_slip: bool,
}

pub struct DriftArgs {
    pub area_flag: bool,
    pub area_factor: f32,
    pub grounded_driving: bool,
    pub steer: f32,
    pub brake: f32,
    pub gas: f32,
    /// `wheel+0x68` of the rear wheels (`veh+0x13f8`, `veh+0x1068`) **[inf]** the rear lateral slip
    pub rear_lat_slip: [f32; 2],
    pub veh_564: f32,
    pub wheels_on_ground: u32,
    pub veh_8c: f32,
    /// `veh+0x1890`
    pub all_wheels_time: f32,
    pub dt: f32,
}

/// What the update asks of the wheels beyond the body commands it issues itself.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct DriftWheelEffects {
    /// vector for the force-and-spin routine `0x8bdef0` (`steering::drag_force` and `steering::wheel_increments`)
    pub maintain_vector: Option<[f32; 4]>,
    /// added to the angular velocity float `+0x48` of both rear wheels as `(r / [settings+0xe0]) * dt`
    pub rear_spin: Option<f32>,
}

fn abs(x: f32) -> f32 {
    if 0.0 > x { -0.0 - x } else { x }
}

fn sign(x: f32) -> f32 {
    if 0.0 > x { -1.0 } else { 1.0 }
}

fn dot3(a: [f32; 4], b: [f32; 4]) -> f32 {
    (a[2] * b[2] + a[1] * b[1]) + a[0] * b[0]
}

fn scale(c: [f32; 4], f: f32) -> [f32; 4] {
    [c[0] * f, c[1] * f, c[2] * f, c[3] * f]
}

impl DriftState {
    pub fn update<B: RigidBodyView + RigidBodyCommands>(&mut self, cfg: &Drift, a: &DriftArgs, body: &mut B) -> DriftWheelEffects {
        let mut fx = DriftWheelEffects::default();
        self.unit = 1.0;
        self.abs_a6 = abs(a.veh_564);
        let [c0, c1, c2] = body.rotation_columns();
        let (v, w) = (body.linear_velocity(), body.angular_velocity());
        let yaw = (w[2] * c1[2] + w[1] * c1[1]) + c1[0] * w[0];
        let speed = (v[2] * v[2] + (v[1] * v[1] + v[0] * v[0])).sqrt();
        let fwd = dot3(v, c2);
        self.active = false;
        if a.grounded_driving && a.wheels_on_ground > 0 {
            let lat = dot3(v, c0);
            let counter = 0.0 > lat * a.steer;
            let fast = speed > FAST_MPS;
            let rear = (a.rear_lat_slip[0] + a.rear_lat_slip[1]) * 0.5;
            let sum = abs(yaw) + abs(lat);
            let thr = if self.side_slip { cfg.rear_lat_slip_to_apply_extra_torque * 0.5 } else { cfg.rear_lat_slip_to_apply_extra_torque };
            self.side_slip = sum > thr && fast;
            let thr = if self.rear_slip { cfg.rear_lat_slip_to_apply_dampening * 0.5 } else { cfg.rear_lat_slip_to_apply_dampening };
            let rear_slip = abs(rear) > thr && fast;
            self.rear_slip = rear_slip;
            self.side_slip |= a.area_flag;
            self.rear_slip |= a.area_flag;
            if self.rear_slip {
                self.active = true;
                let s = sign(rear);
                let v1 = cfg.skid_angle_to_no_gas_torque_curve.eval(a.veh_564) * -s;
                let v2 = cfg.skid_angle_to_gas_torque_curve.eval(a.veh_564) * -s;
                let x = v1 + (v2 - v1) * a.gas;
                let (first, second) = if counter {
                    (&cfg.skid_angle_to_counter_steering_torque_curve, &cfg.skid_angle_to_counter_steering_and_brake_torque_curve)
                } else {
                    (&cfg.skid_angle_to_steering_torque_curve, &cfg.skid_angle_to_steering_and_brake_torque_curve)
                };
                let c3 = first.eval(a.veh_564);
                let c4 = second.eval(a.veh_564);
                let y = c4 * a.brake + c3;
                let t = -(y * a.steer);
                let delta = (t + x) * a.dt;
                self.yaw_rate += delta;
                let k = self.yaw_rate;
                let new_w = [
                    (w[0] - c1[0] * yaw) + c1[0] * k,
                    (w[1] - c1[1] * yaw) + c1[1] * k,
                    (w[2] - c1[2] * yaw) + c1[2] * k,
                    (w[3] - c1[3] * yaw) + c1[3] * k,
                ];
                body.set_angular_velocity(new_w);
                self.yaw_change = sign(self.yaw_rate) * delta;
                let mut skip = true;
                if a.wheels_on_ground == 4 && a.veh_8c > 1.0 {
                    skip = false;
                    let g = a.gas;
                    let m = cfg.speed_to_extra_drift_accel.eval(speed * MPH_PER_MPS) * g * a.area_factor * MPS_PER_MPH;
                    let vec = scale(c2, m);
                    fx.maintain_vector = Some(vec);
                    body.apply_force(a.dt, crate::steering::drag_force(vec, body.mass()));
                    if self.last_speed > speed && 0.05 > a.brake && a.gas > 0.5 && rear_slip {
                        let d = self.last_speed - speed;
                        let c = cfg.speed_to_max_maintain_accel.eval(fwd * MPH_PER_MPS) * MPS_PER_MPH;
                        let cap = c * g * a.area_factor;
                        let rate = d / a.dt;
                        let m1 = if cap > rate { rate } else { cap };
                        let limit = MAINTAIN_SPEED - fwd;
                        let r = if m1 > limit { m1 } else { limit };
                        body.apply_force(a.dt, scale(c2, body.mass() * r));
                        fx.rear_spin = Some(r);
                        self.maintain_speed_gain = r * a.dt;
                    } else {
                        skip = true;
                    }
                }
                if skip {
                    self.last_speed = speed;
                }
            }
            if self.rear_slip {
                let side_a = cfg.skid_angle_to_side_dampening_force.eval(a.veh_564);
                let side_b = cfg.skid_angle_to_side_dampening_without_gas_curve.eval(a.veh_564);
                let p = side_b * (1.0 - a.gas);
                let x0 = if counter { 0.0 } else { abs(a.steer) * cfg.skid_angle_to_side_dampening_with_steering_in.eval(a.veh_564) };
                let z = ((x0 + p) + side_a) * a.dt;
                let m = if z > abs(lat) { abs(lat) } else { z };
                let imp = -((body.mass() * sign(lat)) * m);
                body.apply_impulse(scale(c0, imp));
                let cap = cfg.at_speed_to_max_side_speed.eval(fwd * MPH_PER_MPS) * MPS_PER_MPH;
                let lat2 = dot3(body.linear_velocity(), c0);
                let excess = cap - abs(lat2);
                if 0.0 > excess {
                    let imp = (sign(lat2) * body.mass()) * excess;
                    body.apply_impulse(scale(c0, imp));
                }
            }
        }
        if !self.active {
            self.yaw_rate = yaw;
            let (lo, hi) = (-0.0 - YAW_LIMIT, YAW_LIMIT);
            if lo > self.yaw_rate {
                self.yaw_rate = lo;
            } else if self.yaw_rate > hi {
                self.yaw_rate = hi;
            }
            self.last_speed = speed;
            self.yaw_change = 0.0;
            if self.timer >= 0.0 {
                self.left = true;
                self.timer = 0.0;
            }
            self.timer -= a.dt;
        } else {
            if a.all_wheels_time > 0.2 && 0.0 >= self.timer {
                self.entered = true;
                self.timer = 0.0;
            }
            if self.timer >= 0.0 {
                self.timer += a.dt;
                self.timer_copy = self.timer;
            }
        }
        fx
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::curve::Curve;

    fn flat(v: f32) -> Curve {
        Curve::new(vec![v, v], 1.0, 1.0)
    }

    struct Body {
        v: [f32; 4],
        w: [f32; 4],
        mass: f32,
        forces: Vec<[f32; 4]>,
    }

    impl RigidBodyView for Body {
        fn mass(&self) -> f32 {
            self.mass
        }
        fn origin(&self) -> [f32; 3] {
            [0.0; 3]
        }
        fn center_of_mass(&self) -> [f32; 3] {
            [0.0; 3]
        }
        fn orientation(&self) -> [f32; 4] {
            [0.0, 0.0, 0.0, 1.0]
        }
        fn rotation_columns(&self) -> [[f32; 4]; 3] {
            [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0]]
        }
        fn linear_velocity(&self) -> [f32; 4] {
            self.v
        }
        fn angular_velocity(&self) -> [f32; 4] {
            self.w
        }
    }

    impl RigidBodyCommands for Body {
        fn set_linear_velocity(&mut self, v: [f32; 4]) {
            self.v = v;
        }
        fn set_angular_velocity(&mut self, w: [f32; 4]) {
            self.w = w;
        }
        fn apply_impulse(&mut self, i: [f32; 4]) {
            for k in 0..4 {
                self.v[k] += i[k] / self.mass;
            }
        }
        fn apply_force_at_point(&mut self, _: f32, _: [f32; 4], _: [f32; 4]) {}
        fn apply_force(&mut self, dt: f32, f: [f32; 4]) {
            self.forces.push(f);
            for k in 0..4 {
                self.v[k] += f[k] * dt / self.mass;
            }
        }
        fn apply_torque(&mut self, _: f32, _: [f32; 4]) {}
        fn set_position(&mut self, _: [f32; 4]) {}
        fn set_orientation(&mut self, _: [f32; 4]) {}
    }

    fn cfg() -> Drift {
        Drift {
            skid_angle_to_no_gas_torque_curve: flat(2.0),
            skid_angle_to_gas_torque_curve: flat(4.0),
            skid_angle_to_steering_torque_curve: flat(1.0),
            skid_angle_to_steering_and_brake_torque_curve: flat(3.0),
            skid_angle_to_side_dampening_force: flat(0.5),
            skid_angle_to_side_dampening_without_gas_curve: flat(2.0),
            skid_angle_to_side_dampening_with_steering_in: flat(4.0),
            at_speed_to_max_side_speed: flat(1.0),
            rear_lat_slip_to_apply_extra_torque: 1.0,
            rear_lat_slip_to_apply_dampening: 0.5,
            ..Default::default()
        }
    }

    fn args() -> DriftArgs {
        DriftArgs {
            area_flag: false,
            area_factor: 1.0,
            grounded_driving: true,
            steer: 0.5,
            brake: 0.0,
            gas: 0.5,
            rear_lat_slip: [1.0, 1.0],
            veh_564: 0.0,
            wheels_on_ground: 2,
            veh_8c: 0.0,
            all_wheels_time: 0.5,
            dt: 0.1,
        }
    }

    #[test]
    fn rear_slip_drives_the_yaw_and_damps_the_side_speed() {
        // v = (2, 0, 10), w = (0, 0.2, 0), mass 1000, lat = 2, yaw = 0.2, speed 10.198 > 4.469
        // sum = 2.2 > 1.0 and |rear| = 1 > 0.5 -> both flags; s = +1: v1 = -2, v2 = -4, x = -2 + (-2) * 0.5 = -3
        // c3 = 1, c4 = 3, y = 3 * 0 + 1 = 1, t = -(1 * 0.5), delta = (-0.5 - 3) * 0.1 = -0.35 -> yaw_rate -0.35
        // w.y = (0.2 - 1 * 0.2) + 1 * -0.35 = -0.35; yaw_change = -1 * -0.35 = 0.35
        // side: p = 2 * (1 - 0.5) = 1, x0 = 0.5 * 4 = 2, z = ((2 + 1) + 0.5) * 0.1 = 0.35 <= |lat| -> vx = 2 - 0.35 = 1.65
        // cap = 1 * 0.44694445; excess = 0.44694445 - 1.65 < 0 -> vx = 0.44694445
        let mut b = Body { v: [2.0, 0.0, 10.0, 0.0], w: [0.0, 0.2, 0.0, 0.0], mass: 1000.0, forces: vec![] };
        let mut d = DriftState::default();
        d.update(&cfg(), &args(), &mut b);
        assert!(d.active && d.rear_slip && d.side_slip);
        assert!((d.yaw_rate + 0.35).abs() < 1e-6 && (d.yaw_change - 0.35).abs() < 1e-6);
        assert!((b.w[1] + 0.35).abs() < 1e-6 && b.w[0] == 0.0 && b.w[2] == 0.0);
        assert!((b.v[0] - 0.44694445).abs() < 1e-5 && b.v[2] == 10.0);
        assert!(d.entered && (d.timer - 0.1).abs() < 1e-7 && d.timer_copy == d.timer);
        assert_eq!(d.last_speed, (104.0f32).sqrt());
    }

    #[test]
    fn without_slip_the_yaw_follows_the_body_and_the_timer_runs_down() {
        // |rear| = 0 and yaw 2.5: flags clear; yaw_rate = clamp(2.5, +-1) = 1; timer 0.3 >= 0 -> left, 0, then -0.1
        let mut b = Body { v: [0.0, 0.0, 10.0, 0.0], w: [0.0, 2.5, 0.0, 0.0], mass: 1000.0, forces: vec![] };
        let mut a = args();
        a.rear_lat_slip = [0.0, 0.0];
        let mut d = DriftState { timer: 0.3, ..Default::default() };
        d.update(&cfg(), &a, &mut b);
        assert!(!d.active && !d.rear_slip);
        assert_eq!((d.yaw_rate, d.yaw_change, d.last_speed), (1.0, 0.0, 10.0));
        assert!(d.left && (d.timer + 0.1).abs() < 1e-7);
        assert_eq!(b.w, [0.0, 2.5, 0.0, 0.0]);
    }

    #[test]
    fn the_maintain_force_needs_four_wheels_and_the_catch_up_gate() {
        // 4 wheels, veh_8c 2 > 1, gas 0.8: m = 3 * 0.8 * 1 * 0.44694445 = 1.0726667 -> vector col2 * m, force vec * mass
        // speed 10, last speed 12 > 10, brake 0 < 0.05, gas > 0.5, rear slip: d = 2, cap = 0.44694445 * 0.8 * 1 = 0.3575556,
        // rate = 2 / 0.1 = 20, m1 = 0.3575556, limit = 17.877777 - 10 = 7.877777, r = max(m1, limit) = 7.877777
        let mut c = cfg();
        c.speed_to_extra_drift_accel = flat(3.0);
        c.speed_to_max_maintain_accel = flat(1.0);
        let mk = || Body { v: [0.0, 0.0, 10.0, 0.0], w: [0.0; 4], mass: 1000.0, forces: vec![] };
        let mut a = args();
        a.wheels_on_ground = 4;
        a.veh_8c = 2.0;
        a.gas = 0.8;
        let mut b = mk();
        let mut d = DriftState { last_speed: 12.0, ..Default::default() };
        let fx = d.update(&c, &a, &mut b);
        let m = fx.maintain_vector.unwrap();
        assert!((m[2] - 1.0726667).abs() < 1e-5 && m[0] == 0.0);
        assert!((b.forces[0][2] - 1072.6667).abs() < 1e-2);
        assert!((b.forces[1][2] - 7877.777 * 1.0).abs() < 1e-1);
        assert!((fx.rear_spin.unwrap() - 7.877777).abs() < 1e-5 && (d.maintain_speed_gain - 0.7877777).abs() < 1e-6);
        assert_eq!(d.last_speed, 12.0);
        // last speed equal to the speed: the deceleration branch is skipped and the speed is stored
        let mut b = mk();
        let mut d = DriftState { last_speed: 10.0, ..Default::default() };
        let fx = d.update(&c, &a, &mut b);
        assert!(fx.rear_spin.is_none() && b.forces.len() == 1 && d.last_speed == 10.0);
    }
}
