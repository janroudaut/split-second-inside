//! Central rewind state (object `+0x1a8`, docs/13 §6) and the common subsystem interface (docs/13 §1).

use crate::ring::Ring;

/// The three pure virtual methods of `cRewindTimeSubsystem` [obs].
pub trait Subsystem {
    /// `RewindTimeResetForRecording`: clears the history, then resumes recording.
    fn reset_for_recording(&mut self);
    /// `RewindTimeResumeRecording`: recording flag on, playing-back flag off.
    fn resume_recording(&mut self);
    /// `RewindTimeResetForPlayingBack(time)`: playback of the last `frames_back` frames.
    fn reset_for_playing_back(&mut self, frames_back: u32);
}

pub const MAX_SUBSYSTEMS: usize = 64;
pub const HISTORY_FRAMES: u32 = 360;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Recording,
    Playback,
}

pub struct Manager {
    subs: Vec<Box<dyn Subsystem>>,
    mode: Mode,
    frame_counter: u32,
    recorded: u32,
    loop_flag: bool,
    half_speed: bool,
    pending: Option<u32>,
    span: u32,
    pos: u32,
    phase: bool,
}

impl Default for Manager {
    fn default() -> Self {
        Self {
            subs: Vec::new(),
            mode: Mode::Recording,
            frame_counter: 0,
            recorded: 0,
            loop_flag: false,
            half_speed: false,
            pending: None,
            span: 0,
            pos: 0,
            phase: false,
        }
    }
}

impl Manager {
    /// Table of at most 64 subsystems; `None` when full.
    pub fn register(&mut self, s: Box<dyn Subsystem>) -> Option<usize> {
        if self.subs.len() == MAX_SUBSYSTEMS {
            return None;
        }
        self.subs.push(s);
        Some(self.subs.len() - 1)
    }

    pub fn mode(&self) -> Mode {
        self.mode
    }

    /// `0x7bd7c0`.
    pub fn replaying(&self) -> bool {
        self.mode == Mode::Playback
    }

    /// `0x7bdd20`: frames recorded so far.
    pub fn last_frame(&self) -> u32 {
        self.frame_counter
    }

    /// `0x7bdce0` [inf]: the recording counter, or the position inside the replayed segment.
    pub fn current_frame(&self) -> u32 {
        match self.mode {
            Mode::Recording => self.frame_counter,
            Mode::Playback => self.frame_counter - self.span + self.pos,
        }
    }

    pub fn recorded_frames(&self) -> u32 {
        self.recorded
    }

    /// `0x7bd7e0`. TODO [?]: meaning at the end of playback (replay vs return to recording) is not measured;
    /// modelled as: set = the segment replays, clear = recording resumes.
    pub fn set_loop(&mut self, on: bool) {
        self.loop_flag = on;
    }

    /// `0x7bd7f0` (field `+0x10c`): playback restores a new frame every second step.
    pub fn set_half_speed(&mut self, on: bool) {
        self.half_speed = on;
    }

    pub fn half_speed(&self) -> bool {
        self.half_speed
    }

    /// `0x7bd930`.
    pub fn restart(&mut self) {
        self.subs.iter_mut().for_each(|s| s.reset_for_recording());
        (self.mode, self.frame_counter, self.recorded, self.pending) = (Mode::Recording, 0, 0, None);
    }

    /// `0x7bd820`: counts one recorded step; no-op while replaying.
    pub fn count_frame(&mut self) {
        if self.mode == Mode::Recording {
            self.frame_counter += 1;
            self.recorded = (self.recorded + 1).min(HISTORY_FRAMES);
        }
    }

    /// `0x7bde10(n)`: asks for a playback of the last `n` frames, bounded by the history. Returns the span granted.
    pub fn request_playback(&mut self, n: u32) -> u32 {
        let n = n.min(self.recorded);
        self.pending = (n > 0).then_some(n);
        n
    }

    /// `0x7bdea0(ticks)`: applies a pending request; returns `ticks` when recording, 1 when replaying [inf].
    pub fn update(&mut self, ticks: u32) -> u32 {
        if let Some(n) = self.pending.take() {
            self.subs.iter_mut().for_each(|s| s.reset_for_playing_back(n));
            (self.mode, self.span, self.pos, self.phase) = (Mode::Playback, n, 0, false);
        }
        if self.mode == Mode::Playback { 1 } else { ticks }
    }

    /// One replayed substep: index, counted from the oldest recorded frame of the history, of the frame to restore.
    pub fn step_playback(&mut self) -> Option<u32> {
        if self.mode != Mode::Playback {
            return None;
        }
        let idx = self.recorded - self.span + self.pos;
        let advance = !self.half_speed || self.phase;
        self.phase = !self.phase;
        if advance {
            self.pos += 1;
            if self.pos == self.span {
                if self.loop_flag {
                    self.pos = 0;
                } else {
                    self.stop_playback();
                }
            }
        }
        Some(idx)
    }

    /// Back to recording; the history is kept.
    pub fn stop_playback(&mut self) {
        if self.mode == Mode::Playback {
            self.subs.iter_mut().for_each(|s| s.resume_recording());
            self.mode = Mode::Recording;
        }
    }

    /// One simulation substep: count, [restore if replaying], physics, [record if recording].
    /// The mode is read once at the start; restore always precedes the physics step and record follows it.
    pub fn substep(&mut self, restore: impl FnOnce(u32), physics: impl FnOnce(), record: impl FnOnce()) {
        let replaying = self.replaying();
        self.count_frame();
        if let Some(i) = self.step_playback() {
            restore(i);
        }
        physics();
        if !replaying {
            record();
        }
    }
}

/// Generic frame history of one subsystem: a 360-slot ring plus the playback window.
pub struct FrameHistory<S> {
    ring: Ring<S>,
    recording: bool,
    window_start: usize,
}

impl<S> FrameHistory<S> {
    pub fn new() -> Self {
        Self { ring: Ring::new(HISTORY_FRAMES as usize), recording: true, window_start: 0 }
    }

    pub fn recording(&self) -> bool {
        self.recording
    }

    pub fn record(&mut self, s: S) {
        debug_assert!(self.recording);
        self.ring.push(s);
    }

    /// Frame `i` counted from the oldest recorded frame (the index `Manager::step_playback` returns).
    pub fn frame(&self, i: u32) -> Option<&S> {
        self.ring.get(i as usize)
    }

    pub fn len(&self) -> usize {
        self.ring.len()
    }

    pub fn is_empty(&self) -> bool {
        self.ring.is_empty()
    }

    pub fn window_start(&self) -> usize {
        self.window_start
    }
}

impl<S> Default for FrameHistory<S> {
    fn default() -> Self {
        Self::new()
    }
}

impl<S> Subsystem for FrameHistory<S> {
    fn reset_for_recording(&mut self) {
        self.ring.clear();
        self.resume_recording();
    }

    fn resume_recording(&mut self) {
        self.recording = true;
    }

    fn reset_for_playing_back(&mut self, frames_back: u32) {
        self.recording = false;
        self.window_start = self.ring.len().saturating_sub(frames_back as usize);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;

    type Shared = Rc<RefCell<FrameHistory<u32>>>;

    struct Handle(Shared);
    impl Subsystem for Handle {
        fn reset_for_recording(&mut self) {
            self.0.borrow_mut().reset_for_recording()
        }
        fn resume_recording(&mut self) {
            self.0.borrow_mut().resume_recording()
        }
        fn reset_for_playing_back(&mut self, n: u32) {
            self.0.borrow_mut().reset_for_playing_back(n)
        }
    }

    fn rig() -> (Manager, Shared) {
        let h: Shared = Rc::default();
        let mut m = Manager::default();
        m.register(Box::new(Handle(h.clone())));
        (m, h)
    }

    /// Records the world value `world`, which the physics step increments.
    fn run_record(m: &mut Manager, h: &Shared, world: &mut u32, steps: u32) {
        for _ in 0..steps {
            let w = RefCell::new(&mut *world);
            m.substep(|_| unreachable!(), || **w.borrow_mut() += 1, || h.borrow_mut().record(**w.borrow()));
        }
    }

    #[test]
    fn restore_is_exact_and_precedes_physics() {
        let (mut m, h) = rig();
        let mut world = 0;
        run_record(&mut m, &h, &mut world, 500);
        assert_eq!((m.recorded_frames(), h.borrow().len(), m.last_frame()), (360, 360, 500));
        assert_eq!(m.request_playback(100), 100);
        assert_eq!(m.update(2), 1);
        assert!(!h.borrow().recording());
        let mut seen = vec![];
        for _ in 0..100 {
            let mut order = vec![];
            let o = RefCell::new(&mut order);
            m.substep(|i| { o.borrow_mut().push('r'); seen.push(*h.borrow().frame(i).unwrap()) }, || o.borrow_mut().push('p'), || o.borrow_mut().push('x'));
            assert_eq!(order, ['r', 'p']);
        }
        assert_eq!(seen, (401..=500).collect::<Vec<_>>());
        assert_eq!(m.mode(), Mode::Recording);
        assert!(h.borrow().recording());
    }

    #[test]
    fn request_clamped_to_history() {
        let (mut m, h) = rig();
        let mut w = 0;
        run_record(&mut m, &h, &mut w, 50);
        assert_eq!(m.request_playback(999), 50);
        let (mut m2, _h2) = rig();
        assert_eq!(m2.request_playback(10), 0);
        assert_eq!(m2.update(2), 2);
    }

    #[test]
    fn half_speed_restores_each_frame_twice() {
        let (mut m, h) = rig();
        let mut w = 0;
        run_record(&mut m, &h, &mut w, 20);
        m.set_half_speed(true);
        m.request_playback(3);
        m.update(2);
        let mut idx = vec![];
        for _ in 0..6 {
            m.substep(|i| idx.push(i), || {}, || {});
        }
        assert_eq!(idx, [17, 17, 18, 18, 19, 19]);
        assert_eq!(m.mode(), Mode::Recording);
    }

    #[test]
    fn loop_flag_replays_segment() {
        let (mut m, h) = rig();
        let mut w = 0;
        run_record(&mut m, &h, &mut w, 20);
        m.set_loop(true);
        m.request_playback(2);
        m.update(2);
        let mut idx = vec![];
        for _ in 0..5 {
            m.substep(|i| idx.push(i), || {}, || {});
        }
        assert_eq!(idx, [18, 19, 18, 19, 18]);
        m.stop_playback();
        assert_eq!(m.mode(), Mode::Recording);
    }

    #[test]
    fn frame_counter_frozen_while_replaying_and_restart_clears() {
        let (mut m, h) = rig();
        let mut w = 0;
        run_record(&mut m, &h, &mut w, 10);
        m.request_playback(5);
        m.update(2);
        m.substep(|_| {}, || {}, || {});
        assert_eq!(m.last_frame(), 10);
        m.restart();
        assert_eq!((m.last_frame(), m.recorded_frames(), h.borrow().len()), (0, 0, 0));
    }

    #[test]
    fn at_most_64_subsystems() {
        let mut m = Manager::default();
        for _ in 0..64 {
            assert!(m.register(Box::new(FrameHistory::<u8>::new())).is_some());
        }
        assert!(m.register(Box::new(FrameHistory::<u8>::new())).is_none());
    }
}
