//! Hold timers fed every update with one input value (`0x8d4120` calls them for the four inputs at vehicle
//! `+0x500`). Thresholds are the literals `0xc39030` (0.1) and `0xc39034` (0.9).

const LOW: f32 = 0.1;
const HIGH: f32 = 0.9;

/// `0x8dc600`: fields `+0x00`, `+0x04`, `+0x08`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct InputTimer {
    /// time the input has been at or above 0.1
    pub above_low: f32,
    /// time the input has been at or below 0.9 (reset when the input exceeds 0.9)
    pub at_or_below_high: f32,
    /// time the input has been above 0.9
    pub above_high: f32,
}

impl InputTimer {
    pub fn update(&mut self, value: f32, dt: f32) {
        if value >= LOW {
            self.above_low += dt;
        } else {
            self.above_low = 0.0;
        }
        if HIGH >= value {
            self.at_or_below_high += dt;
            if self.at_or_below_high > HIGH {
                self.above_high = 0.0;
            }
        } else {
            self.above_high += dt;
            self.at_or_below_high = 0.0;
        }
    }

    /// `0x8dc5f0` / `0x8dc670`: clears the first two fields only; `above_high` keeps its value.
    pub fn reset(&mut self) {
        self.above_low = 0.0;
        self.at_or_below_high = 0.0;
    }
}

/// `0x8dc6c0`: the signed variant used for the first input; fields `+0x00..+0x10`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SignedInputTimer {
    pub timer: InputTimer,
    pub previous: f32,
    pub same_sign_time: f32,
}

impl SignedInputTimer {
    pub fn update(&mut self, value: f32, dt: f32) {
        let magnitude = if 0.0 > value { -0.0 - value } else { value };
        self.timer.update(magnitude, dt);
        let product = value * self.previous;
        self.previous = value;
        if product > 0.0 {
            self.same_sign_time += dt;
        } else {
            self.same_sign_time = 0.0;
        }
    }

    /// `0x8dc670`: clears `previous` and `same_sign_time` besides the first two timer fields.
    pub fn reset(&mut self) {
        self.timer.reset();
        self.previous = 0.0;
        self.same_sign_time = 0.0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn full_press_accumulates_above_high() {
        let mut t = InputTimer::default();
        t.update(1.0, 0.25);
        t.update(1.0, 0.25);
        assert_eq!((t.above_low, t.at_or_below_high, t.above_high), (0.5, 0.0, 0.5));
        // a partial press: at_or_below_high counts, above_high is cleared once it exceeds 0.9 s
        t.update(0.5, 0.5);
        assert_eq!((t.above_low, t.at_or_below_high, t.above_high), (1.0, 0.5, 0.5));
        t.update(0.5, 0.5);
        assert_eq!((t.at_or_below_high, t.above_high), (1.0, 0.0));
        t.update(0.0, 0.25);
        assert_eq!(t.above_low, 0.0);
    }

    #[test]
    fn reset_keeps_above_high() {
        let mut t = InputTimer { above_low: 1.0, at_or_below_high: 2.0, above_high: 3.0 };
        t.reset();
        assert_eq!(t, InputTimer { above_low: 0.0, at_or_below_high: 0.0, above_high: 3.0 });
    }

    #[test]
    fn signed_timer_tracks_sign() {
        let mut s = SignedInputTimer::default();
        s.update(-0.5, 0.25); // previous 0 -> product 0 -> not same sign
        assert_eq!((s.same_sign_time, s.previous), (0.0, -0.5));
        s.update(-0.6, 0.25); // product > 0
        assert_eq!(s.same_sign_time, 0.25);
        s.update(0.6, 0.25); // sign change
        assert_eq!(s.same_sign_time, 0.0);
        assert_eq!(s.timer.above_low, 0.75);
    }
}
