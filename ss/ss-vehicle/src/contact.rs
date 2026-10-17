//! The contact events of the substep and what the vehicle makes of them: `0x8bf520` (event list walk), `0x8bc1d0` / `0x8bc140` (is this
//! collision a crash?) and `0x8d0000` (angular velocity limits after a hit).
//!
//! The chassis collision callback (docs/19, `0x8c7570`) records one event per contact in a list at `veh+0x10`; this module consumes it.
//! Record layout, from the reads (`ev` = one event, 0x94 bytes, the pointer to the next at `+0x90`):
//!
//! ```text
//! +0x00 consumed (non-zero: skipped)   +0x30 vec3 contact point A    +0x70 vec3 normal-like vector (impact direction in the world)
//! +0x04 event type (4, 9, 0x13, 0x18, 0x1f handled)  +0x40 vec3 B (relative position / velocity)   +0x80 game object (id at +0x10)
//! +0x10 side sign (x), +0x18 (z)       +0x50 vec3 (recorded)      +0x84 id written back   +0x88 other vehicle
//! +0x20 other rigid body               +0x8c gate byte            +0x8d handled byte written back
//! ```

use crate::interface::{RigidBodyCommands, RigidBodyView};
use crate::settings::{Chassis, Collision};
use crate::steering::OtherCar;

const MPS_PER_MPH: f32 = 0.44694445; // 0xba7b7c
/// `0xbe7f18`, `0xba2954`, `0xba1a80`, `0xba0ec4`
const MIN_NORMALISED_DOWN: f32 = -0.3;
const MIN_UP_COMPONENT: f32 = 0.95;
const MAX_SIDE_COMPONENT: f32 = 0.2;
const MAX_UP_DOT: f32 = 0.5;
/// `0xd48700`, `0xd486fc`: 50 and 90 mph in m/s
const GLANCE_SPEED: f32 = 22.34722;
const HEAD_ON_SPEED: f32 = 40.225;
/// `0xd4867c`, `0xd48684`
const NUDGE_TIME: f32 = 1.0;
const PEER_SPEED: f32 = 1.0;
/// `0xbaba5c`: "no limit" while a car-car hit is counted
const NO_LIMIT: f32 = 999999.0;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct UserObject {
    /// byte `+0` (0x12 for a vehicle), `+0xd`, `+0xe`
    pub kind: u8,
    pub flag_d: u8,
    pub flag_e: u8,
}

/// The rigid body on the other side (`ev+0x20`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct OtherBody {
    pub origin: [f32; 3],
    pub col0: [f32; 3],
    pub velocity: [f32; 3],
    /// the object at `body+0xc`
    pub user: Option<UserObject>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PeerVehicle {
    /// `+0x1754`
    pub slot: u32,
    pub other: OtherCar,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ContactEvent {
    pub consumed: u32,
    pub kind: u32,
    pub side_x: f32,
    pub side_z: f32,
    pub other: OtherBody,
    pub a: [f32; 3],
    pub b: [f32; 3],
    pub c: [f32; 3],
    pub direction: [f32; 3],
    /// `ev+0x80`: the id (`+0x10`) of the game object, `None` for a null pointer
    pub game_object: Option<i32>,
    pub peer_id: i32,
    pub peer: Option<PeerVehicle>,
    pub gate: bool,
    pub handled: bool,
}

/// Vehicle fields that `0x8bf520` and the crash test read and write.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ContactFields {
    /// `veh+0x1c`
    pub counter: i32,
    /// `veh+0x2c`
    pub update_count: u32,
    /// `veh+0x30`, `veh+0x31`
    pub world_hit: bool,
    pub car_hit: bool,
    /// `veh+0x14`: the event that made the car crash this update
    pub current: Option<usize>,
    /// `veh+0x18`: slot of the other car (or -1)
    pub peer_slot: i32,
    /// `veh+0x34`
    pub side_sign: f32,
    /// `veh+0x38`, `veh+0x3c`
    pub timer_a: f32,
    pub timer_b: f32,
    /// `veh+0x40..0x48`: other body's origin relative to ours, in our frame
    pub local_offset: [f32; 3],
    /// `veh+0x50..0x58`: relative velocity in our frame
    pub local_velocity: [f32; 3],
    /// `veh+0x60`
    pub peer: Option<PeerVehicle>,
    /// `veh+0x64..0x6c`, `veh+0x74..0x7c`
    pub hit_point: [f32; 3],
    pub hit_normal: [f32; 3],
    /// `veh+0x84`
    pub crash_nudge_time: f32,
    /// `veh+0x1870`: 0 nothing, 1 world crash, 2 car crash, 3 keyframed crash
    pub kind: u32,
    /// `veh+0x1874`
    pub recent: Option<usize>,
    /// `veh+0x1970..`, `veh+0x1980..`
    pub recorded_c: [f32; 3],
    pub recorded_direction: [f32; 3],
}

/// What the crash test and the list walk read of the vehicle.
#[derive(Clone, Copy, Debug, Default)]
pub struct ContactEnv {
    /// bytes `0xd97a64` and `0xd97aa0` (BSS tweaks, 0 at start)
    pub tweak_off: bool,
    pub tweak_keep_count: bool,
    /// body rotation columns `+0xe0`, `+0xf0`, `+0x100`
    pub cols: [[f32; 4]; 3],
    pub wheels_on_ground: u32,
    /// `veh+0x620 + 0x3c > 0` (`0x8d0ec0`)
    pub area_active: bool,
    /// `veh+0x67c`
    pub state: u32,
}

fn sq3(v: [f32; 3]) -> f32 {
    (v[0] * v[0] + v[1] * v[1]) + v[2] * v[2]
}

/// `0x42cb70`: unit vector, unchanged when the length is 0.
fn normalise(v: [f32; 3]) -> [f32; 3] {
    let len = sq3(v).sqrt();
    if len == 0.0 {
        return v;
    }
    let inv = 1.0 / len;
    [v[0] * inv, v[1] * inv, v[2] * inv]
}

/// `0x8bc140`: a glancing contact is a crash when it is fast enough on both vectors.
fn glance_is_crash(ev: &ContactEvent) -> bool {
    GLANCE_SPEED * GLANCE_SPEED > sq3(ev.a) && sq3(ev.b) > HEAD_ON_SPEED * HEAD_ON_SPEED
}

/// `0x8bc1d0`: does the contact count as a crash? May clear `veh+0x2c`; sets `veh+0x1874` to the event on success (not for type 4).
pub fn is_crash(cs: &Collision, e: &ContactEnv, ev: &ContactEvent, index: usize, f: &mut ContactFields) -> bool {
    if e.tweak_off || !ev.gate {
        return false;
    }
    let d = [ev.a[0] - ev.b[0], ev.a[1] - ev.b[1], ev.a[2] - ev.b[2]];
    let dn = normalise(d);
    let v = ev.direction;
    if (ev.kind == 9 || ev.kind == 0x13) && MIN_NORMALISED_DOWN > dn[1] && v[1] > MIN_UP_COMPONENT && !e.tweak_keep_count {
        f.update_count = 0;
        return false;
    }
    let [c0, c1, c2] = e.cols;
    let mut q0 = (v[2] * c0[2] + v[1] * c0[1]) + v[0] * c0[0];
    let mut q2 = (v[2] * c2[2] + v[1] * c2[1]) + v[0] * c2[0];
    if 0.0 > ev.side_z {
        q2 = -0.0 - q2;
    }
    if 0.0 > ev.side_x {
        q0 = -0.0 - q0;
    }
    let (forward, lateral, scale);
    match ev.kind {
        9 | 0x1f => {
            scale = MPS_PER_MPH;
            forward = cs.speed_change_on_collision_for_crash_forward_environment * scale;
            lateral = cs.speed_change_on_collision_for_crash_lateral_environment;
        }
        0x13 => {
            scale = MPS_PER_MPH;
            let limit = cs.below_this_speed_keyframed_bodies_are_considered_to_be_environment * scale;
            if limit * limit > sq3(ev.b) {
                forward = cs.speed_change_on_collision_for_crash_forward_environment * scale;
                lateral = cs.speed_change_on_collision_for_crash_lateral_environment;
            } else {
                forward = cs.speed_change_on_collision_for_crash_forward_keyframed_bodies * scale;
                lateral = cs.speed_change_on_collision_for_crash_lateral_keyframed_bodies;
            }
        }
        0x18 => {
            scale = MPS_PER_MPH;
            forward = cs.speed_change_on_collision_for_crash_forward_custom_bodies * scale;
            lateral = cs.speed_change_on_collision_for_crash_lateral_custom_bodies;
        }
        4 => return glance_is_crash(ev),
        _ => return false,
    }
    let lateral = lateral * scale;
    let dot = ((v[2] * d[2]) + (v[1] * d[1])) + (v[0] * d[0]);
    let (tf, tl) = if e.area_active {
        let k = 1.0 / cs.area_of_affect_increases_crash_vulnerability_by;
        (k * forward, k * lateral)
    } else {
        (forward, lateral)
    };
    if !(dot * q2 > tf) && !(dot * q0 > tl) {
        return false;
    }
    let abs_y = if v[1] < 0.0 { -0.0 - v[1] } else { v[1] };
    if e.wheels_on_ground < 4 && abs_y > MAX_SIDE_COMPONENT {
        return false;
    }
    let up = ((c1[2] * v[2]) + (c1[1] * v[1])) + (c1[0] * v[0]);
    if up > MAX_UP_DOT {
        return false;
    }
    f.recent = Some(index);
    true
}

/// `0x8d0000` (with `0x8bbb30`): clamps the angular velocity, expressed in the snapshot frame, to the pitch / roll / yaw limits of the
/// chassis (no limit on pitch and roll while a car-car hit is counted at `veh+0x24`, the car-car yaw limit on yaw). `cols` and `omega`
/// are the snapshot columns `veh+0x177c..` and angular velocity `veh+0x17cc`. Returns the new angular velocity, also stored in the snapshot.
pub fn limit_angular_velocity(ch: &Chassis, car_car_counter: i32, cols: [[f32; 3]; 3], omega: [f32; 3], body: &mut impl RigidBodyCommands) -> [f32; 3] {
    let [c0, c1, c2] = cols;
    let (wx, wy, wz) = (omega[0], omega[1], omega[2]);
    let l0 = ((c0[1] * wy) + (c0[2] * wz)) + (c0[0] * wx);
    let l1 = ((c1[1] * wy) + (c1[0] * wx)) + (c1[2] * wz);
    let l2 = ((c2[1] * wy) + (c2[0] * wx)) + (c2[2] * wz);
    let (pitch, roll, yaw) = if car_car_counter > 0 { (NO_LIMIT, NO_LIMIT, ch.car_car_yaw_velocity_limit) } else { (ch.pitch_angular_velocity_limit, ch.roll_angular_velocity_limit, ch.yaw_angular_velocity_limit) };
    let clamp = |x: f32, lim: f32| {
        let lo = -0.0 - lim;
        if lo > x {
            lo
        } else if x > lim {
            lim
        } else {
            x
        }
    };
    let (l0, l1, l2) = (clamp(l0, pitch), clamp(l1, yaw), clamp(l2, roll));
    let new = [
        ((c2[0] * l2) + (c1[0] * l1)) + (c0[0] * l0),
        ((c2[1] * l2) + (c1[1] * l1)) + (c0[1] * l0),
        ((c2[2] * l2) + (c1[2] * l1)) + (c0[2] * l0),
    ];
    body.set_angular_velocity([new[0], new[1], new[2], 0.0]);
    new
}

fn side_sign(ev: &ContactEvent) -> f32 {
    if ev.side_x > 0.0 { -1.0 } else { 1.0 }
}

fn mark_side(f: &mut ContactFields, positive: bool) {
    if !f.world_hit && !f.car_hit {
        if positive {
            f.world_hit = true;
        } else {
            f.car_hit = true;
        }
    }
}

/// `veh+0x18` after a crash against a car or a keyframed body: the other car's slot while the nudge time is recent and the relative
/// speed is over 1, else -1.
fn peer_slot(f: &ContactFields) -> i32 {
    match f.peer {
        Some(p) if NUDGE_TIME >= f.crash_nudge_time && sq3(f.local_velocity) > PEER_SPEED * PEER_SPEED => p.slot as i32,
        _ => -1,
    }
}

/// The chassis-state call at `0x8bfa5c`: the angular velocity limits while the car drives normally.
struct Limits<'a, B> {
    ch: &'a Chassis,
    car_car_counter: i32,
    cols: [[f32; 3]; 3],
    omega: &'a mut [f32; 3],
    body: &'a mut B,
}

impl<B: RigidBodyView + RigidBodyCommands> Limits<'_, B> {
    fn run(&mut self) {
        *self.omega = limit_angular_velocity(self.ch, self.car_car_counter, self.cols, *self.omega, self.body);
    }
}

/// `0x8bf520`: walks the events of the substep, in list order. `cols` / `omega` are the snapshot columns (`veh+0x177c..`) and angular
/// velocity (`veh+0x17cc`); `omega` is replaced when the limits ran.
#[allow(clippy::too_many_arguments)]
pub fn process_events<B: RigidBodyView + RigidBodyCommands>(
    cs: &Collision,
    ch: &Chassis,
    e: &ContactEnv,
    f: &mut ContactFields,
    events: &mut [ContactEvent],
    cols: [[f32; 3]; 3],
    omega: &mut [f32; 3],
    car_car_counter: i32,
    body: &mut B,
) {
    if f.counter == 0 {
        f.car_hit = false;
        f.world_hit = false;
    }
    f.recent = None;
    let mut lim = Limits { ch, car_car_counter, cols, omega, body };
    for i in 0..events.len() {
        let had_kind = f.kind != 0;
        if events[i].consumed == 0 {
            let ev = events[i];
            let mut state_call = false;
            match ev.kind {
                4 | 0x1f => {
                    if is_crash(cs, e, &ev, i, f) {
                        events[i].handled = true;
                        f.current = Some(i);
                        f.recent = Some(i);
                        f.kind = 1;
                    } else {
                        events[i].handled = e.state != 0x1d;
                    }
                    relative_motion(&ev, f, lim.body);
                    state_call = true;
                }
                9 => {
                    if is_crash(cs, e, &ev, i, f) {
                        events[i].handled = true;
                        f.current = Some(i);
                        f.kind = 2;
                        f.peer_slot = peer_slot(f);
                    } else {
                        f.side_sign = side_sign(&ev);
                        mark_side(f, ev.side_x > 0.0);
                        if e.state == 0x1d {
                            lim.run();
                        }
                        events[i].handled = e.state != 0x1d;
                    }
                }
                0x13 | 0x18 => {
                    let id = ev.game_object.unwrap_or(-1);
                    let crash = is_crash(cs, e, &ev, i, f);
                    events[i].handled = crash || e.state != 0x1d;
                    if crash {
                        if id != -1 {
                            f.current = Some(i);
                            events[i].peer_id = id;
                            f.kind = 3;
                            f.peer_slot = peer_slot(f);
                        }
                    } else {
                        if ev.kind == 0x13 {
                            f.side_sign = side_sign(&ev);
                        }
                        mark_side(f, ev.side_x > 0.0);
                        state_call = true;
                    }
                }
                _ => {}
            }
            if state_call && e.state == 0x1d {
                lim.run();
            }
            if let Some(u) = ev.other.user
                && u.kind == 0x12
                && (u.flag_e != 0 || u.flag_d != 0)
            {
                f.hit_point = ev.other.origin;
                f.hit_normal = ev.other.col0;
            }
        }
        if !had_kind && f.kind != 0 {
            f.recorded_c = events[i].c;
            f.recorded_direction = events[i].direction;
        }
    }
}

/// The common block of the types 4 and 0x1f (`0x8bf7ea`): the other body's position and velocity relative to ours, in our frame.
fn relative_motion<B: RigidBodyView>(ev: &ContactEvent, f: &mut ContactFields, body: &B) {
    let [c0, c1, c2] = body.rotation_columns();
    let o = body.origin();
    let (p, v) = (ev.other.origin, body.linear_velocity());
    let (dx, dy, dz) = (p[0] - o[0], p[1] - o[1], p[2] - o[2]);
    f.local_offset = [
        ((c0[0] * dx) + (c0[2] * dz)) + (c0[1] * dy),
        ((c1[0] * dx) + (c1[2] * dz)) + (c1[1] * dy),
        ((c2[0] * dx) + (c2[2] * dz)) + (c2[1] * dy),
    ];
    f.peer = ev.peer;
    let w = ev.other.velocity;
    let (rx, ry, rz) = (w[0] - v[0], w[1] - v[1], w[2] - v[2]);
    let local = [
        ((rx * c0[0]) + (ry * c0[1])) + (rz * c0[2]),
        ((c1[0] * rx) + (c1[2] * rz)) + (c1[1] * ry),
        ((c2[0] * rx) + (c2[2] * rz)) + (c2[1] * ry),
    ];
    let timer = if ev.side_x > 0.0 { &mut f.timer_a } else { &mut f.timer_b };
    if *timer > 1.0 {
        f.local_velocity = local;
    }
    *timer = 0.0;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::golden::{close, parse, Row};
    use crate::interface::SimpleBody;

    #[test]
    fn matches_the_original_bytes_on_the_golden_vectors() {
        let rows = parse(include_str!("../../../specs/data/vehicle-golden-contact.tsv"));
        assert!(rows.len() >= 120);
        let mut seen = std::collections::BTreeMap::<&str, u32>::new();
        for (n, r) in rows.iter().enumerate() {
            let (m, w) = (&r.inp, &r.out);
            let ctx = format!("case {n}");
            let f3 = |k: &str| Row::fv::<3>(m, k);
            let cs = Collision {
                area_of_affect_increases_crash_vulnerability_by: Row::f(m, "c5c"),
                speed_change_on_collision_for_crash_forward_keyframed_bodies: Row::f(m, "c60"),
                speed_change_on_collision_for_crash_lateral_keyframed_bodies: Row::f(m, "c64"),
                below_this_speed_keyframed_bodies_are_considered_to_be_environment: Row::f(m, "c68"),
                speed_change_on_collision_for_crash_forward_custom_bodies: Row::f(m, "c6c"),
                speed_change_on_collision_for_crash_lateral_custom_bodies: Row::f(m, "c70"),
                speed_change_on_collision_for_crash_forward_environment: Row::f(m, "c74"),
                speed_change_on_collision_for_crash_lateral_environment: Row::f(m, "c78"),
                ..Default::default()
            };
            let ch = Chassis { pitch_angular_velocity_limit: Row::f(m, "lb8"), roll_angular_velocity_limit: Row::f(m, "lbc"), yaw_angular_velocity_limit: Row::f(m, "lc0"), car_car_yaw_velocity_limit: Row::f(m, "lc4"), ..Default::default() };
            let cols = Row::fv::<12>(m, "fcols");
            let mut body = SimpleBody {
                inverse_mass: 0.001,
                inverse_inertia: [0.0005, 0.0006, 0.0004],
                origin: Row::fv::<3>(m, "forg"),
                columns: [[cols[0], cols[1], cols[2], cols[3]], [cols[4], cols[5], cols[6], cols[7]], [cols[8], cols[9], cols[10], cols[11]]],
                velocity: Row::fv::<4>(m, "fvel"),
                ..Default::default()
            };
            let env = ContactEnv { tweak_off: Row::i(m, "itw_off") != 0, tweak_keep_count: Row::i(m, "itw_keep") != 0, cols: body.columns, wheels_on_ground: Row::i(m, "iwheels"), area_active: Row::f(m, "faoe") > 0.0, state: Row::i(m, "istate") };
            let dummy_peer = PeerVehicle { slot: 0, other: OtherCar::default() };
            let mut f = ContactFields {
                counter: Row::i(m, "icounter") as i32,
                update_count: Row::i(m, "iupd"),
                world_hit: Row::i(m, "bw") != 0,
                car_hit: Row::i(m, "bc") != 0,
                current: None,
                peer_slot: 0x6666_0000,
                side_sign: Row::f(m, "fside0"),
                timer_a: Row::f(m, "fta"),
                timer_b: Row::f(m, "ftb"),
                local_offset: f3("flocal_off"),
                local_velocity: f3("flocal_vel"),
                peer: Some(dummy_peer),
                hit_point: f3("fhp"),
                hit_normal: f3("fhn"),
                crash_nudge_time: Row::f(m, "ft84"),
                kind: Row::i(m, "ikind0"),
                recent: None,
                recorded_c: f3("frecc"),
                recorded_direction: f3("frecd"),
            };
            let k_ev = Row::i(m, "nev") as usize;
            let mut events: Vec<ContactEvent> = (0..k_ev)
                .map(|k| {
                    let uo = Row::i(m, &format!("evuo{k}")) != 0;
                    ContactEvent {
                        consumed: Row::i(m, &format!("evcons{k}")),
                        kind: Row::i(m, &format!("evtyp{k}")),
                        side_x: Row::f(m, &format!("evsx{k}")),
                        side_z: Row::f(m, &format!("evsz{k}")),
                        other: OtherBody {
                            origin: f3(&format!("evob_org{k}")),
                            col0: f3(&format!("evob_c0{k}")),
                            velocity: f3(&format!("evob_v{k}")),
                            user: uo.then(|| UserObject { kind: Row::i(m, &format!("evuk{k}")) as u8, flag_d: Row::i(m, &format!("evfd{k}")) as u8, flag_e: Row::i(m, &format!("evfe{k}")) as u8 }),
                        },
                        a: f3(&format!("eva{k}")),
                        b: f3(&format!("evb{k}")),
                        c: f3(&format!("evc{k}")),
                        direction: f3(&format!("evd{k}")),
                        game_object: (Row::i(m, &format!("evgo{k}")) != 0).then(|| Row::i(m, &format!("evgid{k}")) as i32),
                        peer_id: 0xABCD,
                        peer: (Row::i(m, &format!("evpv{k}")) != 0).then(|| PeerVehicle { slot: Row::i(m, &format!("evpslot{k}")), other: OtherCar::default() }),
                        gate: Row::i(m, &format!("evgate{k}")) != 0,
                        handled: false,
                    }
                })
                .collect();
            let snap_cols = Row::fv::<9>(m, "fscols");
            let cols3 = [[snap_cols[0], snap_cols[1], snap_cols[2]], [snap_cols[3], snap_cols[4], snap_cols[5]], [snap_cols[6], snap_cols[7], snap_cols[8]]];
            let mut omega = f3("fsom");
            process_events(&cs, &ch, &env, &mut f, &mut events, cols3, &mut omega, Row::i(m, "icarcar") as i32, &mut body);
            // pointers back to indices
            let ptrs: Vec<u32> = (0..k_ev).map(|k| Row::i(w, &format!("oevptr.{k}"))).collect();
            let idx = |p: u32| ptrs.iter().position(|&x| x == p);
            assert_eq!(f.current, idx(Row::i(w, "o14")), "{ctx} current");
            assert_eq!(f.recent, idx(Row::i(w, "o1874")), "{ctx} recent");
            assert_eq!(f.peer_slot as u32, Row::i(w, "o18"), "{ctx} slot");
            assert_eq!(f.kind, Row::i(w, "o1870"), "{ctx} kind");
            assert_eq!((f.world_hit as u32, f.car_hit as u32), (Row::iv::<2>(w, "o30")[0], Row::iv::<2>(w, "o30")[1]), "{ctx} hit bytes");
            assert_eq!(f.update_count, Row::i(w, "o2c"), "{ctx} update count");
            assert_eq!(f.side_sign.to_bits(), Row::f(w, "o34").to_bits(), "{ctx} side sign");
            assert_eq!([f.timer_a, f.timer_b], Row::fv::<2>(w, "otm"), "{ctx} timers");
            for (nm, got) in [("o40", f.local_offset), ("o50", f.local_velocity), ("o64", f.hit_point), ("o74", f.hit_normal), ("o1970", f.recorded_c), ("o1980", f.recorded_direction), ("oom", omega)] {
                for j in 0..3 {
                    assert!(close(got[j], Row::f(w, &format!("{nm}.{j}")), 0), "{ctx} {nm}[{j}] {} vs {}", got[j], Row::f(w, &format!("{nm}.{j}")));
                }
            }
            for (j, (a, b)) in body.angular.iter().zip(Row::fv::<4>(w, "oang")).enumerate() {
                assert!(close(*a, b, 0), "{ctx} angular[{j}] {a} vs {b}");
            }
            let p60 = Row::i(w, "o60");
            let expect_peer = if p60 == 0 { None } else if p60 == 0x5555_0000 { Some(dummy_peer) } else { events.iter().enumerate().find(|(k, _)| p60 == 0x2B00_0000 + 0x100 * *k as u32).and_then(|(_, e)| e.peer) };
            assert_eq!(f.peer.map(|p| p.slot), expect_peer.map(|p| p.slot), "{ctx} peer");
            let evo = (0..k_ev).flat_map(|k| [Row::i(w, &format!("oev.{}", 2 * k)), Row::i(w, &format!("oev.{}", 2 * k + 1))]).collect::<Vec<_>>();
            for (k, e) in events.iter().enumerate() {
                assert_eq!((e.peer_id as u32, e.handled), (evo[2 * k], evo[2 * k + 1] != 0xEE && evo[2 * k + 1] != 0), "{ctx} event {k} written fields");
                *seen.entry(match e.kind { 4 => "t4", 9 => "t9", 0x13 => "t13", 0x18 => "t18", 0x1f => "t1f", _ => "other" }).or_default() += 1;
            }
            *seen.entry("kind1").or_default() += (f.kind == 1) as u32;
            *seen.entry("kind2").or_default() += (f.kind == 2) as u32;
            *seen.entry("kind3").or_default() += (f.kind == 3) as u32;
            *seen.entry("limit").or_default() += (omega != f3("fsom")) as u32;
        }
        println!("{seen:?}");
        assert!(seen.values().all(|&c| c > 3), "coverage {seen:?}");
    }
}
