//! Steering: `0x8d38e0` (update), `0x8d3830` (target angle), `0x8d3170` (nudge-in behaviour), `0x8bdef0` (drag force).
//! State object at vehicle `+0x550`, settings `Steering` (`cfg+0xea0`). Angles are degrees inside the update; the
//! stored angle `+0x08` is radians between updates.

use crate::kinematics::MPH_PER_MPS;
use crate::settings::Steering;

const DEG_TO_RAD: f32 = 0.0174532924;
const RAD_TO_DEG: f32 = 57.2957764;

/// Fields of the object at vehicle `+0x550`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SteeringState {
    /// `+0x08` steering angle, radians between updates
    pub angle: f32,
    /// `+0x0c` angle reached by following the input
    pub follow: f32,
    /// `+0x10` correction towards the velocity direction
    pub align: f32,
    /// `+0x14` skid angle in degrees
    pub skid_angle: f32,
    /// `+0x18` ratio of the skid angle between the align limits
    pub align_ratio: f32,
    /// `+0x1c` ratio of the yaw rate between the reduce limits
    pub yaw_ratio: f32,
    /// `+0x20` previous angle, degrees
    pub previous_angle: f32,
    /// `+0x24` time the steering has been held on one side
    pub persistent_time: f32,
    /// `+0x28` steering drag
    pub drag: f32,
    /// `+0x2c`
    pub countersteered: bool,
}

/// The body quantities the update reads (rigid body offsets in the names).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct BodyView {
    /// `+0x130`, the world centre of mass
    pub center_of_mass: [f32; 3],
    /// `+0x1a0`
    pub linear_velocity: [f32; 3],
    /// `+0x1b0`
    pub angular_velocity: [f32; 3],
    /// rotation columns `+0xe0`, `+0xf0`, `+0x100` (x y z w)
    pub col0: [f32; 4],
    pub col1: [f32; 4],
    pub col2: [f32; 4],
    /// `0x629150` on the motion
    pub mass: f32,
}

/// Input state at vehicle `+0x500`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SteeringInput {
    /// `+0x00` steering, signed
    pub steer: f32,
    /// `+0x0c` argument of `TimeSteeringToSensitivity`
    pub time_sensitivity: f32,
    /// `+0x14` argument of `TimeSteeringToSteeringDragScaleCurve`
    pub time_drag: f32,
    /// `+0x38` pedal that also scales the drag
    pub throttle: f32,
}

/// Fields of the vehicle and of the other car that the nudge reads.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct NudgeContext {
    /// `veh+0x38`, `veh+0x3c`
    pub time_a: f32,
    pub time_b: f32,
    /// `veh+0x40`, `veh+0x48`
    pub hit_x: f32,
    pub hit_z: f32,
    /// `veh+0x50`
    pub lateral_speed: f32,
    /// `veh+0x60` and what is read from it
    pub other: Option<OtherCar>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct OtherCar {
    /// `other+0x570`, `other+0x574` (its steering `previous_angle` and `persistent_time`)
    pub previous_angle: f32,
    pub persistent_time: f32,
    pub mass: f32,
}

/// What the nudge adds to the body; the caller wakes the body and applies them in this order.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct NudgeEffect {
    /// `col0 * (KickAway * s)`, added to the linear velocity (slot `+0x40`)
    pub velocity: [f32; 4],
    /// `col1 * (SpinAway * s)`, added to the angular velocity (slot `+0x44`)
    pub angular_velocity: [f32; 4],
    /// `col0 * (RepositionsAway * s)`, added to the body origin `+0x110` (`0x6319d0`)
    pub position: [f32; 4],
    /// rotation about column 1 of the body, radians, composed into the orientation (`0x667af0`, `0x61f960`, `0x631a00`)
    pub rotation_about_col1: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SteeringOutput {
    /// `col2 * -(drag * K)` to hand to [`drag_force`]; `None` when the vehicle is airborne-gated or stopped
    pub drag_vector: Option<[f32; 4]>,
    pub nudge: Option<NudgeEffect>,
}

pub struct SteeringTweaks {
    /// `0xd97c64`, BSS word after a colour object, never written: 0.0; added per unit throttle above `HIGH_SPEED_MPH`
    pub high_speed_throttle_angle: f32,
}

impl Default for SteeringTweaks {
    fn default() -> Self {
        Self { high_speed_throttle_angle: 0.0 }
    }
}

const HIGH_SPEED_MPH: f32 = 130.0; // 0xd48dd0

fn abs(x: f32) -> f32 {
    if 0.0 > x { -0.0 - x } else { x }
}

fn clamp01(x: f32) -> f32 {
    if 0.0 > x { 0.0 } else if x > 1.0 { 1.0 } else { x }
}

/// `0x8d3830(arg0, stop_force, mass, speed_mph, throttle)`.
pub fn target_angle(cfg: &Steering, arg0: f32, stop_force: f32, mass: f32, speed_mph: f32, throttle: f32, t: &SteeringTweaks) -> f32 {
    let d = if 0.1 > stop_force { 0.1 } else { stop_force };
    let ratio = clamp01(arg0 * mass / d);
    let curve = cfg.speed_to_additional_steering_angle.eval(speed_mph);
    let sum = curve + ((ratio as f64).atan2(1.0) as f32) * RAD_TO_DEG;
    if speed_mph > HIGH_SPEED_MPH { t.high_speed_throttle_angle * throttle + sum } else { sum }
}

/// `0x8bdef0` vector part: force handed to motion slot `+0x58(dt, force)`.
pub fn drag_force(v: [f32; 4], mass: f32) -> [f32; 4] {
    [v[0] * mass, v[1] * mass, v[2] * mass, mass * v[3]]
}

/// `0x8bdef0` wheel part: increments of the per-wheel float at wheel `+0x48` (vehicle `+0x928`, `+0xcb8`, `+0x1048`,
/// `+0x13d8`). `front_dir`/`rear_dir` are the vectors at vehicle `+0x8f0` and `+0x1010`; `divisor[k]` is `+0xe0` of
/// the wheel settings object (`wheel+0x40`), an unregistered word (the registered neighbour at `+0xe4` is `WheelInertia`).
pub fn wheel_increments(front_dir: [f32; 3], rear_dir: [f32; 3], v: [f32; 4], divisor: [f32; 4], dt: f32) -> [f32; 4] {
    let front = (front_dir[2] * v[2] + front_dir[1] * v[1]) + front_dir[0] * v[0];
    let rear = (rear_dir[2] * v[2] + rear_dir[1] * v[1]) + v[0] * rear_dir[0];
    [front / divisor[0] * dt, front / divisor[1] * dt, rear / divisor[2] * dt, rear / divisor[3] * dt]
}

/// `0x8d3170`. `angle_deg` is `[this+8]`; the body effects are returned.
pub fn nudge(cfg: &Steering, angle_deg: &mut f32, n: &NudgeContext, self_mass: f32, col0: [f32; 4], col1: [f32; 4]) -> Option<NudgeEffect> {
    if cfg.total_multiplier == 0.0 {
        return None;
    }
    let (hold, decay) = (cfg.effect_hold_time_s, cfg.effect_decay_time_s);
    let e = |t: f32| ((-1.0 / decay * (t - hold)) as f64).exp() as f32;
    let v1 = if n.time_a > hold { -e(n.time_a) } else { -1.0 };
    let v2 = if n.time_b > hold { e(n.time_b) } else { 1.0 };
    let eff = v1 + v2;
    if 0.01 >= abs(eff) {
        return None;
    }
    let a = ((n.hit_z as f64).atan2(abs(n.hit_x) as f64) as f32) * RAD_TO_DEG;
    let third = 0.033333335;
    let (u, hi, lo) = if -60.0 > a {
        ((a + 90.0) * third, cfg.at_60_deg_rear, cfg.exactly_at_rear)
    } else if -30.0 > a {
        ((a + 60.0) * third, cfg.at_30_deg_side_rear, cfg.at_60_deg_rear)
    } else if 0.0 > a {
        ((a + 30.0) * third, cfg.exactly_at_side, cfg.at_30_deg_side_rear)
    } else if 30.0 > a {
        (a * third, cfg.at_30_deg_side_front, cfg.exactly_at_side)
    } else if 60.0 > a {
        ((a - 30.0) * third, cfg.at_60_deg_front, cfg.at_30_deg_side_front)
    } else {
        ((a - 60.0) * third, cfg.this_car_is_hit_exactly_at_front, cfg.at_60_deg_front)
    };
    let az = (1.0 - u) * lo + hi * u;
    let (ps, cs);
    match n.other {
        Some(o) => {
            let p = cfg.effect_when_no_persistent_steering_detected;
            let mut v = o.persistent_time / cfg.persistence_steering_max_out_time
                * (cfg.effect_when_max_persistent_steering_detected - p)
                + p;
            if o.previous_angle * eff > 0.0 {
                v = p;
            }
            ps = v;
            let l = abs(n.lateral_speed);
            cs = if l > cfg.relative_lateral_collision_speed_for_max_effect_mps {
                cfg.effect_with_max_collisions_speed
            } else {
                (cfg.effect_with_max_collisions_speed - cfg.effect_with_no_collision_speed)
                    * (l / cfg.relative_lateral_collision_speed_for_max_effect_mps)
                    + cfg.effect_with_no_collision_speed
            };
        }
        None => {
            ps = cfg.effect_when_no_persistent_steering_detected;
            cs = cfg.effect_with_no_collision_speed;
        }
    }
    let other_mass = n.other.map_or(self_mass, |o| o.mass);
    if other_mass * self_mass == 0.0 {
        return None;
    }
    let r = other_mass / self_mass;
    let m = cfg.mass_difference_effect;
    let mr = if r >= 1.0 { (r - 1.0) * m + 1.0 } else { 1.0 / ((1.0 / r - 1.0) * m + 1.0) };
    let s = mr * 2.0 / (mr + 1.0) * cfg.total_multiplier * cs * ps * az * eff;
    *angle_deg -= cfg.steer_away_angle * s;
    let (k, w, p) = (cfg.kick_away * s, cfg.spin_away * s, cfg.repositions_away * s);
    let scale = |c: [f32; 4], f: f32| [c[0] * f, c[1] * f, c[2] * f, c[3] * f];
    Some(NudgeEffect {
        velocity: scale(col0, k),
        angular_velocity: scale(col1, w),
        position: scale(col0, p),
        rotation_about_col1: cfg.rotate_away * s,
    })
}

impl SteeringState {
    /// `0x8d38e0(point, body, input, veh, ...)`. `speed_mph` is the `a0` argument (the local `speed_mph` of the
    /// update), `veh124` is `veh+0x124`, `skip_drag` is the byte argument.
    #[allow(clippy::too_many_arguments)]
    pub fn update(
        &mut self,
        cfg: &Steering,
        tw: &SteeringTweaks,
        point: [f32; 3],
        b: &BodyView,
        inp: &SteeringInput,
        n: &NudgeContext,
        speed_mph: f32,
        veh124: f32,
        skip_drag: bool,
        dt: f32,
    ) -> SteeringOutput {
        let r = [point[0] - b.center_of_mass[0], point[1] - b.center_of_mass[1], point[2] - b.center_of_mass[2]];
        let (v, w) = (b.linear_velocity, b.angular_velocity);
        let vp = [
            (w[1] * r[2] - w[2] * r[1]) + v[0],
            v[1] + (w[2] * r[0] - w[0] * r[2]),
            v[2] + (w[0] * r[1] - w[1] * r[0]),
        ];
        let (c0, c1, c2) = (b.col0, b.col1, b.col2);
        let fwd_mph = ((v[2] * c2[2] + v[1] * c2[1]) + c2[0] * v[0]) * MPH_PER_MPS;
        let lat = (vp[0] * c0[0] + c0[2] * vp[2]) + c0[1] * vp[1];
        let n2 = (vp[0] * vp[0] + vp[2] * vp[2]) + vp[1] * vp[1];
        let d = if n2 > 0.01 {
            let inv = 1.0 / n2.sqrt();
            [inv * vp[0], vp[1] * inv, vp[2] * inv]
        } else {
            [c2[0], c2[1], c2[2]]
        };
        let cos = clamp01((d[0] * c2[0] + d[2] * c2[2]) + d[1] * c2[1]);
        let skid = (cos as f64).acos() as f32 * RAD_TO_DEG;
        self.skid_angle = skid;
        self.align_ratio = 0.0;
        let span = cfg.max_skid_angle_to_align_to_velocity - cfg.min_skid_angle_to_align_to_velocity;
        if span > 0.0 && skid > cfg.min_skid_angle_to_align_to_velocity && fwd_mph > 0.1 && speed_mph > 10.0 {
            self.align_ratio = clamp01((skid - cfg.min_skid_angle_to_align_to_velocity) / span);
        }
        let yaw = (w[2] * c1[2] + w[1] * c1[1]) + w[0] * c1[0];
        let yaw = abs(yaw);
        let span = cfg.over_steer_skid_angle_to_reduce_steering_1 - cfg.over_steer_skid_angle_to_reduce_steering_0;
        self.yaw_ratio = 0.0;
        if span > 0.0 && yaw > cfg.over_steer_skid_angle_to_reduce_steering_0 {
            self.yaw_ratio = clamp01((yaw - cfg.over_steer_skid_angle_to_reduce_steering_0) / span);
        }
        let fwd = abs((v[2] * c2[2] + v[1] * c2[1]) + v[0] * c2[0]);
        let stop_force = b.mass * (fwd / dt);
        let sens_curve = cfg.time_steering_to_sensitivity.eval(inp.time_sensitivity);
        let sens = if 0.000001 < abs(inp.steer) { sens_curve } else { 1.0 };
        let (grip_curve, rate) = if 0.0 > inp.steer * self.angle {
            (&cfg.skid_angle_ratio_to_counter_steering_factor, cfg.max_counter_steering_rate)
        } else {
            (&cfg.skid_angle_ratio_to_steering_in_factor, cfg.max_steering_rate)
        };
        let max_delta = rate * sens * dt;
        let grip = grip_curve.eval(self.yaw_ratio) * cfg.max_steering_grip;
        let target = target_angle(cfg, grip + veh124, stop_force, b.mass, speed_mph, inp.throttle, tw);
        let mut delta = inp.steer * target - self.follow;
        if -0.0 - max_delta > delta {
            delta = -0.0 - max_delta;
        } else if delta > max_delta {
            delta = max_delta;
        }
        self.follow += delta;
        let flag = if !self.countersteered && cfg.only_align_wheels_once_countersteered {
            let opposite = 0.0 > inp.steer * lat;
            let f = self.align_ratio > 0.0 && opposite;
            self.align_ratio = 0.0;
            f
        } else {
            self.align_ratio > 0.0
        };
        self.countersteered = flag;
        let m = if skid > cfg.m_max_drift_base_steering_angle { cfg.m_max_drift_base_steering_angle } else { skid };
        let sign = if 0.0 > lat { -1.0 } else { 1.0 };
        let c3 = cfg.skid_angle_ratio_to_match_velocity_curve.eval(self.align_ratio);
        self.align = c3 * -(sign * m);
        let mut angle = self.align + self.follow;
        let (lo, hi) = (-0.0 - cfg.max_steering_angle, cfg.max_steering_angle);
        if lo > angle {
            angle = lo;
        } else if angle > hi {
            angle = hi;
        }
        let nudge_fx = nudge(cfg, &mut angle, n, b.mass, c0, c1);
        if self.previous_angle * angle > 0.0001 {
            self.persistent_time += dt;
            if self.persistent_time > cfg.persistence_steering_max_out_time {
                self.persistent_time = cfg.persistence_steering_max_out_time;
            }
        } else {
            self.persistent_time = 0.0;
        }
        self.previous_angle = angle;
        self.angle = angle * DEG_TO_RAD;
        self.drag = 0.0;
        let mut drag_vector = None;
        if !skip_drag && fwd_mph > 0.0 {
            let d1 = cfg.speed_to_max_steering_drag_curve.eval(speed_mph);
            let d2 = cfg.time_steering_to_steering_drag_scale_curve.eval(inp.time_drag);
            let prod = d2 * d1;
            self.drag = abs(inp.steer) * prod * inp.throttle;
            let s = -0.0 - self.drag * MPH_PER_MPS;
            drag_vector = Some([c2[0] * s, c2[1] * s, c2[2] * s, c2[3] * s]);
        }
        SteeringOutput { drag_vector, nudge: nudge_fx }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::curve::Curve;

    fn flat(v: f32) -> Curve {
        Curve::new(vec![v, v], 1.0, 1.0)
    }

    #[test]
    fn target_angle_adds_curve_and_arctangent() {
        // curve [10, 20] over 100 mph: at 50 mph (10 + 10 * 50 * 0.01) = 15; ratio = 0.5 * 2 / 1 = 1 -> atan 45 degrees
        let cfg = Steering { speed_to_additional_steering_angle: Curve::new(vec![10.0, 20.0], 100.0, 1.0), ..Default::default() };
        let t = SteeringTweaks { high_speed_throttle_angle: 2.0 };
        let a = target_angle(&cfg, 0.5, 1.0, 2.0, 50.0, 0.5, &t);
        assert!((a - 60.0).abs() < 1e-3, "{a}");
        // above 130 mph the curve is clamped to its last sample (20) and 2 * 0.5 is added: 20 + 45 + 1
        let a = target_angle(&cfg, 0.5, 1.0, 2.0, 150.0, 0.5, &t);
        assert!((a - 66.0).abs() < 1e-3, "{a}");
    }

    #[test]
    fn nudge_from_the_front_with_equal_masses() {
        // time_a under the hold time -> -1; time_b = 0.1 + 0.5 ln 2 -> 0.5; effect -0.5
        // hit straight ahead: azimuth 90 degrees -> the 'exactly at front' factor 0.8
        // s = 1 * 1 (total) * 0.25 * 0.5 * 0.8 * -0.5 = -0.05; angle 10 - 10 * -0.05 = 10.5
        let cfg = Steering {
            total_multiplier: 1.0,
            effect_hold_time_s: 0.1,
            effect_decay_time_s: 0.5,
            this_car_is_hit_exactly_at_front: 0.8,
            effect_when_no_persistent_steering_detected: 0.5,
            effect_with_no_collision_speed: 0.25,
            steer_away_angle: 10.0,
            kick_away: 2.0,
            rotate_away: 0.02,
            ..Default::default()
        };
        let n = NudgeContext { time_a: 0.1, time_b: 0.1 + 0.5 * core::f32::consts::LN_2, hit_z: 1.0, ..Default::default() };
        let mut angle = 10.0;
        let fx = nudge(&cfg, &mut angle, &n, 1000.0, [1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0]).unwrap();
        assert!((angle - 10.5).abs() < 1e-4, "{angle}");
        assert!((fx.rotation_about_col1 + 0.001).abs() < 1e-6);
        assert!((fx.velocity[0] + 0.1).abs() < 1e-5 && fx.velocity[1] == 0.0);
    }

    #[test]
    fn nudge_is_skipped_when_the_effect_has_faded() {
        let cfg = Steering { total_multiplier: 1.0, effect_hold_time_s: 0.1, effect_decay_time_s: 0.5, ..Default::default() };
        let mut angle = 3.0;
        // both timers under the hold time: -1 + 1 = 0
        assert!(nudge(&cfg, &mut angle, &NudgeContext::default(), 1.0, [0.0; 4], [0.0; 4]).is_none());
        assert_eq!(angle, 3.0);
    }

    #[test]
    fn straight_ahead_full_steer_saturates_at_the_rate_limit() {
        // car at 10 m/s along +z, 1000 kg, point 1 m ahead; skid 0; fwd_mph = 22.374146
        // stop force = 1000 * (10 / 0.1) = 100000; grip = 0.5 * 2 = 1; ratio = 1 * 1000 / 100000 = 0.01
        // target = 30 + atan(0.01) deg = 30.572939; wanted 30.57, rate limit 100 * 1 * 0.1 = 10 -> follow 10
        // drag = 1 * 0.2 * 1 = 0.2 -> vector z = -(0.2 * 2.2374146) = -0.44748292
        let cfg = Steering {
            speed_to_additional_steering_angle: flat(30.0),
            time_steering_to_sensitivity: flat(1.0),
            skid_angle_ratio_to_steering_in_factor: flat(0.5),
            skid_angle_ratio_to_counter_steering_factor: flat(0.5),
            skid_angle_ratio_to_match_velocity_curve: flat(1.0),
            speed_to_max_steering_drag_curve: flat(0.2),
            time_steering_to_steering_drag_scale_curve: flat(1.0),
            max_steering_grip: 2.0,
            max_steering_rate: 100.0,
            max_counter_steering_rate: 100.0,
            max_steering_angle: 40.0,
            m_max_drift_base_steering_angle: 20.0,
            ..Default::default()
        };
        let body = BodyView {
            linear_velocity: [0.0, 0.0, 10.0],
            col0: [1.0, 0.0, 0.0, 0.0],
            col1: [0.0, 1.0, 0.0, 0.0],
            col2: [0.0, 0.0, 1.0, 0.0],
            mass: 1000.0,
            ..Default::default()
        };
        let inp = SteeringInput { steer: 1.0, throttle: 1.0, ..Default::default() };
        let mut st = SteeringState::default();
        let out = st.update(&cfg, &SteeringTweaks::default(), [0.0, 0.0, 1.0], &body, &inp, &NudgeContext::default(), 22.374146, 0.0, false, 0.1);
        assert_eq!(st.skid_angle, 0.0);
        assert!((st.follow - 10.0).abs() < 1e-4);
        assert!((st.angle - 0.174532924).abs() < 1e-6);
        assert_eq!(st.previous_angle, 10.0);
        assert_eq!(st.persistent_time, 0.0);
        assert!((st.drag - 0.2).abs() < 1e-6);
        let v = out.drag_vector.unwrap();
        assert!((v[2] + 0.44748292).abs() < 1e-5 && v[0] == 0.0);
        assert!(out.nudge.is_none());
    }

    #[test]
    fn wheel_increments_by_hand() {
        // front dir (1, 0, 0) . v (2, 5, 7) = 2, / 4 * 0.5 = 0.25; rear dir (0, 0, 1) . v = 7, / 2 * 0.5 = 1.75
        let r = wheel_increments([1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [2.0, 5.0, 7.0, 0.0], [4.0, 4.0, 2.0, 2.0], 0.5);
        assert_eq!(r, [0.25, 0.25, 1.75, 1.75]);
    }

    #[test]
    fn drag_force_scales_by_mass() {
        assert_eq!(drag_force([1.0, 2.0, 3.0, 0.0], 4.0), [4.0, 8.0, 12.0, 0.0]);
    }
}
