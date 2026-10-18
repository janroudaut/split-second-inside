//! The kinematic snapshot of the vehicle (`veh+0x175c..0x1850`), captured by `0x8be590` once per update, and the ground frame of
//! `0x8be1d0` that it builds from the wheel contacts.
//!
//! ```text
//! +0x175c position (origin)    +0x17bc linear velocity      +0x17fc speed          +0x1824 frame row 0 (lateral)
//! +0x177c column 0             +0x17cc angular velocity     +0x1800 heading angle  +0x1834 frame row 1 (ground normal, "G")
//! +0x178c column 1             +0x17dc previous linear      +0x1804 local velocity +0x1844 frame row 2 (forward)
//! +0x179c column 2             +0x17ec previous angular     +0x1814 local direction
//! ```
//!
//! Not ported: `0x8bc000` (world centre of mass at `+0x176c`, computed from the previous update's columns), `0x8cf9d0` (chassis
//! holder, only when `veh+0x1868` is set) and the quaternion of the columns at `+0x17ac` (`0x579a40`).

use crate::ground::{AirTweaks, Ground};
use crate::interface::RigidBodyView;
use crate::kinematics::MPH_PER_MPS;

/// Largest dot product between a ray direction and its normal that a wheel must beat to give the ground normal (`0xc3526c`).
const BEST_DOT_FLOOR: f32 = -9.99;
const SPEED_EPSILON: f32 = 1.0e-5; // 0xc38cb8
const MIN_SQUARED_SPEED_FOR_ANGLE: f32 = 0.1; // 0xba0d5c
const MIN_FORWARD_LENGTH_SQUARED: f32 = 1.0e-6; // 0xc35218

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Snapshot {
    pub position: [f32; 3],
    pub cols: [[f32; 3]; 3],
    pub linear: [f32; 3],
    pub angular: [f32; 3],
    pub prev_linear: [f32; 3],
    pub prev_angular: [f32; 3],
    pub speed: f32,
    pub angle: f32,
    pub local_velocity: [f32; 3],
    pub direction: [f32; 3],
    /// rows: lateral, ground normal, forward
    pub frame: [[f32; 3]; 3],
}

impl Default for Snapshot {
    fn default() -> Self {
        Self {
            position: [0.0; 3],
            cols: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
            linear: [0.0; 3],
            angular: [0.0; 3],
            prev_linear: [0.0; 3],
            prev_angular: [0.0; 3],
            speed: 0.0,
            angle: 0.0,
            local_velocity: [0.0; 3],
            direction: [0.0, 0.0, 1.0],
            frame: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
        }
    }
}

/// What the ground frame reads of the wheel contacts.
#[derive(Clone, Copy, Debug)]
pub struct WheelContacts {
    pub grounded: [bool; 4],
    pub dir: [[f32; 4]; 4],
    pub normal: [[f32; 4]; 4],
    pub wheels_on_ground: u32,
}

fn sq3(v: [f32; 3]) -> f32 {
    (v[0] * v[0] + v[1] * v[1]) + v[2] * v[2]
}

impl Snapshot {
    /// `0x8be1d0`
    pub fn ground_frame(&mut self, w: &WheelContacts) {
        let mut best = BEST_DOT_FLOOR;
        let mut g = [0.0f32; 3];
        for k in 0..4 {
            if !w.grounded[k] {
                continue;
            }
            let (d, n) = (w.dir[k], w.normal[k]);
            let dot = ((d[2] * n[2]) + (d[1] * n[1])) + (d[0] * n[0]);
            if dot > best {
                g = [n[0], n[1], n[2]];
                best = dot;
            }
        }
        if w.wheels_on_ground == 0 {
            return;
        }
        self.frame[1] = g;
        let mut f = self.cols[2];
        if MIN_FORWARD_LENGTH_SQUARED > sq3(f) {
            let (c1, v) = (self.cols[1], self.linear);
            let dot = ((c1[2] * v[2]) + (c1[1] * v[1])) + (c1[0] * v[0]);
            let s = if 0.0 > dot { -1.0 } else { 1.0 };
            f = [c1[0] * s, c1[1] * s, c1[2] * s];
        }
        let len = (sq3(f)).sqrt();
        let inv = if len == 0.0 { 0.0 } else { 1.0 / len };
        let f = [f[0] * inv, f[1] * inv, f[2] * inv];
        self.frame[2] = f;
        self.frame[0] = [(g[1] * f[2]) - (g[2] * f[1]), (f[0] * g[2]) - (g[0] * f[2]), (g[0] * f[1]) - (f[0] * g[1])];
    }

    /// `0x8be590` (with the ground-state tail): copies the body state, derives speed and the local velocity, rebuilds the ground frame.
    pub fn capture(&mut self, body: &impl RigidBodyView, w: &WheelContacts, ground: &mut Ground, air: &AirTweaks) {
        let o = body.origin();
        self.position = o;
        let c = body.rotation_columns();
        self.cols = [[c[0][0], c[0][1], c[0][2]], [c[1][0], c[1][1], c[1][2]], [c[2][0], c[2][1], c[2][2]]];
        self.prev_linear = self.linear;
        self.prev_angular = self.angular;
        let (v, a) = (body.linear_velocity(), body.angular_velocity());
        self.linear = [v[0], v[1], v[2]];
        self.angular = [a[0], a[1], a[2]];
        self.speed = (((v[0] * v[0]) + (v[1] * v[1])) + (v[2] * v[2])).sqrt();
        self.ground_frame(w);
        let [r0, r1, r2] = self.frame;
        let (vx, vy, vz) = (v[0], v[1], v[2]);
        let lx = ((r0[1] * vy) + (r0[2] * vz)) + (vx * r0[0]);
        let ly = ((r1[1] * vy) + (r1[2] * vz)) + (vx * r1[0]);
        let lz = ((r2[1] * vy) + (r2[2] * vz)) + (vx * r2[0]);
        self.local_velocity = [lx, ly, lz];
        if self.speed > SPEED_EPSILON {
            let inv = 1.0 / self.speed;
            self.direction = [inv * lx, ly * inv, lz * inv];
        } else {
            self.direction = [0.0, 0.0, 1.0];
        }
        if -1.0 > self.direction[0] {
            self.direction[0] = -1.0;
        } else if self.direction[0] > 1.0 {
            self.direction[0] = 1.0;
        }
        let s = self.speed;
        self.angle = if MIN_SQUARED_SPEED_FOR_ANGLE > s * s { 0.0 } else { crate::x87::asin(self.direction[0]).to_f32() };
        ground.step_state(air, self.speed);
        let _ = MPH_PER_MPS;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::golden::{close, parse, Row};
    use crate::interface::SimpleBody;

    #[test]
    fn matches_the_original_bytes_on_the_golden_vectors() {
        let rows = parse(include_str!("../../../specs/data/vehicle-golden-snapshot.tsv"));
        assert!(rows.len() >= 100);
        let (mut with_frame, mut sloped, mut fallback, mut states) = (0, 0, 0, std::collections::BTreeSet::new());
        for (n, r) in rows.iter().enumerate() {
            let (m, w) = (&r.inp, &r.out);
            let ctx = format!("case {n}");
            let cols = Row::fv::<12>(m, "fcols");
            let body = SimpleBody {
                origin: Row::fv::<3>(m, "forigin"),
                columns: [[cols[0], cols[1], cols[2], cols[3]], [cols[4], cols[5], cols[6], cols[7]], [cols[8], cols[9], cols[10], cols[11]]],
                velocity: Row::fv::<4>(m, "fvel"),
                angular: Row::fv::<4>(m, "fang"),
                ..Default::default()
            };
            let old = Row::fv::<9>(m, "fold");
            let mut s = Snapshot {
                linear: Row::fv::<3>(m, "fpl"),
                angular: Row::fv::<3>(m, "fpa"),
                frame: [[old[0], old[1], old[2]], [old[3], old[4], old[5]], [old[6], old[7], old[8]]],
                ..Default::default()
            };
            let gr = Row::iv::<4>(m, "igr");
            let wc = WheelContacts {
                grounded: gr.map(|b| b != 0),
                dir: std::array::from_fn(|k| Row::fv::<4>(m, &format!("dir{k}"))),
                normal: std::array::from_fn(|k| Row::fv::<4>(m, &format!("nrm{k}"))),
                wheels_on_ground: Row::i(m, "icount"),
            };
            let tm = Row::fv::<3>(m, "ftm");
            let mut g = Ground {
                state: Row::i(m, "istate"),
                wheels_on_ground: wc.wheels_on_ground,
                all_wheels_time: tm[0],
                air_time: tm[1],
                air_time_major: tm[2],
                clearance_sum: Row::f(m, "fcs"),
                clearance_peak: Row::f(m, "fcp"),
                ..Default::default()
            };
            s.capture(&body, &wc, &mut g, &AirTweaks::default());
            let chk = |name: &str, got: &[f32], k: &str| {
                for (j, a) in got.iter().enumerate() {
                    let b = Row::f(w, &format!("{k}.{j}"));
                    assert!(close(*a, b, 0), "{ctx} {name}[{j}] {a} vs {b}");
                }
            };
            chk("position", &s.position, "pos");
            chk("cols", &s.cols.concat(), "cols");
            chk("linear", &s.linear, "lin");
            chk("angular", &s.angular, "ang");
            chk("prev linear", &s.prev_linear, "plin");
            chk("prev angular", &s.prev_angular, "pang");
            chk("local velocity", &s.local_velocity, "loc");
            chk("direction", &s.direction, "dirn");
            chk("frame", &s.frame.concat(), "frame");
            assert!(close(s.speed, Row::f(w, "spd"), 0), "{ctx} speed");
            assert!(close(s.angle, Row::f(w, "angle"), 1), "{ctx} angle {} vs {}", s.angle, Row::f(w, "angle"));
            assert_eq!(g.state, Row::i(w, "ostate"), "{ctx} state");
            let t = Row::fv::<4>(w, "otm");
            assert_eq!([g.all_wheels_time, g.air_time, g.air_time_major, g.clearance_peak], t, "{ctx} timers");
            with_frame += (wc.wheels_on_ground > 0) as u32;
            sloped += (s.frame[1][0] != 0.0) as u32;
            fallback += (cols[8..11].iter().all(|x| *x == 0.0)) as u32;
            states.insert(g.state);
        }
        assert!(with_frame > 50 && sloped > 30 && fallback >= 2 && states.len() >= 4, "coverage {with_frame} {sloped} {fallback} {states:?}");
    }
}
