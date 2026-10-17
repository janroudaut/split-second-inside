//! Ordered call schedule of `0x4b2670`: pre-loop calls, the 18 substep groups, the 137 post-loop calls.
//! Addresses are those of the exe on disk; roles are [inf] unless stated.

/// Calls before the substep loop, in measured order (`0x4b4f90` prologue, then `0x4b2670`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PreCall {
    /// `0x7a9f40`, `0x78ad10`, `0x7a68e0`, `0x537d00`: roles unnamed.
    Prologue(u32),
    /// Game time `+0x1a740` accumulates `dt = ticks * 1/60` [inf].
    GameTime(f32),
    /// `0x53aaa0`, `0x53a4f0` with 1/60.
    PhysicsFrameStart,
    /// `0x7bdf30`: rewind machine, may request a replay.
    RewindMachine,
    /// `0x7bc2a0 0x7bbb10 0x7b2130 0x8c3e60 0x7a69b0 0x7aedb0 0x7b0370`.
    Preparations(u32),
    /// Observer `this+0x370`, slot `+0x10`, once before the loop.
    ObserverBegin,
}

pub const PROLOGUE: [u32; 4] = [0x7a9f40, 0x78ad10, 0x7a68e0, 0x537d00];
pub const PREPARATIONS: [u32; 7] = [0x7bc2a0, 0x7bbb10, 0x7b2130, 0x8c3e60, 0x7a69b0, 0x7aedb0, 0x7b0370];

/// The 18 groups of a substep, docs/review/03 §7, in order [obs].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SubstepGroup {
    /// `0x7bd820`: rewind frame counter.
    RewindFrameCount,
    /// `Phys frame every X frames`: when enabled and counter < X, the rest of the substep is skipped.
    PhysicsThrottle,
    /// Local dt = 1/60, times `dt Multiplier` if `Change Phys dt/On`.
    LocalDt,
    /// `0x53d0d0`, `0x7ad540` (string `Furniture Reclaim Mem`).
    OneShotAndReclaim,
    /// `0x8c3b00`: loop over 32 slots.
    VehicleLoopA,
    /// Only if replaying: `0x7ccdc0 0x7cca00 0x7cc170 0x7ca8b0` (+ `0x7c9760` Nemesis).
    RewindRestore,
    /// `0x8c3de0`: loop over 32 slots with lock.
    VehicleLoopLocked,
    /// `0x53a390(dt, time, index)`.
    PhysicsStep,
    /// `0x8c3d60`, `0x8c3ce0`.
    VehiclePostSteps,
    /// `0x7be150(dt)`.
    VehicleDtUpdate,
    /// `0x53a2e0`: contacts accumulated during the step.
    ContactProcessing,
    /// `0x7ad3b0 0x7abac0 0x7bbb50 0x8c4030 0x4bd520`.
    Cleanup,
    /// `0x53a580`, `0x53a010` (debug ray cast and flush).
    InspectionRay,
    /// `0x7ad390(dt)`, `0x53a2f0`, `0x8c4340`.
    ContactFlush,
    /// `0x7be400(dt)`: the "arcade" vehicle layer.
    ArcadeModel,
    /// Only if recording: `0x4afcd0 0x7cd060 0x7cc810 0x7cc490` (+ `0x7c9770` Nemesis).
    RewindRecord,
    /// `0x7ad990`.
    ResetFields,
    /// Observer `this+0x370`, slot `+0x14`.
    ObserverEnd,
}

use SubstepGroup::*;

pub const SUBSTEP_SCHEDULE: [SubstepGroup; 18] = [
    RewindFrameCount, PhysicsThrottle, LocalDt, OneShotAndReclaim, VehicleLoopA, RewindRestore, VehicleLoopLocked,
    PhysicsStep, VehiclePostSteps, VehicleDtUpdate, ContactProcessing, Cleanup, InspectionRay, ContactFlush,
    ArcadeModel, RewindRecord, ResetFields, ObserverEnd,
];

/// The 137 direct calls after the substep loop, in order [obs, `check_frame_order.py`]. The 11 indirect
/// calls of that range are not placed in the sequence [?].
pub const POST_LOOP_CALLS: [u32; 137] = [
    0x7bdd90, 0x7d8120, 0x555350, 0x5553b0, 0x7a7730, 0x7bd7c0, 0x4e0930, 0x4e0af0,
    0x8c34a0, 0x4cc080, 0xa79690, 0x7ca650, 0x5437c0, 0x8700f0, 0x544980, 0x7b2e60,
    0x78e490, 0x4d0310, 0x7cb590, 0x7cb650, 0x5824a0, 0x53c230, 0x7aba00, 0x7acc10,
    0x7acfd0, 0x7ae490, 0x7a7de0, 0x7a7850, 0x54abe0, 0x78e490, 0x7abb20, 0x794350,
    0x5765a0, 0x5765a0, 0x5765a0, 0x576500, 0x54bfd0, 0x7c0320, 0x7bd7c0, 0x4cffb0,
    0x7aabb0, 0x50cd80, 0x4cbf10, 0x4cc010, 0x7bd7c0, 0x446a30, 0x4d00e0, 0x78e490,
    0x4b9e80, 0x4cfca0, 0x4f1ef0, 0x870710, 0x870760, 0xab8870, 0x7be180, 0x518c70,
    0x7bd7c0, 0x78e270, 0xab8b50, 0x4cf7a0, 0x7b00a0, 0x7aea10, 0x7990b0, 0x4cd610,
    0x794ce0, 0x78e490, 0x4cf720, 0x7988d0, 0x4e0260, 0x794200, 0x794200, 0x794350,
    0x8b5390, 0x4bee50, 0x4467e0, 0x786ea0, 0x785360, 0x4bb440, 0x556580, 0x797120,
    0xab6cd0, 0x4467f0, 0x79a530, 0x4aa6b0, 0x4b8dd0, 0x4aa6c0, 0x7b1490, 0x4b0290,
    0x7b1d10, 0x88a3e0, 0x4b1c20, 0x4b17e0, 0x7566f7, 0x794350, 0x794350, 0x7c45d0,
    0x757756, 0x50b370, 0x50aac0, 0x7c45d0, 0x756694, 0x757756, 0x7566f7, 0x794200,
    0x794200, 0x794200, 0x794350, 0x794350, 0x7c45d0, 0x757756, 0x78e490, 0x4467e0,
    0x44b8c0, 0x7566f7, 0x50b370, 0x50aac0, 0x7c45d0, 0x756694, 0x4b10c0, 0x756694,
    0x756694, 0x78b980, 0x56a680, 0x4c83e0, 0x799090, 0x7bd7c0, 0x79bde0, 0x4bf180,
    0x7af390, 0x8b3f60, 0x8c3cb0, 0x4e0af0, 0x7af3f0, 0x4b02e0, 0x7990b0, 0x79a5b0,
    0x4b02e0,
];

/// One post-loop call: `no` is the 1-based position used by the chapter's anchor table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PostCall {
    pub no: usize,
    pub addr: u32,
}

impl PostCall {
    pub fn all() -> impl Iterator<Item = PostCall> {
        POST_LOOP_CALLS.iter().enumerate().map(|(i, &addr)| PostCall { no: i + 1, addr })
    }

    /// Names only for roles documented in the chapter; every other target stays `None` [?].
    pub fn name(&self) -> Option<&'static str> {
        Some(match self.addr {
            0x7bdd90 => "RewindMachineStep",
            0x5824a0 => "CameraTimelineManager",
            0x7bd7c0 => "ReplayPredicate",
            0x794200 => "ActiveViewCount",
            0x50b370 | 0x50aac0 => "StreamingFrustum",
            0x7c45d0 => "BuildPlayerViews",
            _ => return None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chapter_anchors() {
        let at = |no: usize| POST_LOOP_CALLS[no - 1];
        assert_eq!(at(1), 0x7bdd90);
        assert_eq!(at(21), 0x5824a0);
        for no in [6, 39, 45, 57, 126] {
            assert_eq!(at(no), 0x7bd7c0);
        }
        for no in [70, 71, 104, 105, 106] {
            assert_eq!(at(no), 0x794200);
        }
        for no in [96, 100, 109, 117] {
            assert_eq!(at(no), 0x7c45d0);
        }
        assert_eq!((at(98), at(99), at(115), at(116)), (0x50b370, 0x50aac0, 0x50b370, 0x50aac0));
        assert_eq!((at(124), at(125)), (0x4c83e0, 0x799090));
        assert_eq!((at(134), at(137)), (0x4b02e0, 0x4b02e0));
    }

    #[test]
    fn counts_and_no_device_calls() {
        let n = |a| POST_LOOP_CALLS.iter().filter(|&&x| x == a).count();
        assert_eq!((n(0x7c45d0), n(0x50aac0), n(0x794200)), (4, 2, 5));
        assert!(POST_LOOP_CALLS.iter().all(|a| !(0x50e000..0x50ee00).contains(a)));
    }

    #[test]
    fn cameras_before_views() {
        let first = |a| POST_LOOP_CALLS.iter().position(|&x| x == a).unwrap();
        assert!(first(0x5824a0) < first(0x7c45d0));
    }

    #[test]
    fn substep_schedule_matches_chapter_order() {
        let pos = |g| SUBSTEP_SCHEDULE.iter().position(|&x| x == g).unwrap();
        assert!(pos(RewindRestore) < pos(PhysicsStep) && pos(PhysicsStep) < pos(RewindRecord));
        assert!(pos(VehicleLoopLocked) < pos(PhysicsStep) && pos(PhysicsStep) < pos(VehiclePostSteps));
        assert!(pos(PhysicsStep) < pos(ContactProcessing) && pos(ArcadeModel) < pos(RewindRecord));
        assert_eq!((pos(RewindFrameCount), pos(ObserverEnd)), (0, 17));
    }
}
