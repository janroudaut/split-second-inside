//! `0x8d1010(this = veh+0x620, vehicle, input state, dt)`: the area-of-effect state of a car (settings `AreaOfEffect`, constructor
//! `0x8d0ee0`). Events queued by the power plays and by the truck collision fill its fields; the update drains them into the drift yaw rate
//! (`veh+0x138`), a one-shot yaw and a sideways impulse on the body.
//!
//! ```text
//! +0x10 direction (x y z w)   +0x20 impulse strength   +0x24 impulse time left (-1 when idle)   +0x2c steering-kick time left
//! +0x30 one-shot yaw          +0x3c timer              +0x40 active flag
//! ```

use crate::drift::DriftState;
use crate::interface::{RigidBodyCommands, RigidBodyView};
use crate::settings::AreaOfEffect;

const STEERING_KICK_SCALE: f32 = 1.0; // 0xd48bd4

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AreaEffect {
    pub direction: [f32; 4],
    pub strength: f32,
    pub impulse_time: f32,
    pub kick_time: f32,
    pub one_shot_yaw: f32,
    pub timer: f32,
    pub active: bool,
}

impl Default for AreaEffect {
    fn default() -> Self {
        Self { direction: [0.0; 4], strength: 0.0, impulse_time: -1.0, kick_time: 0.0, one_shot_yaw: 0.0, timer: 0.0, active: false }
    }
}

fn abs(x: f32) -> f32 {
    if 0.0 > x { -0.0 - x } else { x }
}

impl AreaEffect {
    /// `0x8d0e60`: clears the queued effect (the unmodelled words `+0x28`, `+0x34`, `+0x38` are set to -1 as well).
    pub fn reset(&mut self) {
        self.strength = 0.0;
        self.impulse_time = -1.0;
        self.kick_time = -1.0;
        self.timer = -1.0;
        self.one_shot_yaw = 0.0;
        self.active = false;
    }

    /// `steer` and `gas` are the input state's `+0x00` and `+0x38`; `counter` is `veh+0x1c`.
    pub fn update<B: RigidBodyView + RigidBodyCommands>(&mut self, cfg: &AreaOfEffect, steer: f32, gas: f32, counter: i32, drift: &mut DriftState, body: &mut B, dt: f32) {
        self.active = false;
        if self.kick_time > 0.0 {
            let kick = -0.0 - (((gas * steer) * STEERING_KICK_SCALE) * dt);
            let yaw = drift.yaw_rate;
            if 0.0 >= kick * yaw || cfg.drift_yaw > abs(yaw) {
                drift.yaw_rate = kick + yaw;
            }
            self.kick_time -= dt;
            self.active = true;
        }
        if self.timer > 0.0 {
            self.timer -= dt;
            self.active = true;
        }
        if abs(self.one_shot_yaw) > 0.0 {
            drift.yaw_rate = self.one_shot_yaw;
            self.one_shot_yaw = 0.0;
            self.active = true;
        }
        if !(self.impulse_time > 0.0) || counter != 0 {
            self.impulse_time = -1.0;
            return;
        }
        let sign = if 0.0 <= self.strength { 1.0 } else { -1.0 };
        let v = body.linear_velocity();
        let d = self.direction;
        let dot = ((v[2] * d[2]) + (v[1] * d[1])) + (v[0] * d[0]);
        if !(abs(self.strength) > sign * dot) {
            self.impulse_time = -1.0;
            return;
        }
        let f = self.strength * body.mass();
        let cols = body.rotation_columns();
        let c2 = cols[2];
        let (x, y, z, w) = (d[0] * f, d[1] * f, d[2] * f, d[3] * f);
        let along = ((c2[2] * z) + (c2[1] * y)) + (c2[0] * x);
        let along = if along > 0.0 { along } else { 0.0 };
        body.apply_impulse([x - (along * c2[0]), y - (along * c2[1]), z - (c2[2] * along), w - (c2[3] * along)]);
        self.impulse_time -= dt;
        self.active = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::golden::{close, parse, Row};
    use crate::interface::SimpleBody;

    #[test]
    fn matches_the_original_bytes_on_the_golden_vectors() {
        let rows = parse(include_str!("../../../specs/data/vehicle-golden-areaeffect.tsv"));
        assert!(rows.len() >= 100);
        let (mut kicks, mut impulses, mut shots) = (0, 0, 0);
        for (n, r) in rows.iter().enumerate() {
            let (m, w) = (&r.inp, &r.out);
            let cols = Row::fv::<12>(m, "fcols");
            let mut body = SimpleBody {
                inverse_mass: Row::f(m, "finvm"),
                columns: [[cols[0], cols[1], cols[2], cols[3]], [cols[4], cols[5], cols[6], cols[7]], [cols[8], cols[9], cols[10], cols[11]]],
                velocity: Row::fv::<4>(m, "fvel"),
                ..Default::default()
            };
            let mut a = AreaEffect {
                direction: Row::fv::<4>(m, "dir"),
                strength: Row::f(m, "f20"),
                impulse_time: Row::f(m, "f24"),
                kick_time: Row::f(m, "t2c"),
                one_shot_yaw: Row::f(m, "f30"),
                timer: Row::f(m, "t3c"),
                active: false,
            };
            let mut drift = DriftState { yaw_rate: Row::f(m, "f138"), ..Default::default() };
            let cfg = AreaOfEffect { drift_yaw: Row::f(m, "fdy"), ..Default::default() };
            let before = (a.kick_time > 0.0, a.one_shot_yaw != 0.0, a.impulse_time > 0.0 && Row::i(m, "icnt") == 0);
            a.update(&cfg, Row::f(m, "fsteer"), Row::f(m, "fgas"), Row::i(m, "icnt") as i32, &mut drift, &mut body, Row::f(m, "fdt"));
            assert_eq!(drift.yaw_rate.to_bits(), Row::f(w, "o138").to_bits(), "case {n} yaw");
            for (j, (x, y)) in body.velocity.iter().zip(Row::fv::<4>(w, "ovel")).enumerate() {
                assert!(close(*x, y, 0), "case {n} velocity[{j}] {x} vs {y}");
            }
            let h = Row::fv::<5>(w, "ohold");
            assert_eq!([a.strength, a.impulse_time, a.kick_time, a.one_shot_yaw, a.timer], h, "case {n} holder");
            assert_eq!(a.active as u32, Row::i(w, "oflag"), "case {n} flag");
            kicks += before.0 as u32;
            shots += before.1 as u32;
            impulses += (Row::i(w, "owake") > 0) as u32;
        }
        assert!(kicks > 20 && shots > 10 && impulses > 3, "coverage {kicks} {shots} {impulses}");
    }
}
