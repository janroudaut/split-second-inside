//! An Air Strike (`HelicopterSurvival`) or Air Revenge (`HelicopterRevenge`) event on the sim (docs/51 section 6.16): the rules of `ss_modes::heli::Session` fed with a
//! kinematic helicopter on the main route, its missile waves and the player's powerplay hits. Wall wrecks do not count; only a missile wrecks the car **[inf]**.
use crate::race::Track;
use ss_modes::heli::{Frame, Inputs, Machine, Mode, Session, State};
use ss_modes::survival::rider;
use ss_modes::timetrial::Curve;
use ss_modes::Setup;

/// Metres from the leader at which the intro places the helicopter (`Intro/Start Offset`, docs/51 6.10) and its height there.
const INTRO_BEHIND_M: f32 = 50.0;
const INTRO_HEIGHT_M: f32 = 4.0;
/// A target put 10 m ahead of the leader when the helicopter starts bombing (`0x4e8980`).
const BOMBING_ENTRY_M: f32 = 10.0;
const CRASHED_S: f32 = 0.5;
const RESPOT_S: f32 = 1.5;
/// Seconds the wreck of a destroyed helicopter stays in view.
const FALL_S: f32 = 4.0;
const LEVEL_TWO_NEEDS: f32 = 66.0;
/// A powerplay of the player reaches the helicopter inside this many metres along the route **[inf]**.
const REACH_M: f32 = 150.0;
const MIN_FIRE_GAP_S: f32 = 1.0;
const MISSILE_GAP_S: (f32, f32) = (0.12, 0.4);
const MISSILE_SPEED_FRACTION: f32 = 200.0;

/// The numbers of the helicopter files (`gamelogic/nemesis/helicopter{survival,revenge}.params`) and of the mode's setup that this run reads.
#[derive(Clone, Debug)]
pub struct Cfg {
    near: f32,
    far: f32,
    height: f32,
    interp: f32,
    to_target_s: f32,
    max_velocity: f32,
    min_time: f32,
    after_respot: f32,
    missiles: Curve,
    salvo_s: Curve,
    radius: f32,
    radius_minor: f32,
    radius_vs_speed: Curve,
    explode_in: f32,
    reaction: f32,
    before_ratio: f32,
    before_range: f32,
    attack: bool,
    levels_lost: f32,
    wave_levels: Option<f32>,
    linear_level: Option<(f32, f32)>,
    wave_scores: [f32; 3],
    wave_speeds: (f32, f32),
    combo: [f32; 4],
    actions_per_level: u32,
    dodge_power: f32,
    perfect_power: f32,
    bar: bool,
    lose_power: bool,
}

fn curve(t: &Setup, g: &str, k: &str, max_key: &str) -> Curve {
    let samples = t.list(g, k);
    let samples = if samples.len() >= 2 { samples } else { vec![0.0, 0.0] };
    Curve { samples, abscissa_max: t.num(g, &format!("{k}_{max_key}")).unwrap_or(1.0), ordinate_scale: t.num(g, &format!("{k}_OrdinateScale")).unwrap_or(1.0) }
}

impl Cfg {
    /// `setup`: `gamelogic/gamemodes/<mode>.params`; `t`: the helicopter file named by its `Nemesis/Selection0`; `root`: its group root (`GameLogic/Nemesis/HelicopterRevenge`).
    pub fn new(setup: &Setup, t: &Setup, root: &str) -> Cfg {
        let n = |g: &str, k: &str, d: f32| t.num(&format!("{root}/{g}"), k).unwrap_or(d);
        let rm = format!("{root}/cNemesisThrowDebrisComponent/Release Mechanics/ReleaseMechanicMissile");
        let dv = format!("{rm}/Difficulty");
        let rv = format!("{root}/cNemesisThrowDebrisComponent/MissileDamageVsSpeed");
        let level = format!("{root}/cNemesisLevelComponent");
        let s = |g: &str, k: &str, d: f32| setup.num(g, k).unwrap_or(d);
        let rd = "cNemesisHelicopterAIComponent/States/Raining Death";
        let wave_on = t.flag(&format!("{level}/Helicopter Wave"), "Enabled");
        Cfg {
            near: n(rd, "Minimum Target Distance", 50.0),
            far: n(rd, "Maximum Target Distance", 100.0),
            height: n("cNemesisHelicopterAIComponent/Height", "Vehicle Height", 6.0),
            interp: n("cNemesisHelicopterAIComponent", "Target Distance Interpolation", 0.07),
            to_target_s: n("cNemesisAirEngineComponent/Movement/Velocity", "Time To Get To Target", 0.35),
            max_velocity: n("cNemesisAirEngineComponent/Movement/Velocity", "Max Velocity", 150.0),
            min_time: n("cNemesisTriggerableComponent/Minimum Time", "Min Time Before Triggerable", 5.0),
            after_respot: n("cNemesisTriggerableComponent/Minimum Time", "Wait Time After Respots", 4.0),
            missiles: curve(t, &dv, "NumberToThrowGraph", "NumToThrowMax"),
            salvo_s: curve(t, &dv, "TimingBetweenSalvosGraph", "TimeMax"),
            radius: t.num(&format!("{rm}/Collisions"), "Radius").unwrap_or(10.0),
            radius_minor: t.num(&format!("{rm}/Collisions"), "Radius for Minor").unwrap_or(4.0),
            radius_vs_speed: Curve { samples: t.list(&rv, "RadiusVsSpeed Multiplier"), abscissa_max: 1.0, ordinate_scale: 1.0 },
            explode_in: t.num(&rm, "Seconds for the Missile to Explode infront of player").unwrap_or(1.0),
            reaction: t.num(&rm, "Reaction Time").unwrap_or(1.5),
            before_ratio: t.num(&format!("{rm}/BeforePlayer"), "Number of Missiles Before Player as Ratio").unwrap_or(0.3),
            before_range: t.num(&format!("{rm}/BeforePlayer"), "Range of Time Before Player").unwrap_or(-1.25).abs(),
            attack: t.flag(&rm, "Player Attacking Chopper Enabled"),
            levels_lost: t.num(&format!("{level}/Player Wrecked"), "Levels To Lose When Player Wrecked").unwrap_or(2.0),
            wave_levels: wave_on.then(|| t.num(&format!("{level}/Helicopter Wave"), "Waves per Level").unwrap_or(1.0)),
            linear_level: t.flag(&format!("{level}/LinearTime"), "Enabled").then(|| (t.num(&format!("{level}/LinearTime"), "Max Level").unwrap_or(20.0), t.num(&format!("{level}/LinearTime"), "Time Until Max Level").unwrap_or(180.0))),
            wave_scores: if setup.flag("Scoring/MissileWave", "Enabled") { ["Score for SURVIVED", "Score for GOOD", "Score for PERFECT"].map(|k| s("Scoring/MissileWave", k, 0.0)) } else { [0.0; 3] },
            wave_speeds: (s("Scoring/MissileWave", "Average speed (bad)", 60.0), s("Scoring/MissileWave", "Average speed (good)", 100.0)),
            combo: [1, 2, 3, 4].map(|l| s("Scoring/Combo", &format!("multiplier - level {l}"), 1.0)),
            actions_per_level: s("Scoring/Combo", "Actions per level", 3.0).max(1.0) as u32,
            dodge_power: s("Logic/PowerBar/MissileWave", "Missile Dodge", 0.0),
            perfect_power: s("Logic/PowerBar/MissileWave", "Perfect Wave Bonus", 0.0),
            bar: setup.flag("Logic/PowerBar", "Enabled") && setup.flag("Logic/PowerBar/MissileWave", "Enabled"),
            lose_power: setup.flag("Logic/PowerBar/Wrecked", "Lose All Power if Wrecked"),
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct Missile {
    to: [f32; 3],
    age: f32,
    flight: f32,
    minor: bool,
}

#[derive(Clone, Debug, Default)]
struct Wave {
    /// Missiles still to launch, and the time to the next launch.
    left: u32,
    next: f32,
    hit: bool,
    elapsed: f32,
    speed_sum: f32,
}

/// What the world hands to the run on one racing tick.
pub struct Input<'a> {
    pub track: &'a Track,
    /// Metres raced by the human along the circuit (`Race::distance`).
    pub distance: f32,
    pub pos: [f32; 3],
    /// m/s.
    pub vel: [f32; 3],
    pub mph: f32,
    pub dt: f32,
}

pub struct Run {
    pub session: Session,
    /// The generated results: scores (Air Strike) or times (Air Revenge); entry 0 unused.
    pub scores: [f32; 8],
    cfg: Cfg,
    machine: Machine,
    /// Position of the helicopter along the route (same axis as `Input::distance`) and its height over the road.
    pub s: f32,
    pub height: f32,
    gap: f32,
    clock: f32,
    since_bombing: f32,
    since_respot: f32,
    since_fire: f32,
    since_wave: f32,
    wave: Option<Wave>,
    missile_gap: f32,
    missiles: Vec<Missile>,
    /// Level of the missile curves (Air Strike: one per wave survived, minus the wrecks).
    pub level: f32,
    /// The player's power in percent: fed by dodged missiles in Air Revenge; a test or a cheat may set it.
    pub power: f32,
    combo: u32,
    rider: u32,
    rider_time: f32,
    pub respot_now: bool,
    fall: Option<f32>,
    seed: u32,
    pub waves_passed: u32,
    pub perfect_waves: u32,
    pub best_combo: u32,
    pub crashes: u32,
    pub missiles_dodged: u32,
    pub missiles_fired: u32,
}

fn dist(a: [f32; 3], b: [f32; 3]) -> f32 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

impl Run {
    pub fn new(mode: Mode, setup: &Setup, template: &Setup, scores: [f32; 8]) -> Run {
        let root = if mode == Mode::Strike { "GameLogic/Nemesis/HelicopterSurvival" } else { "GameLogic/Nemesis/HelicopterRevenge" };
        let cfg = Cfg::new(setup, template, root);
        let mut machine = Machine::new();
        machine.enter(State::Intro);
        let gap = (cfg.near + cfg.far) * 0.5;
        Run {
            session: Session::new(mode, setup, template),
            scores,
            cfg,
            machine,
            s: 0.0,
            height: INTRO_HEIGHT_M,
            gap,
            clock: 0.0,
            since_bombing: 0.0,
            since_respot: f32::MAX,
            since_fire: f32::MAX,
            since_wave: 0.0,
            wave: None,
            missile_gap: MISSILE_GAP_S.1,
            missiles: Vec::new(),
            level: 0.0,
            power: 0.0,
            combo: 0,
            rider: rider::ON_TRACK,
            rider_time: 0.0,
            respot_now: false,
            fall: None,
            seed: 0x2545_f491,
            waves_passed: 0,
            perfect_waves: 0,
            best_combo: 0,
            crashes: 0,
            missiles_dodged: 0,
            missiles_fired: 0,
        }
    }

    fn rand(&mut self) -> f32 {
        self.seed = self.seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (self.seed >> 8) as f32 / (1u32 << 24) as f32
    }

    pub fn state(&self) -> State {
        self.machine.state
    }

    pub fn rider(&self) -> u32 {
        self.rider
    }

    pub fn over(&self) -> bool {
        self.session.over()
    }

    /// The points the ranking reads (Air Strike), whole.
    pub fn points(&self) -> i32 {
        self.session.score as i32
    }

    pub fn clock(&self) -> f32 {
        self.session.clock
    }

    /// 0-based place of the human right now: by score among the generated scores (Air Strike), by clock among the generated times (Air Revenge).
    pub fn place(&self) -> usize {
        match self.session.mode {
            Mode::Strike => self.scores[1..].iter().filter(|&&g| g > self.session.score).count(),
            Mode::Revenge => ss_modes::timetrial::place(self.session.clock, &self.scores),
        }
    }

    pub fn missiles_in_flight(&self) -> usize {
        self.missiles.len()
    }

    pub fn wave_active(&self) -> bool {
        self.wave.is_some()
    }

    fn level_now(&self) -> f32 {
        match self.cfg.linear_level {
            Some((max, until)) => self.level.max((self.clock / until).min(1.0) * max),
            None => self.level,
        }
    }

    /// Hands the human to the results: `None` until the race has ended.
    pub fn outcome(&self) -> Option<ss_career::Outcome> {
        self.session.finished_at?;
        let f = self.session.finish(&self.scores);
        Some(ss_career::Outcome { order: f.order, time: f.time, score: f.score, stats: [0; 7], scores: f.scores })
    }

    fn visible(&self) -> bool {
        match self.fall {
            Some(t) => t < FALL_S,
            None => !matches!(self.machine.state, State::Disabled),
        }
    }

    /// Pose of the helicopter for the scene renderer (`trucks::pose`): on the route, over the road, nose along the direction of travel.
    pub fn pose(&self, track: &Track) -> Option<[f32; 16]> {
        if !self.visible() {
            return None;
        }
        let (mut p, mut f) = track.at(self.s)?;
        let sway = (self.clock * 1.7).sin() * 0.4;
        p[1] += self.height - self.fall.map_or(0.0, |t| 4.9 * t * t) + sway;
        if let Some(t) = self.fall {
            let a = t * 2.5;
            f = [f[0] * a.cos() + f[2] * a.sin(), f[1], f[2] * a.cos() - f[0] * a.sin()];
        }
        // The nose of the model is its -z axis **[inf]** (seen from behind in the first frames: nose towards the camera).
        Some(crate::trucks::pose(p, [-f[0], -f[1], -f[2]]))
    }

    /// The player's powerplay at level 2, fired as soon as the bar pays it and the helicopter is in reach **[inf]**; the number of hits for this frame.
    fn fire(&mut self, distance: f32) -> u32 {
        let reach = (self.s - distance).abs() <= REACH_M && self.machine.state == State::BombingRaceLeader;
        if !(self.cfg.attack && self.cfg.bar) || !reach || self.since_fire < MIN_FIRE_GAP_S || self.power < LEVEL_TWO_NEEDS {
            return 0;
        }
        self.power -= LEVEL_TWO_NEEDS;
        self.since_fire = 0.0;
        self.session.damage.powerplay_starts(2);
        1
    }

    fn move_helicopter(&mut self, i: &Input) {
        let dt = i.dt;
        if self.session.damage.destroyed() {
            self.fall = Some(self.fall.map_or(0.0, |t| t + dt));
            return;
        }
        match self.machine.state {
            State::Intro => {
                self.s = i.distance - INTRO_BEHIND_M;
                self.height = INTRO_HEIGHT_M;
            }
            State::BombingRaceLeader => {
                self.gap += (self.target_gap(i) - self.gap) * self.cfg.interp;
                let want = i.distance + self.gap;
                let v = ((want - self.s) / self.cfg.to_target_s).clamp(-self.cfg.max_velocity, self.cfg.max_velocity);
                self.s += v * dt;
                self.height += (self.cfg.height - self.height) * 0.1;
            }
            State::FlyAway => {
                self.s += self.cfg.max_velocity * dt;
                self.height += 20.0 * dt;
            }
            _ => {}
        }
    }

    /// The distance ahead of the leader that grows with the player's speed inside the Raining Death range.
    fn target_gap(&self, i: &Input) -> f32 {
        self.cfg.near + (self.cfg.far - self.cfg.near) * (i.mph / 160.0).clamp(0.0, 1.0)
    }

    fn start_wave(&mut self) {
        let n = self.cfg.missiles.eval(self.level_now()).round().max(1.0) as u32;
        let interval = self.cfg.salvo_s.eval(self.since_bombing);
        let gap = (interval / n as f32).clamp(MISSILE_GAP_S.0, MISSILE_GAP_S.1);
        self.wave = Some(Wave { left: n, next: self.cfg.reaction, ..Wave::default() });
        self.since_wave = 0.0;
        self.missile_gap = gap;
    }

    fn launch(&mut self, i: &Input) {
        let minor = self.rand() < self.cfg.before_ratio;
        let t = self.cfg.explode_in + if minor { self.cfg.before_range * self.rand() } else { 0.0 };
        let to = [i.pos[0] + i.vel[0] * t, i.pos[1] + i.vel[1] * t, i.pos[2] + i.vel[2] * t];
        self.missiles.push(Missile { to, age: 0.0, flight: self.cfg.explode_in, minor });
        self.missiles_fired += 1;
    }

    fn explode(&mut self, m: Missile, i: &Input) {
        let speed = (i.mph / MISSILE_SPEED_FRACTION).clamp(0.0, 1.0);
        let mult = if self.cfg.radius_vs_speed.samples.len() >= 2 { self.cfg.radius_vs_speed.eval(speed) } else { 1.0 };
        let radius = if m.minor { self.cfg.radius_minor } else { self.cfg.radius } * mult;
        if self.rider == rider::ON_TRACK && dist(m.to, i.pos) < radius {
            self.rider = rider::CRASHED_RACING;
            self.rider_time = 0.0;
            self.crashes += 1;
            self.combo = 0;
            if self.cfg.lose_power {
                self.power = 0.0;
            }
            self.level = (self.level - self.cfg.levels_lost).max(0.0);
            if let Some(w) = &mut self.wave {
                w.hit = true;
            }
        } else {
            self.missiles_dodged += 1;
            if self.cfg.bar {
                self.power = (self.power + self.cfg.dodge_power).min(100.0);
            }
        }
    }

    fn end_wave(&mut self, w: Wave) {
        if w.hit {
            return;
        }
        let avg = w.speed_sum / w.elapsed.max(1e-3);
        let (bad, good) = self.cfg.wave_speeds;
        let kind = if avg >= good { 2 } else if avg >= bad { 1 } else { 0 };
        let mult = self.cfg.combo[((self.combo / self.cfg.actions_per_level) as usize).min(3)];
        self.session.score += (self.cfg.wave_scores[kind] * mult).floor();
        self.waves_passed += 1;
        if kind > 0 {
            self.combo += 1;
            self.best_combo = self.best_combo.max(self.combo);
        }
        if kind == 2 {
            self.perfect_waves += 1;
            if self.cfg.bar {
                self.power = (self.power + self.cfg.perfect_power).min(100.0);
            }
        }
        if let Some(per) = self.cfg.wave_levels {
            self.level += 1.0 / per.max(1.0);
        }
    }

    /// One racing tick.
    pub fn update(&mut self, i: &Input) {
        self.respot_now = false;
        let dt = i.dt;
        if self.session.over() {
            if self.machine.state == State::BombingRaceLeader && !self.session.damage.destroyed() {
                self.machine.enter(State::FlyAway);
            }
            self.machine.step(&Inputs { dt, ..Inputs::default() });
            self.move_helicopter(i);
            return;
        }
        self.clock += dt;
        self.since_respot += dt;
        self.since_fire += dt;
        self.rider_time += dt;
        match self.rider {
            rider::CRASHED_RACING if self.rider_time >= CRASHED_S => {
                self.rider = rider::PERFORM_RESPOT;
                self.rider_time = 0.0;
                self.respot_now = true;
            }
            rider::PERFORM_RESPOT if self.rider_time >= RESPOT_S => {
                self.rider = rider::ON_TRACK;
                self.since_respot = 0.0;
            }
            _ => {}
        }
        let before = self.machine.state;
        self.machine.step(&Inputs { dt, trigger: self.clock >= self.cfg.min_time, has_link: true, ..Inputs::default() });
        if before != State::BombingRaceLeader && self.machine.state == State::BombingRaceLeader {
            self.s = i.distance + BOMBING_ENTRY_M;
            self.since_bombing = 0.0;
            self.since_wave = 0.0;
        }
        self.move_helicopter(i);
        let bombing = self.machine.state == State::BombingRaceLeader && !self.session.damage.destroyed();
        if bombing {
            self.since_bombing += dt;
        }
        for m in &mut self.missiles {
            m.age += dt;
        }
        let (done, flying): (Vec<Missile>, Vec<Missile>) = std::mem::take(&mut self.missiles).into_iter().partition(|m| m.age >= m.flight);
        self.missiles = flying;
        for m in done {
            self.explode(m, i);
        }
        if bombing {
            let eligible = self.rider == rider::ON_TRACK && self.since_respot >= self.cfg.after_respot && self.clock >= self.cfg.min_time;
            if self.wave.is_none() && eligible && self.since_wave >= self.cfg.salvo_s.eval(self.since_bombing) {
                self.start_wave();
            }
            self.since_wave += dt;
            if let Some(mut w) = self.wave.take() {
                w.elapsed += dt;
                w.speed_sum += i.mph * dt;
                w.next -= dt;
                while w.left > 0 && w.next <= 0.0 && self.rider == rider::ON_TRACK {
                    self.launch(i);
                    w.left -= 1;
                    w.next += self.missile_gap;
                }
                if w.left == 0 && self.missiles.is_empty() {
                    self.end_wave(w);
                } else {
                    self.wave = Some(w);
                }
            }
        }
        let hits = self.fire(i.distance);
        self.session.update(&Frame { dt, state: self.rider, respot_busy: false, hits });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn distance_is_euclidean() {
        assert_eq!(dist([0.0; 3], [3.0, 4.0, 0.0]), 5.0);
    }
}
