use std::collections::BTreeMap;

use crate::input::{Pad, PadAxis, PadEvent, button};

/// Pad number of the on-screen controller inside `EventInput`; far from the indices real pads receive.
pub const TOUCH_PAD_ID: u32 = 1 << 16;

/// Layout unit: the safe height, capped so a 4:3 screen keeps the 16:9 arrangement without overlap.
const WIDEST_UNIT_ASPECT: f32 = 16.0 / 9.0;
const STICK_RADIUS: f32 = 0.2;
const STICK_REGION_WIDTH: f32 = 0.4;
const STICK_REGION_HEIGHT: f32 = 0.6;
const FACE_OFFSET: f32 = 0.16;
const FACE_RADIUS: f32 = 0.095;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Insets {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Control {
    Stick,
    Button(u32),
    Trigger(PadAxis),
    /// Right stick held down, which the Xbox 360 table binds to the look-back action.
    LookBack,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Shape {
    Circle { c: [f32; 2], r: f32 },
    Rect { min: [f32; 2], max: [f32; 2] },
}

impl Shape {
    pub fn contains(&self, p: [f32; 2]) -> bool {
        match *self {
            Shape::Circle { c, r } => (p[0] - c[0]).hypot(p[1] - c[1]) <= r,
            Shape::Rect { min, max } => p[0] >= min[0] && p[0] <= max[0] && p[1] >= min[1] && p[1] <= max[1],
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Layout {
    pub regions: Vec<(Control, Shape)>,
    pub stick_center: [f32; 2],
    pub stick_radius: f32,
}

/// Settings-driven look of the overlay (docs/47): `scale` multiplies the layout unit, `left_handed` mirrors the screen left to right.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LayoutOptions {
    pub scale: f32,
    pub left_handed: bool,
}

impl Default for LayoutOptions {
    fn default() -> Self {
        Self { scale: 1.0, left_handed: false }
    }
}

impl Layout {
    /// Landscape layout in pixels inside the viewport minus the safe-area insets; anchored to the bottom corners.
    pub fn new(width: f32, height: f32, insets: Insets) -> Self {
        Self::with_options(width, height, insets, LayoutOptions::default())
    }

    pub fn with_options(width: f32, height: f32, insets: Insets, o: LayoutOptions) -> Self {
        let l = Self::build(width, height, insets, o.scale.max(0.1));
        if !o.left_handed {
            return l;
        }
        let mirror = |x: f32| 2.0 * insets.left + (width - insets.left - insets.right) - x;
        let regions = l
            .regions
            .into_iter()
            .map(|(c, s)| {
                let s = match s {
                    Shape::Circle { c, r } => Shape::Circle { c: [mirror(c[0]), c[1]], r },
                    Shape::Rect { min, max } => Shape::Rect { min: [mirror(max[0]), min[1]], max: [mirror(min[0]), max[1]] },
                };
                (c, s)
            })
            .collect();
        Self { regions, stick_center: [mirror(l.stick_center[0]), l.stick_center[1]], stick_radius: l.stick_radius }
    }

    fn build(width: f32, height: f32, insets: Insets, scale: f32) -> Self {
        let (x0, y0) = (insets.left, insets.top);
        let (x1, y1) = ((width - insets.right).max(x0), (height - insets.bottom).max(y0));
        let (sw, sh) = (x1 - x0, y1 - y0);
        let u = sh.min(sw / WIDEST_UNIT_ASPECT) * scale;
        let rect = |l: f32, t: f32, r: f32, b: f32| Shape::Rect { min: [l, t], max: [r, b] };
        let circle = |x: f32, y: f32, r: f32| Shape::Circle { c: [x, y], r: r * u };
        let stick_center = [x0 + 0.28 * u, y1 - 0.3 * u];
        let (fx, fy) = (x1 - 0.71 * u, y1 - 0.34 * u);
        let (d, r) = (FACE_OFFSET, FACE_RADIUS);
        let regions = vec![
            (Control::Stick, rect(x0, y1 - STICK_REGION_HEIGHT * u, x0 + STICK_REGION_WIDTH * sw, y1)),
            (Control::Trigger(PadAxis::RightTrigger), rect(x1 - 0.2 * u, y1 - 0.65 * u, x1, y1)),
            (Control::Trigger(PadAxis::LeftTrigger), rect(x1 - 0.41 * u, y1 - 0.65 * u, x1 - 0.21 * u, y1)),
            (Control::Button(button::A), circle(fx, fy + d * u, r)),
            (Control::Button(button::B), circle(fx + d * u, fy, r)),
            (Control::Button(button::X), circle(fx - d * u, fy, r)),
            (Control::Button(button::Y), circle(fx, fy - d * u, r)),
            (Control::Button(button::RB), rect(x1 - 0.25 * u, y0, x1, y0 + 0.2 * u)),
            (Control::Button(button::LB), rect(x1 - 0.52 * u, y0, x1 - 0.27 * u, y0 + 0.2 * u)),
            (Control::Button(button::BACK), circle(x0 + sw / 2.0 - 0.1 * u, y0 + 0.1 * u, 0.07)),
            (Control::Button(button::START), circle(x0 + sw / 2.0 + 0.1 * u, y0 + 0.1 * u, 0.07)),
            (Control::LookBack, circle(x0 + 0.13 * u, y0 + 0.13 * u, 0.09)),
        ];
        Self { regions, stick_center, stick_radius: STICK_RADIUS * u }
    }

    pub fn hit(&self, p: [f32; 2]) -> Option<Control> {
        self.regions.iter().find(|(_, s)| s.contains(p)).map(|(c, _)| *c)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum StickMode {
    /// The origin is the drawn centre.
    Fixed,
    /// The origin is the touch-down point and travels with the finger once it goes past the radius.
    #[default]
    Floating,
}

/// Multi-touch state machine: pointer events in, `PadEvent`s out (differences against what was last emitted).
#[derive(Debug)]
pub struct TouchPad {
    layout: Layout,
    mode: StickMode,
    options: LayoutOptions,
    held: BTreeMap<i32, Control>,
    stick_pointer: Option<i32>,
    origin: [f32; 2],
    stick: [f32; 2],
    emitted: Pad,
}

impl TouchPad {
    pub fn new(width: f32, height: f32, insets: Insets, mode: StickMode) -> Self {
        Self::with_options(width, height, insets, mode, LayoutOptions::default())
    }

    pub fn with_options(width: f32, height: f32, insets: Insets, mode: StickMode, options: LayoutOptions) -> Self {
        let layout = Layout::with_options(width, height, insets, options);
        let origin = layout.stick_center;
        Self { layout, mode, options, held: BTreeMap::new(), stick_pointer: None, origin, stick: [0.0; 2], emitted: Pad::default() }
    }

    pub fn layout(&self) -> &Layout {
        &self.layout
    }

    pub fn connect(&self) -> PadEvent {
        PadEvent::Connected(TOUCH_PAD_ID)
    }

    /// Drops every touch; the pad leaves `EventInput`, which forgets its state.
    pub fn disconnect(&mut self) -> PadEvent {
        self.held.clear();
        self.stick_pointer = None;
        self.stick = [0.0; 2];
        self.emitted = Pad::default();
        PadEvent::Disconnected(TOUCH_PAD_ID)
    }

    pub fn is_held(&self, c: Control) -> bool {
        self.held.values().any(|h| *h == c)
    }

    /// Stick base and thumb positions in pixels while a finger drives the stick.
    pub fn stick_view(&self) -> Option<([f32; 2], [f32; 2])> {
        let r = self.layout.stick_radius;
        self.stick_pointer.map(|_| (self.origin, [self.origin[0] + self.stick[0] * r, self.origin[1] - self.stick[1] * r]))
    }

    pub fn down(&mut self, id: i32, p: [f32; 2]) -> Vec<PadEvent> {
        if !self.held.contains_key(&id) {
            match self.layout.hit(p) {
                Some(Control::Stick) if self.stick_pointer.is_none() => {
                    self.stick_pointer = Some(id);
                    self.held.insert(id, Control::Stick);
                    self.origin = if self.mode == StickMode::Fixed { self.layout.stick_center } else { p };
                    self.drag(p);
                }
                Some(Control::Stick) | None => {}
                Some(c) => {
                    self.held.insert(id, c);
                }
            }
        }
        self.flush()
    }

    pub fn moved(&mut self, id: i32, p: [f32; 2]) -> Vec<PadEvent> {
        if self.stick_pointer == Some(id) {
            self.drag(p);
        }
        self.flush()
    }

    /// Pointer up and pointer cancel.
    pub fn release(&mut self, id: i32) -> Vec<PadEvent> {
        if self.held.remove(&id).is_some() && self.stick_pointer == Some(id) {
            self.stick_pointer = None;
            self.stick = [0.0; 2];
        }
        self.flush()
    }

    /// New viewport: regions move, so every touch is released.
    pub fn resize(&mut self, width: f32, height: f32, insets: Insets) -> Vec<PadEvent> {
        self.layout = Layout::with_options(width, height, insets, self.options);
        self.held.clear();
        self.stick_pointer = None;
        self.stick = [0.0; 2];
        self.flush()
    }

    fn drag(&mut self, p: [f32; 2]) {
        let r = self.layout.stick_radius;
        let (dx, dy) = (p[0] - self.origin[0], p[1] - self.origin[1]);
        let d = dx.hypot(dy);
        if d <= r {
            self.stick = [dx / r, -dy / r];
            return;
        }
        let (ux, uy) = (dx / d, dy / d);
        if self.mode == StickMode::Floating {
            self.origin = [p[0] - ux * r, p[1] - uy * r];
        }
        self.stick = [ux, -uy];
    }

    fn desired(&self) -> Pad {
        let mut pad = Pad { left: self.stick, ..Pad::default() };
        for c in self.held.values() {
            match *c {
                Control::Button(m) => pad.buttons |= m,
                Control::Trigger(PadAxis::LeftTrigger) => pad.triggers[0] = 1.0,
                Control::Trigger(_) => pad.triggers[1] = 1.0,
                Control::LookBack => pad.right[1] = -1.0,
                Control::Stick => {}
            }
        }
        pad
    }

    fn flush(&mut self) -> Vec<PadEvent> {
        let (new, old, pad) = (self.desired(), self.emitted, TOUCH_PAD_ID);
        let mut ev = Vec::new();
        for bit in (0..32).map(|i| 1u32 << i).filter(|m| (new.buttons ^ old.buttons) & m != 0) {
            ev.push(PadEvent::Button { pad, mask: bit, down: new.buttons & bit != 0 });
        }
        for (axis, o, n) in [
            (PadAxis::LeftX, old.left[0], new.left[0]),
            (PadAxis::LeftY, old.left[1], new.left[1]),
            (PadAxis::RightY, old.right[1], new.right[1]),
            (PadAxis::LeftTrigger, old.triggers[0], new.triggers[0]),
            (PadAxis::RightTrigger, old.triggers[1], new.triggers[1]),
        ] {
            if o != n {
                ev.push(PadEvent::Axis { pad, axis, value: n });
            }
        }
        self.emitted = new;
        ev
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::input::{EventInput, Input, InputOptions, XBOX360_PAD, action, action_pressed};

    fn radius(l: &Layout, c: Control) -> f32 {
        match l.regions.iter().find(|r| r.0 == c).unwrap().1 {
            Shape::Circle { r, .. } => r,
            Shape::Rect { .. } => unreachable!(),
        }
    }

    #[test]
    fn scaled_layout_grows_every_control() {
        let (a, b) = (Layout::new(1280.0, 720.0, Insets::default()), Layout::with_options(1280.0, 720.0, Insets::default(), LayoutOptions { scale: 1.5, left_handed: false }));
        assert!((radius(&b, Control::Button(button::A)) / radius(&a, Control::Button(button::A)) - 1.5).abs() < 1e-4);
        assert!((b.stick_radius / a.stick_radius - 1.5).abs() < 1e-4);
    }

    #[test]
    fn left_handed_layout_mirrors_and_is_an_involution() {
        let ins = Insets { left: 20.0, top: 0.0, right: 50.0, bottom: 0.0 };
        let o = LayoutOptions { scale: 1.0, left_handed: true };
        let (a, m) = (Layout::new(1280.0, 720.0, ins), Layout::with_options(1280.0, 720.0, ins, o));
        assert!(a.stick_center[0] < 400.0 && m.stick_center[0] > 800.0, "stick moves to the right-hand side");
        let Shape::Circle { c: ca, .. } = a.regions.iter().find(|r| r.0 == Control::Button(button::A)).unwrap().1 else { panic!() };
        let Shape::Circle { c: cm, .. } = m.regions.iter().find(|r| r.0 == Control::Button(button::A)).unwrap().1 else { panic!() };
        assert!((ca[0] + cm[0] - (1280.0 + 20.0 - 50.0)).abs() < 1e-3 && ca[1] == cm[1]);
        let mut t = TouchPad::with_options(1280.0, 720.0, ins, StickMode::Fixed, o);
        let ev = t.down(1, cm);
        assert!(ev.iter().any(|e| matches!(e, PadEvent::Button { mask, down: true, .. } if *mask == button::A)), "{ev:?}");
    }

    const W: f32 = 1280.0;
    const H: f32 = 720.0;

    fn pad(mode: StickMode) -> (TouchPad, EventInput) {
        let t = TouchPad::new(W, H, Insets::default(), mode);
        let mut i = EventInput::new(InputOptions::default());
        i.push(t.connect());
        (t, i)
    }

    fn feed(i: &mut EventInput, ev: Vec<PadEvent>) {
        ev.into_iter().for_each(|e| i.push(e));
    }

    fn centre(t: &TouchPad, c: Control) -> [f32; 2] {
        match t.layout().regions.iter().find(|(k, _)| *k == c).unwrap().1 {
            Shape::Circle { c, .. } => c,
            Shape::Rect { min, max } => [(min[0] + max[0]) / 2.0, (min[1] + max[1]) / 2.0],
        }
    }

    /// Finger down on the drawn stick centre, then dragged to `p`.
    fn drag_to(t: &mut TouchPad, i: &mut EventInput, id: i32, p: [f32; 2]) {
        feed(i, t.down(id, t.layout().stick_center));
        feed(i, t.moved(id, p));
    }

    fn pressed(i: &mut EventInput, a: u8) -> bool {
        action_pressed(&XBOX360_PAD, &i.poll().pads[0].to_di(), a, 0.0)
    }

    #[test]
    fn fixed_stick_extremes() {
        let (mut t, mut i) = pad(StickMode::Fixed);
        let (c, r) = (t.layout().stick_center, t.layout().stick_radius);
        for (p, want) in [
            ([c[0] + r, c[1]], [1.0, 0.0]),
            ([c[0] - 10.0 * r, c[1]], [-1.0, 0.0]),
            ([c[0], c[1] - r], [0.0, 1.0]),
            ([c[0], c[1] + 3.0 * r], [0.0, -1.0]),
            ([c[0], c[1]], [0.0, 0.0]),
        ] {
            drag_to(&mut t, &mut i, 1, p);
            assert_eq!(i.poll().pads[0].left, want);
            feed(&mut i, t.release(1));
            assert_eq!(i.poll().pads[0].left, [0.0, 0.0]);
        }
    }

    #[test]
    fn stick_vector_is_radial_not_per_axis() {
        let (mut t, mut i) = pad(StickMode::Fixed);
        let (c, r) = (t.layout().stick_center, t.layout().stick_radius);
        drag_to(&mut t, &mut i, 1, [c[0] + 5.0 * r, c[1] - 5.0 * r]);
        let [x, y] = i.poll().pads[0].left;
        assert!((x.hypot(y) - 1.0).abs() < 1e-6 && (x - y).abs() < 1e-6 && x > 0.0);
    }

    #[test]
    fn no_dead_zone() {
        let (mut t, mut i) = pad(StickMode::Fixed);
        let c = t.layout().stick_center;
        feed(&mut i, t.down(1, [c[0] + 0.5, c[1]]));
        assert!(i.poll().pads[0].left[0] > 0.0);
    }

    #[test]
    fn floating_origin_is_touch_point_and_travels() {
        let (mut t, mut i) = pad(StickMode::Floating);
        let r = t.layout().stick_radius;
        let p = [100.0, 600.0];
        feed(&mut i, t.down(1, p));
        assert_eq!(i.poll().pads[0].left, [0.0, 0.0]);
        feed(&mut i, t.moved(1, [p[0] + 3.0 * r, p[1]]));
        assert_eq!(i.poll().pads[0].left, [1.0, 0.0]);
        let (origin, thumb) = t.stick_view().unwrap();
        assert!((origin[0] - (p[0] + 2.0 * r)).abs() < 1e-3 && (thumb[0] - (p[0] + 3.0 * r)).abs() < 1e-3);
        feed(&mut i, t.moved(1, [p[0] + 2.0 * r, p[1]]));
        assert_eq!(i.poll().pads[0].left, [0.0, 0.0]);
        feed(&mut i, t.moved(1, [p[0] + 1.5 * r, p[1]]));
        assert_eq!(i.poll().pads[0].left, [-0.5, 0.0]);
    }

    #[test]
    fn stick_feeds_steering_actions() {
        let (mut t, mut i) = pad(StickMode::Fixed);
        let c = t.layout().stick_center;
        drag_to(&mut t, &mut i, 1, [c[0] - 500.0, c[1]]);
        assert!(pressed(&mut i, action::STEER_LEFT) && !pressed(&mut i, action::STEER_RIGHT));
        feed(&mut i, t.moved(1, [c[0] + 500.0, c[1]]));
        assert!(pressed(&mut i, action::STEER_RIGHT) && !pressed(&mut i, action::STEER_LEFT));
    }

    #[test]
    fn triggers_and_look_back_drive_the_table() {
        let (mut t, mut i) = pad(StickMode::Fixed);
        feed(&mut i, t.down(1, centre(&t, Control::Trigger(PadAxis::RightTrigger))));
        assert!(pressed(&mut i, action::THROTTLE) && !pressed(&mut i, action::BRAKE));
        feed(&mut i, t.release(1));
        feed(&mut i, t.down(2, centre(&t, Control::Trigger(PadAxis::LeftTrigger))));
        assert!(pressed(&mut i, action::BRAKE) && !pressed(&mut i, action::THROTTLE));
        feed(&mut i, t.release(2));
        feed(&mut i, t.down(3, centre(&t, Control::LookBack)));
        assert!(pressed(&mut i, action::LOOK_BACK) && !pressed(&mut i, action::LOOK_FORWARD));
        feed(&mut i, t.release(3));
        assert!(!pressed(&mut i, action::LOOK_BACK));
    }

    #[test]
    fn buttons_reach_their_rows() {
        let (mut t, mut i) = pad(StickMode::Fixed);
        for (id, (m, a)) in [(button::A, 11), (button::B, 13), (button::X, 12), (button::Y, 10), (button::LB, 14), (button::RB, 7), (button::START, 1), (button::BACK, 66)]
            .into_iter()
            .enumerate()
        {
            let id = id as i32;
            let ev = t.down(id, centre(&t, Control::Button(m)));
            assert_eq!(ev, [PadEvent::Button { pad: TOUCH_PAD_ID, mask: m, down: true }]);
            feed(&mut i, ev);
            assert!(pressed(&mut i, a), "action {a}");
            let ev = t.release(id);
            assert_eq!(ev, [PadEvent::Button { pad: TOUCH_PAD_ID, mask: m, down: false }]);
            feed(&mut i, ev);
            assert!(!pressed(&mut i, a));
        }
    }

    #[test]
    fn two_simultaneous_touches_are_independent() {
        let (mut t, mut i) = pad(StickMode::Fixed);
        let c = t.layout().stick_center;
        drag_to(&mut t, &mut i, 1, [c[0] - 500.0, c[1]]);
        feed(&mut i, t.down(2, centre(&t, Control::Trigger(PadAxis::RightTrigger))));
        feed(&mut i, t.down(3, centre(&t, Control::Button(button::A))));
        assert!(pressed(&mut i, action::STEER_LEFT) && pressed(&mut i, action::THROTTLE) && pressed(&mut i, 11));
        feed(&mut i, t.release(2));
        assert!(pressed(&mut i, action::STEER_LEFT) && !pressed(&mut i, action::THROTTLE) && pressed(&mut i, 11));
        feed(&mut i, t.release(1));
        assert!(!pressed(&mut i, action::STEER_LEFT) && pressed(&mut i, 11));
    }

    #[test]
    fn second_finger_on_the_stick_is_ignored() {
        let (mut t, mut i) = pad(StickMode::Fixed);
        let c = t.layout().stick_center;
        drag_to(&mut t, &mut i, 1, [c[0] + 500.0, c[1]]);
        assert!(t.down(2, c).is_empty());
        assert!(t.moved(2, [c[0] - 500.0, c[1]]).is_empty());
        assert!(t.release(2).is_empty());
        assert_eq!(i.poll().pads[0].left, [1.0, 0.0]);
    }

    #[test]
    fn two_fingers_on_one_button_keep_it_until_both_leave() {
        let (mut t, _) = pad(StickMode::Fixed);
        let p = centre(&t, Control::Button(button::A));
        assert_eq!(t.down(1, p).len(), 1);
        assert!(t.down(2, p).is_empty());
        assert!(t.release(1).is_empty());
        assert_eq!(t.release(2).len(), 1);
    }

    #[test]
    fn a_finger_sliding_off_a_button_keeps_it() {
        let (mut t, _) = pad(StickMode::Fixed);
        t.down(1, centre(&t, Control::Button(button::A)));
        assert!(t.moved(1, [0.0, 0.0]).is_empty());
        assert!(t.is_held(Control::Button(button::A)));
    }

    #[test]
    fn cancel_releases_and_unknown_pointers_are_harmless() {
        let (mut t, mut i) = pad(StickMode::Floating);
        feed(&mut i, t.down(7, [100.0, 600.0]));
        feed(&mut i, t.moved(7, [400.0, 600.0]));
        feed(&mut i, t.down(8, centre(&t, Control::Trigger(PadAxis::RightTrigger))));
        feed(&mut i, t.release(7));
        feed(&mut i, t.release(8));
        let p = i.poll().pads[0];
        assert_eq!((p.left, p.triggers, p.buttons), ([0.0, 0.0], [0.0, 0.0], 0));
        assert!(t.stick_view().is_none());
        assert!(t.release(99).is_empty() && t.moved(99, [1.0, 1.0]).is_empty());
        assert!(t.down(5, [W / 2.0, H / 2.0]).is_empty());
        assert!(t.release(5).is_empty());
    }

    #[test]
    fn resize_relayouts_and_releases() {
        let (mut t, mut i) = pad(StickMode::Fixed);
        let old = centre(&t, Control::Trigger(PadAxis::RightTrigger));
        feed(&mut i, t.down(1, old));
        assert!(pressed(&mut i, action::THROTTLE));
        feed(&mut i, t.resize(2000.0, 900.0, Insets::default()));
        assert!(!pressed(&mut i, action::THROTTLE));
        assert_eq!(t.layout().hit(old), None);
        let new = centre(&t, Control::Trigger(PadAxis::RightTrigger));
        assert!(new[0] > old[0]);
        feed(&mut i, t.down(2, new));
        assert!(pressed(&mut i, action::THROTTLE));
    }

    #[test]
    fn layouts_stay_inside_the_safe_area_without_overlap() {
        let insets = Insets { left: 44.0, top: 0.0, right: 44.0, bottom: 21.0 };
        for (w, h, ins) in [
            (1280.0, 720.0, Insets::default()),
            (1024.0, 768.0, Insets::default()),
            (2400.0, 1080.0, Insets::default()),
            (844.0, 390.0, insets),
            (320.0, 180.0, Insets::default()),
            (3840.0, 2160.0, insets),
        ] {
            let l = Layout::new(w, h, ins);
            let (x0, y0, x1, y1) = (ins.left, ins.top, w - ins.right, h - ins.bottom);
            for (c, s) in &l.regions {
                let (lo, hi) = match *s {
                    Shape::Circle { c, r } => ([c[0] - r, c[1] - r], [c[0] + r, c[1] + r]),
                    Shape::Rect { min, max } => (min, max),
                };
                assert!(lo[0] >= x0 - 1e-3 && lo[1] >= y0 - 1e-3 && hi[0] <= x1 + 1e-3 && hi[1] <= y1 + 1e-3, "{c:?} at {w}x{h}");
            }
            for (k, (c, s)) in l.regions.iter().enumerate() {
                let mut pts = vec![];
                for n in 0..=20 {
                    for m in 0..=20 {
                        pts.push([x0 + (x1 - x0) * n as f32 / 20.0, y0 + (y1 - y0) * m as f32 / 20.0]);
                    }
                }
                for p in pts.into_iter().filter(|p| s.contains(*p)) {
                    assert_eq!(l.hit(p), Some(*c), "{k} at {w}x{h}");
                    assert_eq!(l.regions.iter().filter(|(_, o)| o.contains(p)).count(), 1, "overlap at {p:?} {w}x{h}");
                }
            }
        }
    }

    #[test]
    fn touch_outside_the_safe_area_hits_nothing() {
        let ins = Insets { left: 100.0, top: 0.0, right: 100.0, bottom: 0.0 };
        let l = Layout::new(W, H, ins);
        assert_eq!(l.hit([50.0, H - 10.0]), None);
        assert_eq!(l.hit([W - 50.0, H - 10.0]), None);
    }

    #[test]
    fn degenerate_viewport_does_not_panic() {
        let mut t = TouchPad::new(0.0, 0.0, Insets { left: 10.0, top: 10.0, right: 10.0, bottom: 10.0 }, StickMode::Fixed);
        let _ = t.down(1, [0.0, 0.0]);
        let _ = t.moved(1, [5.0, 5.0]);
        let _ = t.release(1);
    }

    #[test]
    fn disconnect_forgets_the_pad() {
        let (mut t, mut i) = pad(StickMode::Fixed);
        feed(&mut i, t.down(1, centre(&t, Control::Button(button::A))));
        i.push(t.disconnect());
        assert!(i.poll().pads.is_empty());
        assert!(!t.is_held(Control::Button(button::A)));
    }
}
