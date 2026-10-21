//! World side of the chassis collision callback. `ss-physics` calls a [`ContactListener`] when a contact point is added or removed, the
//! same moments as the original's callback slots: on add the filter `0x8c67f0` and the response `0x8c6e10` decide, here, whether the point
//! is kept and with which friction and restitution (`ContactEvent::reject`, `friction`, `restitution`); the event record of `0x8c7570`
//! is queued for the next vehicle update; on removal the reaction `0x8c6760` is queued. The vehicle numbers the pure functions need
//! are a snapshot that `Car` refreshes at the end of every update.
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use ss_physics::contact::{ContactEvent, ContactListener};
use ss_physics::tables::FRICTION_DECODE;
use ss_physics::{BodyId, MotionType};
use ss_vehicle::chassis_filter::{filter, FilterTweaks, FilterVeh};
use ss_vehicle::chassis_response::{response, PeerLink, RespVeh, ResponseCfg};

/// `cHavokMeshMaterial.type` of every triangle of the static mesh bodies, as `Level::materials`.
pub type Materials = Arc<HashMap<BodyId, Vec<u32>>>;

/// What the listener knows of the car; refreshed by `Car` after each update.
#[derive(Clone, Debug, Default)]
pub struct Snap {
    pub resp: RespVeh,
    pub filter: FilterVeh,
    pub cfg: ResponseCfg,
    pub tweaks: Option<FilterTweaks>,
    /// chassis frame, `body+0xe0`: three columns and the origin
    pub frame: [[f32; 4]; 4],
    /// The triangle material the wall rule of the filter reads (`0x8c6550`); without a table every contact has the default material.
    pub materials: Materials,
}

#[derive(Debug, Default)]
pub struct Shared {
    /// new contact points with the gate byte the filter and the response left (`contact+0xa4`)
    pub added: Vec<(ContactEvent, bool)>,
    /// layer-table types of the contact points that disappeared
    pub removed: Vec<u32>,
    /// the filter asked for `veh+0x189c = 0.25`
    pub kicks: u32,
    /// the inverse-mass scales (`0xb0a950`) the response asked for, `(self, other)`; applied to the pair's manifold through `ContactEvent::inv_mass_scale`
    pub mass_scales: Vec<(f32, f32)>,
    /// the spark records the filter queued (`0x8da8b0`), for the effects and sound feeds; drained by the consumer
    pub sparks: Vec<ss_vehicle::chassis_filter::SparkRecord>,
    pub snap: Snap,
}

pub type Queue = Arc<Mutex<Shared>>;

pub struct ChassisListener {
    pub car: BodyId,
    pub queue: Queue,
}

/// The listeners of several cars on one world, in order.
pub struct ChassisListeners(pub Vec<ChassisListener>);

impl ContactListener for ChassisListeners {
    fn contact_added(&mut self, e: &mut ContactEvent) {
        self.0.iter_mut().for_each(|l| l.contact_added(e));
    }

    fn contact_removed(&mut self, e: &ContactEvent) {
        self.0.iter_mut().for_each(|l| l.contact_removed(e));
    }
}

/// `0x665a10`: the friction of a point is stored as the index of the first table entry that is at least the value.
pub fn quantise_friction(f: f32) -> f32 {
    FRICTION_DECODE[FRICTION_DECODE.partition_point(|&t| t < f).min(255)]
}

/// The filter (slot 5) and the response (slot 1) of the chassis callback on one new contact point of the car; returns the gate byte
/// (`contact+0xa4`) they leave. Used by the listener for manifold points and by the car for the impacts resolved by continuous collision,
/// which Havok also reports through `contactPointAddedCallback`. `material`: that of the other body's triangle (`0x8c6550`), the default for an impact with no triangle key.
pub fn judge(s: &mut Shared, car: BodyId, e: &mut ContactEvent, material: u32) -> bool {
    let chassis_b = Some(e.body_b == car);
    // Havok's direction points towards body A
    let dir = [-e.normal.x, -e.normal.y, -e.normal.z];
    let ty = e.collision_type as u32;
    let tw = s.snap.tweaks.unwrap_or_default();
    let f = filter(ty, chassis_b, dir, 0.0, [e.position.x, e.position.y, e.position.z], s.snap.frame, &s.snap.filter, &tw, material);
    let r = response(ty, chassis_b, dir, &s.snap.resp, &s.snap.cfg, &PeerLink::default(), false);
    e.reject = f.reject;
    if let Some(b) = r.restitution {
        e.restitution = b as f32 / ss_physics::config::RESTITUTION_SCALE;
    }
    if let Some(fr) = r.friction {
        e.friction = quantise_friction(fr);
    }
    s.kicks += f.kick as u32;
    let other = if chassis_b == Some(true) { 0 } else { 1 };
    let target = ss_vehicle::chassis_filter::SparkTarget { motion_type: match e.motion[other] { MotionType::Keyframed => 6, MotionType::Fixed => 7, MotionType::Dynamic => 1 }, ..Default::default() };
    let pos = [e.position.x, e.position.y, e.position.z];
    if let Some(rec) = ss_vehicle::chassis_filter::spark_record(ty, true, e.mass[other], pos, dir, chassis_b == Some(true), if other == 0 { e.body_a.0 } else { e.body_b.0 }) {
        if ss_vehicle::chassis_filter::spark_queued(0, &target, 0) {
            s.sparks.push(rec);
        }
    }
    for c in r.calls.iter().filter(|c| c.0 == 1) {
        s.mass_scales.push((c.1, c.2));
        e.inv_mass_scale = if chassis_b == Some(true) { [c.2, c.1] } else { [c.1, c.2] };
    }
    !(f.clear_gate || r.clear_gate)
}

impl ContactListener for ChassisListener {
    fn contact_added(&mut self, e: &mut ContactEvent) {
        if e.body_a != self.car && e.body_b != self.car {
            return;
        }
        let Ok(mut s) = self.queue.lock() else { return };
        let (other, key) = if e.body_a == self.car { (e.body_b, e.key_b) } else { (e.body_a, e.key_a) };
        let material = s.snap.materials.get(&other).and_then(|m| m.get(key as usize)).copied().unwrap_or(ss_vehicle::suspension::DEFAULT_MATERIAL);
        let gate = judge(&mut s, self.car, e, material);
        s.added.push((e.clone(), gate));
    }

    fn contact_removed(&mut self, e: &ContactEvent) {
        if e.body_a == self.car || e.body_b == self.car {
            if let Ok(mut s) = self.queue.lock() {
                s.removed.push(e.collision_type as u32);
            }
        }
    }
}
