//! Pad routing of the window (docs/47 section 5.4): pads with the default layout feed the game as before; a pad with a learned
//! profile, or one gilrs has no layout for (C7), goes through its profile and is turned into the same `PadEvent`s.
use std::collections::{HashMap, HashSet};

use ss_engine::{EventInput, PadAxis, PadEvent, button};
use ss_pad::{Gilrs, Pumped};
use ss_settings::{Key, Nav, PadInfo, PadTracker, Profile, Settings};

pub struct PadRouter {
    pub settings: Settings,
    pub pads: Vec<PadInfo>,
    custom: HashSet<u32>,
    std: PadTracker,
    raw: PadTracker,
    nav: Nav,
    /// Last values pushed per custom pad, so only changes become events.
    sent: HashMap<u32, ss_settings::Drive>,
}

impl PadRouter {
    pub fn new(settings: Settings) -> PadRouter {
        PadRouter { settings, pads: Vec::new(), custom: HashSet::new(), std: PadTracker::default(), raw: PadTracker::default(), nav: Nav::default(), sent: HashMap::new() }
    }

    fn profile(&self, p: &PadInfo) -> Profile {
        self.settings.bindings_for(&p.key())
    }

    fn refresh(&mut self, g: &Gilrs) {
        self.pads = ss_pad::info(g);
        self.custom = self.pads.iter().filter(|p| !p.standard || self.settings.profile(&p.key()).is_some()).map(|p| p.id).collect();
    }

    /// Drains gilrs into `input` (standard pads) and the trackers; custom pads get their `Connected` / `Disconnected` here.
    pub fn pump(&mut self, g: &mut Gilrs, input: &mut EventInput) -> Pumped {
        self.refresh(g);
        let mut out = Pumped::default();
        let custom = self.custom.clone();
        ss_pad::pump_full(g, input, &|p| custom.contains(&p), &mut out);
        for e in &out.raw {
            self.raw.push(e);
        }
        for e in &out.std {
            self.std.push(e);
        }
        for &p in &out.connected {
            if self.custom.contains(&p) {
                input.push(PadEvent::Connected(p));
            }
        }
        for &p in &out.disconnected {
            self.std.disconnect(p);
            self.raw.disconnect(p);
            self.sent.remove(&p);
            if custom.contains(&p) {
                input.push(PadEvent::Disconnected(p));
            }
        }
        out
    }

    /// Menu keys from the rising edges of every pad's menu actions.
    pub fn nav_keys(&mut self) -> Vec<Key> {
        let mut keys = Vec::new();
        for p in self.pads.clone() {
            let (tracker, profile) = if self.custom.contains(&p.id) { (&self.raw, self.profile(&p)) } else { (&self.std, Profile::default_standard()) };
            keys.extend(self.nav.poll(tracker, p.id, &profile));
        }
        keys
    }

    /// Writes the driving state of every custom pad as the `PadEvent`s of a standard pad.
    pub fn synthesize(&mut self, input: &mut EventInput) {
        for p in self.pads.clone() {
            if !self.custom.contains(&p.id) {
                continue;
            }
            let d = self.raw.drive(p.id, &self.profile(&p));
            let last = self.sent.insert(p.id, d).unwrap_or_default();
            let pad = p.id;
            let axis = |axis, value| PadEvent::Axis { pad, axis, value };
            let btn = |mask, down| PadEvent::Button { pad, mask, down };
            if d.steer != last.steer {
                input.push(axis(PadAxis::LeftX, d.steer));
            }
            if d.throttle != last.throttle {
                input.push(axis(PadAxis::RightTrigger, d.throttle));
            }
            if d.brake != last.brake {
                input.push(axis(PadAxis::LeftTrigger, d.brake));
            }
            for (now, before, mask) in [(d.handbrake, last.handbrake, button::X), (d.rewind, last.rewind, button::Y), (d.respawn, last.respawn, button::BACK), (d.look_back, last.look_back, button::RS), (d.pause, last.pause, button::START)] {
                if now != before {
                    input.push(btn(mask, now));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ss_engine::{Input, InputOptions};
    use ss_settings::{Action, Raw, RawEvent, Source};

    #[test]
    fn a_learned_wheel_drives_through_its_profile() {
        let mut s = Settings::default();
        let mut p = Profile::default();
        p.set(Action::SteerRight, vec![Source::Axis { code: 3, positive: true, rest: 0.0 }]);
        p.set(Action::SteerLeft, vec![Source::Axis { code: 3, positive: false, rest: 0.0 }]);
        p.set(Action::Throttle, vec![Source::Button(9)]);
        s.set_profile("name:wheel", p);
        let mut r = PadRouter::new(s);
        r.pads = vec![PadInfo { id: 4, name: "Wheel".into(), vendor: 0, product: 0, standard: false }];
        r.custom = [4].into();
        let mut input = EventInput::new(InputOptions::default());
        input.push(PadEvent::Connected(4));
        r.raw.push(&RawEvent { pad: 4, control: Raw::Axis(3), value: -0.75 });
        r.raw.push(&RawEvent { pad: 4, control: Raw::Button(9), value: 1.0 });
        r.synthesize(&mut input);
        let st = input.poll();
        assert_eq!((st.pads[0].left[0], st.pads[0].triggers[1]), (-0.75, 1.0));
        r.raw.push(&RawEvent { pad: 4, control: Raw::Button(9), value: 0.0 });
        r.synthesize(&mut input);
        assert_eq!(input.poll().pads[0].triggers[1], 0.0);
    }
}
