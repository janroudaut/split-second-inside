//! Driver controls from the polled input state (docs/39 section 6).
use ss_driving::car::Controls;
use ss_engine::{button, InputState};

/// First pad: right trigger or A is the gas, left trigger or B the brake, X the handbrake, the left stick the steering. The
/// physics frame is left-handed with +x lateral, so a positive `Controls::steer` turns left on screen and a stick pushed right is negated.
pub fn controls(s: &InputState) -> Controls {
    let Some(p) = s.pads.first() else { return Controls::default() };
    let on = |m: u32| if p.buttons & m != 0 { 1.0 } else { 0.0 };
    Controls { steer: -p.left[0], throttle: p.triggers[1].max(on(button::A)), brake: p.triggers[0].max(on(button::B)), handbrake: p.buttons & button::X != 0 }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ss_engine::Pad;

    #[test]
    fn stick_right_steers_negative_and_gas_comes_from_trigger_or_a() {
        let s = InputState { pads: vec![Pad { left: [1.0, 0.0], triggers: [0.0, 0.5], buttons: button::B, ..Pad::default() }], keys: vec![] };
        let c = controls(&s);
        assert_eq!((c.steer, c.throttle, c.brake, c.handbrake), (-1.0, 0.5, 1.0, false));
        assert_eq!(controls(&InputState::default()).throttle, 0.0);
    }
}
