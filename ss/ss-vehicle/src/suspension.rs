//! The suspension unit `0x8bd9e0`: the wheel-ray results, the spring impulse and the graphical-penetration push.
//!
//! The holder is the block at `veh+0x170` (constructor `0x8c4d10`); its settings pointer (`H+0x1c0`) is the `Suspension`
//! group (`cfg+0xcb0`). Wheel `k` belongs to axle `a = k >> 1` (0 front, 1 rear).
//!
//! ```text
//! holder   field                                   record (0x70 bytes per wheel, H + 0x70 k)
//! +0x000   4 contact records                       +0x00 hit position       (x y z w)
//! +0x1c0   settings pointer                        +0x10 hit normal         (x y z w)
//! +0x1c4   vehicle pointer                         +0x20 ray direction
//! +0x1cc   ray phantom                             +0x30 ray start
//! +0x1d0   ray start, world       4 x vec4         +0x40 ray end
//! +0x210   ray start, body frame  4 x vec4         +0x50 suspension length (clamped)
//! +0x250   ray end, world         4 x vec4         +0x54 compression speed along the normal
//! +0x290   suspension length      4 x f32          +0x58 -1 / cos(ray, normal)  (1 / clip when flat, 1.0 on a miss)
//! +0x2a0   bottomed out           4 x u8           +0x5c material type
//! +0x2b0   ray direction, world   4 x vec4         +0x60 surface type  (table 0xc1ad68, first word)
//! +0x2f0   normal copy            4 x vec4         +0x64 last shape key
//! +0x330   velocity of ray start  4 x vec4         +0x68 owner body present
//!                                                  +0x6c hit kind (1 environment, 2 layer 19, 0 other)
//! ```
//!
//! The rays are cast by `0x8c0a20` between the Havok step and the update, from the starts and to the ends that the
//! *previous* update left in the holder (`0x8c5400` recomputes them at the top of the next one), `radius + spring length`
//! long. The hits arrive as [`RayHit`]s. Material and surface come from the per-triangle `cHavokMeshMaterial.type`.

use crate::interface::{RigidBodyCommands, RigidBodyView};
use crate::settings::Suspension;

/// First word of the 20-byte records at `0xc1ad68` (`0x7d7040`), indexed by material type 0..=25.
pub const SURFACE_OF_MATERIAL: [i32; 26] = [-1, 0, 0, 0, 3, 9, 0, 6, 0, 8, 4, 5, 4, 11, 11, 11, 11, 11, 11, 11, 11, 11, 11, 5, 11, 0];
/// Material type of a triangle without a material record.
pub const DEFAULT_MATERIAL: u32 = 0x19;
/// Tweak `RejectWheelRaycastWithNonVerticalSurfacesCosLimit` (`0xd487a8`), compared with the world-up component of the normal.
pub const NORMAL_Y_LIMIT: f32 = 0.35;
/// Largest push of the graphical-penetration correction (`0xba1a80`).
pub const MAX_PUSH: f32 = 0.2;

fn axle(k: usize) -> usize {
    k >> 1
}

/// What a wheel ray reports about the collidable it hit (the 0x60-byte entry of the ray job at `veh+0x1908`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RayHit {
    /// entry `+0x10`; a value of 1.0 or more is a miss
    pub fraction: f32,
    /// entry `+0x00`, four lanes
    pub normal: [f32; 4],
    /// entry `+0x20..+0x40`: shape keys, `u32::MAX` ends the list
    pub keys: [u32; 8],
    /// `collidable+0x1c`: the layer is its low five bits
    pub filter_info: u32,
    /// material type resolved by [`material_from_table`] for layer 9 (the caller resolves it for layer 19)
    pub material: u32,
    pub owner: OwnerMotion,
}

/// Motion of the hit collidable's owner body (`+0x130` centre of mass, `+0x1a0` velocity, `+0x1b0` angular velocity).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct OwnerMotion {
    pub com: [f32; 3],
    pub linear: [f32; 3],
    pub angular: [f32; 3],
}

/// The last shape key before the first `u32::MAX` (0 when the first one already is).
pub fn last_key(keys: &[u32; 8]) -> u32 {
    let mut last = 0;
    for &k in keys {
        if k == u32::MAX {
            break;
        }
        last = k;
    }
    last
}

/// Material lookup of the layer-9 branch of `0x8c5c60`: the key selects a record of the mesh's material table
/// (`index = (key & 0x7fffffff) >> (32 - shift)`), `material_of(index)` is the `type` word of its material, `None` for a null pointer.
pub fn material_from_table(key: u32, shift: u32, count: i32, material_of: impl Fn(usize) -> Option<u32>) -> u32 {
    if count <= 0 {
        return DEFAULT_MATERIAL;
    }
    let index = (key & 0x7fff_ffff) >> (32u32.wrapping_sub(shift) & 31);
    if index as i64 >= count as i64 {
        return DEFAULT_MATERIAL;
    }
    material_of(index as usize).unwrap_or(DEFAULT_MATERIAL)
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Contact {
    pub pos: [f32; 4],
    pub normal: [f32; 4],
    pub dir: [f32; 4],
    pub start: [f32; 4],
    pub end: [f32; 4],
    pub length: f32,
    pub speed: f32,
    pub inv_cos: f32,
    pub material: u32,
    pub surface: i32,
    pub key: u32,
    pub owner: bool,
    pub kind: u32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SuspensionState {
    /// `Suspension+0x1a0 + 16k`: wheel centres in the body frame, the spring length already added to y (`0x8e1cc0`)
    pub hubs: [[f32; 4]; 4],
    pub local: [[f32; 4]; 4],
    pub start: [[f32; 4]; 4],
    pub end: [[f32; 4]; 4],
    pub dir: [[f32; 4]; 4],
    pub length: [f32; 4],
    pub bottomed: [bool; 4],
    pub normal: [[f32; 4]; 4],
    pub start_velocity: [[f32; 4]; 4],
    pub contact: [Contact; 4],
    /// `veh+0x18a6..`: wheel k touches the ground
    pub grounded: [bool; 4],
    /// `veh+0x18aa..`, set by the constructors and never cleared
    pub enabled: [bool; 4],
    /// `veh+0x1854`
    pub wheels_on_ground: u32,
    /// `veh+0x18e0`, `veh+0x18f0`
    pub material: [u32; 4],
    pub surface: [i32; 4],
    /// `veh+0x4f0`, `veh+0x4f4` (`0x8c50d0`): distance between the axles and between the wheels, from the wheel centres
    pub wheelbase: f32,
    pub track: f32,
}

impl Default for SuspensionState {
    fn default() -> Self {
        Self {
            hubs: [[0.0; 4]; 4],
            local: [[0.0; 4]; 4],
            start: [[0.0; 4]; 4],
            end: [[0.0; 4]; 4],
            dir: [[0.0; 4]; 4],
            length: [0.0; 4],
            bottomed: [false; 4],
            normal: [[0.0; 4]; 4],
            start_velocity: [[0.0; 4]; 4],
            contact: [Contact::default(); 4],
            grounded: [false; 4],
            enabled: [true; 4],
            wheels_on_ground: 0,
            material: [0; 4],
            surface: [0; 4],
            wheelbase: 0.0,
            track: 0.0,
        }
    }
}

/// Body frame as the update reads it: rotation columns (`+0xe0`, `+0xf0`, `+0x100`) and the origin (`+0x110`).
#[derive(Clone, Copy, Debug)]
pub struct Frame {
    pub cols: [[f32; 4]; 3],
    pub origin: [f32; 3],
}

impl Frame {
    pub fn of(b: &impl RigidBodyView) -> Frame {
        Frame { cols: b.rotation_columns(), origin: b.origin() }
    }

    /// `0x65f790`: `((c2 z + c1 y) + c0 x) + origin` per lane, w = 0.
    fn point(&self, p: [f32; 3]) -> [f32; 4] {
        let [c0, c1, c2] = self.cols;
        let (x, y, z) = (p[0], p[1], p[2]);
        [
            (((c2[0] * z) + (c1[0] * y)) + (c0[0] * x)) + self.origin[0],
            (((c2[1] * z) + (c1[1] * y)) + (c0[1] * x)) + self.origin[1],
            (((c1[2] * y) + (c2[2] * z)) + (c0[2] * x)) + self.origin[2],
            0.0,
        ]
    }

    /// `0x65f850`: the same without the origin.
    fn vector(&self, p: [f32; 3]) -> [f32; 4] {
        let [c0, c1, c2] = self.cols;
        let (x, y, z) = (p[0], p[1], p[2]);
        [((c2[0] * z) + (c1[0] * y)) + (c0[0] * x), ((c2[1] * z) + (c1[1] * y)) + (c0[1] * x), ((c1[2] * y) + (c2[2] * z)) + (c0[2] * x), 0.0]
    }
}

struct Axle<'a> {
    spring_length: f32,
    radius: f32,
    max_velocity: f32,
    min_length: f32,
    max_length: f32,
    clip: f32,
    ride_height: f32,
    max_graphical: f32,
    force: &'a crate::Curve,
    relax: &'a crate::Curve,
}

fn axle_of(s: &Suspension, a: usize) -> Axle<'_> {
    if a == 0 {
        Axle {
            spring_length: s.front_axle_suspension_spring_length,
            radius: s.front_axle_wheel_radius,
            max_velocity: s.front_axle_max_suspension_velocity,
            min_length: s.front_axle_min_suspension_length,
            max_length: s.front_axle_max_suspension_length,
            clip: s.front_axle_raycast_normal_clipping_angle,
            ride_height: s.front_axle_ride_height_adjustment,
            max_graphical: s.front_axle_max_graphical_suspension_lengths,
            force: &s.front_axle_suspension_force_vs_extension,
            relax: &s.front_axle_suspension_relax_vs_susp_velocity,
        }
    } else {
        Axle {
            spring_length: s.rear_axle_suspension_spring_length,
            radius: s.rear_axle_wheel_radius,
            max_velocity: s.rear_axle_max_suspension_velocity,
            min_length: s.rear_axle_min_suspension_length,
            max_length: s.rear_axle_max_suspension_length,
            clip: s.rear_axle_raycast_normal_clipping_angle,
            ride_height: s.rear_axle_ride_height_adjustment,
            max_graphical: s.rear_axle_max_graphical_suspension_lengths,
            force: &s.rear_axle_suspension_force_vs_extension,
            relax: &s.rear_axle_suspension_relax_vs_susp_velocity,
        }
    }
}

/// Velocity of the point `p` of a body: `v + w x (p - com)`, in the operand order of `0x8c5c60`.
fn point_velocity(p: [f32; 3], com: [f32; 3], v: [f32; 3], w: [f32; 3]) -> [f32; 3] {
    let (rx, ry, rz) = (p[0] - com[0], p[1] - com[1], p[2] - com[2]);
    [((w[1] * rz) - (w[2] * ry)) + v[0], v[1] + ((w[2] * rx) - (w[0] * rz)), v[2] + ((w[0] * ry) - (w[1] * rx))]
}

/// Result of the unit for the caller: the box of the ray phantom and the graphical-penetration push (`0x6319d0` argument).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SuspensionOutput {
    pub aabb: ([f32; 4], [f32; 4]),
    pub push: Option<[f32; 4]>,
}

/// The gates of the unit that live in the vehicle.
#[derive(Clone, Copy, Debug)]
pub struct SuspensionInputs {
    pub dt: f32,
    /// `veh+0x186c` is 2 or 4 (the compression speed is then clamped to the axle's maximum)
    pub airborne_state: bool,
    /// `veh+0x67c == 0x1d`
    pub normal_state: bool,
    /// `veh+8`
    pub push_enabled: bool,
    /// tweak `MGF/doSuspensionPenetrationCode` (`0xd486c4`, 1 in the file)
    pub push_tweak: bool,
    /// body-roll matrix `veh+0x84c`
    pub roll_matrix: [[f32; 3]; 3],
}

impl SuspensionState {
    /// Constructor `0x8e1900` values of the four wheel centres (`Suspension+0x1a0..`), used by the cars that have no `.rdata`:
    /// x/z from literals, y = the constructor's spring length (0.66 front, 0.57 rear) plus the constructor's wheel radius 0.37.
    pub fn set_default_hubs(&mut self) {
        let (yf, yr) = (0.66f32 + 0.37, 0.37f32 + 0.57);
        self.hubs = [[0.86, yf, 1.32, 0.0], [-0.86, yf, 1.32, 0.0], [0.92, yr, -1.31, 0.0], [-0.92, yr, -1.31, 0.0]];
        self.set_axes();
    }

    fn set_axes(&mut self) {
        let h = self.hubs;
        self.wheelbase = h[0][2] - h[2][2];
        self.track = (((h[0][0] - h[1][0]) + h[2][0]) - h[3][0]) * 0.5;
    }

    /// `0x8e1cc0` fed with the four wheel centres of `<car>.rdata`: y gains the axle's spring length.
    pub fn set_hubs(&mut self, s: &Suspension, centres: [[f32; 4]; 4]) {
        self.hubs = centres;
        self.set_axes();
        for k in 0..4 {
            let spring = if k < 2 { s.front_axle_suspension_spring_length } else { s.rear_axle_suspension_spring_length };
            self.hubs[k][1] = spring + centres[k][1];
        }
    }

    /// `0x8c4da0` (default branch) and `0x8c5400`: ray starts, directions and ends from the current body frame.
    pub fn prepare(&mut self, s: &Suspension, f: &Frame) {
        for k in 0..4 {
            let a = axle_of(s, axle(k));
            let h = self.hubs[k];
            self.local[k] = [h[0], h[1] - a.ride_height, h[2], h[3]];
            self.start[k] = f.point([self.local[k][0], self.local[k][1], self.local[k][2]]);
            self.dir[k] = f.vector([0.0, -1.0, 0.0]);
            let t = a.radius + a.spring_length;
            let (st, d) = (self.start[k], self.dir[k]);
            self.end[k] = [(d[0] * t) + st[0], (d[1] * t) + st[1], (d[2] * t) + st[2], (d[3] * t) + st[3]];
        }
    }

    /// `0x8c5170`: box of the starts and ends.
    pub fn aabb(&self) -> ([f32; 4], [f32; 4]) {
        let mut lo = [0.0f32; 4];
        let mut hi = [0.0f32; 4];
        for j in 0..4 {
            let (st, en) = (self.start[0][j], self.end[0][j]);
            lo[j] = if en > st { st } else { en };
            hi[j] = if st > en { st } else { en };
        }
        for k in 1..4 {
            for j in 0..4 {
                let (st, en) = (self.start[k][j], self.end[k][j]);
                lo[j] = if en > lo[j] { lo[j] } else { en };
                lo[j] = if st > lo[j] { lo[j] } else { st };
                hi[j] = if hi[j] > en { hi[j] } else { en };
                hi[j] = if hi[j] > st { hi[j] } else { st };
            }
        }
        (lo, hi)
    }

    /// `0x8c5540`: the wheel found nothing usable.
    fn miss(&mut self, s: &Suspension, k: usize) {
        let a = axle_of(s, axle(k));
        let c = &mut self.contact[k];
        c.pos = self.end[k];
        let d = self.dir[k];
        c.normal = [-0.0 - d[0], -0.0 - d[1], -0.0 - d[2], -0.0 - d[3]];
        c.speed = 0.0;
        c.inv_cos = 1.0;
        c.key = 0;
        c.owner = false;
        self.length[k] = a.max_length;
        self.normal[k] = c.normal;
        self.grounded[k] = false;
    }

    /// `0x8c5c60`: turns the hits of this update into contacts, lengths and the grounded flags; returns the box of the ray phantom.
    pub fn process_hits(&mut self, s: &Suspension, body: &impl RigidBodyView, hits: &[Option<RayHit>; 4]) -> ([f32; 4], [f32; 4]) {
        let f = Frame::of(body);
        self.wheels_on_ground = 0;
        self.prepare(s, &f);
        let aabb = self.aabb();
        for k in 0..4 {
            let a = axle_of(s, axle(k));
            self.bottomed[k] = false;
            let hit = hits[k].filter(|h| h.fraction < 1.0);
            {
                let c = &mut self.contact[k];
                c.kind = 0;
                c.surface = 0;
                c.material = 1;
            }
            let Some(h) = hit.filter(|_| self.enabled[k]) else {
                self.miss(s, k);
                continue;
            };
            let layer = h.filter_info & 0x1f;
            let kind = if layer == 9 { 1 } else if layer != 0x13 { 0 } else { 2 };
            let t = (a.spring_length + a.radius) * h.fraction;
            let (d, st) = (self.dir[k], self.start[k]);
            let pos = [(d[0] * t) + st[0], (d[1] * t) + st[1], (d[2] * t) + st[2], (d[3] * t) + st[3]];
            let len = t - a.radius;
            let lowest = if len > a.min_length { len } else { a.min_length };
            let len = if a.max_length > lowest { lowest } else { a.max_length };
            self.length[k] = len;
            self.bottomed[k] = len == a.min_length;
            {
                let c = &mut self.contact[k];
                c.kind = kind;
                c.pos = pos;
                c.normal = h.normal;
                c.dir = d;
                c.start = st;
                c.end = self.end[k];
                c.length = len;
                c.key = last_key(&h.keys);
                c.owner = true;
                c.material = if kind == 0 { 1 } else { h.material };
                c.surface = SURFACE_OF_MATERIAL.get(c.material as usize).copied().unwrap_or(-1);
            }
            let n = h.normal;
            if NORMAL_Y_LIMIT > n[1] {
                self.miss(s, k);
                continue;
            }
            let cos = ((d[0] * n[0]) + (d[2] * n[2])) + (n[1] * d[1]);
            let abs = if cos < 0.0 { -0.0 - cos } else { cos };
            if s.wheel_ray_cast_disallow_cos_angle > abs {
                self.miss(s, k);
                continue;
            }
            self.grounded[k] = true;
            self.wheels_on_ground += 1;
            if cos >= -0.0 - a.clip {
                self.contact[k].speed = 0.0;
                self.contact[k].inv_cos = 1.0 / a.clip;
                continue;
            }
            let va = point_velocity([pos[0], pos[1], pos[2]], body.center_of_mass(), lane3(body.linear_velocity()), lane3(body.angular_velocity()));
            let o = h.owner;
            let vb = point_velocity([pos[0], pos[1], pos[2]], o.com, o.linear, o.angular);
            let inv = -1.0 / cos;
            let sum = (((va[2] - vb[2]) * n[2]) + ((va[1] - vb[1]) * n[1])) + ((va[0] - vb[0]) * n[0]);
            self.contact[k].speed = sum * inv;
            self.contact[k].inv_cos = inv;
        }
        aabb
    }

    /// `0x8c5630`: the spring impulse of every wheel that has an owner body, and the velocity of the ray starts.
    pub fn apply_springs<B: RigidBodyView + RigidBodyCommands>(&mut self, s: &Suspension, body: &mut B, airborne: bool, dt: f32) {
        for k in 0..4 {
            let a = axle_of(s, axle(k));
            let c = self.contact[k];
            if c.owner {
                self.normal[k] = c.normal;
                let len = self.length[k];
                let ext = 1.0 - len / a.spring_length;
                let spring = a.force.eval(ext);
                let f0 = ((a.spring_length - len) * c.inv_cos) * spring;
                let mut v = c.speed;
                if airborne {
                    let lo = -0.0 - a.max_velocity;
                    if lo > v {
                        v = lo;
                    } else if v > a.max_velocity {
                        v = a.max_velocity;
                    }
                }
                let relax = a.relax.eval(if v < 0.0 { -0.0 - v } else { v });
                let force = body.mass() * (f0 - relax * v);
                if force > 0.0 {
                    let s = force * dt;
                    let n = c.normal;
                    body.apply_point_impulse([n[0] * s, n[1] * s, n[2] * s, n[3] * s], self.start[k]);
                }
            }
            let (com, vel, ang) = (body.center_of_mass(), body.linear_velocity(), body.angular_velocity());
            let st = self.start[k];
            let (rx, rz, ry) = (st[0] - com[0], st[2] - com[2], st[1] - com[1]);
            let yt = (ang[2] * rx) - (ang[0] * rz);
            let xt = (ang[1] * rz) - (ang[2] * ry);
            let zt = (ang[0] * ry) - (ang[1] * rx);
            self.start_velocity[k] = [vel[0] + xt, vel[1] + yt, vel[2] + zt, vel[3]];
        }
    }

    /// `0x8c5a30`: how far past the graphical limit the wheel's compression, corrected for the body roll, goes (never negative).
    pub fn penetration(&self, s: &Suspension, k: usize, roll: &[[f32; 3]; 3]) -> f32 {
        let a = axle_of(s, axle(k));
        let l = self.local[k];
        let y = ((roll[2][1] * l[2]) + (roll[0][1] * l[0])) + (roll[1][1] * 0.0);
        let v = ((a.spring_length - self.length[k]) - y) - a.max_graphical;
        if 0.0 > v { 0.0 } else { v }
    }

    /// `0x8bd9e0`: ray results, spring impulses, material/surface arrays and the push of the body along its up axis when a wheel
    /// is compressed past its graphical limit.
    pub fn update<B: RigidBodyView + RigidBodyCommands>(&mut self, s: &Suspension, body: &mut B, hits: &[Option<RayHit>; 4], i: &SuspensionInputs) -> SuspensionOutput {
        let aabb = self.process_hits(s, body, hits);
        self.apply_springs(s, body, i.airborne_state, i.dt);
        let mut worst = 0.0f32;
        for k in 0..4 {
            self.material[k] = self.contact[k].material;
            self.surface[k] = self.contact[k].surface;
            let x = self.penetration(s, k, &i.roll_matrix);
            worst = if x > worst { x } else { worst };
        }
        let mut push = None;
        if i.normal_state && i.push_enabled && i.push_tweak {
            let dist = if worst > MAX_PUSH { MAX_PUSH } else { worst };
            let (up, o) = (body.rotation_columns()[1], body.origin());
            push = Some([(up[0] * dist) + o[0], (up[1] * dist) + o[1], (up[2] * dist) + o[2], 0.0]);
        }
        SuspensionOutput { aabb, push }
    }
}

fn lane3(v: [f32; 4]) -> [f32; 3] {
    [v[0], v[1], v[2]]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::golden::{close, parse, Row};
    use crate::interface::SimpleBody;
    use crate::Curve;
    use std::collections::HashMap;

    fn curve(m: &HashMap<String, u32>, name: &str, n: usize) -> Curve {
        let v: Vec<f32> = (0..n + 2).map(|j| Row::f(m, &format!("{name}.{j}"))).collect();
        Curve::new(v[..n].to_vec(), v[n], v[n + 1])
    }

    fn settings(m: &HashMap<String, u32>) -> Suspension {
        let f = |k: &str| Row::f(m, k);
        Suspension {
            front_axle_suspension_spring_length: f("spl0"),
            rear_axle_suspension_spring_length: f("spl1"),
            front_axle_wheel_radius: f("rad0"),
            rear_axle_wheel_radius: f("rad1"),
            front_axle_max_suspension_velocity: f("mv0"),
            rear_axle_max_suspension_velocity: f("mv1"),
            front_axle_min_suspension_length: f("min0"),
            rear_axle_min_suspension_length: f("min1"),
            front_axle_max_suspension_length: f("max0"),
            rear_axle_max_suspension_length: f("max1"),
            front_axle_raycast_normal_clipping_angle: f("clip0"),
            rear_axle_raycast_normal_clipping_angle: f("clip1"),
            front_axle_ride_height_adjustment: f("ride0"),
            rear_axle_ride_height_adjustment: f("ride1"),
            wheel_ray_cast_disallow_cos_angle: f("dis"),
            front_axle_max_graphical_suspension_lengths: f("gfx0"),
            rear_axle_max_graphical_suspension_lengths: f("gfx1"),
            front_axle_suspension_force_vs_extension: curve(m, "cf0", 10),
            rear_axle_suspension_force_vs_extension: curve(m, "cf1", 10),
            front_axle_suspension_relax_vs_susp_velocity: curve(m, "cr0", 10),
            rear_axle_suspension_relax_vs_susp_velocity: curve(m, "cr1", 10),
            ..Default::default()
        }
    }

    #[test]
    fn matches_the_original_bytes_on_the_golden_vectors() {
        let rows = parse(include_str!("../../../specs/data/vehicle-golden-suspension.tsv"));
        assert!(rows.len() >= 80);
        let (mut springs, mut flat, mut dynamic, mut pushes, mut misses) = (0, 0, 0, 0, 0);
        for (n, r) in rows.iter().enumerate() {
            let (m, w) = (&r.inp, &r.out);
            let ctx = format!("case {n}");
            let cols = Row::fv::<12>(m, "fcols");
            let mut body = SimpleBody {
                inverse_mass: Row::f(m, "finvm"),
                inverse_inertia: Row::fv::<3>(m, "finvi"),
                origin: Row::fv::<3>(m, "forigin"),
                com: Row::fv::<3>(m, "fcom"),
                columns: [[cols[0], cols[1], cols[2], cols[3]], [cols[4], cols[5], cols[6], cols[7]], [cols[8], cols[9], cols[10], cols[11]]],
                velocity: Row::fv::<4>(m, "fvel"),
                angular: Row::fv::<4>(m, "fang"),
                ..Default::default()
            };
            let cfg = settings(m);
            let mut st = SuspensionState::default();
            let hubs = Row::fv::<16>(m, "hubs");
            st.hubs = std::array::from_fn(|k| [hubs[4 * k], hubs[4 * k + 1], hubs[4 * k + 2], hubs[4 * k + 3]]);
            let en = Row::iv::<4>(m, "ienable");
            st.enabled = en.map(|b| b != 0);
            let hits: [Option<RayHit>; 4] = std::array::from_fn(|k| {
                if Row::i(m, &format!("hbody{k}")) == 0 {
                    return None;
                }
                let keys = Row::iv::<8>(m, &format!("hkeys{k}"));
                let cnt = Row::i(m, &format!("hcnt{k}")) as i32;
                let recs: Vec<u32> = (0..cnt.max(1) as usize).map(|i| Row::i(m, &format!("hrec{k}.{i}"))).collect();
                let mats: Vec<u32> = (0..cnt.max(1) as usize).map(|i| Row::i(m, &format!("hmat{k}.{i}"))).collect();
                let filter = Row::i(m, &format!("hlayer{k}"));
                let material = if filter & 0x1f == 9 { material_from_table(last_key(&keys), 4, cnt, |i| (recs[i] != 0).then(|| mats[i])) } else { 1 };
                let ocom = Row::fv::<4>(m, &format!("hocom{k}"));
                let (ov, ow) = (Row::fv::<4>(m, &format!("hov{k}")), Row::fv::<4>(m, &format!("how{k}")));
                Some(RayHit {
                    fraction: Row::f(m, &format!("hfrac{k}")),
                    normal: Row::fv::<4>(m, &format!("hnrm{k}")),
                    keys,
                    filter_info: filter,
                    material,
                    owner: OwnerMotion { com: [ocom[0], ocom[1], ocom[2]], linear: [ov[0], ov[1], ov[2]], angular: [ow[0], ow[1], ow[2]] },
                })
            });
            let bm = Row::fv::<9>(m, "bmat");
            let inputs = SuspensionInputs {
                dt: Row::f(m, "fdt"),
                airborne_state: false,
                normal_state: Row::i(m, "istate") == 0x1d,
                push_enabled: Row::i(m, "iv8") != 0,
                push_tweak: true,
                roll_matrix: [[bm[0], bm[1], bm[2]], [bm[3], bm[4], bm[5]], [bm[6], bm[7], bm[8]]],
            };
            let mut inputs = inputs;
            inputs.airborne_state = matches!(Row::i(m, "i186c"), 2 | 4);
            let out = st.update(&cfg, &mut body, &hits, &inputs);
            // contacts
            let hw: Vec<u32> = (0..0x1c0 / 4).map(|j| Row::i(w, &format!("hw.{j}"))).collect();
            let hh: Vec<u32> = (0..0x68).map(|j| Row::i(w, &format!("hh.{j}"))).collect();
            let fl = |a: &[u32], at: usize, c: usize| -> f32 { f32::from_bits(a[at + c]) };
            for k in 0..4 {
                let b = 28 * k;
                let c = &st.contact[k];
                for j in 0..4 {
                    assert!(close(c.pos[j], fl(&hw, b, j), 0), "{ctx} pos[{k}][{j}] {} vs {}", c.pos[j], fl(&hw, b, j));
                    assert!(close(c.normal[j], fl(&hw, b + 4, j), 0), "{ctx} normal[{k}][{j}]");
                    assert!(close(c.dir[j], fl(&hw, b + 8, j), 0), "{ctx} dir[{k}][{j}]");
                    assert!(close(c.start[j], fl(&hw, b + 12, j), 0), "{ctx} start[{k}][{j}]");
                    assert!(close(c.end[j], fl(&hw, b + 16, j), 0), "{ctx} end[{k}][{j}]");
                    assert!(close(st.start[k][j], fl(&hh, 4 * k, j), 0), "{ctx} holder start[{k}][{j}]");
                    assert!(close(st.local[k][j], fl(&hh, 0x10 + 4 * k, j), 0), "{ctx} local[{k}][{j}]");
                    assert!(close(st.end[k][j], fl(&hh, 0x20 + 4 * k, j), 0), "{ctx} holder end[{k}][{j}]");
                    assert!(close(st.dir[k][j], fl(&hh, 0x38 + 4 * k, j), 0), "{ctx} holder dir[{k}][{j}]");
                    assert!(close(st.normal[k][j], fl(&hh, 0x48 + 4 * k, j), 0), "{ctx} normal copy[{k}][{j}]");
                    assert!(close(st.start_velocity[k][j], fl(&hh, 0x58 + 4 * k, j), 0), "{ctx} start velocity[{k}][{j}] {} vs {}", st.start_velocity[k][j], fl(&hh, 0x58 + 4 * k, j));
                }
                assert!(close(c.length, fl(&hw, b + 20, 0), 0), "{ctx} contact length[{k}]");
                assert!(close(c.speed, fl(&hw, b + 21, 0), 0), "{ctx} speed[{k}] {} vs {}", c.speed, fl(&hw, b + 21, 0));
                assert!(close(c.inv_cos, fl(&hw, b + 22, 0), 0), "{ctx} inv_cos[{k}]");
                assert_eq!((c.material, c.surface, c.key, c.owner, c.kind), (hw[b + 23], hw[b + 24] as i32, hw[b + 25], hw[b + 26] != 0, hw[b + 27]), "{ctx} record[{k}]");
                assert!(close(st.length[k], fl(&hh, 0x30, k), 0), "{ctx} length[{k}]");
                assert_eq!(st.bottomed[k], hh[0x34] >> (8 * k) & 0xff != 0, "{ctx} bottomed[{k}]");
                assert_eq!(st.grounded[k], Row::i(w, &format!("hg.{k}")) != 0, "{ctx} grounded[{k}]");
                assert_eq!((st.material[k], st.surface[k]), (Row::i(w, &format!("hm.{k}")), Row::i(w, &format!("hm.{}", 4 + k)) as i32), "{ctx} arrays[{k}]");
                flat += (c.owner && st.grounded[k] && c.speed == 0.0) as u32;
                dynamic += (st.grounded[k] && c.speed != 0.0) as u32;
                misses += !c.owner as u32;
            }
            assert_eq!(st.wheels_on_ground, Row::i(w, "hc.0"), "{ctx} count");
            for (j, (a, b)) in body.velocity.iter().zip(Row::fv::<4>(w, "fvel")).enumerate() {
                assert!(close(*a, b, 0), "{ctx} velocity[{j}] {a} vs {b}");
            }
            for (j, (a, b)) in body.angular.iter().zip(Row::fv::<4>(w, "fang")).enumerate() {
                assert!(close(*a, b, 0), "{ctx} angular[{j}] {a} vs {b}");
            }
            let aabb = Row::fv::<8>(w, "haabb");
            for j in 0..4 {
                assert!(close(out.aabb.0[j], aabb[j], 0) && close(out.aabb.1[j], aabb[4 + j], 0), "{ctx} aabb[{j}]");
            }
            assert_eq!(out.push.is_some(), Row::i(w, "hpush") != 0, "{ctx} push");
            if let Some(p) = out.push {
                let e = Row::fv::<4>(w, "hpos");
                assert!((0..3).all(|j| close(p[j], e[j], 0)), "{ctx} push position {p:?} vs {e:?}");
                pushes += 1;
            }
            springs += (st.contact.iter().filter(|c| c.owner).count() > 0) as u32;
        }
        assert!(springs > 40 && flat > 5 && dynamic > 40 && pushes > 3 && misses > 20, "coverage {springs} {flat} {dynamic} {pushes} {misses}");
    }
}
