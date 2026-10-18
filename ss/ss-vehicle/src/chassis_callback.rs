//! The chassis collision callback `0x8c7570` (docs/19 section 3, docs/review/06b section 13.10): one call per contact between the
//! chassis and another body. It allocates an event record (the list the walk `0x8bf520` consumes, [`crate::contact`]), fills it from
//! the contact and bumps the vehicle's hit counters and timers. Types of the 32 x 32 layer table handled here: 2, 5, 10 (scenery),
//! 4, 6 and 9; type 1 (car against car) and 3 (debris) are not ported, nor the response `0x8c6e10` and the filter `0x8c67f0`.

use crate::contact::{ContactEvent, OtherBody};
use crate::sim::{Fields, Hooks, VehicleSim};

/// Bytes `0x00..0x90` of an event record (`+0x90` / `+0x94` are the list links, kept by the caller).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RawEvent {
    pub w: [u32; 36],
}

impl RawEvent {
    /// `0x8d02f0`.
    fn fresh() -> Self {
        let mut w = [0u32; 36];
        w[0] = 0xdead_dead;
        w[1] = 0x20;
        w[3] = 3;
        w[9] = 0xffff_ffff;
        w[35] = 1;
        Self { w }
    }

    fn set_f(&mut self, off: usize, v: f32) {
        self.w[off / 4] = v.to_bits();
    }

    fn f(&self, off: usize) -> f32 {
        f32::from_bits(self.w[off / 4])
    }

    fn set_v(&mut self, off: usize, v: [f32; 4]) {
        for (k, x) in v.iter().enumerate() {
            self.set_f(off + 4 * k, *x);
        }
    }

    fn v3(&self, off: usize) -> [f32; 3] {
        [self.f(off), self.f(off + 4), self.f(off + 8)]
    }

    /// The consumer's view; `other` is the body at `+0x20` and `game_object_id` the id at `+0x10` of the object at `+0x80`.
    pub fn to_contact_event(&self, other: OtherBody, game_object_id: i32) -> ContactEvent {
        ContactEvent {
            consumed: self.w[0],
            kind: self.w[1],
            side_x: self.f(0x10),
            side_z: self.f(0x18),
            other,
            a: self.v3(0x30),
            b: self.v3(0x40),
            c: self.v3(0x50),
            direction: self.v3(0x70),
            game_object: (self.w[0x80 / 4] != 0).then_some(game_object_id),
            peer_id: self.w[0x84 / 4] as i32,
            peer: None,
            gate: self.w[35] & 0xff != 0,
            handled: (self.w[35] >> 8) & 0xff != 0,
        }
    }
}

/// The game object at `body+0xc`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct User {
    pub addr: u32,
    /// byte `+0`
    pub kind: u8,
    /// byte `+1`, written for kind `0x11`
    pub b1: u8,
    /// byte `+0xe`
    pub flag_e: u8,
    /// dword `+4`, written for kind `0x11`
    pub w4: u32,
    /// dword `+0x10`
    pub id10: u32,
    /// what the object registry (`0x7a4970` / `0x7a4840`) answers for a kind-4 object
    pub kind4_value: u32,
    /// dword `+4` of a vehicle's object: the vehicle it belongs to
    pub peer: Option<Peer>,
    /// words `+0x20..0x2c` and `+0x30`, written for kind 1 (the chassis velocity)
    pub vel: [f32; 4],
    pub w30: f32,
    /// `0x7ad960(registry, object, &local)` for kinds `0xf` and `0x10`: the success byte and the word at `local+0x60`
    pub debris_ok: bool,
    pub debris_val: u32,
}

/// Another vehicle as `0x8c7570` reads it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Peer {
    pub addr: u32,
    /// `veh+0x1854`
    pub wheels: u32,
    /// `veh+0x67c`
    pub state: u32,
    /// byte `veh+0x1868`, set when the vehicle is not in normal driving
    pub b1868: bool,
}

/// The call `0x8d2600(veh+0x59c, value, position, velocity)` that a debris hit makes.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct DebrisCall {
    pub value: u32,
    pub position: [f32; 4],
    pub direction: [f32; 4],
}

/// One body of the contact. `m` is `body+0xe0` as 16 floats (rotation rows, then the position row at `+0x110`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Body {
    pub addr: u32,
    /// `body+0xc0 == callback+8`: this is the chassis
    pub chassis: bool,
    pub m: [[f32; 4]; 4],
    /// `body+0x134`
    pub f134: f32,
    pub user: Option<User>,
    /// `[[body+0x10]+0x34] != 0`
    pub shape_flag: bool,
    /// `0x8c6550(body, id)`: the material of the triangle that was hit (25 by default)
    pub material: u32,
    /// `+0x1a0` (4 lanes)
    pub vel: [f32; 4],
    /// the vehicle that the callback map `[0xd710b0]+4` gives for this body's handle (`0xa4d8e0`), when it is not the chassis's own callback
    pub map_peer: Option<Peer>,
}

/// The Havok contact point (`arg1`), fields as read.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Contact {
    pub dir: [f32; 4],
    pub p0: [f32; 4],
    pub p1: [f32; 4],
    pub vel: [f32; 4],
    pub f80: f32,
    pub id_a: u32,
    pub id_b: u32,
    pub layer_a: u32,
    pub layer_b: u32,
    pub gate: u8,
    pub w_a8: u32,
}

/// What the callback reads of the vehicle besides [`Fields`].
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct VehView {
    /// ground frame rows `veh+0x1824`, `+0x1834`, `+0x1844`
    pub frame: [[f32; 3]; 3],
    /// `veh+0x1854`
    pub wheels_on_ground: u32,
    /// `veh+0x186c`
    pub ground_state: u32,
    /// `cfg+0x11c0` (constructor value 0.7, unregistered)
    pub flatten_limit: f32,
    /// `cfg+0x11bc` (0.7 likewise): the limit of type 3
    pub flatten_limit_object: f32,
    /// byte `veh+0x1868`, set by a car-car contact while the car is not in normal driving
    pub b1868: bool,
    /// out: the debris call of type 3
    pub debris_call: Option<DebrisCall>,
}

/// The tweak variables of the data section (`0xd48884`, `0xd48874`, `0xd4888c`, `0xd4887c`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tweaks {
    pub fixed_friction: bool,
    pub friction_add: f32,
    pub fixed_friction_add: f32,
    pub truck_add: f32,
}

impl Default for Tweaks {
    fn default() -> Self {
        Self { fixed_friction: true, friction_add: -1.0, fixed_friction_add: -0.3, truck_add: -0.3 }
    }
}

fn dot3(a: [f32; 3], b: [f32; 3]) -> f32 {
    (a[0] * b[0] + a[1] * b[1]) + a[2] * b[2]
}

/// `0x42cb70`: unit vector, unchanged when the length is 0.
fn normalise(v: [f32; 3]) -> [f32; 3] {
    let len = ((v[0] * v[0] + v[1] * v[1]) + v[2] * v[2]).sqrt();
    if len == 0.0 {
        return v;
    }
    let inv = 1.0 / len;
    [v[0] * inv, v[1] * inv, v[2] * inv]
}

/// `0x8c6380(a, b)`: `b` with its component along `a` removed, then unit length (zero when nothing is left).
fn reject_unit(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    let d = dot3(b, a);
    let r = [b[0] - a[0] * d, b[1] - d * a[1], b[2] - d * a[2]];
    let len2 = (r[0] * r[0] + r[1] * r[1]) + r[2] * r[2];
    let inv = if len2 == 0.0 { 0.0 } else { 1.0 / len2.sqrt() };
    [r[0] * inv, r[1] * inv, r[2] * inv]
}

/// `0x8c6640(ev, contact, self, other, id, layer)`: the contact position in the chassis frame (`ev+0x10..0x18`).
fn locate(ev: &mut RawEvent, chassis: &Body, other: &Body, id: u32, layer: u32) {
    ev.w[0x88 / 4] = 0;
    if layer == 9 && other.shape_flag && id & 0x8000_0000 != 0 {
        ev.w[1] = 2;
        return;
    }
    let m = chassis.m;
    let p = ev.v3(0x50);
    let d = [p[0] - m[3][0], p[1] - m[3][1], p[2] - m[3][2]];
    ev.set_f(0x10, (m[0][0] * d[0] + m[0][2] * d[2]) + m[0][1] * d[1]);
    ev.set_f(0x14, (m[1][0] * d[0] + m[1][2] * d[2]) + m[1][1] * d[1]);
    ev.set_f(0x18, (m[2][0] * d[0] + m[2][1] * d[1]) + m[2][2] * d[2]);
}

/// The flattening of types 3, 5 and 10: the property direction (negated when the chassis is body B) loses its component along the ground up
/// when that component is under `limit`, is normalised and stored back.
fn flatten(props: &mut [f32; 8], chassis_is_b: bool, up: [f32; 3], limit: f32) {
    let sign = if chassis_is_b { -1.0 } else { 1.0 };
    let v = [props[4] * sign, props[5] * sign, props[6] * sign];
    let dot = (up[2] * v[2] + up[1] * v[1]) + v[0] * up[0];
    if limit > dot.abs() {
        let w = [v[0] - up[0] * dot, v[1] - up[1] * dot, v[2] - up[2] * dot];
        let u = if chassis_is_b { [-0.0 - w[0], -0.0 - w[1], -0.0 - w[2]] } else { w };
        props[4..7].copy_from_slice(&normalise(u));
    }
}

/// Type 1 (`0x8c7740`): the chassis against another vehicle.
fn car_car(ev: &mut RawEvent, me: &Body, other: &mut Body, veh: &mut VehView, f: &mut Fields, props: &mut [f32; 8]) {
    let Some(ud) = other.user.as_mut() else { return };
    let Some(peer) = ud.peer.as_mut() else { return };
    f.counter_1c += 1;
    f.counters[0] += 1;
    f.t8c = 0.0;
    f.counters[2] += 1;
    f.t84 = 0.0;
    if peer.state != 0x1d {
        peer.b1868 = true;
    }
    if f.state != 0x1d {
        veh.b1868 = true;
    }
    if peer.state != 0x1d {
        ev.w[35] &= !0xff;
    }
    let m = me.m;
    let p = ev.v3(0x50);
    let d = [p[0] - m[3][0], p[1] - m[3][1], p[2] - m[3][2]];
    ev.set_f(0x10, (m[0][2] * d[2] + m[0][1] * d[1]) + m[0][0] * d[0]);
    ev.set_f(0x14, (m[1][1] * d[1] + m[1][0] * d[0]) + m[1][2] * d[2]);
    ev.set_f(0x18, (m[2][1] * d[1] + m[2][0] * d[0]) + m[2][2] * d[2]);
    let mapped = other.map_peer;
    ev.w[0x88 / 4] = mapped.map_or(0, |p| p.addr);
    let Some(mapped) = mapped else { return };
    if mapped.wheels != 4 || veh.wheels_on_ground != 4 || f.state != 0x1d || mapped.state != 0x1d {
        return;
    }
    let b = reject_unit(veh.frame[1], [props[4], props[5], props[6]]);
    props[4..7].copy_from_slice(&b);
}

/// Type 3 (`0x8c7e7a`): debris and kinematic bodies.
fn debris(ev: &mut RawEvent, c: &Contact, me: &Body, other: &mut Body, chassis_is_b: bool, veh: &mut VehView, props: &mut [f32; 8]) {
    ev.w[1] = 2;
    let sign = if chassis_is_b { -1.0 } else { 1.0 };
    if let Some(ud) = other.user.as_mut() {
        if ud.kind == 1 {
            ud.vel = me.vel;
            ud.w30 = 0.0;
        }
        if (ud.kind == 0xf || ud.kind == 0x10) && ud.debris_ok {
            veh.debris_call = Some(DebrisCall { value: ud.debris_val, position: c.vel, direction: [props[4] * sign, props[5] * sign, props[6] * sign, props[7] * sign] });
        }
    }
    flatten(props, chassis_is_b, veh.frame[1], veh.flatten_limit_object);
}

/// The end shared by types 2, 5 and 10 (`0x8c7dc5`): the friction property of the contact point.
fn tail(props: &mut [f32; 8], chassis: &Body, tw: &Tweaks) {
    if !(props[5].abs() < 0.2) {
        return;
    }
    if tw.fixed_friction {
        props[1] = chassis.f134 + tw.fixed_friction_add;
    } else if tw.friction_add != 0.0 {
        props[1] += tw.friction_add;
    }
}

/// `0x8c7570(contact, result)` with `props` = `[result+0xc]` (eight floats from `+0`; `+0x10..0x1c` is a direction, `+4` and `+0x14` are read).
/// `ty` is the entry of the type table `0xd830c0[layer_a * 32 + layer_b]`. Returns the new event (the original links it at the head of
/// the list at `veh+0x10` before anything can fail), `None` when the callback is disabled or the pool is empty.
#[allow(clippy::too_many_arguments)]
pub fn record(
    enabled: bool,
    ty: u32,
    c: &Contact,
    a: &mut Body,
    b: &mut Body,
    veh: &mut VehView,
    tw: &Tweaks,
    f: &mut Fields,
    props: &mut [f32; 8],
) -> Option<RawEvent> {
    if !enabled {
        return None;
    }
    let mut ev = RawEvent::fresh();
    ev.w[0] = 0;
    ev.set_v(0x50, c.vel);
    ev.set_v(0x70, c.dir);
    ev.set_f(0x60, c.f80);
    ev.w[35] = (ev.w[35] & !0xff) | c.gate as u32;
    ev.w[0x24 / 4] = c.w_a8;
    let (chassis_is_b, id, layer) = if a.chassis {
        ev.set_v(0x30, c.p0);
        ev.set_v(0x40, c.p1);
        ev.w[0x20 / 4] = b.addr;
        (false, c.id_b, c.layer_b)
    } else if b.chassis {
        ev.set_v(0x30, c.p1);
        ev.set_v(0x40, c.p0);
        ev.w[0x20 / 4] = a.addr;
        let d = ev.v3(0x70);
        ev.set_v(0x70, [-0.0 - d[0], -0.0 - d[1], -0.0 - d[2], 0.0]);
        (true, c.id_a, c.layer_a)
    } else {
        return Some(ev);
    };
    ev.w[1] = layer;
    ev.w[2] = ty;
    if ty == 4 {
        if let Some(ud) = a.user.as_mut() {
            if ud.kind == 0x11 {
                ud.b1 = 1;
                ud.w4 = f.slot;
                ev.w[1] = 0x10;
            }
        }
        return Some(ev);
    }
    if ty == 1 || ty == 3 {
        let (me, other) = if chassis_is_b { (*b, &mut *a) } else { (*a, &mut *b) };
        if ty == 1 {
            car_car(&mut ev, &me, other, veh, f, props);
        } else {
            debris(&mut ev, c, &me, other, chassis_is_b, veh, props);
        }
        return Some(ev);
    }
    let (me, other_snapshot) = if chassis_is_b { (*b, *a) } else { (*a, *b) };
    match ty {
        2 => {
            f.counter_1c += 1;
            f.counters[0] += 1;
            f.t8c = 0.0;
            f.counters[1] += 1;
            f.t90 = 0.0;
            locate(&mut ev, &me, &other_snapshot, id, layer);
            ev.w[3] = other_snapshot.material;
            if veh.wheels_on_ground > 0 && f.state == 0x1d && (veh.ground_state == 1 || veh.ground_state == 3) {
                let up = veh.frame[1];
                let n = [c.dir[0], c.dir[1], c.dir[2]];
                let dp = (n[0] * up[0] + n[1] * up[1]) + n[2] * up[2];
                let r0 = veh.frame[0];
                let ds = (r0[0] * n[0] + n[1] * r0[1]) + n[2] * r0[2];
                let abs = if 0.0 > ds { -0.0 - ds } else { ds };
                if dp > 0.0 && 0.5 > dp && abs > 0.5 {
                    let r = reject_unit(up, [props[4], props[5], props[6]]);
                    props[4..7].copy_from_slice(&r);
                }
            }
            tail(props, &me, tw);
        }
        5 | 10 => {
            if ty == 5 {
                f.counter_1c += 1;
                f.counters[0] += 1;
                f.t8c = 0.0;
                f.counters[1] += 1;
                f.t90 = 0.0;
            }
            flatten(props, chassis_is_b, veh.frame[1], veh.flatten_limit);
            if ty == 5 {
                if let Some(ud) = other_snapshot.user {
                    if ud.kind == 4 {
                        ev.w[3] = ud.kind4_value;
                    }
                }
            }
            if let Some(ud) = other_snapshot.user {
                ev.w[0x80 / 4] = ud.addr;
            }
            ev.w[1] = layer;
            locate(&mut ev, &me, &other_snapshot, id, layer);
            tail(props, &me, tw);
        }
        6 => ev.w[1] = 0x11,
        9 => {
            ev.w[1] = 0x1f;
            if let Some(ud) = other_snapshot.user {
                if ud.kind == 0x12 && ud.flag_e != 0 {
                    f.counters[3] += 1;
                    f.t88 = 0.0;
                    f.t1934 = 0.0;
                    if props[5].abs() < 0.2 && tw.truck_add != 0.0 {
                        let m = me.m[3];
                        props[0] = (props[0] - m[0]) + m[0];
                        props[1] = ((props[1] - m[1]) + m[1]) + tw.truck_add;
                        props[2] = (props[2] - m[2]) + m[2];
                        props[3] = (props[3] - m[3]) + m[3];
                    }
                }
            }
        }
        _ => {}
    }
    Some(ev)
}

/// `cfg+0x11c0`: constructor value of the chassis block (`0x8deee0`), not a registered setting.
pub const FLATTEN_LIMIT: f32 = 0.7;

impl<H: Hooks> VehicleSim<H> {
    /// One call of the chassis callback on this car: records the event at the head of [`VehicleSim::events`] (the list `0x8bf520` walks, newest
    /// first) and returns the debris call of type 3, if any (`0x8d2600`, a world effect). `other` is the world's description of the body on the other side, `ty` the entry of the type table.
    /// `props` is the contact-point property record the original edits in place; the world adapter may ignore the result.
    pub fn on_chassis_contact(&mut self, ty: u32, c: &Contact, a: &mut Body, b: &mut Body, other: OtherBody, game_object_id: i32, props: &mut [f32; 8]) -> Option<Option<DebrisCall>> {
        let mut veh = VehView { frame: self.snap.frame, wheels_on_ground: self.ground.wheels_on_ground, ground_state: self.ground.state, flatten_limit: FLATTEN_LIMIT, flatten_limit_object: FLATTEN_LIMIT, b1868: self.f.b1868, ..Default::default() };
        let ev = record(true, ty, c, a, b, &mut veh, &Tweaks::default(), &mut self.f, props)?;
        self.f.b1868 = veh.b1868;
        self.events.insert(0, ev.to_contact_event(other, game_object_id));
        if let Some(d) = veh.debris_call {
            let f = self.snap.frame[2];
            self.collision.debris_hit([d.direction[0], d.direction[1], d.direction[2]], [f[0], f[1], f[2]]);
        }
        Some(veh.debris_call)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::golden::{parse, Row};

    #[test]
    fn callback_replays_the_original() {
        let rows = parse(include_str!("../../../specs/data/vehicle-golden-callback.tsv"));
        let mut seen = std::collections::BTreeMap::new();
        for (i, r) in rows.iter().enumerate() {
            let (m, w) = (&r.inp, &r.out);
            let side = Row::i(m, "iside");
            let pv = Row::iv::<2>(m, "ipv");
            let pv2 = Row::iv::<2>(m, "ipv2");
            let peer = |addr, v: [u32; 2]| Peer { addr, wheels: v[0], state: v[1], b1868: false };
            let user = (Row::i(m, "ihasuser") != 0).then(|| User {
                addr: 0x4600_0000,
                kind: Row::i(m, "iukind") as u8,
                b1: Row::i(m, "iub1") as u8,
                flag_e: Row::i(m, "iue") as u8,
                w4: Row::i(m, "iuw4"),
                id10: Row::i(m, "iuw10"),
                kind4_value: Row::i(m, "ik4"),
                peer: (Row::i(m, "ipeer") != 0).then(|| peer(0x4900_0000, pv)),
                debris_ok: Row::i(m, "idbok") != 0,
                debris_val: Row::i(m, "idbv"),
                ..Default::default()
            });
            let map_peer = match Row::i(m, "imap") {
                1 => Some(peer(0x4900_0000, pv)),
                2 => Some(peer(0x4910_0000, pv2)),
                _ => None,
            };
            let fs = Row::fv::<16>(m, "fself");
            let frame = std::array::from_fn(|k| std::array::from_fn(|j| fs[4 * k + j]));
            let mut me = Body { addr: 0x4400_0000, chassis: side != 2, m: frame, f134: Row::f(m, "ff134"), vel: Row::fv(m, "fsvel"), ..Default::default() };
            let mut other = Body { addr: 0x4500_0000, user, shape_flag: Row::i(m, "ishape") != 0, material: Row::i(m, "imat"), map_peer, ..Default::default() };
            let c = Contact {
                dir: Row::fv(m, "fdir"),
                p0: Row::fv(m, "fp0"),
                p1: Row::fv(m, "fp1"),
                vel: Row::fv(m, "fvel"),
                f80: Row::f(m, "ff80"),
                id_a: Row::i(m, "iida"),
                id_b: Row::i(m, "iidb"),
                layer_a: Row::i(m, "ila"),
                layer_b: Row::i(m, "ilb"),
                gate: Row::i(m, "igate") as u8,
                w_a8: Row::i(m, "ia8"),
            };
            let g = Row::fv::<9>(m, "fgr");
            let mut veh = VehView {
                frame: [[g[0], g[1], g[2]], [g[3], g[4], g[5]], [g[6], g[7], g[8]]],
                wheels_on_ground: Row::i(m, "iw1854"),
                ground_state: Row::i(m, "ign"),
                flatten_limit: Row::fv::<2>(m, "fthr")[1],
                flatten_limit_object: Row::fv::<2>(m, "fthr")[0],
                ..Default::default()
            };
            let tw = Tweaks { fixed_friction: Row::i(m, "itwb") != 0, friction_add: Row::f(m, "ftwf"), ..Default::default() };
            let ctr = Row::iv::<4>(m, "ictr");
            let tm = Row::fv::<5>(m, "ftm");
            let mut f = Fields::default();
            f.state = Row::i(m, "istate");
            f.slot = Row::i(m, "islot");
            f.counter_1c = ctr[0] as i32;
            f.counters = ctr.map(|x| x as i32);
            (f.t84, f.t88, f.t8c, f.t90, f.t1934) = (tm[0], tm[1], tm[2], tm[3], tm[4]);
            let mut props = Row::fv::<8>(m, "fprops");
            let enabled = Row::i(m, "ien") != 0;
            let (a, b) = if side == 0 { (&mut me, &mut other) } else { (&mut other, &mut me) };
            let ty = Row::i(m, "itype");
            let ev = record(enabled, ty, &c, a, b, &mut veh, &tw, &mut f, &mut props);
            let tag = format!("row {i} (type {ty} side {side})");
            if let Some(ev) = ev {
                let exp = Row::iv::<36>(w, "oev");
                for k in 0..36 {
                    assert_eq!(ev.w[k], exp[k], "{tag} event word {:#x}", 4 * k);
                }
            } else {
                assert_eq!(Row::iv::<36>(w, "oev")[0], 0, "{tag} disabled leaves the record untouched");
            }
            let oc = Row::iv::<4>(w, "octr");
            assert_eq!([f.counter_1c as u32, f.counters[1] as u32, f.counters[2] as u32, f.counters[3] as u32], oc, "{tag} counters");
            let ot = Row::iv::<5>(w, "otm");
            assert_eq!([f.t84, f.t88, f.t8c, f.t90, f.t1934].map(f32::to_bits), [ot[0], ot[1], ot[2], ot[3], ot[4]], "{tag} timers");
            assert_eq!(props.map(f32::to_bits), Row::iv::<8>(w, "oprops"), "{tag} properties");
            let ou = Row::iv::<2>(w, "ouser");
            if let Some(u) = other.user {
                if ty != 1 {
                    assert_eq!([u.b1 as u32, u.w4], ou, "{tag} user object");
                }
                let od = Row::iv::<5>(w, "oud");
                assert_eq!([u.vel[0].to_bits(), u.vel[1].to_bits(), u.vel[2].to_bits(), u.vel[3].to_bits(), u.w30.to_bits()], od, "{tag} object velocity");
                let op = Row::iv::<3>(w, "opeer");
                assert_eq!(u.peer.map_or(0, |p| p.b1868 as u32), op[0], "{tag} peer byte");
            }
            let op = Row::iv::<3>(w, "opeer");
            assert_eq!(veh.b1868 as u32, op[2], "{tag} own byte 0x1868");
            let oc = Row::iv::<10>(w, "ocall");
            assert_eq!(veh.debris_call.is_some() as u32, oc[0], "{tag} debris call");
            if let Some(dc) = veh.debris_call {
                let got = [dc.value, dc.position[0].to_bits(), dc.position[1].to_bits(), dc.position[2].to_bits(), dc.position[3].to_bits(), dc.direction[0].to_bits(), dc.direction[1].to_bits(), dc.direction[2].to_bits(), dc.direction[3].to_bits()];
                assert_eq!(got, [oc[1], oc[2], oc[3], oc[4], oc[5], oc[6], oc[7], oc[8], oc[9]], "{tag} debris call args");
            }
            *seen.entry((ty, side.min(2), ev.is_some())).or_insert(0u32) += 1;
        }
        println!("{seen:?}");
        for ty in [1, 2, 3, 4, 5, 6, 9, 10] {
            assert!(seen.keys().filter(|k| k.0 == ty && k.2).count() >= 2, "type {ty} coverage {seen:?}");
        }
    }
}
