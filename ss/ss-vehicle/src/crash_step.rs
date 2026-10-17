//! Step 5 of the vehicle update, `0x8c0e30`: choose the kind of crash from the vehicle's flags, build the context record, run the mode state
//! machine on it and push the resulting centre of mass and damping into the body.
//!
//! ```text
//! kind 0 simple (veh+0x1864)            kind 3 crushed (game-object flag, or veh+0x1867 under the controller query)
//! kind 1 explosion (veh+0x1865 / 0x1878 / veh+0x185c without another car, start point v30)
//! kind 2 collision (veh+0x1874, the recent contact event)   kind 4 drone takedown (veh+0x185c with another car)
//! kind 5 remote (veh+0x1866 under the controller query)     kind 7 none (the machine only classifies from 7 -> not at all)
//! ```

use std::sync::Arc;

use crate::contact::ContactEvent;
use crate::crash_ctx::{CrashCtx, CrashState, Lcg};
use crate::crash_machine::update;
use crate::crash_state::{CrashConfig, NORMAL};
use crate::interface::{CarBody, RigidBodyView};
use crate::sim::Fields;
use crate::snapshot::Snapshot;

const MPH_PER_MPS: f32 = 2.2374146; // 0xbb7cc4
/// `0xd486e4`, `0xd486d4`, `0xd486dc`, `0xd486cc`: the tweaks `MGF/HorizontalUpComponentCrashDetection/*` (data section values)
const LOW_SPEED_MPH: f32 = 5.0;
const MIN_UP_Y_HIGH_SPEED: f32 = 0.8;
const MIN_UP_Y_LOW_SPEED: f32 = 0.95;
const RECENT_CONTACT_TIME: f32 = 2.0;

/// The mode-state machine of one car: its state record (`veh+0x670`) and the crash-state object shared by every car (`[manager+0x15c]`).
#[derive(Clone, Debug)]
pub struct CrashMode {
    pub state: CrashState,
    pub config: Arc<CrashConfig>,
}

impl CrashMode {
    pub fn new(config: Arc<CrashConfig>) -> Self {
        let mut state = CrashState::default();
        state.reset();
        Self { state, config }
    }
}

/// What the machine needs from outside the vehicle: the process-wide generator, the corner-ray phantom and the other car of a takedown.
pub struct ModeEnv<'a> {
    pub rng: &'a mut Lcg,
    /// the body behind `veh+0x1860`
    pub other: Option<&'a dyn RigidBodyView>,
}

/// Vehicle fields of `0x8c0e30` that the rest of the update does not own.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ModeFields {
    /// `veh+0x1864` (horizontal-up crash), `+0x1865`, `+0x1866`, `+0x1867` (explosion / remote / remote-crushed triggers), `+0x1878`, `+0x186a`
    pub b1864: bool,
    pub b1865: bool,
    pub b1866: bool,
    pub b1867: bool,
    pub b1878: bool,
    pub b186a: bool,
    /// `veh+0x187c`: start point of a scripted explosion
    pub v187c: [f32; 3],
    /// `veh+0x1874`: the contact event that crashed the car
    pub event: Option<ContactEvent>,
    /// `veh+0x1860 != 0`: another car is the cause
    pub other_vehicle: bool,
    /// the byte `[veh+0x188c + slot + 8]` of the game object
    pub game_object_flag: bool,
    /// `*[veh+0x830]` = `HighSpeedEffects/mHighSpeedMPH`
    pub high_speed_mph: f32,
}

/// `0x8c0e30(dt)`. `ground_state` is `veh+0x186c`, `f.state` is `veh+0x67c`.
#[allow(clippy::too_many_arguments)]
pub fn mode_step<B: CarBody>(
    cm: &mut CrashMode,
    f: &mut Fields,
    ground_state: &mut u32,
    wheels_on_ground: u32,
    air_time: f32,
    snap: &Snapshot,
    area: &mut crate::area_effect::AreaEffect,
    chassis: &crate::settings::Chassis,
    body: &mut B,
    env: &mut ModeEnv,
    dt: f32,
) {
    let eligible = *ground_state != 5 && f.state != 0x1a && (!f.has_game_object || f.race_table_byte == 0);
    let speed_mph = snap.speed * MPH_PER_MPS;
    let min_up = if LOW_SPEED_MPH > speed_mph { MIN_UP_Y_LOW_SPEED } else { MIN_UP_Y_HIGH_SPEED };
    if RECENT_CONTACT_TIME > f.t8c && min_up > snap.cols[1][1] && eligible && wheels_on_ground == 0 {
        f.mode.b1864 = true;
    }
    let m = &mut f.mode;
    let mut kind = 7u32;
    let mut v30 = [0.0f32; 3];
    let mut event = None;
    if f.flag_1759 {
        if m.game_object_flag {
            m.b1867 = true;
        }
        if m.b1865 {
            v30 = m.v187c;
            kind = 1;
        } else if m.b1866 {
            kind = if m.b1867 { 3 } else { 5 };
        }
    } else if m.game_object_flag {
        kind = 3;
    } else if f.flag_185c {
        if m.other_vehicle {
            kind = 4;
        } else {
            let (c0, c1, c2, p) = (snap.cols[0], snap.cols[1], snap.cols[2], snap.position);
            v30 = std::array::from_fn(|i| (((c1[i] + c0[i]) * 0.0) + c2[i]) + p[i]);
            kind = 1;
        }
    } else if m.b1878 {
        v30 = m.v187c;
        kind = 1;
    } else if m.event.is_some() {
        kind = 2;
        event = m.event;
    } else if m.b1864 {
        kind = 0;
    } else if m.b1865 {
        v30 = m.v187c;
        kind = 1;
    }
    let ctx = CrashCtx {
        frame: snap.frame,
        v30,
        v40: [0.0; 3],
        event,
        dt,
        f60: m.high_speed_mph,
        wheels: wheels_on_ground,
        f68: air_time,
        counter: f.counter_1c as u32,
        kind,
        slot: f.slot,
        human: f.push_enabled,
        flag79: f.mode_is_3,
    };
    cm.state.set_u32(0x0c, f.state);
    update(&mut cm.state, &cm.config, &ctx, body, env.other, env.rng);
    f.state = cm.state.state();
    f.grip_scale = cm.state.f(0x34);
    let st = &cm.state;
    if f.state == NORMAL {
        let c = chassis.com;
        body.set_damping(chassis.linear_damping, chassis.angular_damping);
        body.set_center_of_mass_local([c[0], c[1], c[2], 0.0]);
    } else {
        let c = st.vec3(0x38);
        body.set_damping(0.0, 0.0);
        body.set_center_of_mass_local([c[0], c[1], c[2], 0.0]);
        if area.active {
            f.mode.b186a = true;
            area.reset();
        }
    }
    f.mode.b1878 = false;
    if f.state != NORMAL {
        *ground_state = 5;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::area_effect::AreaEffect;
    use crate::crash_machine::tests::{base_config, body_of, with_deltas};
    use crate::golden::{parse, Row};
    use crate::interface::SimpleBody;
    use crate::settings::Chassis;

    #[test]
    fn step_replays_the_original() {
        let rows = parse(include_str!("../../../specs/data/vehicle-golden-crashstep.tsv"));
        let base = base_config();
        let mut kinds = std::collections::HashMap::new();
        for (i, r) in rows.iter().enumerate() {
            let (m, w) = (&r.inp, &r.out);
            let cfg = with_deltas(base.clone(), m);
            let mut cm = CrashMode::new(Arc::new(cfg));
            let words = Row::iv::<76>(m, "istate_in");
            for (k, x) in words.iter().enumerate() {
                cm.state.set_u32(4 * k, *x);
            }
            let by = Row::iv::<9>(m, "bytes");
            let b = |k: usize| by[k] != 0;
            let cnt = Row::iv::<2>(m, "fcnt");
            let gr = Row::fv::<4>(m, "fgr");
            let fr = Row::fv::<9>(m, "fframe9");
            let cols = Row::fv::<9>(m, "fcols");
            let mut f = Fields::default();
            f.state = Row::i(m, "istate");
            f.has_game_object = Row::i(m, "igobj") != 0;
            f.race_table_byte = Row::i(m, "itb") as u8;
            f.slot = Row::i(m, "islot");
            f.flag_1759 = b(0);
            f.flag_185c = b(1);
            f.mode = ModeFields {
                b1864: b(2),
                b1865: b(3),
                b1866: b(4),
                b1867: b(5),
                b1878: b(6),
                b186a: false,
                v187c: Row::fv::<3>(m, "fv187c"),
                event: (Row::i(m, "iev") != 0).then(|| ContactEvent { a: Row::fv::<3>(m, "fev30"), b: Row::fv::<3>(m, "fev40"), direction: Row::fv::<3>(m, "fev70"), side_x: Row::f(m, "fev10"), ..Default::default() }),
                other_vehicle: Row::i(m, "iother") != 0,
                game_object_flag: Row::i(m, "igobj") != 0 && Row::i(m, "igf") != 0,
                high_speed_mph: Row::f(m, "fhs"),
            };
            f.push_enabled = b(8);
            f.mode_is_3 = Row::i(m, "imode3") != 0;
            f.counter_1c = cnt[1] as i32;
            f.t8c = gr[2];
            let mut snap = Snapshot::default();
            snap.speed = gr[1];
            snap.position = Row::fv::<3>(m, "fpos");
            snap.cols = [[cols[0], cols[1], cols[2]], [cols[3], cols[4], cols[5]], [cols[6], cols[7], cols[8]]];
            snap.cols[1][1] = gr[3];
            snap.frame = [[fr[0], fr[1], fr[2]], [fr[3], fr[4], fr[5]], [fr[6], fr[7], fr[8]]];
            let ch = Row::fv::<5>(m, "fch");
            let chassis = Chassis { com: [ch[0], ch[1], ch[2]], linear_damping: ch[3], angular_damping: ch[4], ..Default::default() };
            let mut gs = Row::i(m, "igs");
            let a8 = Row::fv::<8>(m, "faoe");
            let mut area = AreaEffect { strength: a8[0], impulse_time: a8[1], kick_time: a8[3], one_shot_yaw: a8[4], timer: a8[7], active: b(7), ..Default::default() };
            let mut body = body_of(m);
            let other = SimpleBody { columns: [[0.0; 4]; 3], ..Default::default() };
            let mut rng = Lcg { state: Row::i(m, "irng"), mult: Lcg::AT_START.mult };
            let mut env = ModeEnv { rng: &mut rng, other: f.mode.other_vehicle.then_some(&other as &dyn RigidBodyView) };
            let kind_before = f.state;
            mode_step(&mut cm, &mut f, &mut gs, cnt[0], gr[0], &snap, &mut area, &chassis, &mut body, &mut env, Row::f(m, "fdt"));
            let exp = Row::iv::<76>(w, "ost");
            for k in 0..76 {
                assert_eq!(cm.state.u32(4 * k), exp[k], "row {i} state word {:#x} (state {kind_before:#x} -> {:#x})", 4 * k, f.state);
            }
            assert_eq!(f.state, Row::i(w, "ostate"), "row {i} veh+0x67c");
            assert_eq!(gs, Row::i(w, "ogs"), "row {i} ground state");
            assert_eq!(f.grip_scale.to_bits(), Row::f(w, "ogrip").to_bits(), "row {i} grip scale");
            assert_eq!([f.mode.b1864, f.mode.b1867, f.mode.b186a, f.mode.b1878].map(u32::from), Row::iv::<4>(w, "ofl"), "row {i} flags");
            assert_eq!(body.b.velocity.map(f32::to_bits), Row::fv::<4>(w, "ovel").map(f32::to_bits), "row {i} velocity");
            assert_eq!(body.b.angular.map(f32::to_bits), Row::fv::<4>(w, "oang").map(f32::to_bits), "row {i} angular");
            assert_eq!(rng.state, Row::i(w, "orng"), "row {i} rng");
            assert_eq!(body.com_calls.len() as u32, Row::i(w, "ncom"), "row {i} centre of mass calls");
            // the w lane is a stale stack word in the original outside normal driving, and unregistered chassis padding inside it
            assert_eq!(body.com_calls.last().copied().map(|c| [c[0].to_bits(), c[1].to_bits(), c[2].to_bits()]), Some([0, 1, 2].map(|k| Row::fv::<4>(w, "ocom")[k].to_bits())), "row {i} centre of mass");
            let d = Row::fv::<2>(w, "odamp");
            assert_eq!(body.damping.map(|(a, b)| [a.to_bits(), b.to_bits()]), Some(d.map(f32::to_bits)), "row {i} damping");
            let aoe = Row::iv::<9>(w, "oaoe");
            assert_eq!((area.strength.to_bits(), area.impulse_time.to_bits(), area.kick_time.to_bits(), area.one_shot_yaw.to_bits(), area.timer.to_bits()), (aoe[0], aoe[1], aoe[3], aoe[4], aoe[7]), "row {i} area holder");
            body.rays.check(&cm.state, w, &format!("row {i}"));
            *kinds.entry(f.state).or_insert(0u32) += 1;
        }
        println!("{kinds:?}");
        assert!(kinds.len() >= 6, "coverage {kinds:?}");
    }
}
