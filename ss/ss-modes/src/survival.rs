//! The Survival (`Nemesis`) game-logic components that need no world (docs/51 section 7): `cCountdown` `0x4454f0`, `cLives` `0x43f6a0`,
//! `cScoreTruckOvertake` `0x823760`, `cScoreDistanceRaced` `0x823460`. Each update is the executable's, replayed in `tests/golden.rs` against
//! `specs/data/modes-golden-*.tsv` (produced by running the original bytes in `tools/vehicle/emu.py`).
use crate::setup::Setup;

/// Initial value of `0xd0b7fc`: the reward of the second flag of the Nemesis-destroyed loop, registered by no tweak.
const SECOND_FLAG_REWARD: f32 = 5.0;
const COUNTDOWN_MAX: f32 = 3600.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TruckAward {
    pub seconds: f32,
    pub reduction: f32,
    pub round_up: u32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct CountdownConfig {
    pub enabled: bool,
    pub initial: f32,
    pub per_victim: Option<f32>,
    pub truck: Option<TruckAward>,
    pub barrel: Option<f32>,
    pub nemesis_destroyed: Option<f32>,
}

impl CountdownConfig {
    pub fn from_setup(s: &Setup) -> CountdownConfig {
        let on = |g: &str| s.flag(&format!("Logic/Countdown/{g}"), "Enabled");
        let n = |g: &str, k: &str| s.num(&format!("Logic/Countdown/{g}"), k).unwrap_or(0.0);
        CountdownConfig {
            enabled: s.flag("Logic/Countdown", "Enabled"),
            initial: s.num("Logic/Countdown", "Initial Countdown").unwrap_or(600.0),
            per_victim: on("Wreck").then(|| n("Wreck", "Time Increase Per Victim")),
            truck: on("Truck Overtake").then(|| TruckAward {
                seconds: n("Truck Overtake", "Time Increase Per Overtake"),
                reduction: n("Truck Overtake", "Percentage Time Award Reduction"),
                round_up: n("Truck Overtake", "Round time up to nearest") as u32,
            }),
            barrel: on("Barrel Pickups").then(|| n("Barrel Pickups", "Reward Amount")),
            nemesis_destroyed: on("Nemesis Destroyed").then(|| n("Nemesis Destroyed", "Reward Amount")),
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct CountdownInput<'a> {
    pub dt: f32,
    /// The race state word `[root+4]+0x10` equals 6 (racing).
    pub racing: bool,
    pub victims: i32,
    /// `record+0x30 - record+0x34` of the player's 0x58-byte race record: trucks passed since the last frame.
    pub new_overtakes: i32,
    /// Output `+0x19` of `cLives`: the sudden death has begun.
    pub sudden_death: bool,
    /// Byte `+0x38` of the player's record.
    pub barrel_pickup: bool,
    /// Per racer: byte `+0x4f8` (Nemesis destroyed) and byte `+0x55a` of the 0x570-byte records.
    pub racers: &'a [(bool, bool)],
}

#[derive(Clone, Debug, PartialEq)]
pub struct Countdown {
    pub cfg: CountdownConfig,
    /// Output `+0xc`.
    pub remaining: f32,
    /// Output `+0x10`.
    pub previous: f32,
    /// Output `+0x14`: seconds the wreck rule added this frame.
    pub wreck_award: f32,
    /// Component `+0x34`.
    pub total_overtakes: i32,
    /// Component `+0x38`: the highest total that has been paid.
    pub highest: i32,
}

/// `cvttss2si` / `_ftol`: out of range or NaN gives `i32::MIN`.
pub fn ftol(x: f32) -> i32 {
    if x.is_nan() || x >= 2_147_483_648.0 || x < -2_147_483_648.0 {
        i32::MIN
    } else {
        x as i32
    }
}

/// `ceil(seconds * reduction^(total-1))` rounded up to a multiple of `round_up` (`0x4455ee..0x44562f`).
pub fn truck_award(a: TruckAward, total: i32) -> i32 {
    let x = (f64::from(a.reduction).powf(f64::from(total - 1)) * f64::from(a.seconds)) as f32;
    let v = ftol(x.ceil());
    match (v as u32).checked_rem(a.round_up) {
        Some(r) if r != 0 => (v as u32 + (a.round_up - r)) as i32,
        _ => v,
    }
}

impl Countdown {
    pub fn new(cfg: CountdownConfig) -> Countdown {
        Countdown { remaining: cfg.initial, previous: 0.0, wreck_award: 0.0, total_overtakes: 0, highest: 0, cfg }
    }

    pub fn update(&mut self, i: &CountdownInput) {
        self.wreck_award = 0.0;
        if !self.cfg.enabled {
            return;
        }
        self.previous = self.remaining;
        if !i.racing {
            return;
        }
        let mut rem = self.remaining - i.dt;
        if let Some(t) = self.cfg.per_victim {
            if i.victims > 0 {
                let add = i.victims as f32 * t;
                rem += add;
                self.wreck_award = add;
            }
        }
        if let Some(a) = self.cfg.truck {
            if !i.sudden_death {
                if i.new_overtakes > 0 {
                    self.total_overtakes += i.new_overtakes;
                }
                let fresh = self.total_overtakes - self.highest;
                if fresh > 0 {
                    rem = truck_award(a, self.total_overtakes) as f32 * fresh as f32 + rem;
                }
                self.highest = self.highest.max(self.total_overtakes);
            }
        }
        if let (Some(r), false, true) = (self.cfg.barrel, i.sudden_death, i.barrel_pickup) {
            rem += r;
        }
        if let (Some(r), false) = (self.cfg.nemesis_destroyed, i.sudden_death) {
            for &(a, b) in i.racers {
                if a {
                    rem += r;
                }
                if b {
                    rem += SECOND_FLAG_REWARD;
                }
            }
        }
        self.remaining = if rem < 0.0 { 0.0 } else if rem > COUNTDOWN_MAX { COUNTDOWN_MAX } else { rem };
    }
}

/// `E_RIDERSTATE_*` of `cVehicleState` (output `+4`): the names come from the log strings at `0xba7468..0xba75d0`; state 2 has none.
pub mod rider {
    pub const ON_TRACK: u32 = 0;
    pub const CRASHING: u32 = 1;
    pub const CRASHED_RACING: u32 = 2;
    pub const PERFORM_RESPOT: u32 = 3;
    pub const HIDING: u32 = 4;
    pub const NO_UPDATE: u32 = 5;

    /// `0x431a20`: states 1, 2 and 3.
    pub fn wrecked(s: u32) -> bool {
        matches!(s, 1..=3)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct LivesConfig {
    pub enabled: bool,
    pub starting: i32,
    pub idle_while_countdown_runs: bool,
    pub max_sudden_death: f32,
    pub damage_critical_message: bool,
    pub dnf_when_out: bool,
}

impl LivesConfig {
    pub fn from_setup(s: &Setup) -> LivesConfig {
        LivesConfig {
            enabled: s.flag("Logic/Lives", "Enabled"),
            starting: s.num("Logic/Lives", "Starting Number of Lives").unwrap_or(3.0) as i32,
            idle_while_countdown_runs: s.flag("Logic/Lives/Sudden Death", "Disable Component When Countdown Time Left"),
            max_sudden_death: s.num("Logic/Lives/Sudden Death", "Maximum Sudden Death Duration").unwrap_or(-1.0),
            damage_critical_message: s.flag("Logic/Lives", "Show Damage Critical Message"),
            dnf_when_out: s.flag("Logic/Lives", "Show DNF If Out Of Lives"),
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct LivesInput {
    pub dt: f32,
    /// Race clock `[root+4]+8`.
    pub clock: f32,
    pub state: u32,
    pub previous_state: u32,
    /// Output `+0xe` of `cRespot`.
    pub respot_busy: bool,
    /// Output `+8` of `cEndGame`.
    pub finished: bool,
    pub countdown: f32,
    pub countdown_previous: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Lives {
    pub cfg: LivesConfig,
    pub lives: i32,
    /// Output `+6`: no life left (never cleared).
    pub out_of_lives: bool,
    /// Output `+5`.
    pub disqualified: bool,
    /// Output `+0x18`.
    pub gated: bool,
    /// Output `+0x19`: the countdown has reached zero, sudden death.
    pub sudden_death: bool,
    /// Output `+0x1a`: true on the frame sudden death begins.
    pub sudden_death_begins: bool,
    /// Output `+0x20`.
    pub critical: bool,
    pub sudden_timer: f32,
}

impl Lives {
    pub fn new(cfg: LivesConfig) -> Lives {
        Lives { lives: cfg.starting, cfg, out_of_lives: false, disqualified: false, gated: false, sudden_death: false, sudden_death_begins: false, critical: false, sudden_timer: 0.0 }
    }

    pub fn update(&mut self, i: &LivesInput) {
        self.sudden_death_begins = false;
        self.critical = false;
        self.disqualified = false;
        if !self.cfg.enabled || i.finished {
            return;
        }
        if self.cfg.idle_while_countdown_runs {
            self.gated = true;
            if i.countdown <= 0.0 && i.countdown_previous > 0.0 {
                self.sudden_death = true;
                self.sudden_death_begins = true;
            }
            if i.countdown > 0.0 {
                return;
            }
            if self.cfg.max_sudden_death > 0.0 {
                self.sudden_timer -= i.dt;
                if self.sudden_timer < 0.0 {
                    self.lives = 0;
                }
            }
        }
        if i.clock > 1.0 && rider::wrecked(i.state) && !rider::wrecked(i.previous_state) && !i.respot_busy {
            self.lives -= 1;
        }
        if self.cfg.damage_critical_message && self.lives == 1 && i.state == rider::PERFORM_RESPOT {
            self.critical = true;
        }
        if self.lives <= 0 {
            self.out_of_lives = true;
            self.disqualified = self.cfg.dnf_when_out;
        }
    }
}

/// `cScoreTruckOvertake::Update` `0x823760`: the score of the trucks passed since the last call, or `None`.
#[derive(Clone, Debug, PartialEq)]
pub struct TruckScore {
    pub enabled: bool,
    pub base: f32,
    pub per_overtake: f32,
    pub counted: i32,
}

impl TruckScore {
    pub fn from_setup(s: &Setup) -> TruckScore {
        let g = "Scoring/TrucksOvertaken";
        TruckScore { enabled: s.flag(g, "Enabled (Score)"), base: s.num(g, "Base Value").unwrap_or(0.0), per_overtake: s.num(g, "Per Overtake Increase (multiple of base value)").unwrap_or(0.0), counted: 0 }
    }

    /// `(score, whole points stored in the input at +0x6c)` when `total` trucks have now been passed.
    pub fn update(&mut self, total: i32) -> Option<(f32, i32)> {
        if !self.enabled || total <= self.counted {
            return None;
        }
        let fresh = total - self.counted;
        self.counted = total;
        let mult = (total - 1) as f32 * self.per_overtake + 1.0;
        let score = self.base * fresh as f32 * mult;
        Some((score, ftol(score)))
    }
}

/// `cScoreDistanceRaced::Update` `0x823460`.
#[derive(Clone, Debug, PartialEq)]
pub struct DistanceScore {
    pub enabled: bool,
    pub earn: f32,
    pub every_m: f32,
    pub counted: f32,
}

impl DistanceScore {
    pub fn from_setup(s: &Setup) -> DistanceScore {
        let g = "Scoring/DistanceRaced";
        DistanceScore { enabled: s.flag(g, "Enabled (Score)"), earn: s.num(g, "Earn X Score").unwrap_or(0.0), every_m: s.num(g, "Every Y Meters").unwrap_or(0.0), counted: 0.0 }
    }

    pub fn update(&mut self, distance: f32, disabled: bool) -> Option<f32> {
        if !self.enabled || disabled {
            return None;
        }
        let d = distance - self.counted;
        if !(d > self.every_m) {
            return None;
        }
        let n = ftol(d / self.every_m) as f32;
        let score = self.earn * n;
        self.counted += self.every_m * n;
        Some(score)
    }
}

/// The two score tables of the track overlay (`DCB/Survival/Scores1` and `Scores2`) and the randomness (`0x78d910`).
#[derive(Clone, Debug, PartialEq)]
pub struct PlaceTables {
    pub scores: [[f32; 8]; 2],
    pub episode2: i32,
    pub randomness: f32,
}

impl PlaceTables {
    /// `overlay` is the parsed `racesetupoverlay_<sub>.params` of a `nem_*` track; `None` when it has no Survival tables.
    pub fn from_overlay(o: &Setup) -> Option<PlaceTables> {
        let table = |g: &str| -> Option<[f32; 8]> {
            let mut t = [0.0; 8];
            for (i, v) in t.iter_mut().enumerate() {
                *v = o.num(&format!("RaceSetupOverlay/{g}"), &format!("{:03};Survival Score for player {}", i + 1, i + 1))?;
            }
            Some(t)
        };
        Some(PlaceTables {
            scores: [table("DCB/Survival/Scores1")?, table("DCB/Survival/Scores2")?],
            episode2: o.num("RaceSetupOverlay/DCB/Survival/Scores2", "000;Episode where this scores apply")? as i32,
            randomness: o.num("RaceSetupOverlay/DCB/Survival", "000;Survival max randomness (in points)")?,
        })
    }

    /// `0x78d290`: entry 0 is the human's slot; the others are the table of the episode plus `rng() * randomness`, cut to hundreds.
    /// Scores1 serves every episode but the one of Scores2.
    pub fn generate(&self, episode: i32, mut rng: impl FnMut() -> f32) -> [f32; 8] {
        let table = &self.scores[usize::from(episode == self.episode2)];
        let mut out = [0.0; 8];
        for i in 1..8 {
            let n = ftol(rng() * self.randomness + table[i]);
            out[i] = ((n / 100) * 100) as f32;
        }
        out
    }
}

/// 0-based place of a human with `score` among the generated scores (entry 0 ignored): the number of generated scores strictly above it.
/// A tie goes to the human **[?]**: the order of `0x79c9a0` was not read.
pub fn place_of(score: f32, generated: &[f32; 8]) -> usize {
    generated[1..].iter().filter(|&&g| g > score).count()
}
