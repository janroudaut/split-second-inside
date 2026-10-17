//! The chassis collision callback's contact response `0x8c6e10` and reaction `0x8c6760` (docs/19 section 3, docs/review/06b section 13.10).
//!
//! The response sets the friction and the restitution of a new contact point from the type of the layer table and the state of the cars,
//! and scales the inverse masses of the pair (Havok mass-changer modifiers `0xb0a950`). The original writes into the Havok contact
//! record; here the answers are returned and the caller applies them.

use crate::sim::Fields;

/// `cfg+0x1158..0x117c`: unregistered Chassis-block words (constructor `0x8deee0`; `0x1170` is 0.1, `0x1178` and `0x117c` are the
/// registered car-car friction and restitution).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ResponseCfg {
    pub f: [f32; 10],
}

impl Default for ResponseCfg {
    fn default() -> Self {
        Self { f: [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.1, 0.0, 0.025, 0.2] }
    }
}

/// What the response reads of a vehicle.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RespVeh {
    /// `veh+0x67c`
    pub state: u32,
    /// `veh+0x186c`
    pub ground_state: u32,
    /// `veh+4`: 0 standard, 1 drone, 2 demolition boss
    pub category: u32,
    /// `veh+0x1758`, `veh+0x1759`, `veh+0x1868`
    pub flag_1758: bool,
    pub flag_1759: bool,
    pub b1868: bool,
    /// `veh+0x6c8`: the friction used while a crash motion runs
    pub grip: f32,
    /// `1 / inverse mass` of the vehicle's body (0 for an infinite mass)
    pub mass: f32,
    /// `cfg+0x1180..0x11a0`: the nine car-car scales, in file order (`0x60..0x80` of the Chassis block)
    pub scales: [f32; 9],
    /// the restitution of the current crash motion (record `+0x94`)
    pub crash_restitution: f32,
    /// snapshot up column `veh+0x178c`
    pub up: [f32; 3],
}

impl RespVeh {
    fn s(&self, off: usize) -> f32 {
        self.scales[(off - 0x60) / 4]
    }
}

/// The other body of a car-car contact: its object points at a vehicle (`ud+4`), and the callback map gives the vehicle that owns the other collidable.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PeerLink {
    pub object_has_vehicle: bool,
    pub mapped: Option<RespVeh>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Response {
    /// the value passed to `0x665a10` (the friction of the point)
    pub friction: Option<f32>,
    /// the byte stored at `record+8+5` (restitution times 128)
    pub restitution: Option<u8>,
    /// `(1, f_self, f_other)` for `0xb0a950` (inverse mass scales of the chassis and of the other body), `(2, ..)` for the debug draw `0xb0aa80`
    pub calls: Vec<(u8, f32, f32)>,
    /// byte `contact+0xa4` cleared
    pub clear_gate: bool,
}

const ONE_THIRD_UP: f32 = 0.7; // 0xbad4e0
const LIGHT_PEER: f32 = 1.25; // 0xd4891c
const FLAGGED: f32 = 1.75; // 0xd4890c
const DEBRIS_SELF: f32 = 0.1; // 0xba0d5c
const DEBRIS_OTHER: f32 = 2000.0; // 0xba9f0c
const DEBUG_DRAW: f32 = 0.1; // 0xd488fc, 0xd48904

/// fistp of `x * 128` (round to nearest even), low byte.
fn byte128(x: f32) -> u8 {
    ((x * 128.0).round_ties_even() as i32 & 0xff) as u8
}

/// `0x8c65c0(vec, veh)`: the contact direction is not steeper than 0.7 against the car's up, nor 0.7 high, and the ground state is not 2 or 4.
fn lean(v: [f32; 3], veh: &RespVeh) -> bool {
    let dot = (v[2] * veh.up[2] + v[0] * veh.up[0]) + v[1] * veh.up[1];
    ONE_THIRD_UP > dot && ONE_THIRD_UP > v[1] && veh.ground_state != 4 && veh.ground_state != 2
}

/// `0x8c6e10`. `chassis_b`: `Some(false)` when body A is the chassis, `Some(true)` for B, `None` when neither is (nothing is done). `dir` is the contact
/// direction (`contact+0`), `debug_draw` the byte `0xd97b5c` (BSS, 0).
pub fn response(ty: u32, chassis_b: Option<bool>, dir: [f32; 3], veh: &RespVeh, cfg: &ResponseCfg, link: &PeerLink, debug_draw: bool) -> Response {
    let mut r = Response::default();
    let Some(is_b) = chassis_b else { return r };
    let v = if is_b { [dir[0] * -1.0, dir[1] * -1.0, dir[2] * -1.0] } else { dir };
    let nn = veh.state != 0x1d;
    let fixed_gs = veh.ground_state == 4 || veh.ground_state == 2;
    match ty {
        2 | 5 => {
            let (rest, lean_f, flat_f) = if ty == 2 { (cfg.f[0], cfg.f[1], cfg.f[2]) } else { (cfg.f[4], cfg.f[5], cfg.f[3]) };
            let al = lean(v, veh);
            r.restitution = Some(if fixed_gs { byte128(0.0) } else if nn { byte128(veh.crash_restitution) } else { byte128(rest) });
            r.friction = Some(if nn { veh.grip } else if al { lean_f } else { flat_f });
            if ty == 2 && debug_draw {
                r.calls.push((2, DEBUG_DRAW, DEBUG_DRAW));
            }
        }
        3 | 4 | 6 => {
            r.restitution = Some(byte128(cfg.f[6]));
            r.friction = Some(cfg.f[7]);
            r.calls.push((1, DEBRIS_SELF, DEBRIS_OTHER));
        }
        1 => {
            r.friction = Some(cfg.f[8]);
            r.restitution = Some(byte128(cfg.f[9]));
            car_car(&mut r, veh, link);
        }
        _ => {}
    }
    r
}

fn car_car(r: &mut Response, veh: &RespVeh, link: &PeerLink) {
    if !link.object_has_vehicle {
        return;
    }
    let Some(p) = link.mapped else { return };
    let mut call = |a: f32, b: f32| r.calls.push((1, a, b));
    let flagged_hit = veh.flag_1758 && veh.b1868;
    match (veh.category, p.category) {
        (2, 1) => call(veh.s(0x60), p.s(0x6c)),
        (1, 2) => call(veh.s(0x6c), p.s(0x60)),
        (0, 1) if p.ground_state == 5 => call(veh.s(0x68), p.s(0x74)),
        (0, 1) => call(veh.s(0x64), p.s(0x70)),
        (1, 0) if veh.ground_state == 5 => call(veh.s(0x74), p.s(0x68)),
        (1, 0) => call(veh.s(0x70), p.s(0x64)),
        _ => {
            if (veh.flag_1758 && veh.ground_state == 5) || flagged_hit {
                r.clear_gate = true;
                r.calls.push((1, veh.s(0x78), 1.0));
            } else if veh.flag_1758 != p.flag_1758 {
                let at_least_one = |x: f32| if 1.0 > x { 1.0 } else { x };
                if veh.flag_1758 {
                    r.calls.push((1, at_least_one(p.mass * LIGHT_PEER / veh.mass), 1.0));
                } else {
                    r.calls.push((1, 1.0, at_least_one(veh.mass * LIGHT_PEER / p.mass)));
                }
            }
        }
    }
    if veh.flag_1759 != p.flag_1759 {
        r.clear_gate = true;
        r.calls.push((1, if veh.flag_1759 { FLAGGED } else { 1.0 / FLAGGED }, 1.0));
    }
}

/// `x - 1`, kept at 0 or more (`0x8bf410`, `0x8bf440`, `0x8bf470`, `0x8bf4a0`).
fn decrement(c: &mut i32) {
    *c -= 1;
    if *c <= 0 {
        *c = 0;
    }
}

/// `0x8c6760`: a contact point disappeared. The counters that the event callback raised are lowered again (`veh+0x24` and `+0x1c` for type 1,
/// `+0x1c` and `+0x20` for types 2 and 5, `+0x28` for type 9; the other types leave them).
pub fn reaction(ty: u32, f: &mut Fields) {
    let mut dec = |k: usize| {
        decrement(&mut f.counters[k]);
        if k == 0 {
            f.counter_1c = f.counters[0];
        }
    };
    match ty {
        1 => {
            dec(2);
            dec(0);
        }
        2 | 5 => {
            dec(0);
            dec(1);
        }
        9 => dec(3),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::golden::{parse, Row};

    #[test]
    fn response_replays_the_original() {
        let rows = parse(include_str!("../../../specs/data/vehicle-golden-callbackresp.tsv"));
        let mut seen = std::collections::BTreeMap::new();
        for (i, r) in rows.iter().enumerate() {
            let (m, w) = (&r.inp, &r.out);
            let fl = Row::iv::<3>(m, "iflags");
            let pf = Row::iv::<2>(m, "ipflags");
            let up = Row::fv::<3>(m, "fup");
            let invm = |x: f32| if x == 0.0 { 0.0 } else { 1.0 / x };
            let veh = RespVeh {
                state: Row::i(m, "istate"),
                ground_state: Row::i(m, "ign"),
                category: Row::i(m, "icat"),
                flag_1758: fl[0] != 0,
                flag_1759: fl[1] != 0,
                b1868: fl[2] != 0,
                grip: Row::f(m, "fgrip"),
                mass: invm(Row::f(m, "finvm")),
                scales: Row::fv(m, "fscales"),
                crash_restitution: Row::f(m, "fcrest"),
                up,
            };
            let peer = RespVeh { category: Row::i(m, "ipcat"), flag_1758: pf[0] != 0, flag_1759: pf[1] != 0, ground_state: Row::i(m, "ipgs"), mass: invm(Row::f(m, "fpinvm")), scales: Row::fv(m, "fpscales"), ..Default::default() };
            let mapped = match Row::i(m, "imap") {
                2 => None,
                _ => Some(peer),
            };
            // map mode 0: neither lookup gives the car's own callback; the original finds no match and stops
            let link = PeerLink { object_has_vehicle: Row::i(m, "ihasud") != 0 && Row::i(m, "iudpeer") != 0, mapped: if Row::i(m, "imap") == 0 { None } else { mapped } };
            let cfg = ResponseCfg { f: Row::fv(m, "fcfg") };
            let side = Row::i(m, "iside");
            let ty = Row::i(m, "itype");
            let got = response(ty, (side != 2).then_some(side == 1), Row::fv(m, "fdir"), &veh, &cfg, &link, Row::i(m, "idebug") != 0);
            let tag = format!("row {i} (type {ty} side {side})");
            assert_eq!(got.restitution.unwrap_or(0xaa) as u32, Row::i(w, "orb"), "{tag} restitution byte");
            assert_eq!(got.friction.is_some() as u32, Row::i(w, "onf"), "{tag} friction call");
            if let Some(f) = got.friction {
                assert_eq!(f.to_bits(), Row::i(w, "ofr"), "{tag} friction");
            }
            assert_eq!(got.calls.len() as u32, Row::i(w, "onm"), "{tag} mass calls");
            let mc = Row::iv::<21>(w, "omc");
            for (k, c) in got.calls.iter().enumerate() {
                assert_eq!([c.0 as u32, c.1.to_bits(), c.2.to_bits()], [mc[7 * k], mc[7 * k + 1], mc[7 * k + 2]], "{tag} mass call {k}");
            }
            assert_eq!(!got.clear_gate as u32, Row::i(w, "ogate"), "{tag} gate byte");
            *seen.entry((ty, side == 2, got.calls.len(), got.clear_gate)).or_insert(0u32) += 1;
        }
        println!("{seen:?}");
        for ty in [1, 2, 3, 4, 5, 6] {
            assert!(seen.keys().any(|k| k.0 == ty && !k.1), "type {ty} coverage");
        }
        assert!(seen.keys().any(|k| k.0 == 1 && k.3), "gate cleared in type 1");
    }

    #[test]
    fn reaction_lowers_the_counters_by_type() {
        let mut f = Fields::default();
        f.counters = [2, 1, 3, 1];
        f.counter_1c = 2;
        reaction(2, &mut f);
        assert_eq!((f.counters, f.counter_1c), ([1, 0, 3, 1], 1));
        reaction(1, &mut f);
        assert_eq!(f.counters, [0, 0, 2, 1]);
        reaction(9, &mut f);
        reaction(9, &mut f);
        assert_eq!(f.counters[3], 0);
        reaction(3, &mut f);
        assert_eq!(f.counters, [0, 0, 2, 0]);
    }
}
