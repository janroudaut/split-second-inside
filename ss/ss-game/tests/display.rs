//! Interplay of the display loop, interpolation, rewind playback and camera state (decision C9).

use ss_camera::Camera;
use ss_game::{DisplayLoop, DisplayRate, Interpolate, StatePair};
use ss_rewind::{FrameHistory, Manager, Mode};

const TRM: u32 = 10;

#[derive(Clone)]
struct Cam(Camera);
impl Interpolate for Cam {
    fn lerp(&self, next: &Cam, a: f32) -> Cam {
        Cam(self.0.lerp(&next.0, a))
    }
}

/// Position = tick number while recording; replays restore recorded frames.
struct World {
    mgr: Manager,
    pos: f32,
    tick: f32,
    pair: StatePair<f32>,
    prev_idx: Option<u32>,
}

impl World {
    fn new() -> Self {
        Self { mgr: Manager::default(), pos: 0.0, tick: 0.0, pair: StatePair::new(0.0), prev_idx: None }
    }

    fn substep(&mut self, hist: &mut FrameHistory<f32>) {
        let was = self.mgr.mode();
        let (mut restored, mut idx) = (None, None);
        self.mgr.substep(|i| { restored = hist.frame(i).copied(); idx = Some(i); }, || {}, || {});
        if was == Mode::Recording {
            self.tick += 1.0;
            self.pos = self.tick;
            hist.record(self.pos);
            self.pair.push(self.pos);
        } else {
            self.pos = restored.unwrap();
            match (self.prev_idx, idx) {
                (None, _) => self.pair.teleport(self.pos),
                (Some(p), Some(i)) if p == i => self.pair.hold(),
                (Some(p), Some(i)) if i == p + 1 => self.pair.push(self.pos),
                _ => self.pair.teleport(self.pos),
            }
        }
        self.prev_idx = if self.mgr.mode() == Mode::Playback { idx } else { None };
    }
}

fn drive(w: &mut World, hist: &mut FrameHistory<f32>, l: &mut DisplayLoop, frames: usize, dt: f32, mut each: impl FnMut(&World, f32)) {
    for _ in 0..frames {
        let p = l.plan(dt, TRM);
        for _ in 0..p.ticks {
            let n = w.mgr.update(1);
            for _ in 0..n {
                w.substep(hist);
            }
        }
        each(w, p.alpha);
    }
}

#[test]
fn recording_at_240_is_smooth() {
    let (mut w, mut h) = (World::new(), FrameHistory::new());
    let mut l = DisplayLoop::new(DisplayRate::Hz240);
    let mut drawn = vec![];
    drive(&mut w, &mut h, &mut l, 40, 1.0 / 240.0, |w, a| drawn.push(w.pair.sample(a)));
    let steps: Vec<f32> = drawn.windows(2).map(|p| p[1] - p[0]).collect();
    assert!(steps.iter().skip(4).all(|s| (s - 0.25).abs() < 1e-3), "{steps:?}");
}

fn recorded(n: u32) -> (World, FrameHistory<f32>, DisplayLoop) {
    let (mut w, mut h) = (World::new(), FrameHistory::new());
    let mut l = DisplayLoop::new(DisplayRate::Hz120);
    drive(&mut w, &mut h, &mut l, (n * 2) as usize, 1.0 / 120.0, |_, _| {});
    assert_eq!(w.mgr.recorded_frames(), n);
    (w, h, l)
}

#[test]
fn playback_reads_history_without_modifying_it() {
    let (mut w, mut h, mut l) = recorded(100);
    let before: Vec<f32> = (0..100).map(|i| *h.frame(i).unwrap()).collect();
    w.mgr.request_playback(20);
    let mut drawn = vec![];
    drive(&mut w, &mut h, &mut l, 40, 1.0 / 120.0, |w, a| drawn.push(w.pair.sample(a)));
    assert_eq!((0..100).map(|i| *h.frame(i).unwrap()).collect::<Vec<_>>(), before);
    let steps: Vec<f32> = drawn.windows(2).map(|p| p[1] - p[0]).collect();
    assert!(steps.iter().skip(3).all(|s| (s - 0.5).abs() < 1e-3), "{steps:?}");
}

#[test]
fn playback_start_is_a_teleport_not_a_blend() {
    let (mut w, mut h, mut l) = recorded(100);
    w.mgr.request_playback(20);
    let mut first = None;
    drive(&mut w, &mut h, &mut l, 2, 1.0 / 120.0, |w, a| {
        if w.mgr.replaying() {
            first.get_or_insert(w.pair.sample(a));
        }
    });
    assert_eq!(first, Some(81.0));
}

#[test]
fn half_speed_playback_moves_half_as_fast_and_smoothly() {
    let (mut w, mut h, mut l) = recorded(100);
    w.mgr.set_half_speed(true);
    w.mgr.request_playback(20);
    let mut drawn = vec![];
    drive(&mut w, &mut h, &mut l, 40, 1.0 / 120.0, |w, a| drawn.push(w.pair.sample_span(2, a)));
    let steps: Vec<f32> = drawn.windows(2).map(|p| p[1] - p[0]).collect();
    assert!(steps.iter().skip(5).take(30).all(|s| (s - 0.25).abs() < 1e-3), "{steps:?}");
}

#[test]
fn loop_wrap_teleports() {
    let (mut w, mut h, mut l) = recorded(100);
    w.mgr.set_loop(true);
    w.mgr.request_playback(4);
    let mut drawn = vec![];
    drive(&mut w, &mut h, &mut l, 20, 1.0 / 60.0, |w, a| drawn.push(w.pair.sample(a)));
    assert_eq!(&drawn[..6], &[97.0, 97.0, 98.0, 99.0, 97.0, 97.0]);
}

#[test]
fn backward_stepping_interpolates_downwards() {
    let mut p = StatePair::new(10.0f32);
    for v in [9.0, 8.0] {
        p.push(v);
        assert_eq!(p.sample(0.5), v + 0.5);
    }
}

#[test]
fn camera_cut_and_blend() {
    let a = Cam(Camera::default());
    let b = Cam(Camera { pos: [10.0, 0.0, 0.0], ..Camera::default() });
    let mut p = StatePair::new(a);
    p.push(b.clone());
    assert_eq!(p.sample(0.5).0.pos[0], 5.0);
    p.teleport(Cam(Camera { pos: [100.0, 0.0, 0.0], ..Camera::default() }));
    assert_eq!(p.sample(0.5).0.pos[0], 100.0);
}
