//! Action arbitration of a driving context (`0xabdd50`, run from the context update through `0xa469d0` and `0xabdde0`): each action reports a priority
//! (vtable slot 6) and the first one strictly above `-1` and above all the earlier ones becomes the current action, whose update fills the output record.
//! Only the priorities that do not depend on the navigator are transcribed; `RespawnAction` (`0x52b090`) and `TurnAroundAction` (`0x52a6e0`) are not.

/// `cFollowCloseRacingLine` (`0x52be00`): constant, 0.1.
pub const FOLLOW_PRIORITY: f32 = 0.1;

/// `cHoldFormationAction` (`0x52a3b0`): 1.0 when the debug flag `0xd728a0` or the input record's byte `+0x1684` is set, else 0.
pub fn hold_formation_priority(debug_flag: bool, record_flag_1684: bool) -> f32 {
    if debug_flag || record_flag_1684 { 1.0 } else { 0.0 }
}

/// `cDriftAction` (`0x51f2c0`): 0 when the global `0xd72640` is clear or the record's byte `+0x16a2` is set; `None` otherwise (the drift-line code, not transcribed).
pub fn drift_priority(enabled: bool, record_flag_16a2: bool) -> Option<f32> {
    if !enabled || record_flag_16a2 { Some(0.0) } else { None }
}

/// `0xabdd50`: index of the action with the highest priority, the earliest on a tie; none when every priority is at most `-1`.
pub fn select(priorities: &[f32]) -> Option<usize> {
    let mut best = 0.0_f32 - 1.0;
    let mut pick = None;
    for (i, &p) in priorities.iter().enumerate() {
        if p > best {
            best = p;
            pick = Some(i);
        }
    }
    pick
}
