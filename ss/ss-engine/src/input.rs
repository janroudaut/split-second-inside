use std::collections::BTreeMap;

pub const AXIS_FULL_SCALE: f32 = 32767.5;
pub const PRESS_THRESHOLD: f32 = 0.5;
const HAT_WINDOW: f32 = 45.0;
const HAT_TO_UNIT: f32 = 2.777_777_8e-5;
const HAT_CENTRED_LOW: u32 = 0xFFFF;
const HAT_WRAP_BELOW: u32 = 4500;

/// Radial dead zone of the optional modern path; the original uses none.
pub const DEAD_ZONE: f32 = 0.15;

#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct Pad {
    pub left: [f32; 2],
    pub right: [f32; 2],
    pub triggers: [f32; 2],
    pub buttons: u32,
}

/// Bit n is DirectInput button n of an Xbox 360 pad; the D-pad bits feed the POV hat.
pub mod button {
    pub const A: u32 = 1;
    pub const B: u32 = 1 << 1;
    pub const X: u32 = 1 << 2;
    pub const Y: u32 = 1 << 3;
    pub const LB: u32 = 1 << 4;
    pub const RB: u32 = 1 << 5;
    pub const BACK: u32 = 1 << 6;
    pub const START: u32 = 1 << 7;
    pub const LS: u32 = 1 << 8;
    pub const RS: u32 = 1 << 9;
    pub const UP: u32 = 1 << 10;
    pub const DOWN: u32 = 1 << 11;
    pub const LEFT: u32 = 1 << 12;
    pub const RIGHT: u32 = 1 << 13;
}

#[derive(Clone, Default, Debug)]
pub struct InputState {
    pub pads: Vec<Pad>,
    pub keys: Vec<String>,
}

pub trait Input {
    fn poll(&mut self) -> InputState;
}

/// Modern options; `Default` is the original behaviour.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct InputOptions {
    pub radial_dead_zone: Option<f32>,
}

/// Radial dead zone with rescaling: 0 below `dz`, then a continuous ramp up to 1.
pub fn dead_zone(v: [f32; 2], dz: f32) -> [f32; 2] {
    let m = v[0].hypot(v[1]);
    if m <= dz {
        return [0.0; 2];
    }
    let k = ((m - dz) / (1.0 - dz)).min(1.0) / m;
    [v[0] * k, v[1] * k]
}

/// DIJOYSTATE2 subset: lX lY lZ lRx lRy lRz slider0 slider1, button bits, POV in hundredths of a degree.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DiState {
    pub axes: [i32; 8],
    pub buttons: u32,
    pub pov: u32,
}

impl Default for DiState {
    fn default() -> Self {
        Self { axes: [0; 8], buttons: 0, pov: u32::MAX }
    }
}

fn di_axis(v: f32) -> i32 {
    (v.clamp(-1.0, 1.0) * 32767.0).round() as i32
}

impl Pad {
    /// Xbox 360 pad as DirectInput presents it: Y down is positive, both triggers share lZ (left +, right -).
    pub fn to_di(&self) -> DiState {
        let b = self.buttons;
        let (up, right, down, left) = (b & button::UP, b & button::RIGHT, b & button::DOWN, b & button::LEFT);
        let (dx, dy) = ((right != 0) as i32 - (left != 0) as i32, (up != 0) as i32 - (down != 0) as i32);
        let pov = match (dx, dy) {
            (0, 1) => 0,
            (1, 1) => 4500,
            (1, 0) => 9000,
            (1, -1) => 13500,
            (0, -1) => 18000,
            (-1, -1) => 22500,
            (-1, 0) => 27000,
            (-1, 1) => 31500,
            _ => u32::MAX,
        };
        DiState {
            axes: [
                di_axis(self.left[0]),
                di_axis(-self.left[1]),
                di_axis(self.triggers[0] - self.triggers[1]),
                di_axis(self.right[0]),
                di_axis(-self.right[1]),
                0,
                0,
                0,
            ],
            buttons: b & 0x3FF,
            pov,
        }
    }
}

/// One half of an axis as a magnitude in [0, 1], with the optional per-half dead zone `dz`.
pub fn half_axis(raw: i32, positive: bool, dz: f32) -> f32 {
    let r = if positive { raw as f32 } else { -(raw as f32) };
    let v = r.clamp(0.0, AXIS_FULL_SCALE) / AXIS_FULL_SCALE;
    if dz == 0.0 {
        v
    } else if v < dz {
        0.0
    } else {
        (v - dz) / (1.0 - dz)
    }
}

/// 1.0 when the POV angle lies within 45 degrees (inclusive) of `target` degrees.
pub fn hat_value(pov: u32, target: u16) -> f32 {
    if pov & 0xFFFF == HAT_CENTRED_LOW {
        return 0.0;
    }
    let mut f = pov as f32 * HAT_TO_UNIT;
    if pov < HAT_WRAP_BELOW {
        f += 1.0;
    }
    let deg = f * 360.0;
    let t = target as f32;
    if deg >= t - HAT_WINDOW && deg <= t + HAT_WINDOW { 1.0 } else { 0.0 }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Button,
    Axis,
    Hat,
}

/// Axis token 2k is the positive half and 2k+1 the negative half of `DiState::axes[k]`; angle is a hat target in degrees.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Binding {
    pub action: u8,
    pub kind: Kind,
    pub token: u8,
    pub angle: u16,
}

const fn b(action: u8, kind: Kind, token: u8, angle: u16) -> Binding {
    Binding { action, kind, token, angle }
}

use Kind::{Axis, Button, Hat};

impl Binding {
    pub fn value(&self, s: &DiState, dz: f32) -> f32 {
        match self.kind {
            Button => (self.token < 32 && s.buttons >> self.token & 1 != 0) as u8 as f32,
            Axis => half_axis(s.axes[self.token as usize / 2], self.token % 2 == 0, dz),
            Hat => hat_value(s.pov, self.angle),
        }
    }
}

/// Action ids deduced from the keyboard defaults of the same rows (arrows, numpad 8/2/4/6).
pub mod action {
    pub const THROTTLE: u8 = 41;
    pub const BRAKE: u8 = 42;
    pub const STEER_LEFT: u8 = 43;
    pub const STEER_RIGHT: u8 = 44;
    pub const LOOK_FORWARD: u8 = 55;
    pub const LOOK_BACK: u8 = 56;
    pub const LOOK_LEFT: u8 = 57;
    pub const LOOK_RIGHT: u8 = 58;
}

pub fn action_value(table: &[Binding], s: &DiState, action: u8, dz: f32) -> f32 {
    table.iter().find(|x| x.action == action).map_or(0.0, |x| x.value(s, dz))
}

pub fn action_pressed(table: &[Binding], s: &DiState, action: u8, dz: f32) -> bool {
    action_value(table, s, action, dz) > PRESS_THRESHOLD
}

/// Default bindings of the original for Xbox 360 pads (exe table at 0xcfabf8, unbound rows omitted).
pub const XBOX360_PAD: [Binding; 45] = [
    b(3, Hat, 128, 360),
    b(4, Hat, 128, 180),
    b(5, Hat, 128, 270),
    b(6, Hat, 128, 90),
    b(10, Button, 3, 0),
    b(11, Button, 0, 0),
    b(12, Button, 2, 0),
    b(13, Button, 1, 0),
    b(1, Button, 7, 0),
    b(14, Button, 4, 0),
    b(7, Button, 5, 0),
    b(25, Hat, 128, 360),
    b(26, Hat, 128, 180),
    b(27, Hat, 128, 270),
    b(28, Hat, 128, 90),
    b(29, Button, 0, 0),
    b(30, Button, 1, 0),
    b(31, Button, 7, 0),
    b(32, Button, 1, 0),
    b(33, Button, 3, 0),
    b(34, Button, 0, 0),
    b(35, Button, 2, 0),
    b(36, Button, 1, 0),
    b(37, Axis, 1, 0),
    b(38, Axis, 0, 0),
    b(39, Axis, 3, 0),
    b(40, Axis, 2, 0),
    b(41, Axis, 5, 0),
    b(42, Axis, 4, 0),
    b(43, Axis, 1, 0),
    b(44, Axis, 0, 0),
    b(47, Button, 0, 0),
    b(48, Button, 0, 0),
    b(49, Button, 3, 0),
    b(50, Button, 5, 0),
    b(51, Button, 4, 0),
    b(55, Axis, 9, 0),
    b(56, Axis, 8, 0),
    b(57, Axis, 7, 0),
    b(58, Axis, 6, 0),
    b(63, Button, 7, 0),
    b(64, Button, 0, 0),
    b(65, Button, 1, 0),
    b(66, Button, 6, 0),
    b(68, Button, 0, 0),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PadAxis {
    LeftX,
    LeftY,
    RightX,
    RightY,
    LeftTrigger,
    RightTrigger,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PadEvent {
    Connected(u32),
    Disconnected(u32),
    Button { pad: u32, mask: u32, down: bool },
    Axis { pad: u32, axis: PadAxis, value: f32 },
}

/// `Input` fed by events (gamepad library or test): the polled state is the fold of the events so far.
#[derive(Default)]
pub struct EventInput {
    opts: InputOptions,
    pads: BTreeMap<u32, Pad>,
}

impl EventInput {
    pub fn new(opts: InputOptions) -> Self {
        Self { opts, pads: BTreeMap::new() }
    }

    pub fn push(&mut self, ev: PadEvent) {
        match ev {
            PadEvent::Connected(id) => {
                self.pads.entry(id).or_default();
            }
            PadEvent::Disconnected(id) => {
                self.pads.remove(&id);
            }
            PadEvent::Button { pad, mask, down } => {
                if let Some(p) = self.pads.get_mut(&pad) {
                    if down { p.buttons |= mask } else { p.buttons &= !mask }
                }
            }
            PadEvent::Axis { pad, axis, value } => {
                if let Some(p) = self.pads.get_mut(&pad) {
                    let v = value.clamp(-1.0, 1.0);
                    match axis {
                        PadAxis::LeftX => p.left[0] = v,
                        PadAxis::LeftY => p.left[1] = v,
                        PadAxis::RightX => p.right[0] = v,
                        PadAxis::RightY => p.right[1] = v,
                        PadAxis::LeftTrigger => p.triggers[0] = v.max(0.0),
                        PadAxis::RightTrigger => p.triggers[1] = v.max(0.0),
                    }
                }
            }
        }
    }
}

impl Input for EventInput {
    fn poll(&mut self) -> InputState {
        let dz = self.opts.radial_dead_zone;
        let pads = self
            .pads
            .values()
            .map(|p| match dz {
                Some(z) => Pad { left: dead_zone(p.left, z), right: dead_zone(p.right, z), ..*p },
                None => *p,
            })
            .collect();
        InputState { pads, keys: Vec::new() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn press(s: &DiState, a: u8) -> bool {
        action_pressed(&XBOX360_PAD, s, a, 0.0)
    }

    #[test]
    fn radial_dead_zone() {
        assert_eq!(dead_zone([0.1, 0.05], DEAD_ZONE), [0.0, 0.0]);
        assert_eq!(dead_zone([1.0, 0.0], DEAD_ZONE), [1.0, 0.0]);
        let [x, _] = dead_zone([0.5, 0.0], DEAD_ZONE);
        assert!((x - 0.35 / 0.85).abs() < 1e-6);
    }

    #[test]
    fn half_axes_split_and_scale() {
        assert_eq!(half_axis(32767, true, 0.0), 32767.0 / AXIS_FULL_SCALE);
        assert_eq!(half_axis(32767, false, 0.0), 0.0);
        assert_eq!(half_axis(-32767, false, 0.0), 32767.0 / AXIS_FULL_SCALE);
        assert_eq!(half_axis(0, true, 0.0), 0.0);
        assert_eq!(half_axis(i32::MAX, true, 0.0), 1.0);
    }

    #[test]
    fn half_axis_dead_zone_rescales() {
        assert_eq!(half_axis(3000, true, 0.2), 0.0);
        let v = half_axis(AXIS_FULL_SCALE as i32, true, 0.2);
        assert!((v - 1.0).abs() < 1e-4);
        assert!((half_axis(19660, true, 0.2) - (19660.0 / AXIS_FULL_SCALE - 0.2) / 0.8).abs() < 1e-5);
    }

    #[test]
    fn no_dead_zone_by_default() {
        assert!(half_axis(1, true, 0.0) > 0.0);
    }

    #[test]
    fn hat_windows() {
        assert_eq!(hat_value(u32::MAX, 360), 0.0);
        assert_eq!(hat_value(0, 360), 1.0);
        assert_eq!(hat_value(0, 90), 0.0);
        assert_eq!(hat_value(9000, 90), 1.0);
        assert_eq!(hat_value(18000, 180), 1.0);
        assert_eq!(hat_value(27000, 270), 1.0);
        assert_eq!(hat_value(31500, 360), 1.0);
        assert_eq!(hat_value(4499, 360), 1.0);
        assert_eq!(hat_value(4500, 360), 0.0);
    }

    #[test]
    fn xbox_steering_throttle_brake() {
        let s = Pad { left: [-1.0, 0.0], triggers: [0.0, 1.0], ..Pad::default() }.to_di();
        assert!(press(&s, action::STEER_LEFT));
        assert!(!press(&s, action::STEER_RIGHT));
        assert!(press(&s, action::THROTTLE));
        assert!(!press(&s, action::BRAKE));
        let s = Pad { triggers: [1.0, 0.0], ..Pad::default() }.to_di();
        assert!(press(&s, action::BRAKE));
        assert!(!press(&s, action::THROTTLE));
    }

    #[test]
    fn both_triggers_cancel() {
        let s = Pad { triggers: [1.0, 1.0], ..Pad::default() }.to_di();
        assert_eq!(s.axes[2], 0);
    }

    #[test]
    fn half_pressed_trigger_is_digital_above_threshold() {
        let lo = Pad { triggers: [0.0, 0.4], ..Pad::default() }.to_di();
        let hi = Pad { triggers: [0.0, 0.6], ..Pad::default() }.to_di();
        assert!(!action_pressed(&XBOX360_PAD, &lo, action::THROTTLE, 0.0));
        assert!(action_pressed(&XBOX360_PAD, &hi, action::THROTTLE, 0.0));
    }

    #[test]
    fn stick_up_is_negative_y() {
        let s = Pad { right: [0.0, 1.0], ..Pad::default() }.to_di();
        assert_eq!(s.axes[4], -32767);
        assert!(action_pressed(&XBOX360_PAD, &s, action::LOOK_FORWARD, 0.0));
    }

    #[test]
    fn dpad_and_buttons() {
        let s = Pad { buttons: button::UP | button::A, ..Pad::default() }.to_di();
        assert_eq!(s.pov, 0);
        assert!(action_pressed(&XBOX360_PAD, &s, 3, 0.0));
        assert!(action_pressed(&XBOX360_PAD, &s, 11, 0.0));
        assert_eq!(Pad { buttons: button::DOWN | button::LEFT, ..Pad::default() }.to_di().pov, 22500);
        assert_eq!(Pad::default().to_di().pov, u32::MAX);
    }

    #[test]
    fn events_fold_and_hot_plug() {
        let mut i = EventInput::new(InputOptions::default());
        i.push(PadEvent::Axis { pad: 1, axis: PadAxis::LeftX, value: 0.5 });
        assert!(i.poll().pads.is_empty());
        i.push(PadEvent::Connected(1));
        i.push(PadEvent::Connected(0));
        i.push(PadEvent::Axis { pad: 1, axis: PadAxis::LeftX, value: 0.05 });
        i.push(PadEvent::Button { pad: 0, mask: button::A, down: true });
        i.push(PadEvent::Axis { pad: 0, axis: PadAxis::RightTrigger, value: -0.5 });
        let st = i.poll();
        assert_eq!(st.pads.len(), 2);
        assert_eq!(st.pads[0].buttons, button::A);
        assert_eq!(st.pads[0].triggers, [0.0, 0.0]);
        assert_eq!(st.pads[1].left, [0.05, 0.0]);
        i.push(PadEvent::Button { pad: 0, mask: button::A, down: false });
        i.push(PadEvent::Disconnected(1));
        let st = i.poll();
        assert_eq!((st.pads.len(), st.pads[0].buttons), (1, 0));
    }

    #[test]
    fn modern_dead_zone_is_opt_in() {
        let ev = PadEvent::Axis { pad: 0, axis: PadAxis::LeftX, value: 0.1 };
        let mut orig = EventInput::new(InputOptions::default());
        let mut modern = EventInput::new(InputOptions { radial_dead_zone: Some(DEAD_ZONE) });
        for i in [&mut orig, &mut modern] {
            i.push(PadEvent::Connected(0));
            i.push(ev);
        }
        assert_eq!(orig.poll().pads[0].left, [0.1, 0.0]);
        assert_eq!(modern.poll().pads[0].left, [0.0, 0.0]);
    }

    #[test]
    fn table_has_one_row_per_action() {
        for (i, x) in XBOX360_PAD.iter().enumerate() {
            assert!(XBOX360_PAD[..i].iter().all(|y| y.action != x.action));
        }
    }
}
