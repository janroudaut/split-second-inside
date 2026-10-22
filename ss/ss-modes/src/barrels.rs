//! The barrels of a Survival truck (docs/51 section 6.20): the five pools of `cNemesisThrowDebrisComponent`, the `Sequential` release mechanic `0x500bf0`, the launch
//! velocity `0x503290`, the barrel's clock `0x502cc0` and the trigger that starts a throw (`0x4f1aa0`, target tests `0x4ee0a0` / `0x4eddb0`). Time and the random
//! generator are injected; nothing here touches a world.
use crate::convoy::Pool;
use crate::setup::Setup;

pub const POOLS: usize = 5;
const POOL_NAMES: [&str; POOLS] = ["1. AoE Pool", "2. Death Pool", "3. Sudden Death - AoE Pool", "4. Sudden Death - Death Pool", "5. Missile"];
const GROUP: &str = "GameLogic/Nemesis/TruckTemplate/cNemesisThrowDebrisComponent";

/// A pool: its counts (`0x503040`, `0x502bc0`), its launch (`0x503290`) and its barrel (`0x502cc0`, `0x502ed0`). Offsets are those of the registrar `0x504670`.
#[derive(Clone, Debug, PartialEq)]
pub struct PoolSpec {
    pub count: Pool,
    /// `+0x24`, `+0x28`, `+0x2c`: speed along the truck's axis when the target is close / far, and the distance at which it is far.
    pub speed_close: f32,
    pub speed_far: f32,
    pub how_far: f32,
    /// `+0x40`: random angular velocity.
    pub spin: bool,
    /// `+0x1c`, `+0x20`, `+0x30`: yaw range of the fan, absolute pitch, speed of the fan.
    pub yaw: f32,
    pub pitch: f32,
    pub spread: f32,
    /// `+0x34`, `+0x38`, `+0x3c`.
    pub detonation: f32,
    pub variance: f32,
    pub stay_alive: f32,
    /// `[cfg+1]` and `[cfg+2]`.
    pub instant_kill: bool,
    pub sudden_death: bool,
    pub model: String,
}

impl PoolSpec {
    fn from_template(t: &Setup, name: &str) -> PoolSpec {
        let g = format!("{GROUP}/{name}");
        let n = |sub: &str, k: &str| t.num(&format!("{g}/{sub}"), k).unwrap_or(0.0);
        let own = |k: &str| t.num(&g, k).unwrap_or(0.0);
        let flag = |k: &str| t.flag(&g, k);
        PoolSpec {
            count: Pool::from_template(t, name),
            speed_close: n("Release Velocity", "Debris initial velocity when close"),
            speed_far: n("Release Velocity", "Debris initial velocity when far away"),
            how_far: n("Release Velocity", "How far is far away"),
            spin: t.flag(&format!("{g}/Release Velocity"), "Randomise Angular Velocity"),
            yaw: n("Spread", "Yaw Angle Range"),
            pitch: n("Spread", "Absolute Pitch Angle"),
            spread: n("Spread", "Spread Multiplier"),
            detonation: own("Detonation Time"),
            variance: own("Detonation Time Variance"),
            stay_alive: own("Barrel stay alive time after hit"),
            instant_kill: flag("Instant Kill on Contact"),
            sudden_death: flag("Sudden Death Pool"),
            model: t.get(&g, "Model name").unwrap_or("").to_ascii_lowercase(),
        }
    }
}

/// `ReleaseMechanicSequential` (`[mech+0x1c]`: wait, per level, minimum, distance) and the other keys the truck reads.
#[derive(Clone, Debug, PartialEq)]
pub struct Config {
    pub pools: [PoolSpec; POOLS],
    pub switch_wait: f32,
    pub switch_per_level: f32,
    pub switch_min: f32,
    pub min_distance: f32,
    /// `Barrel Release/Dropping Position`, in the truck frame.
    pub drop: [f32; 3],
    pub target: TargetConfig,
    /// `Auto Trigger`: `Check timer`, `Decrease per level`, `Minimum` (`[state+0x234..0x23c]`); `Min Time Before Triggerable` (`+0x248`).
    pub check: f32,
    pub check_per_level: f32,
    pub check_min: f32,
    pub min_time: f32,
}

/// `cNemesisTargetPlayerComponent`: which human the truck attacks. `Target players only in front, behind or anywhere` is `Backward Progress` in the template
/// (mode 3 of `0x4ee0a0`: the human is behind the truck along the circuit).
#[derive(Clone, Debug, PartialEq)]
pub struct TargetConfig {
    pub range: f32,
    pub range_sudden_death: f32,
    pub min_range: f32,
    pub zone: Option<(f32, f32)>,
}

impl Config {
    pub fn from_template(t: &Setup) -> Option<Config> {
        let g = GROUP;
        let seq = format!("{g}/Release Mechanics/ReleaseMechanicSequential");
        let drop = format!("{g}/Barrel Release/Dropping Position");
        let trig = "GameLogic/Nemesis/TruckTemplate/cNemesisTriggerableComponent";
        let tgt = "GameLogic/Nemesis/TruckTemplate/cNemesisTargetPlayerComponent";
        let n = |grp: &str, k: &str| t.num(grp, k);
        if t.get(&format!("{g}/Release Mechanics"), "Active Release Mechanic") != Some("Sequential") {
            return None;
        }
        let zone_group = format!("{tgt}/No Target Zone");
        Some(Config {
            pools: std::array::from_fn(|i| PoolSpec::from_template(t, POOL_NAMES[i])),
            switch_wait: n(&seq, "Wait Time for Pool Switching")?,
            switch_per_level: n(&seq, "Wait Time for Pool Switching - Per Level Decrease")?,
            switch_min: n(&seq, "Wait Time for Pool Switching - Minimum")?,
            min_distance: n(&seq, "Minimum Distance Between Releases")?,
            drop: [n(&drop, "X Offset")?, n(&drop, "Y Offset")?, n(&drop, "Z Offset")?],
            target: TargetConfig {
                range: n(tgt, "Target maximum range")?,
                range_sudden_death: n(tgt, "Target maximum range SUDDEN DEATH")?,
                min_range: n(tgt, "Target minimum range")?,
                zone: t.flag(&zone_group, "Enabled").then(|| (t.num(&zone_group, "Minimum Distance").unwrap_or(0.0), t.num(&zone_group, "Maximum Distance").unwrap_or(0.0))),
            },
            check: n(&format!("{trig}/Auto Trigger"), "Check timer")?,
            check_per_level: n(&format!("{trig}/Auto Trigger"), "Decrease per level")?,
            check_min: n(&format!("{trig}/Auto Trigger"), "Minimum")?,
            min_time: n(&format!("{trig}/Minimum Time"), "Min Time Before Triggerable")?,
        })
    }
}

/// The progress branch of `0x4ee0a0` (modes 2 and 3 of `Target players only in front, behind or anywhere`; 4 is always valid, 0 and 1 are the geometric tests, not ported):
/// `p` is the wrapped progress difference between the truck and the human as a fraction of the circuit (`0x4edb10`), `len` the circuit length. Mode 3 takes the humans behind
/// the truck (`0 <= p < 0.5`), mode 2 the others; the distance `|p| x len` must lie in `[min, max]`.
pub fn target_in_range(mode: u32, p: f32, len: f32, min: f32, max: f32) -> bool {
    if mode == 4 {
        return true;
    }
    if !(mode == 2 || mode == 3) {
        return false;
    }
    let ahead = p >= 0.0 && 0.5 > p;
    if ahead && mode == 2 || !ahead && mode == 3 {
        return false;
    }
    let d = (p * len).abs();
    !(min > d || d > max)
}

/// What the truck component knows on one frame.
#[derive(Clone, Copy, Debug)]
pub struct ThrowIn {
    pub dt: f32,
    pub level: i32,
    pub sudden_death: bool,
    /// A level gained since sudden death began (`0x502970`).
    pub gained_since_sudden_death: bool,
    /// Metres the truck is ahead of the human along the circuit (negative: behind), `None` without a human.
    pub gap_m: Option<f32>,
    /// The human is wrecked or being respotted: the trigger clock restarts.
    pub human_down: bool,
    pub truck_pos: [f32; 3],
    /// Euclidean distance from the truck to the human.
    pub distance: f32,
}

/// One barrel to throw: `pool`, its rank `k` among the `n` of this wave.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Release {
    pub pool: usize,
    pub k: i32,
    pub n: i32,
}

/// The throw component of one truck.
#[derive(Clone, Debug, PartialEq)]
pub struct Thrower {
    /// `[truck+0x64]`: seconds to the next trigger.
    pub timer: f32,
    pub triggered: bool,
    thrown: [i32; POOLS],
    /// `[pool+0x2dc]`: seconds since the pool's last release.
    clock: [f32; POOLS],
    /// `[mech+0x20]` and `[mech+0x18]` (-1 at construction, `0x500ba4`).
    wait: f32,
    last_pool: i32,
    last_pos: [f32; 3],
}

impl Thrower {
    pub fn new(cfg: &Config) -> Thrower {
        Thrower { timer: cfg.min_time, triggered: false, thrown: [0; POOLS], clock: [0.0; POOLS], wait: 0.0, last_pool: -1, last_pos: [0.0; 3] }
    }

    /// `0x4ee0a0` mode 3 (`Backward Progress`) and `0x4eddb0`: the human is behind the truck by `min_range..=range` metres and outside the no-target zone.
    pub fn valid_target(cfg: &Config, gap_m: f32, sudden_death: bool) -> bool {
        let t = &cfg.target;
        let range = if sudden_death { t.range_sudden_death } else { t.range };
        gap_m >= 0.0 && t.min_range <= gap_m && gap_m <= range && !t.zone.is_some_and(|(lo, hi)| gap_m > lo && gap_m < hi)
    }

    fn pool_level(i: &ThrowIn) -> i32 {
        Pool::pool_level(i.level, i32::from(i.gained_since_sudden_death), i.sudden_death)
    }

    fn exhausted(&self, cfg: &Config, p: usize, i: &ThrowIn) -> bool {
        cfg.pools[p].count.exhausted(self.thrown[p], Self::pool_level(i))
    }

    fn ready(&self, cfg: &Config, p: usize, i: &ThrowIn) -> bool {
        cfg.pools[p].count.ready(self.clock[p], Self::pool_level(i), i.sudden_death)
    }

    /// One frame of the throw component: the trigger (`0x4f1aa0`) while idle, the mechanic `0x500bf0` while triggered. Returns the barrel to release this frame.
    pub fn step(&mut self, cfg: &Config, i: &ThrowIn) -> Option<Release> {
        for c in &mut self.clock {
            *c += i.dt;
        }
        if !self.triggered {
            if i.human_down {
                self.timer = cfg.min_time;
                return None;
            }
            self.timer -= i.dt;
            if self.timer <= 0.0 && i.gap_m.is_some_and(|g| Self::valid_target(cfg, g, i.sudden_death)) {
                self.triggered = true;
                self.timer = (cfg.check - i.level as f32 * cfg.check_per_level).max(cfg.check_min);
            }
            return None;
        }
        if self.wait > 0.0 {
            self.wait -= i.dt;
            return None;
        }
        let Some(p) = (0..POOLS).find(|&p| cfg.pools[p].sudden_death == i.sudden_death && !self.exhausted(cfg, p, i)) else {
            self.triggered = false;
            self.thrown = [0; POOLS];
            self.clock = [0.0; POOLS];
            self.last_pool = -1;
            return None;
        };
        if !self.ready(cfg, p, i) {
            return None;
        }
        if p as i32 != self.last_pool {
            self.wait = (cfg.switch_wait - i.level as f32 * cfg.switch_per_level).max(cfg.switch_min);
            self.last_pool = p as i32;
            return None;
        }
        let d = (0..3).map(|a| (self.last_pos[a] - i.truck_pos[a]).powi(2)).sum::<f32>().sqrt();
        if cfg.min_distance > d {
            return None;
        }
        self.last_pos = i.truck_pos;
        let r = Release { pool: p, k: self.thrown[p], n: cfg.pools[p].count.number_to_throw(Self::pool_level(i)) };
        self.thrown[p] += 1;
        self.clock[p] = 0.0;
        Some(r)
    }
}

/// Launch of one barrel (`0x503290`, `0x502ed0`): the world velocity and angular velocity, and the detonation clock. `forward` is the truck's unit z axis, `distance` the
/// distance to the nearest human, `rand(x)` the engine generator `0x576540` (a float in `[0, x)`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Launch {
    pub velocity: [f32; 3],
    pub spin: [f32; 3],
    /// Seconds to the explosion, `Detonation Time + rand(variance)`; `None` when the pool's time is 0.
    pub fuse: Option<f32>,
}

/// Direction `to_target` is the unit vector from the human to the truck (`B - A` of `0x503a48..0x503a6a` **[inf]**: the release speeds are negative, the barrels go back along the road).
pub fn launch(spec: &PoolSpec, r: Release, forward: [f32; 3], to_truck: [f32; 3], distance: f32, rand: &mut dyn FnMut(f32) -> f32) -> Launch {
    let (c, s) = {
        let a = ((r.k + 1) as f32 / (r.n + 2) as f32 + r.k as f32 / (r.n + 2) as f32) * 0.5 - 0.5;
        let a = a * spec.yaw;
        (a.cos(), a.sin())
    };
    // The fan: the forward axis turned about the up axis, then by the absolute pitch about the lateral axis (0 in every pool).
    let fan = [forward[0] * c + forward[2] * s, forward[1], -forward[0] * s + forward[2] * c];
    let (cp, sp) = (spec.pitch.cos(), spec.pitch.sin());
    let fan = [fan[0] * cp, fan[1] * cp + sp, fan[2] * cp];
    let t = if spec.how_far > 0.0 { (distance / spec.how_far).clamp(0.0, 1.0) } else { 1.0 };
    let speed = (1.0 - t) * spec.speed_close + spec.speed_far * t;
    let velocity = std::array::from_fn(|a| fan[a] * spec.spread + to_truck[a] * speed);
    let spin = if spec.spin { std::array::from_fn(|_| rand(2.0 * SPIN) - SPIN) } else { [1.0; 3] };
    let fuse = (spec.detonation != 0.0).then(|| (spec.detonation + rand(spec.variance)).max(0.0));
    Launch { velocity, spin, fuse }
}

/// `0xbc17a8`: bound of the random angular velocity **[inf]** (`0x5765a0` is not replayed).
const SPIN: f32 = 5.0;

/// A barrel in flight (`0x502cc0`): the fuse runs down; a touch cuts it to the stay-alive time once.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Barrel {
    pub pool: usize,
    pub fuse: f32,
    pub touched: bool,
}

impl Barrel {
    pub fn new(pool: usize, fuse: Option<f32>) -> Barrel {
        Barrel { pool, fuse: fuse.unwrap_or(f32::INFINITY), touched: false }
    }

    pub fn touch(&mut self, spec: &PoolSpec) {
        if !self.touched {
            self.touched = true;
            self.fuse = spec.stay_alive;
        }
    }

    /// True when the barrel explodes this frame.
    pub fn step(&mut self, dt: f32) -> bool {
        self.fuse -= dt;
        self.fuse <= 0.0
    }
}

/// The area of effect of an explosion (the `AreaOfEffect` of `nemesis_bluebarrel_explosion_t.xml` and `nemesis_redbarrel_explosion_t.xml`): the sphere scale, the part of
/// it that wrecks a car and the scale of the handling impulse.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Blast {
    pub radius: f32,
    pub crash_proportion: f32,
    pub impulse_scale: f32,
}

pub const BLUE: Blast = Blast { radius: 8.0, crash_proportion: 0.0, impulse_scale: 1.0 };
pub const RED: Blast = Blast { radius: 11.137_499, crash_proportion: 0.5, impulse_scale: 0.2 };

/// `AreaOfEffects/GlobalParameters`: `Standard Velocity`, `Standard Min force proportion`.
pub const STANDARD_VELOCITY: f32 = 20.0;
pub const MIN_FORCE: f32 = 0.2;

impl Blast {
    pub fn of(spec: &PoolSpec) -> Blast {
        if spec.instant_kill { RED } else { BLUE }
    }

    /// The car at `d` metres wrecks.
    pub fn crashes(&self, d: f32) -> bool {
        self.crash_proportion > 0.0 && d <= self.radius * self.crash_proportion
    }

    /// Speed the handling impulse asks of a car at `d` metres (0 outside the sphere) **[inf]**: the falloff is linear down to the minimum proportion.
    pub fn push(&self, d: f32) -> f32 {
        if d > self.radius {
            return 0.0;
        }
        STANDARD_VELOCITY * self.impulse_scale * (1.0 - d / self.radius).max(MIN_FORCE)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_touch_cuts_the_fuse_once_and_the_blasts_wreck_only_the_red_one() {
        let spec = PoolSpec { count: Pool { initial_amount: 0, increase_per_level: 0.0, maximum: 0, fire_initial: 0.3, fire_decrease_per_level: 0.0, fire_minimum: 0.3 }, speed_close: 0.0, speed_far: 0.0, how_far: 1.0, spin: false, yaw: 0.0, pitch: 0.0, spread: 0.0, detonation: 6.0, variance: 0.0, stay_alive: 0.07, instant_kill: true, sudden_death: false, model: String::new() };
        let mut b = Barrel::new(1, Some(6.0));
        b.touch(&spec);
        b.touch(&spec);
        assert!(!b.step(0.05) && b.step(0.05), "0.07 s after a touch");
        assert!(RED.crashes(5.0) && !RED.crashes(6.0) && !BLUE.crashes(0.0));
        assert!(BLUE.push(0.0) > BLUE.push(7.0) && BLUE.push(9.0) == 0.0);
        assert_eq!(Blast::of(&spec), RED);
    }
}
