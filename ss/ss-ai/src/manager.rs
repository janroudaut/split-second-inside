//! `SSAI::cAIManager` update order (`AIBase::cAIManager::Update` 0xabcb30 with the SSAI pre/post hooks 0x518d60 / 0x518e10)
//! and the powerplay cooldown arming.
//!
//! ```text
//! wrapper 0x5193f0   clock28 += dt                         (even when paused)
//! Update 0xabcb30    paused? -> return
//!   pre-update       clock20 += dt; race script; cooldowns -= dt; actors: pre
//!   actors           actor.update(input, output)
//!   post-update      actors: post; first pending route arms one cooldown
//!   blackboards      blackboard manager update
//! ```

use crate::difficulty_gen::DifficultySetting;
use crate::queue::EventQueue;

pub trait Actor {
    type In;
    type Out;
    /// Slot 16 of the actor, called by the pre-update.
    fn pre(&mut self, out: &mut Self::Out);
    /// Slot 3 (`cAIPlayer`: `0x51a8b0`).
    fn update(&mut self, input: &Self::In, out: &mut Self::Out);
    /// Slot 17, called by the post-update.
    fn post(&mut self, input: &Self::In, out: &mut Self::Out);
    /// Route event raised by this actor during the frame, if any.
    fn pending_route(&mut self) -> Option<PendingRoute> {
        None
    }
}

/// Kind of a route entry of the AI track, from bits 2 and 3 of the entry flags (`entry + 0xb0`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RouteKind {
    RouteChanger,
    Shortcut,
    Powerplay,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PendingRoute {
    pub kind: RouteKind,
}

pub trait Hooks {
    fn paused(&self) -> bool {
        false
    }
    /// Race script step (`0x51cd30`) run by the pre-update; `running` is the manager flag `+0x2c`.
    fn race_script(&mut self, _running: bool, _dt: f32) {}
    fn blackboards(&mut self) {}
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Cooldowns {
    /// `+0xa1c`, `+0xa20`, `+0xa24`
    pub powerplay: f32,
    pub shortcut: f32,
    pub route_changer: f32,
}

#[derive(Debug)]
pub struct Manager<A: Actor> {
    pub actors: Vec<A>,
    /// `+0x28`
    pub clock: f32,
    /// `+0x20`
    pub timer: f32,
    /// `+0x24`: value of `timer` when the race started.
    pub race_start: f32,
    /// `+0x1c`
    pub mode: u32,
    /// `+0x2c`
    pub running: bool,
    pub cooldowns: Cooldowns,
    pub queue: EventQueue,
}

impl<A: Actor> Manager<A> {
    pub fn new(actors: Vec<A>) -> Self {
        Manager {
            actors,
            clock: 0.0,
            timer: 0.0,
            race_start: 0.0,
            mode: 0,
            running: false,
            cooldowns: Cooldowns::default(),
            queue: EventQueue::default(),
        }
    }

    /// `0x518c70`: mode 0 zeroes the timer, mode 2 (game state 6, the race start) latches it and raises the flag.
    pub fn set_mode(&mut self, mode: u32) {
        self.mode = mode;
        if mode == 0 {
            self.timer = 0.0;
        } else if mode == 2 {
            self.running = true;
            self.race_start = self.timer;
        }
    }

    /// Seconds since the race clock was latched (`+0x20 - +0x24`).
    pub fn elapsed(&self) -> f32 {
        self.timer - self.race_start
    }

    /// Reset (`0x519330`): mode and timer to zero, queue and cooldowns emptied.
    pub fn reset(&mut self) {
        self.mode = 0;
        self.timer = 0.0;
        self.queue.clear();
        self.cooldowns = Cooldowns::default();
    }

    pub fn update(&mut self, dt: f32, inputs: &[A::In], outputs: &mut [A::Out], hooks: &mut impl Hooks, block: &DifficultySetting, skill_center: f32) {
        self.clock += dt;
        if hooks.paused() {
            return;
        }
        self.timer += dt;
        hooks.race_script(self.running, dt);
        for c in [&mut self.cooldowns.powerplay, &mut self.cooldowns.shortcut, &mut self.cooldowns.route_changer] {
            if 0.0 < *c {
                *c -= dt;
            }
        }
        for (a, o) in self.actors.iter_mut().zip(outputs.iter_mut()) {
            a.pre(o);
        }
        for ((a, i), o) in self.actors.iter_mut().zip(inputs).zip(outputs.iter_mut()) {
            a.update(i, o);
        }
        let mut armed = false;
        for ((a, i), o) in self.actors.iter_mut().zip(inputs).zip(outputs.iter_mut()) {
            a.post(i, o);
            if let Some(p) = a.pending_route() {
                if !armed {
                    armed = true;
                    arm(&mut self.cooldowns, p.kind, block, skill_center);
                }
            }
        }
        hooks.blackboards();
    }
}

/// `0x518e10`: the first actor with a pending route arms the cooldown of its kind with
/// `lerp(cooldown_skill0, cooldown_skill1, clamp(skill_center, 0, 1))`; the others are dropped.
pub fn arm(c: &mut Cooldowns, kind: RouteKind, b: &DifficultySetting, skill_center: f32) {
    let f = skill_center.clamp(0.0, 1.0);
    match kind {
        RouteKind::RouteChanger => c.route_changer = (b.route_changer_cooldown_skill1 - b.route_changer_cooldown_skill0) * f + b.route_changer_cooldown_skill0,
        RouteKind::Shortcut => c.shortcut = (b.shortcut_cooldown_skill1 - b.shortcut_cooldown_skill0) * f + b.shortcut_cooldown_skill0,
        RouteKind::Powerplay => c.powerplay = (b.powerplay_cooldown_skill1 - b.powerplay_cooldown_skill0) * f + b.powerplay_cooldown_skill0,
    }
}
