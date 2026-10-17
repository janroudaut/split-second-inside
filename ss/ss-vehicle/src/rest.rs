//! Parking: tail of `0x8c1450` (`0x8c265a..0x8c29c5`). A car that has been almost still, with no gas and no
//! brake, is frozen: both velocities are zeroed and the pose is saved; while frozen the saved pose is written
//! back every update.

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rest {
    /// `+0x193c` time spent still
    pub timer: f32,
    /// `+0x1940`
    pub frozen: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RestAction {
    None,
    /// zero both velocities, save position (`body+0x110`) and rotation (`body+0x150`)
    Freeze,
    /// zero both velocities and write the saved pose back
    Hold,
    Release,
}

/// Squared speed under which the car counts as still (`.data` `0xd48710`) and the idle time that freezes it
/// (`.data` `0xd4870c`); input threshold: literal `0xba108c`.
pub const STILL_SPEED_SQ: f32 = 0.25;
pub const FREEZE_TIME: f32 = 3.0;
pub const INPUT_IDLE: f32 = 0.05;

pub struct RestInputs {
    /// linear (`+0x1a0`) then angular (`+0x1b0`) velocity
    pub linear: [f32; 3],
    pub angular: [f32; 3],
    /// `veh+0x538`, `veh+0x518`
    pub input_538: f32,
    pub input_518: f32,
    /// `veh+0x186c`
    pub ground_state: u32,
    /// `veh+0x54c`
    pub flag_54c: bool,
    pub dt: f32,
}

impl Rest {
    pub fn update(&mut self, i: &RestInputs) -> RestAction {
        let (l, a) = (i.linear, i.angular);
        let sq = (((a[0] * a[0] + l[0] * l[0]) + l[1] * l[1]) + l[2] * l[2] + a[1] * a[1]) + a[2] * a[2];
        if STILL_SPEED_SQ > sq && INPUT_IDLE >= i.input_538 && INPUT_IDLE >= i.input_518 && i.ground_state != 5 {
            self.timer += i.dt;
        } else {
            self.timer = 0.0;
        }
        let want = (i.flag_54c || self.timer > FREEZE_TIME) && i.ground_state == 1;
        match (self.frozen, want) {
            (false, true) => {
                self.frozen = true;
                RestAction::Freeze
            }
            (false, false) => RestAction::None,
            (true, true) => RestAction::Hold,
            (true, false) => {
                self.frozen = false;
                RestAction::Release
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn still(dt: f32) -> RestInputs {
        RestInputs { linear: [0.1, 0.0, 0.1], angular: [0.0; 3], input_538: 0.0, input_518: 0.0, ground_state: 1, flag_54c: false, dt }
    }

    #[test]
    fn freezes_after_three_seconds_and_releases_on_motion() {
        let mut r = Rest::default();
        // 0.1^2 + 0.1^2 = 0.02 < 0.25: the timer runs, 12 steps of 0.25 s = 3.0 s is not yet > 3.0
        for _ in 0..12 {
            assert_eq!(r.update(&still(0.25)), RestAction::None);
        }
        assert_eq!(r.timer, 3.0);
        assert_eq!(r.update(&still(0.25)), RestAction::Freeze);
        assert_eq!(r.update(&still(0.25)), RestAction::Hold);
        // gas pressed: the timer resets and the freeze is released
        let mut moving = still(0.25);
        moving.input_538 = 0.5;
        assert_eq!(r.update(&moving), RestAction::Release);
        assert_eq!(r.timer, 0.0);
    }

    #[test]
    fn flag_54c_freezes_at_once_but_only_on_the_ground() {
        let mut r = Rest::default();
        let mut i = still(0.25);
        i.flag_54c = true;
        i.ground_state = 3;
        assert_eq!(r.update(&i), RestAction::None);
        i.ground_state = 1;
        assert_eq!(r.update(&i), RestAction::Freeze);
    }

    #[test]
    fn state_5_blocks_the_timer() {
        let mut r = Rest::default();
        let mut i = still(1.0);
        i.ground_state = 5;
        r.update(&i);
        assert_eq!(r.timer, 0.0);
    }
}
