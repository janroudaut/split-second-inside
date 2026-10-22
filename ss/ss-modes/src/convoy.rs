//! The Nemesis trucks of Survival (docs/51 section 8): the speed block of `cNemesisTruckAIComponent` `0x4f1030`, the level of `cNemesisLevelComponent`
//! `0x4ecd50`, the pool formulas of `cThrowDebrisPool` `0x502970` / `0x503040` / `0x502bc0`, and a kinematic convoy on a closed circuit.
//! The pieces marked **[inf]** (coordination geometry, overtake test, units, acceleration) have no replay against the original.
use crate::setup::Setup;

/// `GameLogic/Nemesis/TruckTemplate/cNemesisTruckAIComponent` and the constant `0xd15d80`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TruckSpeedConfig {
    pub drive: f32,
    pub slowdown: f32,
    pub initial: f32,
    pub per_level: f32,
    pub max: f32,
    /// Multiplier while the level event reports sudden death (`0xd15d80`, 1.15).
    pub boost: f32,
}

pub const SUDDEN_DEATH_BOOST: f32 = 1.15;

impl TruckSpeedConfig {
    pub fn from_template(t: &Setup) -> TruckSpeedConfig {
        let g = "GameLogic/Nemesis/TruckTemplate/cNemesisTruckAIComponent";
        let n = |k: &str, d: f32| t.num(g, k).unwrap_or(d);
        TruckSpeedConfig { drive: n("Drive Speed", 60.0), slowdown: n("Slowdown multiplier", 0.6), initial: n("Initial Speedup multiplier", 1.0), per_level: n("Per Level Speedup multiplier increase", 0.075), max: n("Max Speedup multiplier", 1.3), boost: SUDDEN_DEATH_BOOST }
    }
}

/// Coordination modes written at `[manager+0xb40 + 8 * player]` by `0x4e4f30`: 0 drive, 1 speed up, 2 slow down.
pub mod mode {
    pub const DRIVE: u32 = 0;
    pub const SPEED_UP: u32 = 1;
    pub const SLOW: u32 = 2;
}

/// The target speed written at `this+0x58` (`0x4f1107..0x4f119c`): `scale` is the player-speed adjust of the level event, `sudden_death` its flag.
pub fn truck_speed(c: &TruckSpeedConfig, mode: u32, level: i32, scale: f32, sudden_death: bool) -> f32 {
    let mut v = match mode {
        mode::SPEED_UP => {
            let m = level.max(0) as f32 * c.per_level + c.initial;
            let m = if m < 0.0 { 0.0 } else if m > c.max { c.max } else { m };
            c.drive * m * scale
        }
        mode::SLOW => c.slowdown * c.drive,
        _ => c.drive,
    };
    if sudden_death {
        v *= c.boost;
    }
    v
}

/// `cNemesisLevelComponent` with only `Trucks Overtake` enabled (the Survival setup), `0x4ecd50`.
#[derive(Clone, Debug, PartialEq)]
pub struct LevelConfig {
    pub per_overtake: f32,
    pub levels_lost_per_wreck: i32,
    pub speed_80: f32,
    pub speed_160: f32,
}

impl LevelConfig {
    pub fn from_template(t: &Setup) -> LevelConfig {
        let g = "GameLogic/Nemesis/TruckTemplate/cNemesisLevelComponent";
        LevelConfig {
            per_overtake: t.num(&format!("{g}/Trucks Overtake"), "Level Increase Per Overtake").unwrap_or(1.0),
            levels_lost_per_wreck: t.num(&format!("{g}/Player Wrecked"), "Levels To Lose When Player Wrecked").unwrap_or(3.0) as i32,
            speed_80: t.num(&format!("{g}/Player Max Speed Adjust"), "80 MPH Percentage").unwrap_or(0.9),
            speed_160: t.num(&format!("{g}/Player Max Speed Adjust"), "160 MPH Percentage").unwrap_or(1.3),
        }
    }

    /// Output `+0x20` (`0x4ed0b0..0x4ed0fa`): the blend of the two percentages over the mean player speed in mph, 100 to 160.
    pub fn speed_scale(&self, mean_player_mph: f32) -> f32 {
        let f = (mean_player_mph - 100.0) * 0.016_666_668;
        let f = if f < 0.0 { 0.0 } else if f > 1.0 { 1.0 } else { f };
        (1.0 - f) * self.speed_80 + self.speed_160 * f
    }

    /// Output `+0xc` (`0x4ecde9..0x4ed034`): trucks passed times the increase, minus the levels lost, in `[0, 1000]`.
    pub fn level(&self, trucks_passed: i32, lost: i32) -> f32 {
        let v = trucks_passed as f32 * self.per_overtake - lost as f32;
        if v < 0.0 { 0.0 } else if v > 1000.0 { 1000.0 } else { v }
    }
}

/// `[cfg+4]`, `[cfg+8]`, `[cfg+0xc]`, `[cfg+0x10]`, `[cfg+0x14]`, `[cfg+0x18]` of a `cThrowDebrisPool`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pool {
    pub initial_amount: i32,
    pub increase_per_level: f32,
    pub maximum: i32,
    pub fire_initial: f32,
    pub fire_decrease_per_level: f32,
    pub fire_minimum: f32,
}

impl Pool {
    pub fn from_template(t: &Setup, name: &str) -> Pool {
        let g = format!("GameLogic/Nemesis/TruckTemplate/cNemesisThrowDebrisComponent/{name}");
        let n = |sub: &str, k: &str| t.num(&format!("{g}/{sub}"), k).unwrap_or(0.0);
        Pool {
            initial_amount: n("Number To Throw", "Initial Amount") as i32,
            increase_per_level: n("Number To Throw", "Increase Rate (per overtake)"),
            maximum: n("Number To Throw", "Maximum") as i32,
            fire_initial: n("Fire Rate", "Initial Amount (smaller = faster release)"),
            fire_decrease_per_level: n("Fire Rate", "Increase Rate (per overtake - this should be positive to get faster)"),
            fire_minimum: n("Fire Rate", "Minimum"),
        }
    }

    /// The level a pool reads (`0x502970`): the level, or in sudden death 1 once a level has been gained since it began.
    pub fn pool_level(level: i32, levels_since_sudden_death: i32, sudden_death: bool) -> i32 {
        if sudden_death {
            i32::from(levels_since_sudden_death != 0)
        } else {
            level
        }
    }

    /// `0x503040`.
    pub fn number_to_throw(&self, level: i32) -> i32 {
        let n = crate::survival::ftol(level as u32 as f32 * self.increase_per_level).wrapping_add(self.initial_amount);
        if n < 0 {
            0
        } else {
            n.min(self.maximum)
        }
    }

    /// `0x502bc0` without the clock: seconds between releases.
    pub fn fire_interval(&self, level: i32, sudden_death: bool) -> f32 {
        let v = if sudden_death { self.fire_minimum } else { self.fire_initial - level as u32 as f32 * self.fire_decrease_per_level };
        if self.fire_minimum > v { self.fire_minimum } else { v }
    }

    /// `0x502bc0`: the pool may release again when its clock (seconds since its last release) is above the interval; a pool with neither an initial interval nor a decrease never does.
    pub fn ready(&self, clock: f32, pool_level: i32, sudden_death: bool) -> bool {
        if self.fire_initial <= 0.0 && self.fire_decrease_per_level <= 0.0 {
            return false;
        }
        clock > self.fire_interval(pool_level, sudden_death)
    }

    /// `0x503230`: the pool has released its number.
    pub fn exhausted(&self, thrown: i32, pool_level: i32) -> bool {
        thrown >= self.number_to_throw(pool_level)
    }
}

pub const MPH: f32 = 0.447_04;

/// Speed of the vehicle nearest to `own` among `others` (position, m/s) in the units `0x4bea80` writes: m/s times 2.23741 (not 2.23694), 0 when none lies within 1e4 m.
/// A Survival drone (`Type` 3, car without the `+0x169e` flag, `MGF/nemdrones/Enable drone match speed with nearest truck`) sets its engine factor to
/// this divided by `[[vehicle+0x100]+0x60]` (`0x4beb69`).
pub fn nearest_speed_mph(own: [f32; 3], others: &[([f32; 3], f32)]) -> f32 {
    let (mut best, mut speed) = (1.0e8f32, 0.0f32);
    for &(p, v) in others {
        let (dx, dy, dz) = (p[0] - own[0], p[1] - own[1], p[2] - own[2]);
        let d2 = dz * dz + dy * dy + dx * dx;
        if best > d2 {
            best = d2;
            speed = v * 2.23741;
        }
    }
    speed
}

/// One truck on the circuit: `s` metres from the start line along the racing line, `v` m/s.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Truck {
    pub s: f32,
    pub v: f32,
    pub mode: u32,
}

/// Counts for one frame: `overtaken` trucks the player went past, `undertaken` the ones that passed it back.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Passes {
    pub overtaken: i32,
    pub undertaken: i32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Convoy {
    pub circuit: f32,
    pub trucks: Vec<Truck>,
    pub speed: TruckSpeedConfig,
    /// Metres from a player behind a truck inside which it speeds up (`0xd155a8`, **[obs]** 150; the near bound `0xd71d48` is an unset static, 0).
    pub far: f32,
    /// Metres from the truck behind inside which the pack rule applies (`0xd155b0`, 170).
    pub pack: f32,
    /// m/s per second towards the target speed **[inf]**: `cNemesisKeyframedPhysicsComponent/Acceleration` 50, units not read.
    pub acceleration: f32,
    /// Whether each truck was inside the pass zone (ahead of the player by less than [`ZONE_M`]) on its last tested frame: `[truck + 0x176 + player]`.
    in_zone: Vec<bool>,
    /// Seconds left of the 1 s pause that follows a count, per truck (`truck + 0x180`).
    pause: Vec<f32>,
    /// Index of the last truck counted; the next one counted must be `(last + 1) mod trucks` (`0x4f0d20`) **[inf]**: the writer of the original's field (`[block + 0xc]`) is not traced.
    pub last: i32,
}

/// Length of the zone ahead of the player in which a truck is tracked (`0xba60e8`, 20 m) and the pause after a count (`0xba0b20`, 1 s).
pub const ZONE_M: f32 = 20.0;
pub const PAUSE_S: f32 = 1.0;

/// Signed distance from `a` to `b` along a circuit of length `len`, in `(-len/2, len/2]`.
pub fn wrap(len: f32, d: f32) -> f32 {
    let mut x = d % len;
    if x > len / 2.0 {
        x -= len;
    } else if x <= -len / 2.0 {
        x += len;
    }
    x
}

impl Convoy {
    /// `starts[k]` metres ahead of the player's start along the racing line: the `k`-th `Initial distance from racing line` of `Nemesis/Demolition` **[inf]**.
    pub fn new(circuit: f32, player_s: f32, starts: &[f32], speed: TruckSpeedConfig) -> Convoy {
        let trucks = starts.iter().map(|&d| Truck { s: (player_s + d) % circuit, v: 0.0, mode: mode::DRIVE }).collect::<Vec<_>>();
        let n = trucks.len();
        Convoy { circuit, trucks, speed, far: 150.0, pack: 170.0, acceleration: 50.0 * MPH, in_zone: vec![false; n], pause: vec![0.0; n], last: -1 }
    }

    /// `0x4e4f30` (`0x4e5090..0x4e5135` human test, `0x4e51c9..0x4e5243` and `0x4e5314..0x4e5347` truck tests): a truck with a human within `far` metres behind it speeds up
    /// unless another truck is within `pack` metres ahead of it (then it slows down); with no human that close it slows down unless another truck is within `pack` metres behind it
    /// (then it speeds up). The near bound `0xd71d48` is a NaN in the image, a tweak set at run time **[inf]**: 0.
    pub fn modes(&self, player_s: f32) -> Vec<u32> {
        let len = self.circuit;
        let t = &self.trucks;
        (0..t.len())
            .map(|k| {
                let gap = wrap(len, t[k].s - player_s);
                let other = |ahead: bool| {
                    (0..t.len()).any(|j| {
                        let d = if ahead { wrap(len, t[j].s - t[k].s) } else { wrap(len, t[k].s - t[j].s) };
                        j != k && d > 0.0 && d < self.pack
                    })
                };
                if gap > 0.0 && gap < self.far {
                    if other(true) { mode::SLOW } else { mode::SPEED_UP }
                } else if other(false) {
                    mode::SPEED_UP
                } else {
                    mode::SLOW
                }
            })
            .collect()
    }

    /// One frame: modes, speeds, motion, then `UpdateOvertake` (`0x4f0b20`) against the player at `player_s` (distance raced, unwrapped): a truck that was inside the zone
    /// ahead of the player and is now behind it is passed; the pass pays (`overtaken`) only when it is the next truck of the order, otherwise it is `undertaken`.
    /// A truck overtaking the player counts nothing.
    pub fn update(&mut self, dt: f32, player_s: f32, level: i32, scale: f32, sudden_death: bool) -> Passes {
        let modes = self.modes(player_s);
        for (t, m) in self.trucks.iter_mut().zip(modes) {
            t.mode = m;
            let target = truck_speed(&self.speed, m, level, scale, sudden_death) * MPH;
            let dv = (target - t.v).clamp(-self.acceleration * dt, self.acceleration * dt);
            t.v += dv;
            t.s = (t.s + t.v * dt) % self.circuit;
        }
        let mut p = Passes::default();
        let n = self.trucks.len() as i32;
        for (k, t) in self.trucks.iter().enumerate() {
            self.pause[k] -= dt;
            if self.pause[k] > 0.0 {
                continue;
            }
            let gap = wrap(self.circuit, t.s - player_s);
            let inside = gap > 0.0 && gap < ZONE_M;
            if self.in_zone[k] && !inside && gap < ZONE_M / 2.0 {
                if (self.last + 1).rem_euclid(n) == k as i32 {
                    p.overtaken += 1;
                    self.last = k as i32;
                } else {
                    p.undertaken += 1;
                }
                self.pause[k] = PAUSE_S;
            }
            self.in_zone[k] = inside;
        }
        p
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_speed_blend_is_the_two_percentages_at_the_ends() {
        let l = LevelConfig { per_overtake: 1.0, levels_lost_per_wreck: 3, speed_80: 0.9, speed_160: 1.3 };
        assert_eq!(l.speed_scale(50.0), 0.9);
        assert_eq!(l.speed_scale(100.0), 0.9);
        assert!((l.speed_scale(130.0) - 1.1).abs() < 1e-6);
        assert_eq!(l.speed_scale(200.0), 1.3);
        assert_eq!(l.level(5, 2), 3.0);
        assert_eq!(l.level(1, 3), 0.0);
    }

    #[test]
    fn the_drone_follows_the_speed_of_the_nearest_vehicle() {
        let others = [([100.0, 0.0, 0.0], 20.0), ([30.0, 0.0, 0.0], 10.0), ([1.0e5, 0.0, 0.0], 50.0)];
        assert_eq!(nearest_speed_mph([0.0; 3], &others), 10.0 * 2.23741);
        assert_eq!(nearest_speed_mph([0.0; 3], &others[2..]), 0.0);
    }

    #[test]
    fn pool_counts_follow_the_survival_tables() {
        let aoe = Pool { initial_amount: 3, increase_per_level: 1.0, maximum: 6, fire_initial: 0.3, fire_decrease_per_level: 0.025, fire_minimum: 0.2 };
        assert_eq!([0, 1, 2, 3, 4, 10].map(|l| aoe.number_to_throw(l)), [3, 4, 5, 6, 6, 6]);
        assert_eq!(aoe.fire_interval(0, false), 0.3);
        assert_eq!(aoe.fire_interval(100, false), 0.2);
        assert_eq!(aoe.fire_interval(0, true), 0.2);
    }

    #[test]
    fn a_stopped_player_gains_nothing_when_the_convoy_laps_it() {
        let speed = TruckSpeedConfig { drive: 60.0, slowdown: 0.6, initial: 1.0, per_level: 0.075, max: 1.3, boost: SUDDEN_DEATH_BOOST };
        let mut c = Convoy::new(1700.0, 0.0, &[50.0, 100.0, 150.0], speed);
        let (mut over, mut under) = (0, 0);
        for _ in 0..60 * 200 {
            let p = c.update(1.0 / 60.0, 0.0, 0, 1.0, false);
            (over, under) = (over + p.overtaken, under + p.undertaken);
        }
        assert_eq!((over, under), (0, 0), "a truck coming round from behind counts nothing");
    }

    fn test_speed() -> TruckSpeedConfig {
        TruckSpeedConfig { drive: 60.0, slowdown: 0.6, initial: 1.0, per_level: 0.075, max: 1.3, boost: SUDDEN_DEATH_BOOST }
    }

    /// The player at `from` runs to `to` at 30 m/s against trucks that stand still.
    fn run(c: &mut Convoy, from: f32, to: f32) -> Passes {
        let mut total = Passes::default();
        let mut s = from;
        while s < to {
            s += 0.5;
            for t in &mut c.trucks {
                t.v = 0.0;
            }
            c.acceleration = 0.0;
            let p = c.update(1.0 / 60.0, s, 0, 1.0, false);
            total.overtaken += p.overtaken;
            total.undertaken += p.undertaken;
        }
        total
    }

    #[test]
    fn a_truck_passed_lost_and_passed_again_pays_once() {
        let mut c = Convoy::new(1700.0, 0.0, &[50.0, 100.0, 150.0], test_speed());
        let first = run(&mut c, 0.0, 120.0);
        assert_eq!((first.overtaken, first.undertaken, c.last), (2, 0, 1));
        // A wreck puts the player back before the first truck: passing trucks 0 and 1 again is out of order and pays nothing.
        let again = run(&mut c, 0.0, 120.0);
        assert_eq!((again.overtaken, again.undertaken), (0, 2));
        // The next truck of the order still pays.
        let third = run(&mut c, 120.0, 170.0);
        assert_eq!((third.overtaken, third.undertaken, c.last), (1, 0, 2));
    }

    #[test]
    fn the_order_wraps_after_the_last_truck() {
        let mut c = Convoy::new(1700.0, 0.0, &[50.0, 100.0], test_speed());
        assert_eq!(run(&mut c, 0.0, 120.0).overtaken, 2);
        // The player laps the circuit and meets truck 0 again: it is next in the order.
        let lap = run(&mut c, 120.0, 1700.0 + 60.0);
        assert_eq!((lap.overtaken, lap.undertaken, c.last), (1, 0, 0));
    }

    #[test]
    fn a_pass_pauses_the_truck_for_a_second() {
        let mut c = Convoy::new(1700.0, 0.0, &[50.0], test_speed());
        assert_eq!(run(&mut c, 0.0, 60.0).overtaken, 1);
        // Back in the zone within the pause: neither the entry nor the exit is tested.
        c.pause[0] = PAUSE_S;
        c.in_zone[0] = false;
        let p = c.update(1.0 / 60.0, 40.0, 0, 1.0, false);
        assert_eq!((p.overtaken, p.undertaken, c.in_zone[0]), (0, 0, false));
    }

    #[test]
    fn a_player_faster_than_the_convoy_passes_every_truck_once_and_is_not_counted_twice() {
        let speed = TruckSpeedConfig { drive: 60.0, slowdown: 0.6, initial: 1.0, per_level: 0.075, max: 1.3, boost: SUDDEN_DEATH_BOOST };
        let mut c = Convoy::new(1700.0, 0.0, &[50.0, 100.0, 150.0], speed);
        let (mut s, mut total) = (0.0f32, 0);
        for _ in 0..60 * 40 {
            s += 40.0 / 60.0;
            total += c.update(1.0 / 60.0, s, total, 1.0, false).overtaken;
        }
        assert_eq!(total, 3);
    }
}
