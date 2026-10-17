//! Hold timers fed every update with one input value (`0x8d4120` calls them for the four inputs at vehicle
//! `+0x500`). Thresholds are the literals `0xc39030` (0.9) and `0xc39034` (0.1).

const FULL: f32 = 0.9;
const RELEASED: f32 = 0.1;

/// `0x8dc600`: fields `+0x00`, `+0x04`, `+0x08`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct InputTimer {
    /// time the input has been at or above 0.9
    pub full_time: f32,
    /// time the input has been at or below 0.1
    pub released_time: f32,
    /// time the input has been above 0.1; cleared once the input has been released for more than 0.1 s
    pub pressed_time: f32,
}

impl InputTimer {
    pub fn update(&mut self, value: f32, dt: f32) {
        if value >= FULL {
            self.full_time += dt;
        } else {
            self.full_time = 0.0;
        }
        if RELEASED >= value {
            self.released_time += dt;
            if self.released_time > RELEASED {
                self.pressed_time = 0.0;
            }
        } else {
            self.pressed_time += dt;
            self.released_time = 0.0;
        }
    }

    /// `0x8dc5f0` / `0x8dc670`: clears the first two fields only; `pressed_time` keeps its value.
    pub fn reset(&mut self) {
        self.full_time = 0.0;
        self.released_time = 0.0;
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
    fn press_release_cycle() {
        let mut t = InputTimer::default();
        t.update(1.0, 0.25);
        t.update(1.0, 0.25);
        assert_eq!((t.full_time, t.released_time, t.pressed_time), (0.5, 0.0, 0.5));
        // 0.5 is pressed but not full: full_time restarts, pressed_time keeps counting
        t.update(0.5, 0.25);
        assert_eq!((t.full_time, t.released_time, t.pressed_time), (0.0, 0.0, 0.75));
        // released: released_time counts; the pressed time is cleared once it exceeds 0.1 s
        t.update(0.0, 0.0625);
        assert_eq!((t.released_time, t.pressed_time), (0.0625, 0.75));
        t.update(0.0, 0.0625);
        assert_eq!((t.released_time, t.pressed_time), (0.125, 0.0));
    }

    #[test]
    fn reset_keeps_pressed_time() {
        let mut t = InputTimer { full_time: 1.0, released_time: 2.0, pressed_time: 3.0 };
        t.reset();
        assert_eq!(t, InputTimer { full_time: 0.0, released_time: 0.0, pressed_time: 3.0 });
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
        // the magnitudes 0.5, 0.6, 0.6 were all above 0.1
        assert_eq!(s.timer.pressed_time, 0.75);
    }
}
