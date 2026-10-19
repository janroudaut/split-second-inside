//! How the AI drivers trigger powerplays (docs/46 section 5.12): the candidate evaluation of `0x4360f0`, the scored action of
//! `cTriggerPowerplayAction` (`0x52ce20`, gate `0x52c990`, chance `0x52c390`, delay `0x52c590`) and the per-powerplay chance table
//! (`RaceSetupOverlay/AI/PowerplayChances`, loader `0x51b240`).
//!
//! The random numbers come from the engine's shared generator (`0xd11b64`, the pointer stored at `+0x10ec` of every AI input record by
//! `0x4bde1c`), the same object as the route planner's; the caller hands its `Rng` in and takes it back.
use ss_ai::difficulty_gen::DifficultySetting;
use ss_ai::params::{self, Value};
use ss_ai::planner::Rng;
use std::collections::HashMap;

/// A candidate stays in the action's history this long (`0xd17ea8`, aged by `0x52c330`) before it is evaluated again.
pub const RECONSIDER_S: f32 = 20.0;
/// Victim weight rule of `0x4360f0`: the swept fraction of the zone window must reach `0.4 x clamp((window - 2) / 4, 0, 1)`
/// (`0xd06434`, `0xd0643c`, `0xd06438`).
pub const WEIGHT_RATIO: f32 = 0.4;
pub const WEIGHT_FLOOR_S: f32 = 2.0;
pub const WEIGHT_SPAN_S: f32 = 4.0;

/// Bits of byte `+8` of a candidate (`pp + 0x54`): repeatable, `AiCanTrigger`, route changing (`0x541510`), open shortcut **[inf: names]**.
pub const F_REPEATABLE: u8 = 1;
pub const F_AI_CAN: u8 = 2;
pub const F_ROUTE_CHANGER: u8 = 4;
pub const F_SHORTCUT: u8 = 8;

/// `0x4360f0` lines 0x4363ba..0x436427: does a car hit by a zone of `window` seconds with the swept `weight` count as a victim.
pub fn victim_ok(weight: f32, window: f32) -> bool {
    let x = (window - WEIGHT_FLOOR_S) / WEIGHT_SPAN_S;
    let x = if x > 0.0 { x } else { 0.0 };
    let x = if 1.0 > x { x } else { 1.0 };
    let frac = weight / window;
    !(frac < x * WEIGHT_RATIO || frac.is_nan())
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Chance {
    pub min: f32,
    pub max: f32,
    /// `Maximum distance to the player to trigger Powerplay` (0 = unlimited) and `Maximum powerbar the player may have ...`.
    pub max_distance: f32,
    pub max_bar: f32,
    pub scripted: bool,
}

/// `RaceSetupOverlay/AI/PowerplayChances`: one entry per powerplay name and the defaults (`-1` in an entry means "use the default").
#[derive(Clone, Debug, PartialEq)]
pub struct Chances {
    pub base: (f32, f32),
    pub route_changer: (f32, f32),
    pub shortcut: (f32, f32),
    pub repeatable: (f32, f32),
    pub per: HashMap<String, Chance>,
}

impl Default for Chances {
    fn default() -> Chances {
        Chances { base: (0.0, 0.3), route_changer: (0.0, 0.1), shortcut: (0.0, 1.0), repeatable: (0.0, 0.3), per: HashMap::new() }
    }
}

impl Chances {
    pub fn parse(text: &str) -> Chances {
        const ROOT: &str = "/RaceSetupOverlay/AI/PowerplayChances";
        let mut out = Chances::default();
        let p = params::parse(text);
        let pair = |g: &params::Group, a: &str, b: &str, d: (f32, f32)| (g.float(a).unwrap_or(d.0), g.float(b).unwrap_or(d.1));
        if let Some(g) = p.group(ROOT) {
            out.base = pair(g, "Default Min Skill Chances", "Default Max Skill Chances", out.base);
            out.route_changer = pair(g, "Default Min Skill Chances for Route Changers", "Default Max Skill Chances for Route Changers", out.route_changer);
            out.shortcut = pair(g, "Default Min Skill Chances for Shortcuts", "Default Max Skill Chances for Shortcuts", out.shortcut);
            out.repeatable = pair(g, "Default Min Skill Chances for Repeatable Powerplays", "Default Max Skill Chances for Repeatable Powerplays", out.repeatable);
        }
        for g in &p.groups {
            let Some(name) = g.path.strip_prefix(ROOT).and_then(|r| r.strip_prefix('/')) else { continue };
            let scripted = matches!(g.get("Use scripted behaviour"), Some(Value::Bool(true)));
            out.per.insert(
                name.to_ascii_lowercase(),
                Chance {
                    min: g.float("Min Skill Chances").unwrap_or(-1.0),
                    max: g.float("Max Skill Chances").unwrap_or(-1.0),
                    max_distance: g.float("Maximum distance to the player to trigger Powerplay").unwrap_or(0.0),
                    max_bar: g.float("Maximum powerbar the player may have to trigger Powerplay").unwrap_or(100.0),
                    scripted,
                },
            );
        }
        out
    }

    pub fn entry(&self, name: &str) -> Option<&Chance> {
        self.per.get(&name.to_ascii_lowercase())
    }

    /// `0x51ae40`: the entry's pair, or when both of its values are negative the default pair of the candidate's kind.
    pub fn pair(&self, name: &str, flags: u8) -> (f32, f32) {
        if let Some(c) = self.entry(name) {
            if !(0.0 > c.min && 0.0 > c.max) {
                return (c.min, c.max);
            }
        }
        if flags & F_ROUTE_CHANGER != 0 {
            self.route_changer
        } else if flags & F_SHORTCUT != 0 {
            self.shortcut
        } else if flags & F_REPEATABLE != 0 {
            self.repeatable
        } else {
            self.base
        }
    }
}

/// `0x52c390`: the chance of one candidate for a driver of `skill`: the entry's pair interpolated by the skill, times the multiplier of the
/// reference player's leaderboard place (`Powerplay chances multiplier when player is in the N leaderboard position`), clamped to [0, 1].
pub fn chance(pair: (f32, f32), skill: f32, place_multiplier: f32) -> f32 {
    let m = if 0.0 > skill { 0.0 } else if skill > 1.0 { 1.0 } else { skill };
    let p0 = (pair.1 - pair.0) * m + pair.0;
    let p = place_multiplier * p0;
    if 0.0 > p {
        0.0
    } else if p > 1.0 {
        1.0
    } else {
        p
    }
}

/// One candidate as the AI action sees it (a record of 0xfc bytes built from the manager record of `0x4360f0`).
#[derive(Clone, Debug, PartialEq)]
pub struct Candidate {
    pub trigger: usize,
    pub def: usize,
    pub name: String,
    pub flags: u8,
    pub level: i32,
    /// Drivers the estimator puts in the zones, with the sampled weight rule applied.
    pub victims: Vec<usize>,
}

/// What the action needs to know about the driver it runs for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Context {
    pub driver: usize,
    pub skill: f32,
    /// Fraction of the race run (`0..1`), compared to the windows of the difficulty block.
    pub race_fraction: f32,
    /// The reference player (the human) and its place (1-based), bar and distance from this driver.
    pub reference: Option<usize>,
    pub reference_place: usize,
    pub reference_bar: f32,
    pub reference_distance: f32,
    /// A human currently holds the candidate in its own list (`0x52c590`: the player "can trigger it too").
    pub dt: f32,
    pub finished: bool,
}

#[derive(Clone, Debug, Default)]
struct State {
    history: Vec<(usize, f32)>,
    /// Chosen trigger and the seconds left before the request (`+0x14` / `+0x10` of the action).
    pending: Option<(usize, f32)>,
    /// Trigger the context asks `0x4360f0` to request (`+0x10` of the context state).
    wanted: Option<usize>,
}

/// Reasons a candidate is not evaluated, for the logs and the tests.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Skip {
    Cooldown,
    InHistory,
    NotAiCan,
    Window,
    NoReferenceVictim,
    Scripted,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// A candidate was drawn: chance, random number, accepted.
    Drew { driver: usize, trigger: usize, chance: f32, r: f32, accepted: bool },
    Chosen { driver: usize, trigger: usize, delay: f32 },
    Wanted { driver: usize, trigger: usize },
    /// The gate refused a candidate (logged when the reason changes, only with [`AiLogic::trace`]).
    Skipped { driver: usize, trigger: usize, why: Skip },
}

pub struct AiLogic {
    pub setting: DifficultySetting,
    pub chances: Chances,
    pub rng: Rng,
    /// Manager cooldowns (`+0xa1c` powerplay, `+0xa20` shortcut, `+0xa24` route changer), counted down by the manager.
    pub cooldown: [f32; 3],
    states: HashMap<usize, State>,
    pub events: Vec<Event>,
    /// Log the gate's refusals as events.
    pub trace: bool,
    last_skip: HashMap<(usize, usize), Skip>,
}

fn lerp(a: f32, b: f32, f: f32) -> f32 {
    (b - a) * f + a
}

impl AiLogic {
    pub fn new(setting: DifficultySetting, chances: Chances) -> AiLogic {
        AiLogic { setting, chances, rng: Rng::default(), cooldown: [0.0; 3], states: HashMap::new(), events: Vec::new(), trace: false, last_skip: HashMap::new() }
    }

    /// Start and stop of the window (race fractions) for a driver of `skill`, as `0x52c990` reads them (`+0x34` and `+0x40`).
    pub fn window(&self, skill: f32) -> (f32, f32) {
        let s = &self.setting;
        let f = skill.clamp(0.0, 1.0);
        (lerp(s.powerplay_start_skill0, s.powerplay_start_skill1, f), lerp(s.powerplay_stop_skill0, s.powerplay_stop_skill1, f))
    }

    pub fn tick_cooldowns(&mut self, dt: f32) {
        for c in &mut self.cooldown {
            if 0.0 < *c {
                *c -= dt;
            }
        }
    }

    /// The trigger the driver's context asks `0x4360f0` to request, if any; cleared by [`AiLogic::took`].
    pub fn wanted(&self, driver: usize) -> Option<usize> {
        self.states.get(&driver)?.wanted
    }

    pub fn took(&mut self, driver: usize) {
        if let Some(s) = self.states.get_mut(&driver) {
            s.wanted = None;
        }
    }

    /// `0x52c990`: may this candidate be evaluated now.
    fn gate(&self, st: &State, ctx: &Context, c: &Candidate) -> Result<(), Skip> {
        let kind = if c.flags & F_ROUTE_CHANGER != 0 {
            2
        } else if c.flags & F_SHORTCUT != 0 {
            1
        } else {
            0
        };
        if self.cooldown[kind] > 0.0 {
            return Err(Skip::Cooldown);
        }
        if st.history.iter().any(|h| h.0 == c.trigger) {
            return Err(Skip::InHistory);
        }
        if c.flags & F_AI_CAN == 0 {
            return Err(Skip::NotAiCan);
        }
        let (start, stop) = self.window(ctx.skill);
        if start > ctx.race_fraction || ctx.race_fraction > stop {
            return Err(Skip::Window);
        }
        let hits_reference = ctx.reference.is_some_and(|r| c.victims.contains(&r));
        match self.chances.entry(&c.name).filter(|e| e.scripted) {
            Some(e) => {
                let near = e.max_distance <= 0.0 || ctx.reference_distance <= e.max_distance;
                if !(near && ctx.reference_bar < e.max_bar) {
                    return Err(Skip::Scripted);
                }
                if c.flags & (F_ROUTE_CHANGER | F_SHORTCUT) == 0 && !hits_reference {
                    return Err(Skip::NoReferenceVictim);
                }
            }
            None => {
                if c.flags & (F_ROUTE_CHANGER | F_SHORTCUT) == 0 && !hits_reference {
                    return Err(Skip::NoReferenceVictim);
                }
            }
        }
        Ok(())
    }

    /// `0x52c590`: seconds between the choice and the request.
    fn delay(&self, ctx: &Context, c: &Candidate, human_holds: bool) -> f32 {
        let s = &self.setting;
        let f = ctx.skill.clamp(0.0, 1.0);
        if c.flags & F_ROUTE_CHANGER != 0 || c.flags & F_SHORTCUT != 0 {
            return 0.0;
        }
        if human_holds {
            lerp(s.powerplay_delay_player_can_skill0, s.powerplay_delay_player_can_skill1, f)
        } else {
            lerp(s.powerplay_delay_player_cannot_skill0, s.powerplay_delay_player_cannot_skill1, f)
        }
    }

    /// `0x52ce20` for one driver: ages the history, evaluates the candidates when idle (one random number each, until one is accepted), counts the
    /// delay down and, when it runs out, asks the context to request the trigger. Returns the trigger chosen to be requested this call.
    pub fn act(&mut self, ctx: &Context, cands: &[Candidate], human_holds: &dyn Fn(usize) -> bool) -> Option<usize> {
        let mut st = self.states.remove(&ctx.driver).unwrap_or_default();
        for h in &mut st.history {
            h.1 += ctx.dt;
        }
        st.history.retain(|h| h.1 <= RECONSIDER_S);
        let mut fired = None;
        if !ctx.finished {
            if st.pending.is_none() {
                for c in cands {
                    if let Err(why) = self.gate(&st, ctx, c) {
                        if self.trace && self.last_skip.insert((ctx.driver, c.trigger), why) != Some(why) {
                            self.events.push(Event::Skipped { driver: ctx.driver, trigger: c.trigger, why });
                        }
                        continue;
                    }
                    let mult = self.setting.powerplay_multiplier(ctx.reference_place).unwrap_or(1.0);
                    let p = chance(self.chances.pair(&c.name, c.flags), ctx.skill, mult);
                    let r = self.rng.float(1.0);
                    let accepted = p >= r;
                    st.history.push((c.trigger, 0.0));
                    self.events.push(Event::Drew { driver: ctx.driver, trigger: c.trigger, chance: p, r, accepted });
                    if accepted {
                        let d = self.delay(ctx, c, human_holds(c.trigger));
                        st.pending = Some((c.trigger, d));
                        self.events.push(Event::Chosen { driver: ctx.driver, trigger: c.trigger, delay: d });
                        break;
                    }
                }
            }
            if let Some((t, timer)) = st.pending {
                let left = timer - ctx.dt;
                if left < 0.0 {
                    let kind = cands.iter().find(|c| c.trigger == t).map_or(0, |c| if c.flags & F_ROUTE_CHANGER != 0 { 2 } else if c.flags & F_SHORTCUT != 0 { 1 } else { 0 });
                    let s = &self.setting;
                    let f = ctx.skill.clamp(0.0, 1.0);
                    self.cooldown[kind] = match kind {
                        2 => lerp(s.route_changer_cooldown_skill0, s.route_changer_cooldown_skill1, f),
                        1 => lerp(s.shortcut_cooldown_skill0, s.shortcut_cooldown_skill1, f),
                        _ => lerp(s.powerplay_cooldown_skill0, s.powerplay_cooldown_skill1, f),
                    };
                    st.pending = None;
                    st.wanted = Some(t);
                    self.events.push(Event::Wanted { driver: ctx.driver, trigger: t });
                    fired = Some(t);
                } else {
                    st.pending = Some((t, left));
                }
            }
        }
        self.states.insert(ctx.driver, st);
        fired
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn weight_rule() {
        assert!(victim_ok(0.0, 2.0), "a window of 2 s or less needs no overlap");
        assert!(!victim_ok(0.5, 6.0) && victim_ok(2.4, 6.0), "a window of 6 s needs 0.4 x 1 of it, a window of 4 s 0.4 x 0.5");
        assert!(victim_ok(0.8, 4.0) && !victim_ok(0.7, 4.0));
        assert!(!victim_ok(0.0, 0.0), "NaN is rejected");
    }

    #[test]
    fn chance_pairs_and_clamps() {
        assert_eq!(chance((0.0, 0.3), 0.5, 1.0), 0.15);
        assert_eq!(chance((0.0, 0.3), 2.0, 0.5), 0.15);
        assert_eq!(chance((0.0, 1.0), 1.0, 5.0), 1.0);
        let c = Chances::parse("!directory: /RaceSetupOverlay\n\n/RaceSetupOverlay/AI/PowerplayChances:\n\t'000;Default Min Skill Chances' = 0.1 (0.0, 1.0);\n\t'001;Default Max Skill Chances' = 0.2 (0.0, 1.0);\n\n/RaceSetupOverlay/AI/PowerplayChances/Foo:\n\t'000;Min Skill Chances' = -1.0 (-1.0, 1.0);\n\t'001;Max Skill Chances' = -1.0 (-1.0, 1.0);\n\n/RaceSetupOverlay/AI/PowerplayChances/Bar:\n\t'000;Min Skill Chances' = 0.4 (-1.0, 1.0);\n\t'001;Max Skill Chances' = 0.5 (-1.0, 1.0);\n");
        assert_eq!(c.pair("foo", 0), (0.1, 0.2));
        assert_eq!(c.pair("BAR", F_AI_CAN), (0.4, 0.5));
        assert_eq!(c.pair("none", F_ROUTE_CHANGER), c.route_changer);
    }

    fn cand(trigger: usize, victims: Vec<usize>) -> Candidate {
        Candidate { trigger, def: 0, name: "X".into(), flags: F_AI_CAN, level: 1, victims }
    }

    #[test]
    fn action_draws_once_per_candidate_and_waits_for_the_cooldown() {
        let mut setting = DifficultySetting::default();
        setting.powerplay_start_skill0 = 0.0;
        setting.powerplay_start_skill1 = 0.0;
        setting.powerplay_stop_skill0 = 1.0;
        setting.powerplay_stop_skill1 = 1.0;
        setting.powerplay_delay_player_cannot_skill0 = 0.5;
        setting.powerplay_delay_player_cannot_skill1 = 0.5;
        let mut ch = Chances::default();
        ch.base = (1.0, 1.0);
        let mut ai = AiLogic::new(setting, ch);
        let ctx = Context { driver: 3, skill: 0.5, race_fraction: 0.5, reference: Some(0), reference_place: 1, reference_bar: 0.0, reference_distance: 10.0, dt: 0.25, finished: false };
        assert_eq!(ai.act(&ctx, &[cand(7, vec![1])], &|_| false), None, "the reference is not a victim: nothing is drawn");
        assert!(ai.events.is_empty());
        let c = [cand(7, vec![0])];
        assert_eq!(ai.act(&ctx, &c, &|_| false), None, "chosen, the delay of 0.5 s has not run out");
        assert_eq!(ai.act(&ctx, &c, &|_| false), None);
        assert_eq!(ai.act(&ctx, &c, &|_| false), Some(7), "0.5 s - 3 x 0.25 s < 0");
        assert_eq!(ai.wanted(3), Some(7));
        ai.took(3);
        assert_eq!(ai.wanted(3), None);
        assert!(ai.cooldown[0] > 0.0);
        assert_eq!(ai.act(&ctx, &c, &|_| false), None, "the trigger is in the history and the cooldown runs");
        assert_eq!(ai.events.iter().filter(|e| matches!(e, Event::Drew { .. })).count(), 1);
    }
}
