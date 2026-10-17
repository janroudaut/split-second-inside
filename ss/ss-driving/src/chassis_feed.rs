//! World side of the chassis collision callback. `ss-physics` calls a [`ContactListener`] when a contact point is added or removed, the
//! same moments as the original's callback slots: on add the filter `0x8c67f0` and the response `0x8c6e10` decide, here, whether the point
//! is kept and with which friction and restitution (`ContactEvent::reject`, `friction`, `restitution`); the event record of `0x8c7570`
//! is queued for the next vehicle update; on removal the reaction `0x8c6760` is queued. The vehicle numbers the pure functions need
//! are a snapshot that `Car` refreshes at the end of every update.
use std::sync::{Arc, Mutex};

use ss_physics::contact::{ContactEvent, ContactListener};
use ss_physics::tables::FRICTION_DECODE;
use ss_physics::BodyId;
use ss_vehicle::chassis_filter::{filter, FilterTweaks, FilterVeh};
use ss_vehicle::chassis_response::{response, PeerLink, RespVeh, ResponseCfg};

/// What the listener knows of the car; refreshed by `Car` after each update.
#[derive(Clone, Debug, Default)]
pub struct Snap {
    pub resp: RespVeh,
    pub filter: FilterVeh,
    pub cfg: ResponseCfg,
    pub tweaks: Option<FilterTweaks>,
    /// chassis frame, `body+0xe0`: three columns and the origin
    pub frame: [[f32; 4]; 4],
}

#[derive(Debug, Default)]
pub struct Shared {
    /// new contact points with the gate byte the filter and the response left (`contact+0xa4`)
    pub added: Vec<(ContactEvent, bool)>,
    /// layer-table types of the contact points that disappeared
    pub removed: Vec<u32>,
    /// the filter asked for `veh+0x189c = 0.25`
    pub kicks: u32,
    /// the inverse-mass scales (`0xb0a950`) the response wanted, `(self, other)`; `ss-physics` has no per-pair mass modifier, so they are only recorded
    pub mass_scales: Vec<(f32, f32)>,
    pub snap: Snap,
}

pub type Queue = Arc<Mutex<Shared>>;

pub struct ChassisListener {
    pub car: BodyId,
    pub queue: Queue,
}

/// `0x665a10`: the friction of a point is stored as the index of the first table entry that is at least the value.
pub fn quantise_friction(f: f32) -> f32 {
    FRICTION_DECODE[FRICTION_DECODE.partition_point(|&t| t < f).min(255)]
}

impl ContactListener for ChassisListener {
    fn contact_added(&mut self, e: &mut ContactEvent) {
        if e.body_a != self.car && e.body_b != self.car {
            return;
        }
        let Ok(mut s) = self.queue.lock() else { return };
        let chassis_b = Some(e.body_b == self.car);
        // Havok's direction points towards body A
        let dir = [-e.normal.x, -e.normal.y, -e.normal.z];
        let ty = e.collision_type as u32;
        let tw = s.snap.tweaks.unwrap_or_default();
        // the material of the triangle is not known here: the default (25) is outside the road range the wall rule skips
        let f = filter(ty, chassis_b, dir, 0.0, [e.position.x, e.position.y, e.position.z], s.snap.frame, &s.snap.filter, &tw, ss_vehicle::suspension::DEFAULT_MATERIAL);
        let r = response(ty, chassis_b, dir, &s.snap.resp, &s.snap.cfg, &PeerLink::default(), false);
        e.reject = f.reject;
        if let Some(b) = r.restitution {
            e.restitution = b as f32 / ss_physics::config::RESTITUTION_SCALE;
        }
        if let Some(fr) = r.friction {
            e.friction = quantise_friction(fr);
        }
        s.kicks += f.kick as u32;
        s.mass_scales.extend(r.calls.iter().filter(|c| c.0 == 1).map(|c| (c.1, c.2)));
        s.added.push((e.clone(), !(f.clear_gate || r.clear_gate)));
    }

    fn contact_removed(&mut self, e: &ContactEvent) {
        if e.body_a == self.car || e.body_b == self.car {
            if let Ok(mut s) = self.queue.lock() {
                s.removed.push(e.collision_type as u32);
            }
        }
    }
}
