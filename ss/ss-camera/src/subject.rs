//! Camera subjects: the objects a behavior looks at or is placed relative to, addressed by id (0..15).

use crate::math::V3;

/// Pose a subject exposes through its virtual getters: position (slot 1) and rotation rows (slot 2, right, up, forward).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SubjectPose {
    pub pos: V3,
    pub rot: [V3; 3],
    /// Velocity (slot 3), read by the fixed-to-subject camera when it orients along the movement.
    pub vel: V3,
}

impl SubjectPose {
    pub fn at(pos: V3) -> SubjectPose {
        SubjectPose { pos, rot: crate::spline::IDENTITY, vel: [0.0; 3] }
    }
}

/// The 16-slot subject array every behavior receives.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Subjects {
    pub slots: [Option<SubjectPose>; 16],
}

impl Subjects {
    pub fn set(&mut self, id: usize, pose: SubjectPose) {
        self.slots[id] = Some(pose);
    }

    /// **[obs]** 0xa60d20, 0xa59280, 0xa59950, 0xa5bdf0: the requested slot, else slot 0, else nothing (the behavior does not run).
    pub fn resolve(&self, id: i32) -> Option<&SubjectPose> {
        usize::try_from(id).ok().and_then(|i| self.slots.get(i)).and_then(|s| s.as_ref()).or(self.slots[0].as_ref())
    }
}
