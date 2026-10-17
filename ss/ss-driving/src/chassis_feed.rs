//! World side of the chassis collision callback: the contacts that `ss-physics` confirms on the car body are queued by a listener and
//! turned into the callback's input (`ss_vehicle::chassis_callback`) before the next update. The Havok contact record has no
//! counterpart here, so its fields are filled from the physics event; what is guessed is marked in `Car::feed_contacts`.
use std::sync::{Arc, Mutex};

use ss_physics::contact::{ContactEvent, ContactListener};
use ss_physics::BodyId;

pub type Queue = Arc<Mutex<Vec<ContactEvent>>>;

pub struct ChassisListener {
    pub car: BodyId,
    pub queue: Queue,
}

impl ContactListener for ChassisListener {
    fn contact_confirmed(&mut self, e: &ContactEvent) {
        if e.body_a == self.car || e.body_b == self.car {
            if let Ok(mut q) = self.queue.lock() {
                q.push(e.clone());
            }
        }
    }
}
