#![forbid(unsafe_code)]
use gilrs::{Axis, Button, EventType, GilrsBuilder};
pub use gilrs::Gilrs;
use ss_engine::{EventInput, PadAxis, PadEvent, button};
use ss_settings::{PadInfo, Raw, RawEvent, std_codes};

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

/// The event in the standard layout codes of `ss_settings::std_codes`, for the default profile (the same table as [`translate`]).
pub fn std_events(pad: u32, ev: Ev) -> Vec<RawEvent> {
    let e = |control, value| RawEvent { pad, control, value };
    match ev {
        Ev::Pressed(b) | Ev::Released(b) => {
            let v = if matches!(ev, Ev::Pressed(_)) { 1.0 } else { 0.0 };
            button_mask(b).map(|m| e(Raw::Button(m.trailing_zeros()), v)).into_iter().collect()
        }
        Ev::Changed(Button::LeftTrigger2, v) => vec![e(Raw::Axis(std_codes::LEFT_TRIGGER), v)],
        Ev::Changed(Button::RightTrigger2, v) => vec![e(Raw::Axis(std_codes::RIGHT_TRIGGER), v)],
        Ev::Axis(Axis::DPadX, v) => vec![e(Raw::Button(std_codes::DPAD_LEFT), f32::from(v <= -PRESS)), e(Raw::Button(std_codes::DPAD_RIGHT), f32::from(v >= PRESS))],
        Ev::Axis(Axis::DPadY, v) => vec![e(Raw::Button(std_codes::DPAD_DOWN), f32::from(v <= -PRESS)), e(Raw::Button(std_codes::DPAD_UP), f32::from(v >= PRESS))],
        Ev::Axis(a, v) => match a {
            Axis::LeftStickX => vec![e(Raw::Axis(std_codes::LEFT_X), v)],
            Axis::LeftStickY => vec![e(Raw::Axis(std_codes::LEFT_Y), v)],
            Axis::RightStickX => vec![e(Raw::Axis(2), v)],
            Axis::RightStickY => vec![e(Raw::Axis(3), v)],
            _ => Vec::new(),
        },
        _ => Vec::new(),
    }
}

/// The event with the device's own control code, whatever gilrs made of it (C7: pads without a known layout end up here).
pub fn raw_event(pad: u32, e: &EventType) -> Option<RawEvent> {
    let (control, value) = match e {
        EventType::ButtonPressed(_, c) => (Raw::Button(c.into_u32()), 1.0),
        EventType::ButtonReleased(_, c) => (Raw::Button(c.into_u32()), 0.0),
        EventType::ButtonChanged(_, v, c) => (Raw::Axis(c.into_u32()), *v),
        EventType::AxisChanged(_, v, c) => (Raw::Axis(c.into_u32()), *v),
        _ => return None,
    };
    Some(RawEvent { pad, control, value })
}

pub fn info(g: &Gilrs) -> Vec<PadInfo> {
    g.gamepads()
        .map(|(id, p)| PadInfo {
            id: usize::from(id) as u32,
            name: p.name().to_string(),
            vendor: p.vendor_id().unwrap_or(0),
            product: p.product_id().unwrap_or(0),
            standard: !matches!(p.mapping_source(), gilrs::MappingSource::None),
        })
        .collect()
}

/// Everything one drain of gilrs produced besides the game's own `PadEvent`s.
#[derive(Default)]
pub struct Pumped {
    pub raw: Vec<RawEvent>,
    pub std: Vec<RawEvent>,
    pub connected: Vec<u32>,
    pub disconnected: Vec<u32>,
}

/// Like [`pump`], also collecting the raw and standard-layout events; the `PadEvent`s of the pads for which `custom` is true
/// (learned profile, or a layout gilrs does not know) are withheld so the host can synthesise them from the profile.
pub fn pump_full(gilrs: &mut Gilrs, input: &mut EventInput, custom: &dyn Fn(u32) -> bool, out: &mut Pumped) {
    while let Some(e) = gilrs.next_event() {
        let pad = usize::from(e.id) as u32;
        match e.event {
            EventType::Connected => out.connected.push(pad),
            EventType::Disconnected => out.disconnected.push(pad),
            _ => {}
        }
        out.raw.extend(raw_event(pad, &e.event));
        out.std.extend(std_events(pad, e.event.into()));
        if !custom(pad) {
            for ev in translate(pad, e.event.into()) {
                input.push(ev);
            }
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
    fn standard_events_use_the_standard_codes() {
        assert_eq!(std_events(0, Ev::Pressed(Button::South)), [RawEvent { pad: 0, control: Raw::Button(std_codes::A), value: 1.0 }]);
        assert_eq!(std_events(0, Ev::Changed(Button::RightTrigger2, 0.3))[0].control, Raw::Axis(std_codes::RIGHT_TRIGGER));
        let d = std_events(0, Ev::Axis(Axis::DPadY, 1.0));
        assert_eq!((d[0].value, d[1].control.clone(), d[1].value), (0.0, Raw::Button(std_codes::DPAD_UP), 1.0));
        assert!(std_events(0, Ev::Pressed(Button::Mode)).is_empty());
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
