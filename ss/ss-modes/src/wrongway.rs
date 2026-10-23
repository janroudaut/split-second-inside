//! Wrong way (docs/43 section 10, docs/51 section 6.23): `cTrackLogic` (`0x437ae0`, accumulator `0x437920`) counts the seconds a car drives against its link,
//! `cRespot` (`0x43c2e0`) turns them into the warning flag, `0x439d80` into the forced respot and `0x4c56b0` posts the HUD element. Pure logic: the caller measures.

/// `0xba7ae0`: the car faces against the link when the unit vector from the link's start node to its end node, taken backwards, has this dot with the car's forward axis.
pub const FACING_DOT: f32 = f32::from_bits(0x3dbf_e1b0);
/// `0xba7adc`: velocity dot forward axis (m/s, not normalised) below this is reversing.
pub const REVERSE_DOT: f32 = f32::from_bits(0xbdcc_cccd);
/// Follower `+0x40` (`0xba62c0`, stored by `0x437760`): metres behind the best progress that count as wrong way when the car is not on the link's side of the test.
pub const BEHIND_M: f32 = 200.0;

/// `Wrong way respot` of `RaceSetupStatic/Logic/Respot` (`0xd06704`, `0xd06700`, `0xd6afc8`). The shipped file holds 2 s and 6 s; the image holds 0.5 s and 2 s.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Config {
    pub warning_s: f32,
    pub respot_s: f32,
    pub disabled: bool,
}

impl Default for Config {
    fn default() -> Config {
        Config { warning_s: 2.0, respot_s: 6.0, disabled: false }
    }
}

impl Config {
    pub fn from_static(s: &crate::Setup) -> Config {
        let g = "RaceSetupStatic/Logic/Respot/Wrong way respot";
        let d = Config::default();
        Config { warning_s: s.num(g, "Wrong Way Time Before Warning").unwrap_or(d.warning_s), respot_s: s.num(g, "Wrong Way Time Before Respot").unwrap_or(d.respot_s), disabled: s.flag(g, "Disable Wrong Way Respot") }
    }
}

/// The route follower's lap bookkeeping (`0x447ab0`, fields `+0x54..+0x6c` of the follower): the lap, the distance along the lap and the best of both so far.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Follower {
    pub circuit: f32,
    pub lap: i32,
    pub dist: f32,
    pub best_lap: i32,
    pub best_dist: f32,
}

impl Follower {
    pub fn new(circuit: f32, dist: f32) -> Follower {
        Follower { circuit, lap: 0, dist, best_lap: 0, best_dist: dist }
    }

    /// `0x447ab0` with the route distance `dist` of this frame: a drop of more than three quarters of the circuit is the lap line crossed forwards, a rise the same backwards.
    pub fn step(&mut self, dist: f32) {
        let jump = self.dist - dist;
        let limit = self.circuit * 0.75;
        if jump > limit {
            self.lap += 1;
        } else if -limit > jump && self.lap >= 0 && self.lap > self.best_lap - 1 {
            self.lap -= 1;
        }
        self.dist = dist;
        if self.lap == self.best_lap {
            if dist > self.best_dist {
                self.best_dist = dist;
            }
        } else if self.lap > self.best_lap {
            self.best_lap = self.lap;
            self.best_dist = dist;
        }
    }

    /// `0x447c40`: the car was put somewhere (a respot): the best progress restarts here.
    pub fn reset(&mut self, dist: f32) {
        self.step(dist);
        self.best_lap = self.lap;
        self.best_dist = self.dist;
    }

    /// Metres behind the best progress; a lap behind counts a circuit more (`0x437a7b..0x437a98`).
    pub fn behind(&self) -> f32 {
        let cur = if self.lap < self.best_lap { self.dist - self.circuit } else { self.dist };
        self.best_dist - cur
    }
}

/// What `0x437920` reads of the world.
#[derive(Clone, Copy, Debug)]
pub struct Input {
    /// Positions of the start and end nodes of the car's link; `None` while the follower has no link (the time then stays as it is).
    pub link: Option<([f32; 3], [f32; 3])>,
    /// The vehicle's forward axis (`veh+0x179c`) and linear velocity (`veh+0x17bc`).
    pub forward: [f32; 3],
    pub velocity: [f32; 3],
    /// The racer's byte `+0x7d` (finished or out) or the respot applier's `+0x49` (the car was just put back): the time is cleared.
    pub idle: bool,
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[2] * b[2] + a[1] * b[1] + a[0] * b[0]
}

/// `0x430d70`: a zero vector stays zero.
fn unit(v: [f32; 3]) -> [f32; 3] {
    let n = dot(v, v).sqrt();
    let k = if n != 0.0 { 1.0 / n } else { 0.0 };
    [v[0] * k, v[1] * k, v[2] * k]
}

/// Whether the car runs against its link: facing against it, or reversing, but not both (`0x437a13..0x437a63`).
pub fn against(start: [f32; 3], end: [f32; 3], forward: [f32; 3], velocity: [f32; 3]) -> bool {
    let back = unit([start[0] - end[0], start[1] - end[1], start[2] - end[2]]);
    let facing_back = dot(back, unit(forward)) > FACING_DOT;
    let reversing = REVERSE_DOT > dot(velocity, forward);
    facing_back != reversing
}

/// Output `+0xc` of `cTrackLogic`: seconds against the link.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WrongWay {
    pub seconds: f32,
}

impl WrongWay {
    /// `0x437920`: `follower` is `None` for the input `+0x4a` set, which skips the progress test **[?]** (the byte is copied from an argument of `0x4cffb0` and no reader of its meaning was found).
    pub fn step(&mut self, dt: f32, i: &Input, follower: Option<&Follower>) {
        if i.idle {
            self.seconds = 0.0;
            return;
        }
        let Some((start, end)) = i.link else { return };
        let wrong = against(start, end, i.forward, i.velocity) || follower.is_some_and(|f| f.behind() > BEHIND_M);
        self.seconds = if wrong { self.seconds + dt } else { 0.0 };
    }

    /// `cRespot` output `+0xd` (`0x43c37d`): the warning shows.
    pub fn warning(&self, c: &Config) -> bool {
        self.seconds > c.warning_s
    }

    /// `0x439e69`: the forced respot (also the wrong-way flag at the respot output `+0xe`).
    pub fn respot(&self, c: &Config) -> bool {
        self.seconds > c.respot_s && !c.disabled
    }
}

/// What `0x4c56b0` posts to the HUD.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Post {
    /// Message `0x17`: `ShowWrongWay`.
    Show,
    /// Message `0x18`: `HideWrongWay`.
    Hide,
}

/// The per-player flag of `0x4c56b0` (`+0x4c` of the player block): the warning was raised and not yet lowered.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Poster {
    pub shown: bool,
}

impl Poster {
    /// One call of `0x4c56b0`. `normal`: the vehicle's state word is `0x1d` (not crashing); `warning`: `cRespot` output `+0xd`; `enabled`: `RaceSetup/HUD/Wrong Way Enabled` (`0xd36e38`).
    pub fn step(&mut self, warning: bool, normal: bool, enabled: bool) -> Option<Post> {
        if !self.shown && normal {
            if !warning {
                return None;
            }
            self.shown = true;
            return enabled.then_some(Post::Show);
        }
        if warning {
            return None;
        }
        self.shown = false;
        Some(Post::Hide)
    }
}
