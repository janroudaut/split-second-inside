//! Update of the Nemesis keyframed truck `0x7d4740(this = model, dt)` (`SplitSecondNemesis::cNemesisKeyframedPhysicsComponent`).
//!
//! The contact block `[model+0xd4]` is filled by `0x82fdd0` and `0x82fa50` before this function and consumed by `0x830bd0`
//! afterwards; those helpers are not ported: the block is plain data here. The pose handed back to the keyframed
//! children (`0xb13030`, `0x830bd0`) is returned as a request.

use crate::curve::Curve;
use crate::interface::CarBody;
use crate::kinematics::MPH_PER_MPS;
use crate::nemesis::NemesisTruck;

const MPS_PER_MPH: f32 = 0.44694445; // 0xba7b7c
const GRAVITY: f32 = 9.81000042; // 0xbe9ba4
const HALF_PI: f32 = 1.57079637; // 0xbaba60
const DEG_TO_RAD: f32 = 0.0174532924; // 0xba4c8c
const RAD_TO_DEG: f32 = 57.2957764; // 0xbb8da0
const MIN_TURN_SPEED: f32 = 5.0; // 0xbc17a8
const ACCEL_FADE_MPH: f32 = 35.0; // 0xc1a5a8
const MIN_STEER_RAD: f32 = 0.001; // 0xba1648

/// Tweaks `MGF/NemesisTruckPhysics/*` (`.data` `0xd3c094`, `0xd3c09c`, `0xd3c0a4`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TruckTweaks {
    pub max_off_course: f32,
    pub correction_ang_vel_scaler: f32,
    pub min_off_course: f32,
}

impl Default for TruckTweaks {
    fn default() -> Self {
        Self { max_off_course: 25.0, correction_ang_vel_scaler: 0.5, min_off_course: 2.0 }
    }
}

/// One entry of the contact block (stride 0x70 from `block+0x160`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TruckContact {
    /// `+0x160`: velocity change per unit of `weight * dt / mass`
    pub force: [f32; 4],
    /// `+0x170`: force that acts at the block point
    pub arm_force: [f32; 4],
    /// `+0x1b4`
    pub weight: f32,
}

/// The parts of the block `[model+0xd4]` this update reads and writes.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TruckBlock {
    pub contacts: [TruckContact; 4],
    /// `block+0x50 + 0x10 k`
    pub points: [[f32; 4]; 4],
    /// `block+0x3a0`: angular accumulator
    pub torque: [f32; 4],
}

/// Fields of the model object.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TruckModel {
    /// `+0x04` (passed to `0xb13030`)
    pub f04: u32,
    /// `+0x14` speed
    pub speed: f32,
    /// `+0x18`
    pub enabled: bool,
    /// `+0x20` velocity being built (the body velocity after gravity, steering and acceleration)
    pub velocity: [f32; 4],
    /// `+0x30` angular velocity being built, `+0x40` off-course correction
    pub angular: [f32; 4],
    pub correction: [f32; 4],
    /// `+0x60`: previous orientation rows dotted with the new velocity
    pub heading_dots: [f32; 3],
    /// `+0x70` steering input, `+0x74` throttle, `+0x78` brake
    pub steer_in: f32,
    pub throttle: f32,
    pub brake: f32,
    /// `+0x7d`, `+0x7e`
    pub b7d: bool,
    pub b7e: bool,
    /// `+0x80`, `+0x90`, `+0xa0`: orientation rows of the previous update
    pub rows: [[f32; 3]; 3],
    /// `+0xb0`: previous position
    pub position: [f32; 3],
    /// `+0xc0` wheelbase, `+0xc4` steering angle (degrees), `+0xc8` its target
    pub wheelbase: f32,
    pub angle: f32,
    pub target_angle: f32,
    /// `+0xd8` top speed copy, `+0xdc` distance accumulator
    pub top_speed: f32,
    pub distance: f32,
    /// `+0xe0..0x10c`: orientation of the trailer frame relative to the body (3 rows of 4)
    pub frame: [[f32; 4]; 3],
    /// `+0x110..`: children whose `0x830bd0(dt)` runs after the update
    pub children: [bool; 4],
}

/// What the update asks of the keyframed children.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TruckPoseRequest {
    pub position: [f32; 3],
    pub orientation: [f32; 4],
    pub inverse_dt: f32,
    pub f04: u32,
    pub children: [bool; 4],
}

fn abs(x: f32) -> f32 {
    if 0.0 > x { -0.0 - x } else { x }
}

fn eval_abs(c: &Curve, x: f32) -> f32 {
    c.eval(abs(x))
}

impl TruckModel {
    /// `0x7d4740`; returns `None` when the model is disabled.
    pub fn update<B: CarBody>(&mut self, s: &NemesisTruck, t: &TruckTweaks, blk: &mut TruckBlock, body: &mut B, dt: f32) -> Option<TruckPoseRequest> {
        if !self.enabled {
            return None;
        }
        let rows = body.rotation_columns();
        let mass = s.mass;
        for k in 0..4 {
            let c = blk.contacts[k];
            if !(c.weight > 0.0) {
                continue;
            }
            let v = body.linear_velocity();
            let t0 = c.weight * dt;
            let t1 = t0 / mass;
            body.set_linear_velocity([(c.force[0] * t1) + v[0], (c.force[1] * t1) + v[1], (c.force[2] * t1) + v[2], (c.force[3] * t1) + v[3]]);
            let p = blk.points[k];
            let (px, py, pz) = (-0.0 - p[0], -0.0 - p[1], -0.0 - p[2]);
            let a = c.arm_force;
            let t4 = t0 * (a[0] * -1.0);
            let t5 = (a[1] * -1.0) * t0;
            let t9 = (a[2] * -1.0) * t0;
            let t7 = (py * t4) - (t5 * px);
            let t11 = (t9 * px) - (pz * t4);
            let t13 = (t5 * pz) - (t9 * py);
            let (m, b) = (&self.frame, &rows);
            let t2 = ((m[1][0] * b[2][1]) + (b[2][0] * m[0][0])) + (b[2][2] * m[2][0]);
            let t8 = ((m[1][0] * b[1][1]) + (b[1][0] * m[0][0])) + (b[1][2] * m[2][0]);
            let t12 = ((m[1][0] * b[0][1]) + (b[0][0] * m[0][0])) + (b[0][2] * m[2][0]);
            let t14 = ((m[2][1] * b[2][2]) + (m[1][1] * b[2][1])) + (b[2][0] * m[0][1]);
            let t15 = ((m[2][1] * b[1][2]) + (m[1][1] * b[1][1])) + (b[1][0] * m[0][1]);
            let t16 = ((m[2][1] * b[0][2]) + (m[1][1] * b[0][1])) + (b[0][0] * m[0][1]);
            let t17 = ((b[0][1] * m[1][2]) + (b[0][2] * m[2][2])) + (b[0][0] * m[0][2]);
            let t18 = ((b[1][1] * m[1][2]) + (b[1][2] * m[2][2])) + (b[1][0] * m[0][2]);
            let t19 = ((b[2][1] * m[1][2]) + (b[2][2] * m[2][2])) + (b[2][0] * m[0][2]);
            blk.torque[0] = blk.torque[0] + (((t2 * t7) + (t8 * t11)) + (t12 * t13));
            blk.torque[1] = (((t14 * t7) + (t15 * t11)) + (t16 * t13)) + blk.torque[1];
            blk.torque[2] = ((t13 * t17) + ((t11 * t18) + (t7 * t19))) + blk.torque[2];
            blk.torque[3] = 0.0 + blk.torque[3];
        }
        let v = body.linear_velocity();
        self.velocity = v;
        let dv = ((mass * GRAVITY) * dt) / mass;
        let ndv = -0.0 - dv;
        let zero = ndv * 0.0;
        self.velocity = [zero + v[0], v[1] + ndv, v[2] + zero, zero + v[3]];
        let u = self.velocity;
        self.speed = (((u[2] * u[2]) + (u[1] * u[1])) + (u[0] * u[0])).sqrt();
        self.distance = (((self.speed + self.speed) * dt) * HALF_PI) + self.distance;
        if !self.b7d || self.b7e {
            self.steer(s, t, blk, body, dt);
        }
        if body.motion_type() != 7 {
            body.set_linear_velocity(self.velocity);
        }
        let u = self.velocity;
        let r = &self.rows;
        self.heading_dots = [
            ((r[0][2] * u[2]) + (r[0][1] * u[1])) + (r[0][0] * u[0]),
            ((r[1][2] * u[2]) + (r[1][1] * u[1])) + (r[1][0] * u[0]),
            ((r[2][2] * u[2]) + (r[2][1] * u[1])) + (u[0] * r[2][0]),
        ];
        let pos = body.origin();
        self.position = pos;
        let rot = body.rotation_columns();
        self.rows = [[rot[0][0], rot[0][1], rot[0][2]], [rot[1][0], rot[1][1], rot[1][2]], [rot[2][0], rot[2][1], rot[2][2]]];
        Some(TruckPoseRequest { position: pos, orientation: body.orientation(), inverse_dt: 1.0 / dt, f04: self.f04, children: self.children })
    }

    fn steer<B: CarBody>(&mut self, s: &NemesisTruck, t: &TruckTweaks, blk: &mut TruckBlock, body: &mut B, dt: f32) {
        let rows = body.rotation_columns();
        self.target_angle = -0.0 - (s.max_steer_angle * self.steer_in);
        self.angle = self.angle - ((1.0 - s.steer_damping) * (self.angle - self.target_angle));
        let rad = self.angle * DEG_TO_RAD;
        let sin_a = (rad as f64).sin() as f32;
        let rate = (sin_a * self.speed) / self.wheelbase;
        let up = rows[1];
        self.angular = [up[0] * rate, up[1] * rate, up[2] * rate, up[3] * rate];
        let u = self.velocity;
        if self.speed > MIN_TURN_SPEED {
            let len2 = ((u[0] * u[0]) + (u[2] * u[2])) + (u[1] * u[1]);
            let inv = if len2 == 0.0 { 0.0 } else { 1.0 / len2.sqrt() };
            let (ny, nz) = (u[1] * inv, u[2] * inv);
            let c2 = rows[2];
            let mut dot = ((c2[2] * nz) + (c2[1] * ny)) + ((inv * u[0]) * c2[0]);
            dot = if -1.0 > dot { -1.0 } else if dot > 1.0 { 1.0 } else { dot };
            let theta = ((dot as f64).acos() as f32) * RAD_TO_DEG;
            if theta > t.min_off_course {
                self.correction = up;
                let ratio = theta / t.max_off_course;
                let mut ratio = if 0.0 > ratio { 0.0 } else if ratio > 1.0 { 1.0 } else { ratio };
                let c0 = rows[0];
                let side = ((u[2] * c0[2]) + (u[1] * c0[1])) + (c0[0] * u[0]);
                if side > 0.0 {
                    ratio *= -1.0;
                }
                let k = -0.0 - (t.correction_ang_vel_scaler * ratio);
                for lane in &mut self.correction {
                    *lane = k * *lane;
                }
            } else {
                self.correction = [0.0; 4];
            }
        } else {
            self.correction = [0.0; 4];
        }
        for i in 0..4 {
            self.angular[i] = self.correction[i] + self.angular[i];
        }
        for i in 0..4 {
            self.angular[i] = blk.torque[i] + self.angular[i];
        }
        if body.motion_type() != 7 {
            body.set_angular_velocity(self.angular);
        }
        if abs(rad) > MIN_STEER_RAD {
            let c0 = rows[0];
            let radius = self.wheelbase / sin_a;
            let a = (((self.speed * self.speed) * s.mass) / radius * dt) / s.mass;
            for i in 0..4 {
                self.velocity[i] = (c0[i] * a) + self.velocity[i];
            }
        }
        let mph = self.speed * MPH_PER_MPS;
        let acc = eval_abs(&s.acceleration_vs_speed, mph) * MPS_PER_MPH;
        let dec = eval_abs(&s.deceleration_vs_speed, mph) * MPS_PER_MPH;
        let acc = if self.speed * MPH_PER_MPS > ACCEL_FADE_MPH { eval_abs(&s.accel_multiplier_vs_steer_angle, self.angle) * acc } else { acc };
        self.top_speed = s.top_speed;
        let net = (-0.0 - (self.brake * dec)) + (self.throttle * acc);
        let d = ((net * s.mass) * dt) / s.mass;
        let c2 = rows[2];
        for i in 0..4 {
            self.velocity[i] = (c2[i] * d) + self.velocity[i];
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::golden::{close, parse, Row};
    use crate::interface::{InertiaView, RigidBodyCommands, RigidBodyView, SimpleBody};
    use std::collections::HashMap;

    fn curve(m: &HashMap<String, u32>, name: &str) -> Curve {
        let mut v = Vec::new();
        let mut j = 0;
        while let Some(x) = m.get(&format!("{name}.{j}")) {
            v.push(f32::from_bits(*x));
            j += 1;
        }
        let n = v.len() - 2;
        Curve::new(v[..n].to_vec(), v[n], v[n + 1])
    }

    /// `SimpleBody` plus the motion type byte.
    struct Keyframed(SimpleBody, u8);
    impl RigidBodyView for Keyframed {
        fn mass(&self) -> f32 {
            self.0.mass()
        }
        fn origin(&self) -> [f32; 3] {
            self.0.origin()
        }
        fn center_of_mass(&self) -> [f32; 3] {
            self.0.center_of_mass()
        }
        fn orientation(&self) -> [f32; 4] {
            self.0.orientation()
        }
        fn rotation_columns(&self) -> [[f32; 4]; 3] {
            self.0.rotation_columns()
        }
        fn linear_velocity(&self) -> [f32; 4] {
            self.0.linear_velocity()
        }
        fn angular_velocity(&self) -> [f32; 4] {
            self.0.angular_velocity()
        }
        fn motion_type(&self) -> u8 {
            self.1
        }
    }
    impl RigidBodyCommands for Keyframed {
        fn set_linear_velocity(&mut self, v: [f32; 4]) {
            self.0.set_linear_velocity(v)
        }
        fn set_angular_velocity(&mut self, w: [f32; 4]) {
            self.0.set_angular_velocity(w)
        }
        fn apply_impulse(&mut self, i: [f32; 4]) {
            self.0.apply_impulse(i)
        }
        fn apply_force_at_point(&mut self, dt: f32, f: [f32; 4], p: [f32; 4]) {
            self.0.apply_force_at_point(dt, f, p)
        }
        fn apply_force(&mut self, dt: f32, f: [f32; 4]) {
            self.0.apply_force(dt, f)
        }
        fn apply_torque(&mut self, dt: f32, t: [f32; 4]) {
            self.0.apply_torque(dt, t)
        }
        fn set_position(&mut self, p: [f32; 4]) {
            self.0.set_position(p)
        }
        fn set_orientation(&mut self, q: [f32; 4]) {
            self.0.set_orientation(q)
        }
    }
    impl InertiaView for Keyframed {
        fn inverse_inertia_world(&self) -> [[f32; 4]; 3] {
            self.0.inverse_inertia_world()
        }
        fn inverse_mass(&self) -> f32 {
            self.0.inverse_mass()
        }
    }
    impl crate::crash_ctx::CornerWorld for Keyframed {
        fn set_aabb(&self, _: [f32; 4], _: [f32; 4]) {}
        fn cast(&self, _: [f32; 4], _: [f32; 4]) -> Option<[f32; 3]> {
            None
        }
    }
    impl crate::crash_machine::CrashBody for Keyframed {
        fn shape_bounds(&self) -> ([f32; 3], [f32; 3]) {
            self.0.shape_bounds()
        }
        fn inverse_inertia_diagonal(&self) -> [f32; 3] {
            self.0.inverse_inertia_diagonal()
        }
    }
    impl CarBody for Keyframed {
        fn force_and_spin(&mut self, v: [f32; 4], dt: f32) {
            self.0.force_and_spin(v, dt)
        }
    }

    #[test]
    fn matches_the_original_bytes_on_the_golden_vectors() {
        let rows = parse(include_str!("../../../specs/data/vehicle-golden-truck.tsv"));
        assert!(rows.len() >= 120);
        let (mut steered, mut off_course, mut turned, mut pose) = (0, 0, 0, 0);
        for (n, r) in rows.iter().enumerate() {
            let m = &r.inp;
            let body = Row::fv::<12>(m, "fbody");
            let mut b = Keyframed(
                SimpleBody {
                    inverse_mass: 0.001,
                    columns: [[body[0], body[1], body[2], body[3]], [body[4], body[5], body[6], body[7]], [body[8], body[9], body[10], body[11]]],
                    origin: { let p = Row::fv::<4>(m, "fpos"); [p[0], p[1], p[2]] },
                    orientation: Row::fv::<4>(m, "fquat"),
                    velocity: Row::fv::<4>(m, "fvel"),
                    angular: Row::fv::<4>(m, "fang"),
                    ..Default::default()
                },
                Row::i(m, "imt") as u8,
            );
            let s = NemesisTruck {
                mass: Row::f(m, "s0"),
                max_steer_angle: Row::f(m, "s4"),
                top_speed: Row::f(m, "s8"),
                steer_damping: Row::f(m, "s15c"),
                acceleration_vs_speed: curve(m, "c0c"),
                deceleration_vs_speed: curve(m, "c54"),
                accel_multiplier_vs_steer_angle: curve(m, "c114"),
                ..Default::default()
            };
            let f = Row::fv::<12>(m, "fframe");
            let rp = Row::fv::<9>(m, "frows");
            let ch = Row::iv::<4>(m, "ichildren");
            let mut model = TruckModel {
                f04: Row::i(m, "if04"),
                enabled: Row::i(m, "ien") != 0,
                steer_in: Row::f(m, "m70"),
                throttle: Row::f(m, "m74"),
                brake: Row::f(m, "m78"),
                b7d: Row::i(m, "ib7d") != 0,
                b7e: Row::i(m, "ib7e") != 0,
                rows: [[rp[0], rp[1], rp[2]], [rp[3], rp[4], rp[5]], [rp[6], rp[7], rp[8]]],
                wheelbase: Row::f(m, "mc0"),
                angle: Row::f(m, "mc4"),
                distance: Row::f(m, "mdc"),
                frame: [[f[0], f[1], f[2], f[3]], [f[4], f[5], f[6], f[7]], [f[8], f[9], f[10], f[11]]],
                children: [ch[0] != 0, ch[1] != 0, ch[2] != 0, ch[3] != 0],
                ..Default::default()
            };
            let mut blk = TruckBlock::default();
            for k in 0..4 {
                blk.contacts[k] = TruckContact { force: Row::fv::<4>(m, &format!("force{k}")), arm_force: Row::fv::<4>(m, &format!("arm{k}")), weight: Row::f(m, &format!("w{k}")) };
                blk.points[k] = Row::fv::<4>(m, &format!("pt{k}"));
            }
            blk.torque = Row::fv::<4>(m, "ftq");
            let req = model.update(&s, &TruckTweaks::default(), &mut blk, &mut b, Row::f(m, "fdt"));
            let w = &r.out;
            let ctx = format!("case {n}");
            let chk = |name: &str, got: &[f32], want: &[f32]| {
                for (j, (a, c)) in got.iter().zip(want).enumerate() {
                    assert!(close(*a, *c, 0), "{ctx} {name}[{j}]: {a} vs {c} ({:08x} vs {:08x})", a.to_bits(), c.to_bits());
                }
            };
            chk("body velocity", &b.0.velocity, &Row::fv::<4>(w, "fvel"));
            chk("body angular", &b.0.angular, &Row::fv::<4>(w, "fang"));
            chk("block torque", &blk.torque, &Row::fv::<4>(w, "ftq"));
            if req.is_none() {
                assert_eq!(Row::i(w, "nb13"), 0, "{ctx}");
                continue;
            }
            chk("speed", &[model.speed], &[Row::f(w, "m14")]);
            chk("velocity", &model.velocity, &Row::fv::<4>(w, "m20"));
            chk("angular", &model.angular, &Row::fv::<4>(w, "m30"));
            chk("correction", &model.correction, &Row::fv::<4>(w, "m40"));
            chk("heading dots", &model.heading_dots, &Row::fv::<3>(w, "m60"));
            let rows9 = [model.rows[0], model.rows[1], model.rows[2]].concat();
            chk("rows", &rows9, &Row::fv::<9>(w, "m80"));
            chk("position", &model.position, &Row::fv::<3>(w, "mb0"));
            chk("angle", &[model.angle, model.target_angle, model.distance], &[Row::f(w, "mc4"), Row::f(w, "mc8"), Row::f(w, "mdc")]);
            let req = req.unwrap();
            assert_eq!(Row::i(w, "nb13"), 1, "{ctx}");
            chk("pose position", &req.position, &Row::fv::<3>(w, "b13pos"));
            chk("pose orientation", &req.orientation, &Row::fv::<4>(w, "b13quat"));
            chk("pose inverse dt", &[req.inverse_dt], &[Row::f(w, "b13inv")]);
            assert_eq!(req.f04, Row::i(w, "b13f04"), "{ctx}");
            assert_eq!(req.children.iter().filter(|c| **c).count() as u32, Row::i(w, "n830"), "{ctx}");
            steered += (!model.b7d || model.b7e) as u32;
            off_course += (model.correction != [0.0; 4]) as u32;
            turned += (model.angular[0] != 0.0) as u32;
            pose += 1;
        }
        assert!(steered > 30 && off_course > 5 && turned > 30 && pose > 100, "{steered} {off_course} {turned} {pose}");
    }

    fn truck() -> (NemesisTruck, TruckModel, TruckBlock) {
        let s = NemesisTruck { mass: 1000.0, acceleration_vs_speed: Curve::new(vec![4.0, 4.0], 100.0, 1.0), ..Default::default() };
        let m = TruckModel { enabled: true, wheelbase: 5.0, ..Default::default() };
        (s, m, TruckBlock::default())
    }

    #[test]
    fn disabled_model_does_nothing_and_gravity_pulls_the_velocity_down_by_g_dt() {
        let (s, mut m, mut blk) = truck();
        let mut b = SimpleBody::default();
        m.enabled = false;
        assert!(m.update(&s, &TruckTweaks::default(), &mut blk, &mut b, 0.1).is_none() && b.velocity == [0.0; 4]);
        // enabled, steering block skipped (byte 0x7d set, 0x7e clear): dv = (1000 * 9.81 * 0.1) / 1000 = 0.981
        m.enabled = true;
        m.b7d = true;
        let req = m.update(&s, &TruckTweaks::default(), &mut blk, &mut b, 0.1).unwrap();
        assert!((b.velocity[1] + 0.981).abs() < 1e-5 && b.velocity[0] == 0.0 && (m.speed - 0.981).abs() < 1e-5);
        assert!((req.inverse_dt - 10.0).abs() < 1e-5);
    }

    #[test]
    fn throttle_accelerates_along_the_heading_and_the_off_course_correction_turns_it_back() {
        // v = (0, 0, 10): throttle 1, curve 4 -> acc = 4 * 0.44694445 = 1.7877778 m/s^2 -> v.z = 10 + 0.17877778
        // gravity tilts the velocity 5.6 degrees below the heading: theta = 5.607, ratio = 0.2243, no flip (side = 0),
        // correction = up * -(0.5 * 0.2243) = (0, -0.1121, 0)
        let (s, mut m, mut blk) = truck();
        let mut b = SimpleBody { velocity: [0.0, 0.0, 10.0, 0.0], ..Default::default() };
        m.throttle = 1.0;
        m.update(&s, &TruckTweaks::default(), &mut blk, &mut b, 0.1).unwrap();
        assert!((b.velocity[2] - 10.178778).abs() < 1e-4, "{:?}", b.velocity);
        assert!((m.correction[1] + 0.1121).abs() < 1e-3, "{:?}", m.correction);
        assert!((b.angular[1] + 0.1121).abs() < 1e-3);
    }
}
