//! Continuous-collision policy of the studio's `cHavokToiResourceManager` (docs/review/05 section 9), as pure functions.
use crate::config::*;
use crate::math::V3;

/// Per-body record of accepted TOIs within a step: at most 4 normals and times (stride 0xb0 in the exe). [obs]
#[derive(Clone, Copy, Debug, Default)]
pub struct ToiHistory {
    normals: [V3; 4],
    times: [f32; 4],
    n: usize,
}

impl ToiHistory {
    pub fn clear(&mut self) {
        self.n = 0;
    }
    pub fn len(&self) -> usize {
        self.n
    }
    pub fn is_empty(&self) -> bool {
        self.n == 0
    }
    /// `0x540610`: stop accepting at `TOI_MAX_PER_BODY` stored events; reject when the new normal is within
    /// `TOI_REJECTION_DOT` of a stored one, or when a stored time exceeds the new time by more than `TOI_TIME_EPSILON`.
    pub fn accepts(&self, normal: V3, time: f32) -> bool {
        if self.n >= TOI_MAX_PER_BODY as usize {
            return false;
        }
        (0..self.n).all(|i| normal.dot(self.normals[i]) <= TOI_REJECTION_DOT && self.times[i] <= time + TOI_TIME_EPSILON)
    }
    pub fn push(&mut self, normal: V3, time: f32) {
        if self.n < 4 {
            self.normals[self.n] = normal;
            self.times[self.n] = time;
            self.n += 1;
        }
    }
}

/// Solver effort (minimum, maximum iterations) given the number of TOIs already processed this step (`+0xb14`). [obs]
pub fn effort(tois_this_step: u32) -> (u32, u32) {
    if tois_this_step > TOI_LOWEST_ITERATIONS_ABOVE {
        (0, 1)
    } else if tois_this_step > TOI_LOW_ITERATIONS_ABOVE {
        (1, 2)
    } else {
        (3, 4)
    }
}

/// Outcome of the policy for one TOI.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ToiGrant {
    pub effort: (u32, u32),
    pub limits: [f32; 4],
}

/// `0x540a90`: history test, then effort and limits. `None` = the TOI is dropped.
pub fn decide(history: &ToiHistory, normal: V3, time: f32, tois_this_step: u32) -> Option<ToiGrant> {
    history.accepts(normal, time).then(|| ToiGrant { effort: effort(tois_this_step), limits: TOI_LIMITS })
}

/// A time of impact that was applied.
#[derive(Clone, Copy, Debug)]
pub struct ToiEvent {
    pub body_a: crate::body::BodyId,
    pub body_b: crate::body::BodyId,
    /// Fraction of the step.
    pub time: f32,
    pub normal: V3,
    pub grant: ToiGrant,
}
