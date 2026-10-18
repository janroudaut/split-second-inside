//! Collision response `0x8d2720` (component at vehicle `+0x59c`, settings `Collision` `cfg+0x12a0`).
//!
//! Stack arguments (`ret 0x24`, call site `0x8c1eb7`): vehicle, rear mid-point, front mid-point, `fwd_mph` (the signed
//! forward speed slot shared with the brake), the weight-transfer gate `max(0, -veh+0x14c)`, `veh+0x150`, the catch-up
//! state (`veh+0x8c8`), the catch-up flag and `dt`. Order: speed loss and yaw correction after a hit, then the first-hit
//! block (velocity damping and the area-of-effect event), the three object-collision decelerations, and the clean-up.

use crate::interface::CarBody;
use crate::kinematics::MPH_PER_MPS;
use crate::settings::Collision;

const MPS_PER_MPH: f32 = 0.44694445; // 0xba7b7c
const GATE_LIMIT: f32 = 4.0; // 0xc2382c
const C150_LIMIT: f32 = 2.0; // 0xbc4e78
const PLANE_LIMIT: f32 = 1.0; // 0xba0b20
const NO_TIMER: f32 = -1.0; // 0xba0d54

/// Fields of the component at `veh+0x59c`, written by the chassis collision callback (docs/19) and consumed here.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CollisionState {
    /// `+0x08`, `+0x0c`, `+0x10`: hits of the light, medium and heavy object classes since the last update
    pub counts: [u32; 3],
    /// `+0x14`, `+0x18`, `+0x1c`: cleared with the others, never read here
    pub pending: [f32; 3],
    /// `+0x20`, `+0x24`, `+0x28`: accumulated effect per class
    pub magnitudes: [f32; 3],
    /// `+0x2c`, `+0x30`, `+0x34`: the clamped ratio of the last deceleration
    pub ratios: [f32; 3],
    /// `+0x38`: time since the last area-of-effect event, [`NO_TIMER`] when armed (constructor `0x8d26d0`)
    pub aoe_timer: f32,
}

impl CollisionState {
    /// `0x8d2600(this, a, b, dir)`: a debris hit along `dir`; `forward` is the body's forward column (`body+0x100`). Counts the hit, keeps
    /// the largest and adds up `clamp(-0 - dir . forward, 0, 1)`.
    pub fn debris_hit(&mut self, dir: [f32; 3], forward: [f32; 3]) {
        let dot = ((dir[2] * forward[2]) + (dir[1] * forward[1])) + (dir[0] * forward[0]);
        let v = -0.0 - dot;
        let v = if v > 0.0 { v } else { 0.0 };
        let v = if 1.0 > v { v } else { 1.0 };
        self.counts[0] += 1;
        if v > self.pending[0] {
            self.pending[0] = v;
        }
        self.magnitudes[0] += v;
    }
}

impl Default for CollisionState {
    fn default() -> Self {
        Self { counts: [0; 3], pending: [0.0; 3], magnitudes: [0.0; 3], ratios: [0.0; 3], aoe_timer: NO_TIMER }
    }
}

/// Tweak variables read by the function. `.data` values are registered tweaks (`Nemesis/Debug/AOEOnTruckCollision/*`);
/// the BSS ones have no initial value in the file and are 0.0 until a data file sets them (none in the archives
/// extracted so far **[inf]**). `yaw_flip_scale` is the unregistered BSS word `0xd97c44`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CollisionTweaks {
    /// `0xd97c44`: scales the sign of the yaw rate into the target of the yaw correction
    pub yaw_flip_scale: f32,
    /// `0xd97c48` CamShakeScale, BSS
    pub cam_shake_scale: f32,
    /// `0xd97c50` AOEImpulse, BSS
    pub aoe_impulse: f32,
    /// `0xd97c58` RadiusProportion, BSS
    pub radius_proportion: f32,
    /// `0xd48d58` CamShakeTime, `.data` 2.5
    pub cam_shake_time: f32,
    /// `0xd48d60` MinTimeBetweenTruckAOEs, `.data` 0.8
    pub min_time_between_aoes: f32,
}

impl Default for CollisionTweaks {
    fn default() -> Self {
        Self { yaw_flip_scale: 0.0, cam_shake_scale: 0.0, aoe_impulse: 0.0, radius_proportion: 0.0, cam_shake_time: 2.5, min_time_between_aoes: 0.8 }
    }
}

/// Vehicle fields read by the function.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CollisionInputs {
    /// `veh+0x67c == 0x1d`
    pub normal_state: bool,
    /// `veh+0x1854`
    pub wheels_on_ground: u32,
    /// `veh+0x30`, `veh+0x31`
    pub world_hit: bool,
    pub car_hit: bool,
    /// the `fwd_mph` slot of the update (signed)
    pub fwd_mph: f32,
    /// `max(0, -veh+0x14c)`
    pub gate: f32,
    /// `veh+0x150`
    pub veh_150: f32,
    /// `veh+0x88` (time since a car hit), `veh+0x90` (since a world hit), `veh+0x84`
    pub time_car: f32,
    pub time_world: f32,
    pub time_84: f32,
    /// `veh+0x1724` (minus the steering angle)
    pub steer_neg: f32,
    pub rear_mid: [f32; 3],
    pub front_mid: [f32; 3],
    /// `veh+0x1758`
    pub flag_1758: bool,
    /// `veh+0x2c` update counter, `veh+4`
    pub update_count: u32,
    pub veh_4: u32,
    /// `veh+0x64` hit point, `veh+0x74` hit normal, `veh+0x175c` position, `veh+0x177c` rotation column 0 (snapshot)
    pub hit_point: [f32; 3],
    pub hit_normal: [f32; 3],
    pub position: [f32; 3],
    pub column0: [f32; 3],
    /// `veh+0x17fc` speed in m/s, `veh+0x1754` slot
    pub speed_mps: f32,
    pub slot: u32,
    /// the global getter `0x791be0` returned 3
    pub mode_is_3: bool,
    /// `0x8beae0(veh)`
    pub scripted: bool,
    /// catch-up flag and the friction multiplier `[veh+0x8c8]`
    pub catchup_enabled: bool,
    pub catchup_friction: f32,
    pub dt: f32,
}

/// The call to `0x8284b0` (`this = [0xd70f58]`) that queues an area-of-effect event in a 32-entry array of 60-byte
/// records. The other arguments are the constants 1, 1.0, 0.0, 0.0, 0 **[obs]**; `slot` is passed twice.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AoeEvent {
    pub slot: u32,
    pub cam_shake_time: f32,
    pub cam_shake_scale: f32,
    /// `+AOEImpulse` when the car is within 1 m of the hit plane, `-AOEImpulse` otherwise
    pub impulse: f32,
    pub radius_proportion: f32,
    /// `veh+0x175c + column 0`
    pub position: [f32; 3],
}

/// What the function writes outside the body.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CollisionOutput {
    /// `veh+0x138` (written together with `veh+0x14c = 0`)
    pub veh_138: Option<f32>,
    pub veh_14c_cleared: bool,
    /// `veh+0x1860 = 0`, `veh+0x185c = 1`
    pub flag_185c_set: bool,
    pub aoe: Option<AoeEvent>,
}

fn abs(x: f32) -> f32 {
    if 0.0 > x { -0.0 - x } else { x }
}

fn sign(x: f32) -> f32 {
    if 0.0 > x { -1.0 } else { 1.0 }
}

fn scale4(v: [f32; 4], f: f32) -> [f32; 4] {
    [v[0] * f, v[1] * f, v[2] * f, v[3] * f]
}

/// `0x8be060(X, dt)`: force-and-spin with column 2 scaled by `X`.
fn forward_push<B: CarBody>(body: &mut B, x: f32, dt: f32) {
    let c2 = body.rotation_columns()[2];
    body.force_and_spin([c2[0] * x, c2[1] * x, c2[2] * x, c2[3] * x], dt);
}

impl CollisionState {
    pub fn update<B: CarBody>(&mut self, cfg: &Collision, tw: &CollisionTweaks, i: &CollisionInputs, body: &mut B) -> CollisionOutput {
        let mut out = CollisionOutput::default();
        if i.normal_state && i.wheels_on_ground == 4 && i.fwd_mph > cfg.min_speed_to_apply_speed_loss_and_yaw_correction {
            self.crash_response(cfg, tw, i, body, &mut out);
        }
        if !i.flag_1758 && i.time_car == 0.0 && self.aoe_timer == NO_TIMER {
            self.aoe_timer = 0.0;
            let v = body.linear_velocity();
            body.set_linear_velocity(scale4(v, cfg.damping_on_nemesis_collision));
            let (p, n, q) = (i.hit_point, i.hit_normal, i.position);
            let dot = (((q[0] - p[0]) * n[0]) + (n[1] * (q[1] - p[1]))) + (n[2] * (q[2] - p[2]));
            let impulse = if PLANE_LIMIT > dot { tw.aoe_impulse } else { -0.0 - tw.aoe_impulse };
            out.aoe = Some(AoeEvent {
                slot: i.slot,
                cam_shake_time: tw.cam_shake_time,
                cam_shake_scale: tw.cam_shake_scale,
                impulse,
                radius_proportion: tw.radius_proportion,
                position: [q[0] + i.column0[0], i.column0[1] + q[1], i.column0[2] + q[2]],
            });
        }
        if self.aoe_timer != NO_TIMER {
            self.aoe_timer += i.dt;
            if self.aoe_timer > tw.min_time_between_aoes {
                self.aoe_timer = NO_TIMER;
            }
        }
        if i.update_count == 0 {
            let mut v = body.linear_velocity();
            if v[1] > 0.0 {
                v[1] = 0.0;
                body.set_linear_velocity(v);
            }
        }
        if i.veh_4 == 1 && i.time_world == 0.0 && i.time_84 == 0.0 && i.mode_is_3 {
            out.flag_185c_set = true;
        }
        let mph = i.speed_mps * MPH_PER_MPS;
        let thresholds = [cfg.light_object_effect_for_full_deceleration, cfg.medium_object_effect_for_full_deceleration, cfg.heavy_object_effect_for_full_deceleration];
        for k in 0..3 {
            if self.counts[k] > 0 {
                let c = cfg.speed_to_max_deceleration_curve.eval(mph);
                let mut ratio = self.magnitudes[k] / thresholds[k];
                if 0.0 > ratio {
                    ratio = 0.0;
                } else if ratio > 1.0 {
                    ratio = 1.0;
                }
                forward_push(body, -0.0 - (c * MPS_PER_MPH) * ratio, i.dt);
                self.ratios[k] = ratio;
            }
        }
        self.counts = [0; 3];
        self.pending = [0.0; 3];
        self.magnitudes = [0.0; 3];
        if i.scripted && 0.5 > i.time_car {
            body.set_linear_velocity([0.0; 4]);
        }
        out
    }

    fn crash_response<B: CarBody>(&mut self, cfg: &Collision, tw: &CollisionTweaks, i: &CollisionInputs, body: &mut B, out: &mut CollisionOutput) {
        let speed = i.fwd_mph;
        if (i.world_hit || i.car_hit) && (i.gate > GATE_LIMIT || C150_LIMIT > i.veh_150) {
            let a = abs(speed);
            let r = cfg.friction_speed_loss_per_second.eval(a);
            let m = if r > a { a } else { r };
            let x = -(sign(speed) * (m * MPS_PER_MPH));
            let c2 = body.rotation_columns()[2];
            let mut v = [c2[0] * x, c2[1] * x, c2[2] * x, c2[3] * x];
            if i.catchup_enabled {
                v = scale4(v, i.catchup_friction);
            }
            body.force_and_spin(v, i.dt);
        }
        let strength = if cfg.time_to_apply_yaw_correction_on_car_collisions > i.time_car {
            1.0
        } else if cfg.time_to_apply_yaw_correction_on_world_collisions > i.time_world {
            cfg.understeer_on_world_collisions
        } else {
            return;
        };
        let st = -0.0 - i.steer_neg;
        let (a, b) = (i.rear_mid, i.front_mid);
        let (dx, dy, dz) = (a[0] - b[0], a[1] - b[1], a[2] - b[2]);
        let l2 = (dx * dx + dz * dz) + dy * dy;
        let inv = if l2 == 0.0 { 0.0 } else { 1.0 / l2.sqrt() };
        let [_, c1, c2] = body.rotation_columns();
        let (v, w) = (body.linear_velocity(), body.angular_velocity());
        let fwd = (v[2] * c2[2] + v[1] * c2[1]) + c2[0] * v[0];
        let k = ((cfg.understeer_on_world_collisions * fwd) * inv) * st;
        let mut target = (-0.0 - k) * strength;
        let yaw = (w[2] * c1[2] + w[1] * c1[1]) + w[0] * c1[0];
        let hit_side = (yaw > 0.0 && i.world_hit) | (0.0 > yaw && i.car_hit);
        if hit_side {
            target = -(sign(yaw) * tw.yaw_flip_scale);
            out.veh_138 = Some(target);
            out.veh_14c_cleared = true;
        }
        if yaw * target > 0.0 && !(abs(yaw) <= abs(target)) && !hit_side {
            return;
        }
        let delta = target - yaw;
        body.set_angular_velocity([w[0] + c1[0] * delta, w[1] + c1[1] * delta, w[2] + c1[2] * delta, w[3] + c1[3] * delta]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::interface::SimpleBody;
    use crate::Curve;

    #[test]
    fn debris_hit_replays_the_executable() {
        use crate::golden::{parse, Row};
        let rows = parse(include_str!("../../../specs/data/vehicle-golden-debris.tsv"));
        assert!(rows.len() >= 200);
        for (n, r) in rows.iter().enumerate() {
            let mut st = CollisionState { counts: [Row::i(&r.inp, "icount"), 0, 0], pending: [Row::f(&r.inp, "fmax"), 0.0, 0.0], magnitudes: [Row::f(&r.inp, "fsum"), 0.0, 0.0], ..Default::default() };
            st.debris_hit(Row::fv::<3>(&r.inp, "fdir"), Row::fv::<3>(&r.inp, "ffwd"));
            assert_eq!((st.counts[0], st.pending[0].to_bits(), st.magnitudes[0].to_bits()), (r.out["ocount"], r.out["omax"], r.out["osum"]), "row {n}");
        }
    }

    fn cfg() -> Collision {
        Collision {
            // 2 samples, 0 -> 10, scale 1: speed loss 0.2 mph per mph... eval(a) = 10 * a / 100
            friction_speed_loss_per_second: Curve::new(vec![0.0, 10.0], 100.0, 1.0),
            time_to_apply_yaw_correction_on_world_collisions: 0.5,
            time_to_apply_yaw_correction_on_car_collisions: 0.5,
            understeer_on_world_collisions: 0.5,
            min_speed_to_apply_speed_loss_and_yaw_correction: 4.0,
            speed_to_max_deceleration_curve: Curve::new(vec![10.0, 10.0], 100.0, 1.0),
            light_object_effect_for_full_deceleration: 2.0,
            medium_object_effect_for_full_deceleration: 4.0,
            heavy_object_effect_for_full_deceleration: 8.0,
            damping_on_nemesis_collision: 0.9,
            ..Default::default()
        }
    }

    fn inputs() -> CollisionInputs {
        CollisionInputs {
            normal_state: true,
            wheels_on_ground: 4,
            fwd_mph: 50.0,
            gate: 10.0,
            veh_150: 5.0,
            time_car: 9.0,
            time_world: 9.0,
            time_84: 9.0,
            rear_mid: [0.0, 0.0, -1.0],
            front_mid: [0.0, 0.0, 1.0],
            flag_1758: true,
            update_count: 1,
            dt: 0.1,
            ..Default::default()
        }
    }

    fn body() -> SimpleBody {
        SimpleBody { velocity: [0.0, 0.0, 20.0, 0.0], inverse_mass: 0.001, ..Default::default() }
    }

    #[test]
    fn world_hit_slows_the_car_along_its_heading() {
        // a = 50, curve(50) = 5 -> m = 5; X = -(1 * 5 * 0.44694445) = -2.2347223; v.z = 20 + X * dt = 19.776527
        let mut b = body();
        let mut i = inputs();
        i.world_hit = true;
        let mut s = CollisionState::default();
        let o = s.update(&cfg(), &CollisionTweaks::default(), &i, &mut b);
        assert!((b.velocity[2] - 19.776527).abs() < 1e-4, "{}", b.velocity[2]);
        assert_eq!(o, CollisionOutput::default());
    }

    #[test]
    fn catch_up_friction_scales_the_speed_loss_and_the_gate_blocks_it() {
        let mut b = body();
        let mut i = inputs();
        i.world_hit = true;
        i.catchup_enabled = true;
        i.catchup_friction = 2.0;
        CollisionState::default().update(&cfg(), &CollisionTweaks::default(), &i, &mut b);
        assert!((b.velocity[2] - (20.0 - 2.0 * 0.22347223)).abs() < 1e-4);
        // gate 4 (not above 4) and veh+0x150 = 2 (not below 2): no speed loss
        let mut b = body();
        i.gate = 4.0;
        i.veh_150 = 2.0;
        CollisionState::default().update(&cfg(), &CollisionTweaks::default(), &i, &mut b);
        assert_eq!(b.velocity[2], 20.0);
    }

    #[test]
    fn reversing_or_slow_cars_are_left_alone() {
        let mut b = body();
        let mut i = inputs();
        i.world_hit = true;
        i.fwd_mph = -50.0;
        CollisionState::default().update(&cfg(), &CollisionTweaks::default(), &i, &mut b);
        assert_eq!(b.velocity[2], 20.0);
    }

    #[test]
    fn recent_world_hit_pulls_the_yaw_rate_towards_the_target() {
        // time_world 0.1 < 0.5: strength understeer 0.5. d = rear - front = (0, 0, -2): inv = 0.5, fwd = 20, steering 0.3.
        // k = ((0.5 * 20) * 0.5) * 0.3 = 1.5, target = (-1.5) * 0.5 = -0.75; yaw = 0.25 (no contact bytes): delta = -1.0
        let mut b = body();
        b.angular = [0.0, 0.25, 0.0, 0.0];
        let mut i = inputs();
        i.time_world = 0.1;
        i.steer_neg = -0.3;
        CollisionState::default().update(&cfg(), &CollisionTweaks::default(), &i, &mut b);
        assert!((b.angular[1] + 0.75).abs() < 1e-6, "{:?}", b.angular);
    }

    #[test]
    fn same_sign_yaw_above_the_target_is_not_reduced_unless_the_hit_side_matches() {
        // yaw 2.0 and target 0.75 (same sign, larger): untouched without contact
        let mut b = body();
        b.angular = [0.0, 2.0, 0.0, 0.0];
        let mut i = inputs();
        i.time_world = 0.1;
        i.steer_neg = 0.3; // st = -0.3: k = -1.5, target = +0.75
        CollisionState::default().update(&cfg(), &CollisionTweaks::default(), &i, &mut b);
        assert_eq!(b.angular[1], 2.0);
        // world contact on the side of the rotation: the flip scale (0 by default) replaces the target, veh+0x138 and 0x14c are written
        i.world_hit = true;
        let o = CollisionState::default().update(&cfg(), &CollisionTweaks::default(), &i, &mut b);
        assert_eq!(o.veh_138.map(f32::to_bits), Some((-0.0f32).to_bits()));
        assert!(o.veh_14c_cleared);
        assert_eq!(b.angular[1], 0.0);
    }

    #[test]
    fn first_hit_damps_the_velocity_and_queues_one_aoe_event_per_window() {
        let mut b = body();
        let mut i = inputs();
        i.flag_1758 = false;
        i.time_car = 0.0;
        i.hit_point = [0.0, 0.0, 0.0];
        i.hit_normal = [0.0, 1.0, 0.0];
        i.position = [1.0, 0.5, 2.0];
        i.column0 = [1.0, 0.0, 0.0];
        i.slot = 7;
        let tw = CollisionTweaks { aoe_impulse: 3.0, ..Default::default() };
        let mut s = CollisionState::default();
        let o = s.update(&cfg(), &tw, &i, &mut b);
        assert!((b.velocity[2] - 18.0).abs() < 1e-5);
        let e = o.aoe.unwrap();
        // distance along the normal 0.5 < 1: +impulse; position = (1, 0.5, 2) + column 0
        assert_eq!((e.slot, e.impulse, e.position), (7, 3.0, [2.0, 0.5, 2.0]));
        assert_eq!(s.aoe_timer, 0.1);
        // the timer runs until 0.8 s, then re-arms
        let later = CollisionInputs { time_car: 9.0, dt: 0.5, ..i };
        s.update(&cfg(), &tw, &later, &mut b);
        assert_eq!(s.aoe_timer, 0.6);
        s.update(&cfg(), &tw, &later, &mut b);
        assert_eq!(s.aoe_timer, -1.0);
        i.position = [1.0, 5.0, 2.0];
        let o = s.update(&cfg(), &tw, &i, &mut b);
        assert_eq!(o.aoe.unwrap().impulse, -3.0);
    }

    #[test]
    fn object_decelerations_clamp_the_ratio_and_clear_the_counters() {
        // class 0: 3 / 2 -> clamped to 1; class 2: 2 / 8 = 0.25; curve 10 mph per ... X = -((10 * 0.44694445) * ratio)
        let mut b = body();
        let mut s = CollisionState { counts: [1, 0, 2], magnitudes: [3.0, 9.0, 2.0], ..Default::default() };
        let i = CollisionInputs { speed_mps: 10.0, ..inputs() };
        s.update(&cfg(), &CollisionTweaks::default(), &i, &mut b);
        assert_eq!(s.ratios, [1.0, 0.0, 0.25]);
        assert_eq!((s.counts, s.magnitudes), ([0; 3], [0.0; 3]));
        // dv = (4.4694445 + 1.1173611) * 0.1 = 0.5586806
        assert!((b.velocity[2] - (20.0 - 0.5586806)).abs() < 1e-4, "{}", b.velocity[2]);
    }

    #[test]
    fn first_update_clamps_upward_velocity_and_scripted_cars_stop() {
        let mut b = body();
        b.velocity = [1.0, 2.0, 3.0, 0.0];
        let mut i = inputs();
        i.update_count = 0;
        i.scripted = true;
        i.time_car = 0.4;
        i.flag_1758 = true;
        let mut s = CollisionState::default();
        s.update(&cfg(), &CollisionTweaks::default(), &i, &mut b);
        assert_eq!(b.velocity, [0.0; 4]);
        i.veh_4 = 1;
        i.time_world = 0.0;
        i.time_84 = 0.0;
        i.mode_is_3 = true;
        assert!(s.update(&cfg(), &CollisionTweaks::default(), &i, &mut b).flag_185c_set);
    }

    #[test]
    fn matches_the_original_bytes_on_the_golden_vectors() {
        use crate::golden::{close, parse, Row};
        let rows = parse(include_str!("../../../specs/data/vehicle-golden-collision.tsv"));
        assert!(rows.len() >= 80);
        let cfg_of = |m: &std::collections::HashMap<String, u32>| Collision {
            friction_speed_loss_per_second: Curve::new(Row::fv::<5>(m, "curve0").to_vec(), 180.0, 1.0),
            time_to_apply_yaw_correction_on_world_collisions: Row::f(m, "fc48"),
            time_to_apply_yaw_correction_on_car_collisions: Row::f(m, "fc4c"),
            understeer_on_world_collisions: Row::f(m, "fc50"),
            min_speed_to_apply_speed_loss_and_yaw_correction: Row::f(m, "fc58"),
            speed_to_max_deceleration_curve: Curve::new(Row::fv::<5>(m, "curve7c").to_vec(), 180.0, Row::f(m, "fscale7c")),
            light_object_effect_for_full_deceleration: Row::f(m, "fcc4"),
            medium_object_effect_for_full_deceleration: Row::f(m, "fcc8"),
            heavy_object_effect_for_full_deceleration: Row::f(m, "fccc"),
            damping_on_nemesis_collision: Row::f(m, "fcd4"),
            ..Default::default()
        };
        let mode_is_3 = false; // the global read by 0x791be0 is 6 in the file
        for (n, r) in rows.iter().enumerate() {
            let m = &r.inp;
            let cols = Row::fv::<12>(m, "fcols");
            let mut body = SimpleBody {
                inverse_mass: Row::f(m, "fmassinv"),
                columns: [[cols[0], cols[1], cols[2], cols[3]], [cols[4], cols[5], cols[6], cols[7]], [cols[8], cols[9], cols[10], cols[11]]],
                velocity: Row::fv::<4>(m, "fvel"),
                angular: Row::fv::<4>(m, "fang"),
                ..Default::default()
            };
            let (hit_point, hit_normal) = ([Row::f(m, "f64"), Row::f(m, "f68"), Row::f(m, "f6c")], [Row::f(m, "f74"), Row::f(m, "f78"), Row::f(m, "f7c")]);
            let gate = Row::f(m, "fgate");
            let inputs = CollisionInputs {
                normal_state: Row::i(m, "i67c") == 0x1d,
                wheels_on_ground: Row::i(m, "iwheels"),
                world_hit: Row::i(m, "bworld") != 0,
                car_hit: Row::i(m, "bcar") != 0,
                fwd_mph: Row::f(m, "ffwd"),
                gate,
                veh_150: Row::f(m, "f150"),
                time_car: Row::f(m, "f88"),
                time_world: Row::f(m, "f90"),
                time_84: Row::f(m, "f84"),
                steer_neg: Row::f(m, "f1724"),
                rear_mid: Row::fv::<3>(m, "frear"),
                front_mid: Row::fv::<3>(m, "ffront"),
                flag_1758: Row::i(m, "b1758") != 0,
                update_count: Row::i(m, "iupd"),
                veh_4: Row::i(m, "iveh4"),
                hit_point,
                hit_normal,
                position: [Row::f(m, "f175c"), Row::f(m, "f1760"), Row::f(m, "f1764")],
                column0: [Row::f(m, "f177c"), Row::f(m, "f1780"), Row::f(m, "f1784")],
                speed_mps: Row::f(m, "f17fc"),
                slot: Row::i(m, "islot"),
                mode_is_3,
                scripted: Row::i(m, "i67c") == 0x1a,
                catchup_enabled: Row::i(m, "icatch") != 0,
                catchup_friction: Row::f(m, "fcatchf"),
                dt: Row::f(m, "fdt"),
            };
            let mut st = CollisionState {
                counts: Row::iv::<3>(m, "icounts"),
                pending: [5.0; 3],
                magnitudes: Row::fv::<3>(m, "fmags"),
                ratios: [0.0; 3],
                aoe_timer: Row::f(m, "ftimer"),
            };
            let o = st.update(&cfg_of(m), &CollisionTweaks::default(), &inputs, &mut body);
            let w = &r.out;
            let ctx = format!("case {n}");
            for (k, (a, b)) in body.velocity.iter().zip(Row::fv::<4>(w, "fvel")).enumerate() {
                assert!(close(*a, b, 0), "{ctx} velocity[{k}] {a} vs {b}");
            }
            for (k, (a, b)) in body.angular.iter().zip(Row::fv::<4>(w, "fang")).enumerate() {
                assert!(close(*a, b, 0), "{ctx} angular[{k}] {a} vs {b}");
            }
            assert_eq!(o.veh_138.unwrap_or(0.0).to_bits() == Row::f(w, "f138").to_bits() || o.veh_138.is_none(), true, "{ctx} f138");
            if let Some(v) = o.veh_138 {
                assert_eq!(v.to_bits(), Row::f(w, "f138").to_bits(), "{ctx} f138");
            }
            assert_eq!(o.flag_185c_set, Row::i(w, "b185c") != 0, "{ctx} 185c");
            assert_eq!((st.counts, st.pending), (Row::iv::<3>(w, "icounts"), Row::fv::<3>(w, "fpend")), "{ctx} holder");
            assert_eq!(st.magnitudes, Row::fv::<3>(w, "fmags"), "{ctx} magnitudes");
            assert_eq!(st.ratios, Row::fv::<3>(w, "fratios"), "{ctx} ratios");
            assert_eq!(st.aoe_timer.to_bits(), Row::f(w, "ftimer").to_bits(), "{ctx} timer");
            assert_eq!(o.aoe.is_some() as u32, Row::i(w, "naoe"), "{ctx} aoe count");
            if let Some(e) = o.aoe {
                let a = Row::fv::<9>(w, "aoe");
                assert_eq!((e.cam_shake_time, e.cam_shake_scale, e.impulse, e.radius_proportion), (a[2], a[3], a[4], a[5]), "{ctx} aoe");
                assert_eq!(e.position, [a[6], a[7], a[8]], "{ctx} aoe position");
                assert_eq!(Row::i(w, "aoe.0"), e.slot, "{ctx} aoe slot");
            }
        }
    }
}
