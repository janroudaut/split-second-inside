//! Driver controls from the polled input state (docs/39 section 6).
use ss_driving::car::Controls;
use crate::sim::Buttons;
use ss_engine::{button, InputState};

/// First pad: right trigger or A is the gas, left trigger or B the brake, X the handbrake, the left stick the steering. The
/// picture is mirrored against the data frame (`chase::view`), so a positive `Controls::steer` turns right on screen, as the stick.
pub fn controls(s: &InputState) -> Controls {
    let Some(p) = s.pads.first() else { return Controls::default() };
    let on = |m: u32| if p.buttons & m != 0 { 1.0 } else { 0.0 };
    Controls { steer: p.left[0], throttle: p.triggers[1].max(on(button::A)), brake: p.triggers[0].max(on(button::B)), handbrake: p.buttons & button::X != 0 }
}

/// The steering of the original's local input stream (`0xabae10`, docs/41 section 10): the right half axis minus the left one, then the
/// response selected by the word at `0xd5c1ac` (0 linear, 1 signed square, 2 cube; the shipped value is 1 and nothing writes it), clamped
/// to [-1, 1]. A key is a half axis at 0 or 1 (`0x40f0f0`), so the keyboard gives -1, 0 or 1 with no ramp at this layer. Not applied by
/// [`controls`]: the port keeps its linear stick.
pub fn stream_steer(right: f32, left: f32, mode: u32) -> f32 {
    let x = right - left;
    let y = match mode {
        1 => x * x.abs(),
        2 => x * x * x,
        _ => x,
    };
    y.clamp(-1.0, 1.0)
}

/// Y rewinds (replays the last three seconds), Back respawns at the last checkpoint; the keyboard maps R and T to them.
pub fn buttons(s: &InputState) -> Buttons {
    let Some(p) = s.pads.first() else { return Buttons::default() };
    Buttons { rewind: p.buttons & button::Y != 0, respawn: p.buttons & button::BACK != 0 }
}

/// The camera-change button: right bumper (the original's binding is not determined, docs/27 section 12); the keyboard maps C to it.
pub fn camera_button(s: &InputState) -> bool {
    s.pads.first().is_some_and(|p| p.buttons & button::RB != 0)
}

/// One diagnostic line: pads seen, first pad raw values (the keyboard is pad 1000 and sorts last), resulting controls, car state.
pub fn diagnostic(s: &InputState, c: &Controls, speed_mph: f32, heading_deg: f32) -> String {
    let p = s.pads.first().copied().unwrap_or_default();
    format!(
        "pads {} (keyboard included) | stick {:+.2} {:+.2} | triggers L {:.2} R {:.2} | steer {:+.2} throttle {:.2} brake {:.2} | {:.1} mph heading {:.1} deg",
        s.pads.len(), p.left[0], p.left[1], p.triggers[0], p.triggers[1], c.steer, c.throttle, c.brake, speed_mph, heading_deg
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use ss_engine::Pad;

    #[test]
    fn stick_right_steers_positive_and_gas_comes_from_trigger_or_a() {
        let s = InputState { pads: vec![Pad { left: [1.0, 0.0], triggers: [0.0, 0.5], buttons: button::B, ..Pad::default() }], keys: vec![] };
        let c = controls(&s);
        println!("FIG input.stick_right_steer={}", c.steer);
        assert_eq!((c.steer, c.throttle, c.brake, c.handbrake), (1.0, 0.5, 1.0, false));
        assert_eq!(controls(&InputState::default()).throttle, 0.0);
    }

    #[test]
    fn stream_steer_follows_the_exe_response_modes() {
        let v = [((1.0, 0.0, 1), 1.0), ((0.0, 1.0, 1), -1.0), ((0.5, 0.0, 1), 0.25), ((0.0, 0.5, 1), -0.25), ((0.5, 0.0, 2), 0.125), ((0.5, 0.0, 0), 0.5), ((1.0, 1.0, 1), 0.0)];
        for ((r, l, m), want) in v {
            assert_eq!(stream_steer(r, l, m), want, "{r} {l} {m}");
        }
        println!("FIG input.stream_steer_half_stick_mode1={}", stream_steer(0.5, 0.0, 1));
    }

    #[test]
    fn diagnostic_line_shows_raw_and_derived_values() {
        let s = InputState { pads: vec![Pad { left: [0.5, -0.25], triggers: [0.0, 1.0], ..Pad::default() }], keys: vec![] };
        let l = diagnostic(&s, &controls(&s), 12.34, 90.0);
        assert_eq!(l, "pads 1 (keyboard included) | stick +0.50 -0.25 | triggers L 0.00 R 1.00 | steer +0.50 throttle 1.00 brake 0.00 | 12.3 mph heading 90.0 deg");
    }
}
