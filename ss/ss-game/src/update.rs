//! `0x417940` Update -> `0x4b4f90` -> fixed-step runner `0x4b2670`, as a schedule driven through a host trait.

use crate::clock::{STEP, TickOverrides};
use crate::schedule::{POST_LOOP_CALLS, PREPARATIONS, PROLOGUE, PostCall, PreCall, SUBSTEP_SCHEDULE, SubstepGroup};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SubstepCtx {
    pub dt: f32,
    /// Sum of the local dt of the previous substeps of this update. TODO [?]: initial value and exact
    /// accumulation point inside the substep are not measured.
    pub time: f32,
    pub index: u32,
}

pub trait UpdateHost {
    fn pre(&mut self, call: PreCall);
    /// `0x7bdea0(ticks)`: `ticks` when recording; a segment duration (or 1) when replaying [inf].
    fn substep_count(&mut self, ticks: u32) -> u32;
    /// `0x7bd7c0`.
    fn replaying(&self) -> bool;
    /// `Phys frame every X frames` test: true skips the rest of the substep.
    fn physics_throttled(&mut self) -> bool {
        false
    }
    /// `Physics/Change Phys dt/dt Multiplier` when `Change Phys dt/On`.
    fn dt_multiplier(&self) -> Option<f32> {
        None
    }
    /// Every group except `PhysicsThrottle` and `LocalDt`, which the runner resolves itself.
    fn substep(&mut self, group: SubstepGroup, ctx: &SubstepCtx);
    fn post(&mut self, call: PostCall);
}

/// One `Update(ticks)`. Rendering is not part of it: it happens once, after this returns.
/// TODO [?]: the debug-freeze branch (`0x4b2120`, `0x4af810`) is not modelled.
pub fn run_update<H: UpdateHost>(h: &mut H, ticks: u32, ov: &TickOverrides) {
    for a in PROLOGUE {
        h.pre(PreCall::Prologue(a));
    }
    let ticks = ov.apply(ticks);
    let total_dt = ticks as f32 * STEP;
    h.pre(PreCall::GameTime(total_dt));
    h.pre(PreCall::PhysicsFrameStart);
    h.pre(PreCall::RewindMachine);
    let n = h.substep_count(ticks);
    for a in PREPARATIONS {
        h.pre(PreCall::Preparations(a));
    }
    h.pre(PreCall::ObserverBegin);
    let mut time = 0.0;
    'sub: for index in 0..n {
        let mut dt = STEP;
        for g in SUBSTEP_SCHEDULE {
            match g {
                SubstepGroup::PhysicsThrottle => {
                    if h.physics_throttled() {
                        continue 'sub;
                    }
                }
                SubstepGroup::LocalDt => dt = STEP * h.dt_multiplier().unwrap_or(1.0),
                SubstepGroup::RewindRestore if !h.replaying() => {}
                SubstepGroup::RewindRecord if h.replaying() => {}
                g => h.substep(g, &SubstepCtx { dt, time, index }),
            }
        }
        time += dt;
    }
    debug_assert_eq!(POST_LOOP_CALLS.len(), 137);
    for c in PostCall::all() {
        h.post(c);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clock::{FrameHost, FrameLoop, TICK_RATE_MAX};

    #[derive(Default)]
    struct Rec {
        log: Vec<String>,
        replay: bool,
        throttle_every_other: bool,
        n_calls: u32,
        substeps: Vec<(SubstepGroup, SubstepCtx)>,
        post: Vec<u32>,
        pre: Vec<PreCall>,
    }

    impl UpdateHost for Rec {
        fn pre(&mut self, c: PreCall) {
            self.pre.push(c);
        }
        fn substep_count(&mut self, t: u32) -> u32 {
            self.n_calls += 1;
            if self.replay { 1 } else { t }
        }
        fn replaying(&self) -> bool {
            self.replay
        }
        fn physics_throttled(&mut self) -> bool {
            self.throttle_every_other && {
                self.n_calls += 1;
                self.n_calls.is_multiple_of(2)
            }
        }
        fn substep(&mut self, g: SubstepGroup, c: &SubstepCtx) {
            self.substeps.push((g, *c));
            self.log.push(format!("sub:{g:?}"));
        }
        fn post(&mut self, c: PostCall) {
            self.post.push(c.addr);
            self.log.push("post".into());
        }
    }

    impl FrameHost for Rec {
        fn sleep_ms(&mut self, _: u32) {
            self.log.push("sleep".into());
        }
        fn pump(&mut self) {
            self.log.push("pump".into());
        }
        fn update(&mut self, ticks: u32) {
            self.log.push("update".into());
            run_update(self, ticks, &TickOverrides::default());
        }
        fn render(&mut self) {
            self.log.push("render".into());
        }
    }

    #[test]
    fn two_substeps_per_slice_then_137_posts() {
        let mut h = Rec::default();
        run_update(&mut h, 2, &TickOverrides::default());
        let physics: Vec<_> = h.substeps.iter().filter(|(g, _)| *g == SubstepGroup::PhysicsStep).collect();
        assert_eq!(physics.len(), 2);
        assert_eq!(physics[0].1, SubstepCtx { dt: STEP, time: 0.0, index: 0 });
        assert_eq!(physics[1].1.time, STEP);
        assert_eq!(h.post.len(), 137);
        assert_eq!(h.post, POST_LOOP_CALLS);
    }

    #[test]
    fn substep_order_restore_physics_record() {
        let mut h = Rec { replay: true, ..Rec::default() };
        run_update(&mut h, 2, &TickOverrides::default());
        let g: Vec<_> = h.substeps.iter().map(|x| x.0).collect();
        assert!(g.contains(&SubstepGroup::RewindRestore) && !g.contains(&SubstepGroup::RewindRecord));
        assert!(g.iter().position(|&x| x == SubstepGroup::RewindRestore) < g.iter().position(|&x| x == SubstepGroup::PhysicsStep));
        let mut h = Rec::default();
        run_update(&mut h, 2, &TickOverrides::default());
        let g: Vec<_> = h.substeps.iter().map(|x| x.0).collect();
        assert!(!g.contains(&SubstepGroup::RewindRestore));
        let (p, r) = (g.iter().position(|&x| x == SubstepGroup::PhysicsStep), g.iter().position(|&x| x == SubstepGroup::RewindRecord));
        assert!(p < r && r.is_some());
    }

    #[test]
    fn throttle_skips_rest_of_substep() {
        let mut h = Rec { throttle_every_other: true, ..Rec::default() };
        run_update(&mut h, 4, &TickOverrides::default());
        let n = h.substeps.iter().filter(|(g, _)| *g == SubstepGroup::PhysicsStep).count();
        assert!(n < 4 && n > 0, "{n}");
        assert!(h.log.iter().filter(|l| *l == "sub:RewindFrameCount").count() == 4);
    }

    #[test]
    fn fix_tick_rate_changes_substeps() {
        let mut h = Rec::default();
        run_update(&mut h, 2, &TickOverrides { fix_tick_rate: 3, ..Default::default() });
        assert_eq!(h.substeps.iter().filter(|(g, _)| *g == SubstepGroup::PhysicsStep).count(), 3);
    }

    #[test]
    fn render_once_after_update_never_in_substep() {
        let mut h = Rec::default();
        let mut l = FrameLoop::default();
        l.frame(0.09, TICK_RATE_MAX, &mut h);
        let at = |s: &str| h.log.iter().position(|x| x == s).unwrap();
        assert_eq!(h.log.iter().filter(|x| *x == "render").count(), 1);
        assert_eq!(h.log.iter().filter(|x| *x == "pump").count(), 1);
        assert!(at("pump") < at("update") && at("update") < at("sub:PhysicsStep"));
        assert_eq!(at("render"), h.log.len() - 1);
        assert_eq!(h.substeps.iter().filter(|(g, _)| *g == SubstepGroup::PhysicsStep).count(), 4);
    }

    #[test]
    fn pre_order() {
        let mut h = Rec::default();
        run_update(&mut h, 2, &TickOverrides::default());
        assert_eq!(h.pre[0], PreCall::Prologue(0x7a9f40));
        assert_eq!(h.pre[4], PreCall::GameTime(2.0 * STEP));
        assert_eq!(h.pre[5..7], [PreCall::PhysicsFrameStart, PreCall::RewindMachine]);
        assert_eq!(*h.pre.last().unwrap(), PreCall::ObserverBegin);
    }
}
