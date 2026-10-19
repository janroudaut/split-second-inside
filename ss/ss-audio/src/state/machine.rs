//! The generic state machine of the audio code (`AudioStateMachine`, `0x8a89b0`, `0x8a89e0`, `0x8a8a10`), instantiated for the one tree
//! the engine uses: `NormalDriving` with the sub-states `Skidding`, `RevLimiter`, `GearUpWobble`, `GearChangeUp`, `GearChangeDown`
//! (`Engine_States.xml`).
//!
//! A frame is three passes over the active states: pre-update (`0x8ab680`), transitions and update (`0x8ab1a0`, `0x8ab4c0`, `0x8ab6b0`)
//! and post-update (`0x8ab7f0`). A state enters when its `Enter?` callback says so, in the order of the XML; entering evicts the active
//! states of the same or greater depth unless they are AND states, and is refused when an active state of the same depth has a higher
//! priority. A state leaves when its `Exit?` callback says so; a state may ask for another to enter in its place. When a state that is not
//! an AND state leaves for good, the states after it in the list are not visited again in that frame (the scan for its descendants ends the pass).

use super::callbacks::{Ctx, Request};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    NormalDriving,
    Skidding,
    RevLimiter,
    GearUpWobble,
    GearChangeUp,
    GearChangeDown,
}

use State::*;

/// The sub-states in the order of `Engine_States.xml`.
const CHILDREN: [State; 5] = [Skidding, RevLimiter, GearUpWobble, GearChangeUp, GearChangeDown];

impl State {
    fn index(self) -> usize {
        self as usize
    }

    /// Nesting depth (`+0x14c`), `Priority` (`+0x140`) and `IsANDState` (`+0x144`).
    fn depth(self) -> i32 {
        if self == NormalDriving {
            1
        } else {
            2
        }
    }

    fn priority(self) -> f32 {
        if self == GearUpWobble {
            1.0
        } else {
            0.0
        }
    }

    fn is_and(self) -> bool {
        matches!(self, Skidding | RevLimiter)
    }
}

#[derive(Clone, Debug)]
pub struct Machine {
    /// Active states in the order they entered (`NormalDriving` first).
    pub active: Vec<State>,
    pub flag: [bool; 6],
    pending: Option<State>,
}

impl Default for Machine {
    fn default() -> Self {
        let mut flag = [false; 6];
        flag[0] = true;
        Machine { active: vec![NormalDriving], flag, pending: None }
    }
}

impl Machine {
    fn can_enter(s: State, c: &mut Ctx) -> bool {
        match s {
            NormalDriving | GearUpWobble => false,
            Skidding => c.skid_can_enter(),
            RevLimiter => c.limiter_can_enter(),
            GearChangeUp => c.up_can_enter(),
            GearChangeDown => c.down_can_enter(),
        }
    }

    fn on_enter(s: State, c: &mut Ctx) {
        match s {
            GearUpWobble => c.wobble_enter(),
            GearChangeUp => c.up_enter(),
            GearChangeDown => c.down_enter(),
            NormalDriving | Skidding | RevLimiter => {}
        }
    }

    fn can_exit(s: State, c: &mut Ctx) -> bool {
        match s {
            NormalDriving => false,
            Skidding => c.skid_can_exit(),
            RevLimiter => c.limiter_can_exit(),
            GearUpWobble => c.wobble_can_exit(),
            GearChangeUp | GearChangeDown => c.shift_can_exit(),
        }
    }

    fn on_exit(s: State, c: &mut Ctx) -> Request {
        match s {
            GearChangeUp => c.up_exit(),
            GearChangeDown => {
                c.down_exit();
                Request::default()
            }
            _ => Request::default(),
        }
    }

    fn update(s: State, c: &mut Ctx) {
        match s {
            NormalDriving => c.nd_update(),
            Skidding => c.skid_update(),
            RevLimiter => c.limiter_update(),
            GearUpWobble => c.wobble_update(),
            GearChangeUp => c.up_update(),
            GearChangeDown => c.down_update(),
        }
    }

    /// `0x8ab4c0`
    fn enter(&mut self, s: State, c: &mut Ctx) {
        if !s.is_and() {
            if self.active.iter().any(|&a| !a.is_and() && a.depth() == s.depth() && a.priority() > s.priority()) {
                return;
            }
            let flag = &mut self.flag;
            self.active.retain(|&a| {
                let keep = a.is_and() || s.depth() > a.depth();
                if !keep {
                    flag[a.index()] = false;
                }
                keep
            });
        }
        self.active.push(s);
        Self::on_enter(s, c);
        self.flag[s.index()] = true;
    }

    /// `0x8ab6b0`
    fn process(&mut self, c: &mut Ctx) {
        let mut i = 0;
        while i < self.active.len() {
            let a = self.active[i];
            if Self::can_exit(a, c) {
                if self.flag[a.index()] {
                    let r = Self::on_exit(a, c);
                    self.flag[a.index()] = false;
                    if r.wobble {
                        self.pending = Some(GearUpWobble);
                    }
                }
                if let Some(p) = self.pending.take() {
                    self.enter(p, c);
                } else {
                    self.flag[a.index()] = false;
                    self.active.remove(i);
                    if !a.is_and() {
                        let flag = &mut self.flag;
                        let mut j = i;
                        while j < self.active.len() {
                            let b = self.active[j];
                            if !b.is_and() && b.depth() > a.depth() {
                                flag[b.index()] = false;
                                self.active.remove(j);
                            } else {
                                j += 1;
                            }
                        }
                        i = j;
                    }
                }
            } else {
                Self::update(a, c);
                i += 1;
            }
        }
    }

    /// One frame of the machine (`0x8576e0` calls the three passes in turn).
    pub fn frame(&mut self, c: &mut Ctx) {
        for a in self.active.clone() {
            if a == NormalDriving {
                c.nd_pre_update();
            }
        }
        for s in CHILDREN {
            if !self.flag[s.index()] && Self::can_enter(s, c) {
                self.enter(s, c);
            }
        }
        self.process(c);
        for a in self.active.clone() {
            if a == NormalDriving {
                c.nd_post_update();
            }
        }
    }
}
