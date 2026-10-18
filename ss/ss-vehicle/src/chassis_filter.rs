//! The chassis collision callback's contact filter `0x8c67f0` (slot 5, called when a contact point is added): decides whether the point is
//! kept. Before its rejection rules it also queues a spark record for the collision-effects manager (`0x8da530`, `0x8da980`, `0x8da8b0`):
//! [`spark_record`] and [`spark_queued`]; that has no effect on the answer.

const MPH_PER_MPS: f32 = 2.2374146; // 0xbb7cc4
const KICK_TIME: f32 = 0.25; // 0xd486a4, written to `veh+0x189c`

/// The tweak variables of the data section (the BSS ones are 0 at start: `0xd97b74`, and the first coordinate of `p0` at `0xd97b38`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FilterTweaks {
    /// byte `0xd97b74` (BSS): reject everything
    pub reject_all: bool,
    /// `0xd4886c`
    pub dir_y_limit: f32,
    /// byte `0xd48914`
    pub type1_pass: bool,
    /// `0xba0f50`, `0xba1058`
    pub type1_f80_min: f32,
    pub type1_dir_y_min: f32,
    /// byte `0xd488f4`: the scenery wall rule
    pub wall_rule: bool,
    /// `0xbc17a8`
    pub wall_speed_mph: f32,
    /// `0xd488d4`, `0xd488dc`
    pub wall_y_lo: f32,
    pub wall_y_hi: f32,
    /// the three points of the wall plane (`0xd97b38 / 0xd48894 / 0xd4889c`, `0xd488a4..`, `0xd488bc..`)
    pub p0: [f32; 3],
    pub p1: [f32; 3],
    pub p2: [f32; 3],
}

impl Default for FilterTweaks {
    fn default() -> Self {
        Self {
            reject_all: false,
            dir_y_limit: 0.7071,
            type1_pass: true,
            type1_f80_min: 0.3,
            type1_dir_y_min: 0.75,
            wall_rule: true,
            wall_speed_mph: 5.0,
            wall_y_lo: 0.03,
            wall_y_hi: 0.97,
            p0: [0.0, 0.36, 2.35],
            p1: [1.59, 0.36, 0.23],
            p2: [-1.59, 0.36, 0.23],
        }
    }
}

/// `DAT_00d48924`: the mass (kg) a body must have for a type-10 contact to start a spark record.
pub const SPARK_MIN_MASS: f32 = 2000.0;

/// The record `0x8c67f0` queues for the collision-effects manager (`0x8da8b0`): contact position (`contact+0x70`), contact direction (`contact+0`,
/// negated when the chassis is body B) and the other body.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SparkRecord {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    pub other: u32,
}

/// The first test of `0x8c67f0` (before the rejection rules): a record is made when the effects queue exists (`manager+0x14`), the layer-table
/// type is not 1, 3, 4 or 6, and a type-10 contact has an `other_mass` of at least [`SPARK_MIN_MASS`] (`0x629150` of the other body).
pub fn spark_record(ty: u32, queue_present: bool, other_mass: f32, position: [f32; 3], dir: [f32; 3], chassis_b: bool, other: u32) -> Option<SparkRecord> {
    let mass = if ty == 10 { other_mass } else { SPARK_MIN_MASS };
    if !queue_present || matches!(ty, 1 | 3 | 4 | 6) || SPARK_MIN_MASS > mass {
        return None;
    }
    let n = if chassis_b { [-0.0 - dir[0], -0.0 - dir[1], -0.0 - dir[2]] } else { dir };
    Some(SparkRecord { position, normal: n, other })
}

/// What `0x8da980` asks of the other body: its motion type (`body+0xd8`: 6 keyframed, 7 fixed), or an owner object of kind `0x12` with its flag
/// (`owner+0xe`), or the filter layer `0x18` (`body+0x2c`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SparkTarget {
    pub motion_type: u8,
    pub owner_kind_0x12_flag: bool,
    pub layer: u32,
}

/// `0x8da980(slot, record)`: the record joins the queue of vehicle `slot` (below 32) when the other body is scenery-like and the slot's state word
/// (`manager+0x30+0x920 slot`) is not `0x40`.
pub fn spark_queued(slot: u32, t: &SparkTarget, slot_state: u32) -> bool {
    slot < 0x20 && (t.motion_type == 6 || t.motion_type == 7 || t.owner_kind_0x12_flag || t.layer == 0x18) && slot_state != 0x40
}

/// What the filter reads of the vehicle.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FilterVeh {
    pub state: u32,
    pub ground_state: u32,
    /// byte `veh+0x1867`
    pub b1867: bool,
    /// `0x8beae0`: state `0x1a`, or a game object whose race-table byte is set
    pub crashed: bool,
    /// byte `veh+8`
    pub push_enabled: bool,
    /// `veh+0x189c`
    pub kick_timer: f32,
    /// `veh+0x17fc`
    pub speed: f32,
    /// `*0xd36ee8 == 3`
    pub mode3: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FilterOut {
    /// byte written through the first output pointer
    pub reject: bool,
    /// byte written through the second output pointer, when written
    pub second: Option<bool>,
    /// byte `contact+0xa4` cleared
    pub clear_gate: bool,
    /// `veh+0x189c` set to 0.25 (`0x8bf3e0`)
    pub kick: bool,
}

/// `0x57a490(this, a, b, c)`: the plane through three points, normalised, with `w = -(a . n)`; all zero when the normal is zero.
fn plane(a: [f32; 3], b: [f32; 3], c: [f32; 3]) -> [f32; 4] {
    let u = [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    let w = [a[0] - c[0], a[1] - c[1], a[2] - c[2]];
    let mut n = [w[2] * u[1] - w[1] * u[2], w[0] * u[2] - w[2] * u[0], w[1] * u[0] - w[0] * u[1]];
    let len = ((n[2] * n[2] + n[1] * n[1]) + n[0] * n[0]).sqrt();
    if len != 0.0 {
        let inv = 1.0 / len;
        n = [inv * n[0], n[1] * inv, n[2] * inv];
    }
    if n[0] == 0.0 && n[1] == 0.0 && n[2] == 0.0 {
        return [0.0; 4];
    }
    let d = (a[0] * n[0] + a[1] * n[1]) + n[2] * a[2];
    [n[0], n[1], n[2], -0.0 - d]
}

/// `0x8c67f0`. `chassis_b` as for the response (`None`: neither body is the chassis, nothing is done). `dir`, `f80`, `pos` are the contact
/// record's direction (`+0`), float (`+0x80`) and position (`+0x70`); `m` the chassis frame (`body+0xe0`); `material` the material of the triangle
/// of the other body (`0x8c6550`).
#[allow(clippy::too_many_arguments)]
pub fn filter(ty: u32, chassis_b: Option<bool>, dir: [f32; 3], f80: f32, pos: [f32; 3], m: [[f32; 4]; 4], veh: &FilterVeh, tw: &FilterTweaks, material: u32) -> FilterOut {
    let mut o = FilterOut::default();
    let Some(flipped) = chassis_b else { return o };
    let reject = |o: &mut FilterOut| {
        o.reject = true;
        o.clear_gate = true;
    };
    if tw.reject_all {
        reject(&mut o);
        return o;
    }
    let sign = if flipped { -1.0 } else { 1.0 };
    let low_dir = ty != 2 && tw.dir_y_limit > dir[1] * sign;
    let flagged = (veh.state != 0x1d && veh.crashed) || veh.b1867;
    if low_dir && flagged {
        reject(&mut o);
        o.second = Some(true);
        return o;
    }
    let kick = |o: &mut FilterOut| {
        o.kick = true;
        reject(o);
    };
    if ty == 8 {
        if veh.kick_timer > 0.0 {
            kick(&mut o);
            return o;
        }
        if veh.push_enabled && veh.mode3 && veh.state == 0x1a {
            reject(&mut o);
            return o;
        }
    } else if ty == 1 {
        if veh.kick_timer > 0.0 {
            kick(&mut o);
            return o;
        }
        if !tw.type1_pass {
            reject(&mut o);
            return o;
        }
        if f80 > tw.type1_f80_min && dir[1].abs() > tw.type1_dir_y_min {
            kick(&mut o);
            return o;
        }
    }
    if !tw.wall_rule || ty != 2 {
        return o;
    }
    let gs = veh.ground_state;
    let free = !(gs == 5 || gs == 2 || gs == 4) && !veh.crashed;
    let fast = veh.speed * MPH_PER_MPS > tw.wall_speed_mph;
    let y = if flipped { -0.0 - dir[1] } else { dir[1] };
    let off_axis = tw.wall_y_lo > y || y > tw.wall_y_hi;
    let not_road = material.wrapping_sub(14) > 9;
    if free && off_axis && not_road && fast {
        let p = plane(tw.p2, tw.p1, tw.p0);
        let d = [pos[0] - m[3][0], pos[1] - m[3][1], pos[2] - m[3][2]];
        let x = (m[0][0] * d[0] + m[0][2] * d[2]) + m[0][1] * d[1];
        let yy = (m[1][2] * d[2] + m[1][1] * d[1]) + m[1][0] * d[0];
        let z = (m[2][2] * d[2] + m[2][1] * d[1]) + m[2][0] * d[0];
        let total = (p[2] * (z - tw.p0[2]) + p[1] * (yy - tw.p0[1])) + p[0] * (x - tw.p0[0]);
        if total > 0.0 {
            reject(&mut o);
            o.second = Some(false);
        }
    }
    o
}

/// `0x8beae0`: the vehicle is in the crushed state or its game object's race-table byte is set.
pub fn crashed(state: u32, has_game_object: bool, race_table_byte: u8) -> bool {
    state == 0x1a || (has_game_object && race_table_byte != 0)
}

impl FilterOut {
    /// Applies the kick to the vehicle timer.
    pub fn apply(&self, kick_timer: &mut f32) {
        if self.kick {
            *kick_timer = KICK_TIME;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::golden::{parse, Row};

    #[test]
    fn spark_gate_follows_the_type_and_the_mass_of_a_type_10_contact() {
        let r = |ty, q, m| spark_record(ty, q, m, [1.0, 2.0, 3.0], [0.0, 1.0, 0.0], false, 7);
        assert!(r(2, true, 0.0).is_some());
        assert!(r(2, false, 0.0).is_none());
        assert!([1, 3, 4, 6].iter().all(|&t| r(t, true, 9999.0).is_none()));
        assert!(r(10, true, 1999.0).is_none() && r(10, true, 2000.0).is_some());
        let flipped = spark_record(2, true, 0.0, [0.0; 3], [0.0, 1.0, 0.0], true, 7).unwrap();
        assert_eq!(flipped.normal, [-0.0, -1.0, -0.0]);
        let t = |m| SparkTarget { motion_type: m, ..Default::default() };
        assert!(spark_queued(3, &t(7), 0) && spark_queued(3, &t(6), 0) && !spark_queued(3, &t(1), 0));
        assert!(!spark_queued(32, &t(7), 0) && !spark_queued(3, &t(7), 0x40));
    }

    #[test]
    fn filter_replays_the_original() {
        let rows = parse(include_str!("../../../specs/data/vehicle-golden-callbackfilter.tsv"));
        let mut seen = std::collections::BTreeMap::new();
        for (i, r) in rows.iter().enumerate() {
            let (m, w) = (&r.inp, &r.out);
            let t = Row::fv::<6>(m, "ftw");
            let ti = Row::iv::<3>(m, "itw");
            let tw = FilterTweaks {
                reject_all: ti[2] != 0,
                dir_y_limit: t[0],
                type1_pass: ti[0] != 0,
                type1_f80_min: t[1],
                type1_dir_y_min: t[2],
                wall_rule: ti[1] != 0,
                wall_speed_mph: t[3],
                wall_y_lo: t[4],
                wall_y_hi: t[5],
                p0: Row::fv(m, "fp0"),
                p1: Row::fv(m, "fp1"),
                p2: Row::fv(m, "fp2"),
            };
            let state = Row::i(m, "istate");
            let veh = FilterVeh {
                state,
                ground_state: Row::i(m, "ign"),
                b1867: Row::i(m, "ib1867") != 0,
                crashed: crashed(state, Row::i(m, "igobj") != 0, Row::i(m, "itb") as u8),
                push_enabled: Row::i(m, "ipush") != 0,
                kick_timer: Row::f(m, "ft189c"),
                speed: Row::f(m, "fspeed"),
                mode3: Row::i(m, "imode") == 3,
            };
            let fs = Row::fv::<16>(m, "fself");
            let frame = std::array::from_fn(|k| std::array::from_fn(|j| fs[4 * k + j]));
            let side = Row::i(m, "iside");
            let ty = Row::i(m, "itype");
            let o = filter(ty, Some(side == 1), Row::fv(m, "fdir"), Row::f(m, "ff80"), Row::fv(m, "fpos"), frame, &veh, &tw, Row::i(m, "imat"));
            let tag = format!("row {i} (type {ty} side {side})");
            assert_eq!(o.reject as u32, Row::i(w, "oa2") & 1, "{tag} reject");
            assert_eq!(o.second.map_or(0xaa, |b| b as u32), Row::i(w, "oa3"), "{tag} second output");
            assert_eq!(!o.clear_gate as u32, Row::i(w, "ogate"), "{tag} gate byte");
            let mut k = veh.kick_timer;
            o.apply(&mut k);
            assert_eq!(k.to_bits(), Row::i(w, "o189c"), "{tag} kick timer");
            *seen.entry((ty, o.reject, o.second, o.kick)).or_insert(0u32) += 1;
        }
        println!("{seen:?}");
        assert!(seen.keys().any(|k| k.0 == 2 && k.2 == Some(false)), "wall plane rejection reached");
        assert!(seen.keys().any(|k| k.0 == 2 && !k.1), "wall pass");
        assert!(seen.keys().any(|k| k.2 == Some(true)), "low-direction reject");
        assert!(seen.keys().any(|k| k.0 == 1 && k.3) && seen.keys().any(|k| k.0 == 8 && k.3), "kick");
    }
}
