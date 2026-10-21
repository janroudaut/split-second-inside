//! Air Strike (`HelicopterSurvival`) and Air Revenge (`HelicopterRevenge`), docs/51 section 7: the helicopter's damage and destruction
//! (`cNemesisPlayerTriggerableComponent` `0x4e7310`), the destroyed-helicopter score (`cScoreNemesisDestroyed` `0x823580`), the seven generated results
//! (`0x78d530`, `0x78d3b0`), the helicopter's state names and a session that wires them to the lives and the end of the race. Time is injected.
use crate::setup::Setup;
use crate::survival::{ftol, rider, Lives, LivesConfig, LivesInput};
use crate::timetrial::{self, Curve};

/// `cScoreNemesisDestroyed::Update` `0x823580`, on `Scoring/HelicopterDestroyed`.
#[derive(Clone, Debug, PartialEq)]
pub struct DestroyedScore {
    pub enabled: bool,
    pub high: f32,
    pub low: f32,
    pub timer: f32,
    pub per_death: f32,
    pub damaged: f32,
    /// Helicopters already paid (`+0x2c`).
    pub counted: i32,
    /// Seconds since the first hit on the current helicopter (`+0x30`).
    pub t: f32,
    pub active: bool,
    pub damaged_paid: bool,
}

/// What one call hands back: the whole points stored in the output (`+0x70`), the scores added to the manager, and the begin / end events of the score.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ScoreFrame {
    pub running: i32,
    pub added: Vec<f32>,
    pub begin: bool,
    pub end: bool,
}

impl DestroyedScore {
    pub fn from_setup(s: &Setup) -> DestroyedScore {
        let g = "Scoring/HelicopterDestroyed";
        DestroyedScore {
            enabled: s.flag(g, "Enabled (Score)"),
            high: s.num(g, "Base Value (High)").unwrap_or(0.0),
            low: s.num(g, "Base Value (Low)").unwrap_or(0.0),
            timer: s.num(g, "High to Low timer").unwrap_or(0.0),
            per_death: s.num(g, "Per Death Increase (multiple of base value)").unwrap_or(0.0),
            damaged: s.num(g, "Base Value for Damaged").unwrap_or(0.0),
            counted: 0,
            t: 0.0,
            active: false,
            damaged_paid: false,
        }
    }

    /// `total`: helicopters destroyed so far (input `+0x3c`); `hit`: the helicopter was hit this frame (`+0x40`). Every step is rounded to f32, the way the
    /// interpreter's x87 does (1,500 rows).
    pub fn update(&mut self, dt: f32, total: i32, hit: bool) -> ScoreFrame {
        let mut o = ScoreFrame::default();
        if !self.enabled {
            return o;
        }
        let kill = total > self.counted;
        let mut v = 0.0f32;
        if self.active {
            self.t += dt;
            let n = if kill { total - 1 } else { total };
            let m = self.per_death * n as f32 + 1.0;
            let mut f = self.t / self.timer;
            if f < 0.0 {
                f = 0.0;
            } else if f > 1.0 {
                f = 1.0;
            }
            v = (self.low * f + self.high * (1.0 - f)) * m;
            o.running = ftol(v);
        }
        if hit {
            o.begin = true;
            let first = !self.damaged_paid;
            self.active = true;
            if first {
                o.added.push(self.damaged);
            }
            self.damaged_paid = true;
        }
        if kill {
            self.counted += 1;
            o.added.push(v);
            o.end = true;
            self.t = 0.0;
            self.damaged_paid = false;
            self.active = false;
        }
        o
    }
}

/// `cNemesisPlayerTriggerableComponent` with the keys of `gamelogic/nemesis/helicopter{survival,revenge}.params`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DamageConfig {
    pub life: i32,
    pub level_one: i32,
    pub level_two: i32,
    /// `IsDestroyable`: only gates the health fraction written for the HUD (`0x4e7558`); the destroy path runs at `damage >= life` either way.
    pub health_shown: bool,
}

impl DamageConfig {
    pub fn from_template(s: &Setup) -> DamageConfig {
        let g = "GameLogic/Nemesis/HelicopterRevenge/cNemesisPlayerTriggerableComponent";
        let g = if s.get(g, "HelicopterLife").is_some() { g } else { "GameLogic/Nemesis/HelicopterSurvival/cNemesisPlayerTriggerableComponent" };
        DamageConfig {
            life: s.num(g, "HelicopterLife").unwrap_or(16.0) as i32,
            level_one: s.num(g, "DamageForLevelOnePowerplay").unwrap_or(1.0) as i32,
            level_two: s.num(g, "DamageForLevelTwoPowerplay").unwrap_or(4.0) as i32,
            health_shown: s.flag(g, "IsDestroyable"),
        }
    }
}

/// What the component leaves for the world on one frame (`0x4e7310`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DamageFrame {
    /// The frame of the destruction: the record flags `+0x4f8` and `+0x546` of the owner are set for this frame only.
    pub just_destroyed: bool,
    /// `1 - damage / life` clamped to `[0, 1]`, or -1 when `IsDestroyable` is off (record `+0x828`).
    pub health: f32,
    /// `(damage - 1) / 4`, -1 without damage (record `+0x590`).
    pub stage: i32,
    /// The byte copied to the manager (`+0x855c`) and from there to the Nemesis input `+0x10` that `End Condition Nemesis Destroyed` reads.
    pub destroyed: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Damage {
    pub cfg: DamageConfig,
    pub damage: i32,
    done: bool,
    flag: bool,
    level_two: bool,
    level_two_paid: bool,
}

impl Damage {
    pub fn new(cfg: DamageConfig) -> Damage {
        Damage { cfg, damage: 0, done: false, flag: false, level_two: false, level_two_paid: false }
    }

    /// A powerplay of the player starts: level 1 or higher (`0x4e7440..0x4e747a`: `+0x49` is set for any level but 1 **[inf]**) and the once-per-cycle flag resets.
    pub fn powerplay_starts(&mut self, level: u32) {
        self.level_two = level != 1;
        self.level_two_paid = false;
    }

    /// A powerplay hits the helicopter (`0x4e7140`, `0x4e72a1..0x4e72c8`): the level-1 damage, or the level-2 damage once per cycle.
    pub fn hit(&mut self) {
        if !self.level_two {
            self.damage += self.cfg.level_one;
        } else if !self.level_two_paid {
            self.level_two_paid = true;
            self.damage += self.cfg.level_two;
        }
    }

    /// Test hook: the `+0x48` (destroy path already run) and `+0x35` (destroyed byte) flags.
    pub fn set_state(&mut self, done: bool, flag: bool) {
        self.done = done;
        self.flag = flag;
    }

    pub fn destroyed(&self) -> bool {
        self.flag
    }

    /// The tail of the update: destroy test, health fraction, damage stage, destroyed byte (`0x4e7522..0x4e76fa`, 1,200 golden rows).
    pub fn frame(&mut self) -> DamageFrame {
        let mut just = false;
        if self.damage >= self.cfg.life {
            if !self.done {
                self.flag = true;
                just = true;
                self.done = true;
            }
        }
        let health = if self.cfg.health_shown {
            let x = 1.0 - self.damage as f32 / self.cfg.life as f32;
            if x < 0.0 {
                0.0
            } else if x > 1.0 {
                1.0
            } else {
                x
            }
        } else {
            -1.0
        };
        let stage = if self.damage == 0 { -1 } else { (self.damage - 1) / 4 };
        DamageFrame { just_destroyed: just, health, stage, destroyed: self.flag }
    }
}

/// The helicopter AI states (`SetState` `0x4e8740`, names from the switch at `0x4e7a20`); 1 and 7 have no name in the exe.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Disabled = 0,
    Intro = 1,
    Triggerable = 2,
    FindingRaceLeader = 3,
    BombingRaceLeader = 4,
    TravellingOnHelicopterOnlySpline = 5,
    WaitingForPlayerAtLink = 6,
    State7 = 7,
    FlyAway = 8,
}

/// Seconds `FlyAway` lasts before `Disabled` (`0x4ea697`).
pub const FLY_AWAY_S: f32 = 2.0;

/// The predicates the world evaluates for the transitions (single reading of `0x4e7b70` / `0x4ea480`, **[inf]**): the code of each is on the AI link graph.
#[derive(Clone, Copy, Debug, Default)]
pub struct Inputs {
    pub dt: f32,
    pub trigger: bool,
    pub has_link: bool,
    pub shares_target_link: bool,
    /// `0x4e7ee0` holds (the helicopter's route and the target's differ and meet).
    pub leave: bool,
    /// `0x4e7f60` holds.
    pub resume: bool,
    /// `0x4e82b0`: a helicopter-only link was found.
    pub only_link: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct Machine {
    pub state: State,
    previous: State,
    timer: f32,
}

impl Machine {
    pub fn new() -> Machine {
        Machine { state: State::Disabled, previous: State::Disabled, timer: 0.0 }
    }

    /// Puts the machine in `s` the way the entry points (not decoded for 2, 6, 8) do.
    pub fn enter(&mut self, s: State) {
        self.set(s);
    }

    pub fn set_state_for_test(&mut self, s: State) {
        self.set(s);
    }

    fn set(&mut self, s: State) {
        self.previous = self.state;
        self.state = s;
        self.timer = 0.0;
    }

    pub fn step(&mut self, i: &Inputs) -> State {
        self.timer += i.dt;
        match self.state {
            State::Intro if i.trigger || !i.has_link => self.set(State::BombingRaceLeader),
            State::FindingRaceLeader if i.shares_target_link => self.set(State::BombingRaceLeader),
            State::BombingRaceLeader if i.leave => self.set(State::State7),
            State::TravellingOnHelicopterOnlySpline | State::WaitingForPlayerAtLink if i.resume => {
                let back = self.previous;
                self.set(back);
            }
            State::FlyAway if self.timer >= FLY_AWAY_S => self.set(State::Disabled),
            _ => {}
        }
        if i.only_link && !matches!(self.state, State::TravellingOnHelicopterOnlySpline | State::FlyAway) {
            self.set(State::TravellingOnHelicopterOnlySpline);
        }
        self.state
    }
}

impl Default for Machine {
    fn default() -> Self {
        Machine::new()
    }
}

/// The overlay keys of the two modes' results.
fn group(g: &str) -> String {
    format!("RaceSetupOverlay/DCB/{g}")
}

/// `0x78d3b0`: the eight times of an Air Revenge event, the Time Trial generator (`timetrial::ai_times`) with the curve `Air Revenge  times vs DCB` (two spaces),
/// the time to beat and the randomness of the `AirRevenge` group. `skill` = the player's DCB plus the episode modifier.
pub fn revenge_times(overlay: &Setup, skill: f32, rand: &mut dyn FnMut() -> f32) -> Option<[f32; 8]> {
    let g = group("AirRevenge");
    let k = "000;Air Revenge  times vs DCB";
    let samples = overlay.list(&g, k);
    if samples.len() < 2 {
        return None;
    }
    let curve = Curve { samples, abscissa_max: overlay.num(&g, &format!("{k}_AbscissaMax")).unwrap_or(1.0), ordinate_scale: overlay.num(&g, &format!("{k}_OrdinateScale")).unwrap_or(1.0) };
    let ttb = overlay.num(&g, "002;Air Revenge Time to beat in Season Mode (in seconds)")?;
    let randomness = overlay.num(&g, "001;Air Revenge max randomness (in seconds)")?;
    Some(timetrial::ai_times(ttb, curve.eval(skill), randomness, rand))
}

/// `0x78d530`: the seven other scores of an Air Strike event: `ftol(rand x randomness + table[k]) / 10 x 10`, `table` = the scores of players 1..=8 of `DCB/AirStrike`
/// (the code reads players 2..=8 for entries 1..=7); entry 0 is the human's slot.
#[derive(Clone, Debug, PartialEq)]
pub struct StrikeTable {
    pub scores: [f32; 8],
    pub randomness: f32,
}

impl StrikeTable {
    pub fn from_overlay(o: &Setup) -> Option<StrikeTable> {
        let g = group("AirStrike");
        let mut scores = [0.0; 8];
        for (i, v) in scores.iter_mut().enumerate() {
            *v = o.num(&g, &format!("{:03};Air Strike Score for player {}", i, i + 1))?;
        }
        Some(StrikeTable { scores, randomness: o.num(&g, "008;Air Strike max randomness (in points)")? })
    }

    pub fn generate(&self, mut rng: impl FnMut() -> f32) -> [f32; 8] {
        let mut out = [0.0; 8];
        for i in 1..8 {
            let n = ftol(rng() * self.randomness + self.scores[i]);
            out[i] = ((n / 10) * 10) as f32;
        }
        out
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Strike,
    Revenge,
}

/// What the world hands to the logic on one frame.
#[derive(Clone, Copy, Debug)]
pub struct Frame {
    pub dt: f32,
    /// `survival::rider` state of the human's car.
    pub state: u32,
    pub respot_busy: bool,
    /// Powerplay hits on the helicopter this frame (`Damage::hit` count).
    pub hits: u32,
}

impl Default for Frame {
    fn default() -> Self {
        Frame { dt: 1.0 / 60.0, state: rider::ON_TRACK, respot_busy: false, hits: 0 }
    }
}

/// The fields of `ss_career::Outcome` (`scores` empty in the time mode).
#[derive(Clone, Debug, PartialEq)]
pub struct Finish {
    pub order: Vec<usize>,
    pub time: f32,
    pub score: i32,
    pub scores: Vec<i32>,
}

/// One Air Strike or Air Revenge event for a human. The end is `cEndGame`: Lives (Air Strike) and `Nemesis Destroyed` (both), after the mode's wait.
#[derive(Clone, Debug)]
pub struct Session {
    pub mode: Mode,
    pub lives: Lives,
    pub damage: Damage,
    pub score_cfg: DestroyedScore,
    pub clock: f32,
    /// Sum the ranking reads.
    pub score: f32,
    wait: f32,
    end_on_lives: bool,
    end_on_destroyed: bool,
    prev_state: u32,
    pending: Option<f32>,
    pub finished_at: Option<f32>,
}

impl Session {
    /// `setup`: `gamelogic/gamemodes/helicoptersurvival.params` or `helicopterrevenge.params`; `template`: the matching `gamelogic/nemesis/` file.
    pub fn new(mode: Mode, setup: &Setup, template: &Setup) -> Session {
        let e = "Logic/EndGame";
        Session {
            mode,
            lives: Lives::new(LivesConfig::from_setup(setup)),
            damage: Damage::new(DamageConfig::from_template(template)),
            score_cfg: DestroyedScore::from_setup(setup),
            clock: 0.0,
            score: 0.0,
            wait: setup.num(e, "Wait Time Before Ending Game").unwrap_or(-1.0),
            end_on_lives: setup.flag(e, "End Condition Lives"),
            end_on_destroyed: setup.flag(e, "End Condition Nemesis Destroyed"),
            prev_state: rider::ON_TRACK,
            pending: None,
            finished_at: None,
        }
    }

    pub fn over(&self) -> bool {
        self.finished_at.is_some()
    }

    pub fn update(&mut self, f: &Frame) -> DamageFrame {
        let idle = DamageFrame { just_destroyed: false, health: -1.0, stage: -1, destroyed: self.damage.destroyed() };
        if self.over() {
            return idle;
        }
        self.clock += f.dt;
        for _ in 0..f.hits {
            self.damage.hit();
        }
        let d = self.damage.frame();
        let s = self.score_cfg.update(f.dt, i32::from(self.damage.destroyed()), f.hits > 0);
        self.score += s.added.iter().sum::<f32>();
        self.lives.update(&LivesInput { dt: f.dt, clock: self.clock, state: f.state, previous_state: self.prev_state, respot_busy: f.respot_busy, finished: false, countdown: 0.0, countdown_previous: 0.0 });
        self.prev_state = f.state;
        self.end_game(f.dt, d.destroyed);
        d
    }

    fn end_game(&mut self, dt: f32, destroyed: bool) {
        if let Some(t) = self.pending {
            let t = t - dt;
            if t < 0.0 {
                self.finished_at = Some(self.clock);
            }
            self.pending = Some(t);
        } else if (self.end_on_lives && self.lives.out_of_lives) || (self.end_on_destroyed && destroyed) {
            if self.wait > 0.0 {
                self.pending = Some(self.wait);
            } else {
                self.finished_at = Some(self.clock);
            }
        }
    }

    /// What `Career::finish_race` needs: Air Strike places the score among `generated` scores (`StrikeTable::generate`), Air Revenge the race time among `generated`
    /// times (`revenge_times`), both the way Survival and Time Trial do it.
    pub fn finish(&self, generated: &[f32; 8]) -> Finish {
        let time = self.finished_at.unwrap_or(self.clock);
        match self.mode {
            Mode::Strike => {
                let place = generated[1..].iter().filter(|&&g| g > self.score).count();
                let mut order: Vec<usize> = (1..8).collect();
                order.sort_by(|&a, &b| generated[b].total_cmp(&generated[a]));
                order.insert(place, 0);
                let scores = (0..8).map(|r| if r == 0 { self.score as i32 } else { generated[r] as i32 }).collect();
                Finish { order, time, score: self.score as i32, scores }
            }
            Mode::Revenge => Finish { order: timetrial::order(time, generated), time, score: -1, scores: Vec::new() },
        }
    }
}
