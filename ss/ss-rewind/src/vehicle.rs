//! `cVehicleRewindTimeManager` (docs/13 §3-4): frame ring of 32 vehicle slots, event ring of detached parts.

use crate::manager::{FrameHistory, Subsystem};
use crate::ring::Ring;

pub const SLOTS: usize = 32;
pub const EVENT_CAPACITY: usize = 800;
/// Playback derives velocity as a finite difference at 60 Hz [obs].
pub const RATE: f32 = 60.0;

/// One frame, 0x400 bytes: position xyz + flags per slot, then a quaternion per slot [obs].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VehicleFrame {
    pub pos: [[f32; 3]; SLOTS],
    pub flags: [u32; SLOTS],
    pub quat: [[f32; 4]; SLOTS],
}

impl Default for VehicleFrame {
    fn default() -> Self {
        Self { pos: [[0.0; 3]; SLOTS], flags: [0; SLOTS], quat: [[0.0, 0.0, 0.0, 1.0]; SLOTS] }
    }
}

/// One detached-part record, 0x4c bytes: four 16-byte-aligned vectors, vehicle index, time, flag [obs].
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct PartEvent {
    pub vectors: [[f32; 4]; 4],
    pub vehicle: u32,
    pub time: f32,
    pub flag: u32,
}

#[derive(Default)]
pub struct VehicleRewind {
    frames: FrameHistory<VehicleFrame>,
    events: Ring<PartEvent>,
}

impl Default for Ring<PartEvent> {
    fn default() -> Self {
        Ring::new(EVENT_CAPACITY)
    }
}

impl VehicleRewind {
    /// `0x7cd060`: one frame and the part events logged with it.
    pub fn record(&mut self, frame: VehicleFrame, events: &[PartEvent]) {
        self.frames.record(frame);
        events.iter().for_each(|e| self.events.push(*e));
    }

    /// `0x7ccdc0`: the frame to restore; index from `Manager::step_playback`.
    pub fn frame(&self, i: u32) -> Option<&VehicleFrame> {
        self.frames.frame(i)
    }

    /// Velocity of the first playback frame: `(next.pos - pos) * 60` per slot.
    pub fn velocity(&self, i: u32) -> Option<[[f32; 3]; SLOTS]> {
        let (a, b) = (self.frame(i)?, self.frame(i + 1)?);
        Some(std::array::from_fn(|s| std::array::from_fn(|k| (b.pos[s][k] - a.pos[s][k]) * RATE)))
    }

    /// `0x7ccb20`: events whose time equals the replay time recreate their part.
    pub fn events_at(&self, time: f32) -> impl Iterator<Item = &PartEvent> {
        self.events.iter().filter(move |e| e.time == time)
    }

    pub fn event_count(&self) -> usize {
        self.events.len()
    }
}

impl Subsystem for VehicleRewind {
    fn reset_for_recording(&mut self) {
        self.frames.reset_for_recording();
        self.events.clear();
    }
    fn resume_recording(&mut self) {
        self.frames.resume_recording();
    }
    fn reset_for_playing_back(&mut self, frames_back: u32) {
        self.frames.reset_for_playing_back(frames_back);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn record_sizes_match_the_exe() {
        assert_eq!(size_of::<VehicleFrame>(), 0x400);
        assert_eq!(size_of::<PartEvent>(), 0x4c);
    }

    fn frame(n: u32) -> VehicleFrame {
        let mut f = VehicleFrame::default();
        f.pos[3] = [n as f32, 0.0, -(n as f32)];
        f.flags[3] = n;
        f
    }

    #[test]
    fn rings_wrap_at_360_and_800() {
        let mut v = VehicleRewind::default();
        for n in 0..400 {
            let e = PartEvent { time: n as f32, ..Default::default() };
            v.record(frame(n), &[e, e, e]);
        }
        assert_eq!(v.frame(0).unwrap().flags[3], 40);
        assert_eq!(v.frame(359).unwrap().flags[3], 399);
        assert!(v.frame(360).is_none());
        assert_eq!(v.event_count(), EVENT_CAPACITY);
        assert_eq!(v.events_at(0.0).count(), 0);
        assert_eq!(v.events_at(399.0).count(), 3);
    }

    #[test]
    fn velocity_is_position_delta_times_60() {
        let mut v = VehicleRewind::default();
        v.record(frame(1), &[]);
        v.record(frame(3), &[]);
        let vel = v.velocity(0).unwrap();
        assert_eq!(vel[3], [120.0, 0.0, -120.0]);
        assert!(v.velocity(1).is_none());
    }

    #[test]
    fn reset_for_recording_clears_both_rings() {
        let mut v = VehicleRewind::default();
        v.record(frame(1), &[PartEvent::default()]);
        v.reset_for_recording();
        assert!(v.frame(0).is_none() && v.event_count() == 0);
    }
}
