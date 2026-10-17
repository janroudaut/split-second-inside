//! Drive torque and tyre forces for the four wheels: `0x8bff30(dt)` (called by step 21 of the update).
//!
//! Not a torque formula: it prepares the arguments of the per-wheel force routine (`tyre::Wheel::compute_forces`, called
//! for wheels 3, 2, 0, 1 in this order), runs the friction sub-steps, keeps the spins of the two wheels of an axle within
//! +-1 rad/s of their mean, then integrates the wheel rotations.

use crate::interface::CarBody;
use crate::tyre::{axis_angle_matrix, ForceInputs, Wheel, WheelParams};
use crate::wheel::{WheelRotation, SETTINGS_E0};

/// `.data` `0xd48708` (int, no tweak registration) and `0xd48704`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DriveTweaks {
    pub substeps: i32,
    pub axle_spin_band: f32,
}

impl Default for DriveTweaks {
    fn default() -> Self {
        Self { substeps: 2, axle_spin_band: 1.0 }
    }
}

/// Vehicle fields read by `0x8bff30`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct DriveInputs {
    /// `veh+0x1854`
    pub wheels_on_ground: u32,
    /// engine settings `+0x280` (rear), `+0x284` (front)
    pub rear_power: f32,
    pub front_power: f32,
    /// `veh+0x108`, `veh+0x10c`, `veh+0x110`
    pub e108: f32,
    pub e10c: f32,
    pub e110: f32,
    /// `veh+0x134`
    pub v134: f32,
    /// brake shares `veh+0x160` (rear), `veh+0x164` (front)
    pub brake_rear: f32,
    pub brake_front: f32,
    /// `veh+0x1c` (signed), `veh+0x30`, `veh+0x31`
    pub counter: i32,
    pub world_hit: bool,
    pub car_hit: bool,
    /// `veh+0x1724`
    pub steer_neg: f32,
    /// `veh+0x564`, `veh+0x6a4`
    pub skid: f32,
    pub grip_scale: f32,
    /// handling modifier per wheel `veh+0x7a4 + 4k`
    pub modifiers: [f32; 4],
    /// ray origin `veh+0x340 + 16k`, direction `veh+0x420 + 16k`, length `veh+0x400 + 4k`, hit normal `veh+0x460 + 16k`
    pub origins: [[f32; 4]; 4],
    pub dirs: [[f32; 4]; 4],
    pub lengths: [f32; 4],
    pub normals: [[f32; 4]; 4],
    /// vertical load per wheel `veh+0xc0 + 4k`
    pub loads: [f32; 4],
    /// ground flags `veh+0x18a6 + k`
    pub grounded: [bool; 4],
    /// `veh+0x12d`
    pub b12d: bool,
    pub dt: f32,
}

/// Wheels 0 and 1 are the front ones; `params[0]` front, `params[1]` rear.
pub fn run<B: CarBody>(wheels: &mut [Wheel; 4], front: &WheelParams, rear: &WheelParams, body: &mut B, i: &DriveInputs, t: &DriveTweaks) {
    let params_of = |k: usize| if k < 2 { front } else { rear };
    if i.wheels_on_ground > 0 {
        let rot = body.rotation_columns();
        let v = body.linear_velocity();
        let lat = ((v[1] * rot[0][1]) + (v[2] * rot[0][2])) + (rot[0][0] * v[0]);
        let mut sliding = false;
        if i.counter > 0 {
            if i.car_hit && lat > 0.0 {
                sliding = true;
            }
            if i.world_hit && 0.0 > lat {
                sliding = true;
            }
        }
        let steer = axis_angle_matrix([0.0, 1.0, 0.0, 0.0], i.steer_neg);
        let identity = [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0]];
        let rear_drive = ((i.e10c + i.e108) * i.e110) * i.rear_power;
        let front_drive = (i.front_power * i.e110) * i.e108;
        for k in [3usize, 2, 0, 1] {
            let (o, d, len) = (i.origins[k], i.dirs[k], i.lengths[k]);
            let point = [(d[0] * len) + o[0], (d[1] * len) + o[1], (d[2] * len) + o[2], (d[3] * len) + o[3]];
            let front_wheel = k < 2;
            let fi = ForceInputs {
                point,
                normal: i.normals[k],
                basis: if front_wheel { steer } else { identity },
                drive: if front_wheel { front_drive } else { rear_drive },
                brake: if front_wheel { i.brake_front } else { i.brake_rear },
                load: i.loads[k],
                a7: if front_wheel { 1.0 } else { i.v134 },
                modifier: i.modifiers[k] * i.grip_scale,
                skid: i.skid,
                dt: i.dt,
                sliding,
            };
            wheels[k].compute_forces(params_of(k), body, &fi);
        }
        let inv_dt = 1.0 / i.dt;
        let mut s = 0;
        if t.substeps > 0 {
            loop {
                s += 1;
                let frac = s as f32 / t.substeps as f32;
                for k in 0..4 {
                    wheels[k].substep(params_of(k), body, i.dt, inv_dt, frac);
                }
                if s >= t.substeps {
                    break;
                }
            }
        }
        for (a, b) in [(2usize, 3usize), (0, 1)] {
            let mean = (wheels[b].spin + wheels[a].spin) * 0.5;
            let (hi, lo) = (t.axle_spin_band + mean, mean - t.axle_spin_band);
            for k in [a, b] {
                let v = wheels[k].spin;
                if lo > v {
                    wheels[k].spin = lo;
                } else if v > hi {
                    wheels[k].spin = hi;
                }
            }
        }
    }
    for k in 0..4 {
        wheels[k].grounded = i.grounded[k];
        wheels[k].integrate_rotation(i.dt);
    }
}

impl Wheel {
    /// `0x8cdaa0`
    pub fn integrate_rotation(&mut self, dt: f32) {
        let mut r = WheelRotation { angle: self.angle, velocity: self.spin, extra_spin: self.extra_spin };
        r.integrate(SETTINGS_E0, dt);
        self.angle = r.angle;
        self.spin = r.velocity;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::golden::{close, parse, Row};
    use crate::interface::SimpleBody;
    use crate::Curve;
    use std::collections::HashMap;

    fn params(m: &HashMap<String, u32>, side: &str, n: [usize; 5]) -> WheelParams {
        let curve = |off: &str, len: usize| {
            let v = (0..len + 2).map(|j| Row::f(m, &format!("{side}.c{off}.{j}"))).collect::<Vec<_>>();
            Curve::new(v[..len].to_vec(), v[len], v[len + 1])
        };
        WheelParams {
            inertia: Row::f(m, &format!("{side}.e4")),
            lat_adhesive_limit: Row::f(m, &format!("{side}.e8")),
            long_adhesive_limit: Row::f(m, &format!("{side}.ec")),
            long_slip_ratio_to_grip: curve("0", n[0]),
            lat_slip_angle_to_grip: curve("70", n[1]),
            vertical_load_to_lateral_force: curve("f8", n[2]),
            speed_to_friction_downforce_factor: curve("140", n[3]),
            drift_angle_to_downforce_scale: curve("188", n[4]),
        }
    }

    #[test]
    fn airborne_car_only_integrates_the_wheel_rotations() {
        // no wheel on the ground: spin 10 + extra 2 over 0.1 s turns the wheel by 1.2 rad; the spin is inside +-80.45
        let mut wheels = [Wheel { spin: 10.0, extra_spin: 2.0, ..Default::default() }; 4];
        let mut body = crate::interface::SimpleBody::default();
        let i = DriveInputs { dt: 0.1, grounded: [true, false, false, true], ..Default::default() };
        let (p, q) = (WheelParams::default(), WheelParams::default());
        run(&mut wheels, &p, &q, &mut body, &i, &DriveTweaks::default());
        assert!((wheels[0].angle - 1.2).abs() < 1e-6 && wheels[0].spin == 10.0);
        assert!(wheels[0].grounded && !wheels[1].grounded && wheels[3].grounded);
        assert_eq!(body.velocity, [0.0; 4]);
        wheels[2].spin = 200.0;
        run(&mut wheels, &p, &q, &mut body, &i, &DriveTweaks::default());
        assert_eq!(wheels[2].spin, 80.45);
    }

    #[test]
    fn matches_the_original_bytes_on_the_golden_vectors() {
        let rows = parse(include_str!("../../../specs/data/vehicle-golden-drive.tsv"));
        assert!(rows.len() >= 60);
        let mut grounded_cases = 0;
        for (n, r) in rows.iter().enumerate() {
            let m = &r.inp;
            let cols = Row::fv::<12>(m, "fcols");
            let mut body = SimpleBody {
                inverse_mass: Row::f(m, "finvm"),
                inverse_inertia: Row::fv::<3>(m, "finvi"),
                com: Row::fv::<3>(m, "fcom"),
                columns: [[cols[0], cols[1], cols[2], cols[3]], [cols[4], cols[5], cols[6], cols[7]], [cols[8], cols[9], cols[10], cols[11]]],
                velocity: Row::fv::<4>(m, "fvel"),
                angular: Row::fv::<4>(m, "fang"),
                ..Default::default()
            };
            let front = params(m, "front", [10, 10, 10, 6, 6]);
            let rear = params(m, "rear", [10, 10, 10, 6, 6]);
            let mut wheels = [Wheel::default(); 4];
            for (k, w) in wheels.iter_mut().enumerate() {
                w.spin = Row::f(m, &format!("spin{k}"));
                w.extra_spin = Row::f(m, &format!("xspin{k}"));
            }
            let g = Row::iv::<4>(m, "bground");
            let i = DriveInputs {
                wheels_on_ground: Row::i(m, "iwheels"),
                rear_power: Row::f(m, "frp"),
                front_power: Row::f(m, "ffp"),
                e108: Row::f(m, "e108"),
                e10c: Row::f(m, "e10c"),
                e110: Row::f(m, "e110"),
                v134: Row::f(m, "f134"),
                brake_rear: Row::f(m, "b160"),
                brake_front: Row::f(m, "b164"),
                counter: Row::i(m, "icnt") as i32,
                world_hit: Row::i(m, "bworld") != 0,
                car_hit: Row::i(m, "bcar") != 0,
                steer_neg: Row::f(m, "f1724"),
                skid: Row::f(m, "f564"),
                grip_scale: Row::f(m, "f6a4"),
                modifiers: [Row::f(m, "m7a4"), Row::f(m, "m7a8"), Row::f(m, "m7ac"), Row::f(m, "m7b0")],
                origins: std::array::from_fn(|k| Row::fv::<4>(m, &format!("org{k}"))),
                dirs: std::array::from_fn(|k| Row::fv::<4>(m, &format!("dir{k}"))),
                lengths: std::array::from_fn(|k| Row::f(m, &format!("len{k}"))),
                normals: std::array::from_fn(|k| Row::fv::<4>(m, &format!("nrm{k}"))),
                loads: [Row::f(m, "ld0"), Row::f(m, "ld1"), Row::f(m, "ld2"), Row::f(m, "ld3")],
                grounded: [g[0] != 0, g[1] != 0, g[2] != 0, g[3] != 0],
                b12d: Row::i(m, "b12d") != 0,
                dt: Row::f(m, "fdt"),
            };
            grounded_cases += (i.wheels_on_ground > 0) as u32;
            run(&mut wheels, &front, &rear, &mut body, &i, &DriveTweaks::default());
            let w = &r.out;
            let ctx = format!("case {n}");
            for k in 0..4 {
                let want = Row::fv::<4>(w, "fvel");
                if k == 0 {
                    for (j, (a, b)) in body.velocity.iter().zip(want).enumerate() {
                        assert!(close(*a, b, 0), "{ctx} velocity[{j}] {a} vs {b}");
                    }
                    for (j, (a, b)) in body.angular.iter().zip(Row::fv::<4>(w, "fang")).enumerate() {
                        assert!(close(*a, b, 0), "{ctx} angular[{j}] {a} vs {b}");
                    }
                }
                let o = |j: usize| f32::from_bits(Row::i(w, &format!("w{k}.{j}")));
                let wh = &wheels[k];
                let fields: Vec<(&str, f32, usize)> = vec![
                    ("contact.x", wh.contact[0], 0), ("contact.y", wh.contact[1], 1), ("contact.z", wh.contact[2], 2), ("contact.w", wh.contact[3], 3),
                    ("dir_long.x", wh.dir_long[0], 4), ("dir_long.y", wh.dir_long[1], 5), ("dir_long.z", wh.dir_long[2], 6),
                    ("dir_lat.x", wh.dir_lat[0], 8), ("dir_lat.y", wh.dir_lat[1], 9), ("dir_lat.z", wh.dir_lat[2], 10),
                    ("normal.x", wh.normal[0], 12), ("normal.y", wh.normal[1], 13), ("normal.z", wh.normal[2], 14), ("normal.w", wh.normal[3], 15),
                    ("angle", wh.angle, 0x44 / 4), ("spin", wh.spin, 0x48 / 4), ("m_lat", wh.eff_mass_lat, 0x4c / 4), ("m_long", wh.eff_mass_long, 0x50 / 4),
                    ("m_series", wh.eff_mass_series, 0x54 / 4), ("inertia", wh.inertia, 0x58 / 4), ("slip_ratio", wh.slip_ratio, 0x5c / 4),
                    ("slip_angle", wh.slip_angle, 0x60 / 4), ("slip_speed", wh.slip_speed, 0x64 / 4), ("lateral_speed", wh.lateral_speed, 0x68 / 4),
                    ("grip_long", wh.grip_long, 0x6c / 4), ("grip_lat", wh.grip_lat, 0x70 / 4), ("acc_long", wh.acc_long, 0x74 / 4),
                    ("acc_lat", wh.acc_lat, 0x78 / 4), ("limit_lat", wh.limit_lat, 0x7c / 4), ("limit_long", wh.limit_long, 0x80 / 4),
                    ("extra_spin", wh.extra_spin, 0x84 / 4), ("force_long_max", wh.force_long_max, 0x8c / 4), ("force_lat_max", wh.force_lat_max, 0x90 / 4),
                    ("o94", wh.o94, 0x94 / 4), ("o98", wh.o98, 0x98 / 4), ("o9c", wh.o9c, 0x9c / 4), ("oa0", wh.oa0, 0xa0 / 4),
                    ("o2f8", wh.o2f8, 0xa4 / 4), ("o2fc", wh.o2fc, 0xa4 / 4 + 1),
                ];
                for (name, got, idx) in fields {
                    let want = o(idx);
                    assert!(close(got, want, 0), "{ctx} wheel {k} {name}: {got} vs {want} ({:08x} vs {:08x})", got.to_bits(), want.to_bits());
                }
                let flags = Row::i(w, &format!("w{k}.{}", 0x88 / 4));
                assert_eq!(((flags & 0xff) != 0, ((flags >> 8) & 0xff) != 0), (wh.saturated, wh.grounded), "{ctx} wheel {k} flags");
            }
        }
        assert!(grounded_cases > 30);
    }
}
