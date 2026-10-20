//! A Survival (`Nemesis`) event for one human: the components of `survival` and `convoy` in the order of the root update `0x446a30`
//! (Countdown 6, Lives 8, EndGame 9, Nemesis 0x14, Scoring 0x1a), fed by the caller with what the world measures.
use crate::convoy::{Convoy, LevelConfig, Passes, TruckSpeedConfig, MPH};
use crate::setup::Setup;
use crate::survival::{place_of, rider, Countdown, CountdownConfig, CountdownInput, DistanceScore, Lives, LivesConfig, LivesInput, TruckScore};

/// What the world hands to the logic on one frame.
#[derive(Clone, Copy, Debug)]
pub struct Frame {
    pub dt: f32,
    /// Metres raced by the human (the record's distance, `input+0x44`).
    pub distance: f32,
    pub speed_mph: f32,
    /// `cVehicleState` output `+4` (`survival::rider`).
    pub state: u32,
    pub respot_busy: bool,
    pub racing: bool,
}

impl Default for Frame {
    fn default() -> Self {
        Frame { dt: 1.0 / 60.0, distance: 0.0, speed_mph: 0.0, state: rider::ON_TRACK, respot_busy: false, racing: true }
    }
}

#[derive(Clone, Debug)]
pub struct Survival {
    pub countdown: Countdown,
    pub lives: Lives,
    truck_score: TruckScore,
    distance_score: DistanceScore,
    pub level_cfg: LevelConfig,
    pub convoy: Convoy,
    /// Race clock (`root+8`), f32 accumulated each racing frame.
    pub clock: f32,
    /// Output `+0x420` of `cNemesis`: trucks passed, only ever increased.
    pub trucks_passed: i32,
    pub levels_lost: i32,
    wreck_cooldown: f32,
    prev_state: u32,
    /// The score the ranking reads (`cScoreManager+0x10`).
    pub score: f32,
    wait: f32,
    pending: Option<f32>,
    pub finished_at: Option<f32>,
    pub sudden_death_at: Option<f32>,
    /// Trucks paid so far and the points of the last payment (`cScoreTruckOvertake` output `+0x6c`), for the overtake message of the HUD (`0x4c43f0`).
    pub awards: u32,
    pub last_award: i32,
}

const WRECK_LEVEL_COOLDOWN: f32 = 3.0;

impl Survival {
    /// `setup`: `gamelogic/gamemodes/nemesis.params`; `template`: `gamelogic/nemesis/trucktemplate.params`; `starts`: where the convoy begins ahead of the human.
    pub fn new(setup: &Setup, template: &Setup, circuit: f32, human_s: f32, starts: &[f32]) -> Option<Survival> {
        let lives = LivesConfig::from_setup(setup);
        let countdown = CountdownConfig::from_setup(setup);
        if !lives.enabled || !countdown.enabled {
            return None;
        }
        Some(Survival {
            countdown: Countdown::new(countdown),
            lives: Lives::new(lives),
            truck_score: TruckScore::from_setup(setup),
            distance_score: DistanceScore::from_setup(setup),
            level_cfg: LevelConfig::from_template(template),
            convoy: Convoy::new(circuit, human_s, starts, TruckSpeedConfig::from_template(template)),
            clock: 0.0,
            trucks_passed: 0,
            levels_lost: 0,
            wreck_cooldown: 0.0,
            prev_state: rider::ON_TRACK,
            score: 0.0,
            wait: setup.num("Logic/EndGame", "Wait Time Before Ending Game").unwrap_or(-1.0),
            pending: None,
            finished_at: None,
            sudden_death_at: None,
            awards: 0,
            last_award: 0,
        })
    }

    pub fn level(&self) -> i32 {
        self.level_cfg.level(self.trucks_passed, self.levels_lost) as i32
    }

    pub fn over(&self) -> bool {
        self.finished_at.is_some()
    }

    /// Whole points shown on the HUD and stored on the board.
    pub fn points(&self) -> i32 {
        self.score as i32
    }

    /// One logic frame; returns the passes the convoy counted.
    pub fn update(&mut self, f: &Frame) -> Passes {
        if self.over() {
            return Passes::default();
        }
        if f.racing {
            self.clock += f.dt;
        }
        let passes = self.convoy.update(f.dt, f.distance, self.level(), self.level_cfg.speed_scale(f.speed_mph), self.lives.sudden_death);
        let net = passes.overtaken - passes.undertaken;
        let victims: &[(bool, bool)] = &[];
        self.countdown.update(&CountdownInput { dt: f.dt, racing: f.racing, victims: 0, new_overtakes: net, sudden_death: self.lives.sudden_death, barrel_pickup: false, racers: victims });
        let was_sd = self.lives.sudden_death;
        self.lives.update(&LivesInput {
            dt: f.dt,
            clock: self.clock,
            state: f.state,
            previous_state: self.prev_state,
            respot_busy: f.respot_busy,
            finished: false,
            countdown: self.countdown.remaining,
            countdown_previous: self.countdown.previous,
        });
        if self.lives.sudden_death && !was_sd {
            self.sudden_death_at = Some(self.clock);
        }
        self.end_game(f.dt);
        if net > 0 {
            self.trucks_passed += net;
        }
        self.wreck_level_loss(f);
        if let Some((s, whole)) = self.truck_score.update(self.trucks_passed) {
            self.score += s;
            self.awards += 1;
            self.last_award = whole;
        }
        if let Some(s) = self.distance_score.update(f.distance, false) {
            self.score += s;
        }
        self.prev_state = f.state;
        passes
    }

    /// `cEndGame` for the Lives condition with the wait of `0x442590` / `0x442e02`.
    fn end_game(&mut self, dt: f32) {
        if let Some(t) = self.pending {
            let t = t - dt;
            if t < 0.0 {
                self.finished_at = Some(self.clock);
            }
            self.pending = Some(t);
        } else if self.lives.out_of_lives {
            if self.wait > 0.0 {
                self.pending = Some(self.wait);
            } else {
                self.finished_at = Some(self.clock);
            }
        }
    }

    /// `Levels To Lose When Player Wrecked`, once per wreck with a 3 s cooldown **[inf]** (`0x4ecfa0..0x4ecfd9`, the player flags are not named).
    fn wreck_level_loss(&mut self, f: &Frame) {
        if self.wreck_cooldown >= 0.0 {
            self.wreck_cooldown -= f.dt;
        }
        if self.wreck_cooldown < 0.0 && rider::wrecked(f.state) && !rider::wrecked(self.prev_state) {
            self.levels_lost = (self.levels_lost + self.level_cfg.levels_lost_per_wreck).min(self.trucks_passed);
            self.wreck_cooldown += WRECK_LEVEL_COOLDOWN;
        }
    }

    /// The hand-over to `Career::finish_race`: the human among seven generated scores (`PlaceTables::generate`).
    pub fn outcome(&self, generated: &[f32; 8]) -> ss_career::Outcome {
        let place = place_of(self.score, generated);
        let mut others: Vec<usize> = (1..8).collect();
        others.sort_by(|&a, &b| generated[b].total_cmp(&generated[a]));
        let mut order = others;
        order.insert(place, 0);
        let scores = (0..8).map(|r| if r == 0 { self.points() } else { generated[r] as i32 }).collect();
        ss_career::Outcome { order, time: self.finished_at.unwrap_or(self.clock), score: self.points(), stats: [0; 7], scores }
    }

    /// Metres per second of the slowest and fastest truck, for a log line.
    pub fn truck_speeds(&self) -> (f32, f32) {
        let v = self.convoy.trucks.iter().map(|t| t.v);
        (v.clone().fold(f32::MAX, f32::min), v.fold(0.0, f32::max))
    }
}

pub fn mph(v: f32) -> f32 {
    v / MPH
}
