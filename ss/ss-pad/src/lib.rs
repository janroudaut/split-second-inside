#![forbid(unsafe_code)]
use gilrs::{Axis, Button, EventType, GilrsBuilder};
pub use gilrs::Gilrs;
use ss_engine::{EventInput, PadAxis, PadEvent, button};

fn button_mask(b: Button) -> Option<u32> {
    Some(match b {
        Button::South => button::A,
        Button::East => button::B,
        Button::West => button::X,
        Button::North => button::Y,
        Button::LeftTrigger => button::LB,
        Button::RightTrigger => button::RB,
        Button::Select => button::BACK,
        Button::Start => button::START,
        Button::LeftThumb => button::LS,
        Button::RightThumb => button::RS,
        Button::DPadUp => button::UP,
        Button::DPadDown => button::DOWN,
        Button::DPadLeft => button::LEFT,
        Button::DPadRight => button::RIGHT,
        _ => return None,
    })
}

fn stick(a: Axis) -> Option<PadAxis> {
    Some(match a {
        Axis::LeftStickX => PadAxis::LeftX,
        Axis::LeftStickY => PadAxis::LeftY,
        Axis::RightStickX => PadAxis::RightX,
        Axis::RightStickY => PadAxis::RightY,
        _ => return None,
    })
}

/// Digital state the D-pad axes imply on the two opposite buttons; gilrs reports Y with up positive.
fn dpad_axis(pad: u32, neg: u32, pos: u32, value: f32) -> [PadEvent; 2] {
    [
        PadEvent::Button { pad, mask: neg, down: value <= -PRESS },
        PadEvent::Button { pad, mask: pos, down: value >= PRESS },
    ]
}

const PRESS: f32 = ss_engine::PRESS_THRESHOLD;

/// `gilrs::EventType` without the opaque `Code`, which cannot be built outside gilrs.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Ev {
    Connected,
    Disconnected,
    Pressed(Button),
    Released(Button),
    Changed(Button, f32),
    Axis(Axis, f32),
    Other,
}

impl From<EventType> for Ev {
    fn from(e: EventType) -> Self {
        match e {
            EventType::Connected => Ev::Connected,
            EventType::Disconnected => Ev::Disconnected,
            EventType::ButtonPressed(b, _) => Ev::Pressed(b),
            EventType::ButtonReleased(b, _) => Ev::Released(b),
            EventType::ButtonChanged(b, v, _) => Ev::Changed(b, v),
            EventType::AxisChanged(a, v, _) => Ev::Axis(a, v),
            _ => Ev::Other,
        }
    }
}

/// Raw gilrs values only: no gilrs filter is applied, so the original's absence of dead zone is kept.
pub fn translate(pad: u32, ev: Ev) -> Vec<PadEvent> {
    match ev {
        Ev::Connected => vec![PadEvent::Connected(pad)],
        Ev::Disconnected => vec![PadEvent::Disconnected(pad)],
        Ev::Pressed(b) | Ev::Released(b) => {
            let down = matches!(ev, Ev::Pressed(_));
            button_mask(b).map(|mask| PadEvent::Button { pad, mask, down }).into_iter().collect()
        }
        Ev::Changed(b, v) => match b {
            Button::LeftTrigger2 => vec![PadEvent::Axis { pad, axis: PadAxis::LeftTrigger, value: v }],
            Button::RightTrigger2 => vec![PadEvent::Axis { pad, axis: PadAxis::RightTrigger, value: v }],
            _ => Vec::new(),
        },
        Ev::Axis(Axis::DPadX, v) => dpad_axis(pad, button::LEFT, button::RIGHT, v).into(),
        Ev::Axis(Axis::DPadY, v) => dpad_axis(pad, button::DOWN, button::UP, v).into(),
        Ev::Axis(a, value) => {
            stick(a).map(|axis| PadEvent::Axis { pad, axis, value }).into_iter().collect()
        }
        Ev::Other => Vec::new(),
    }
}

/// gilrs with its default filters (dead zone 0.1, jitter, D-pad axis to button) off, to keep the original's raw values.
pub fn open() -> Result<Gilrs, gilrs::Error> {
    GilrsBuilder::new().with_default_filters(false).build()
}

/// Drains the pending gilrs events into `input`.
pub fn pump(gilrs: &mut Gilrs, input: &mut EventInput) {
    while let Some(e) = gilrs.next_event() {
        for ev in translate(usize::from(e.id) as u32, e.event.into()) {
            input.push(ev);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ss_engine::{Input, InputOptions};

    #[test]
    fn connect_and_disconnect() {
        assert_eq!(translate(2, Ev::Connected), [PadEvent::Connected(2)]);
        assert_eq!(translate(2, Ev::Disconnected), [PadEvent::Disconnected(2)]);
        assert!(translate(2, Ev::Other).is_empty());
    }

    #[test]
    fn face_buttons() {
        let p = translate(0, Ev::Pressed(Button::South));
        assert_eq!(p, [PadEvent::Button { pad: 0, mask: button::A, down: true }]);
        let r = translate(0, Ev::Released(Button::Start));
        assert_eq!(r, [PadEvent::Button { pad: 0, mask: button::START, down: false }]);
        assert!(translate(0, Ev::Pressed(Button::Mode)).is_empty());
    }

    #[test]
    fn triggers_stay_analog() {
        let e = translate(0, Ev::Changed(Button::LeftTrigger2, 0.4));
        assert_eq!(e, [PadEvent::Axis { pad: 0, axis: PadAxis::LeftTrigger, value: 0.4 }]);
        assert!(translate(0, Ev::Pressed(Button::LeftTrigger2)).is_empty());
    }

    #[test]
    fn sticks_pass_through_unfiltered() {
        let e = translate(1, Ev::Axis(Axis::LeftStickX, 0.05));
        assert_eq!(e, [PadEvent::Axis { pad: 1, axis: PadAxis::LeftX, value: 0.05 }]);
    }

    #[test]
    fn dpad_axes_become_buttons() {
        let e = translate(0, Ev::Axis(Axis::DPadY, 1.0));
        assert_eq!(e[0], PadEvent::Button { pad: 0, mask: button::DOWN, down: false });
        assert_eq!(e[1], PadEvent::Button { pad: 0, mask: button::UP, down: true });
        let e = translate(0, Ev::Axis(Axis::DPadX, -1.0));
        assert_eq!(e[0], PadEvent::Button { pad: 0, mask: button::LEFT, down: true });
    }

    #[test]
    fn folded_into_original_state() {
        let mut inp = EventInput::new(InputOptions::default());
        for ev in [
            Ev::Connected,
            Ev::Changed(Button::RightTrigger2, 1.0),
            Ev::Axis(Axis::DPadX, 1.0),
        ] {
            for p in translate(0, ev) {
                inp.push(p);
            }
        }
        let s = inp.poll();
        assert_eq!(s.pads[0].triggers, [0.0, 1.0]);
        assert_eq!(s.pads[0].to_di().pov, 9000);
    }
}
