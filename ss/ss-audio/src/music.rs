//! Race music: which section plays and how sections change. The sections are FMOD events (`Music/<Track>/RaceSection01..03`,
//! `RaceSectionDash`, `ResultScreen`, `FinishStingers/*`, docs/42 section 1.2); the rule that picks one is game code in the
//! original (`0x83d1e0`, strings `Music/%s/RaceSection0%d`, tweaks `Audio/Music/Quick Fade Time`, `Slow Fade Time`, `Picker/Race Section`)
//! and its values are not decoded, so the rule below is **[inf]** and the fade times are placeholders.
use crate::feed::Feed;
use crate::mixer::{Clip, Mixer, VoiceId, VoiceParams};
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum MusicCue {
    Race1,
    Race2,
    Race3,
    Dash,
    Win1,
    Win2,
    Win3,
    Lose,
    Result,
}

/// Fraction of the final lap after which the "dash to finish" loop replaces the last intensity layer.
pub const DASH_FROM: f32 = 0.85;
pub const QUICK_FADE_S: f32 = 1.0;
pub const SLOW_FADE_S: f32 = 3.0;

impl MusicCue {
    pub fn is_stinger(self) -> bool {
        matches!(self, MusicCue::Win1 | MusicCue::Win2 | MusicCue::Win3 | MusicCue::Lose)
    }

    /// Intensity rises with the lap (layer 1 on the first lap, 3 on the last), the dash replaces layer 3 near the line, the
    /// stinger of the finishing place plays once, then the result loop.
    pub fn wanted(f: &Feed) -> Option<MusicCue> {
        if f.finished {
            return Some(match f.place {
                1 => MusicCue::Win1,
                2 => MusicCue::Win2,
                3 => MusicCue::Win3,
                _ => MusicCue::Lose,
            });
        }
        if !f.racing {
            return None;
        }
        let last = f.lap >= f.laps.max(1);
        Some(match (f.lap, last) {
            (_, true) if f.lap_progress >= DASH_FROM => MusicCue::Dash,
            (_, true) if f.laps > 1 => MusicCue::Race3,
            (l, _) if l >= 2 => MusicCue::Race2,
            _ => MusicCue::Race1,
        })
    }
}

struct Active {
    cue: MusicCue,
    voice: VoiceId,
    gain: f32,
    target: f32,
}

#[derive(Default)]
pub struct Music {
    pub clips: HashMap<MusicCue, Clip>,
    active: Vec<Active>,
    current: Option<MusicCue>,
    /// How many times each cue was started.
    pub started: HashMap<MusicCue, u32>,
}

impl Music {
    /// Moves the fades by `dt`, starts the cue the feed wants (a missing clip leaves the music silent) and frees faded-out voices.
    pub fn update(&mut self, mixer: &mut Mixer, f: &Feed) {
        let want = MusicCue::wanted(f);
        if want != self.current {
            self.current = want;
            for a in &mut self.active {
                if !a.cue.is_stinger() {
                    a.target = 0.0;
                }
            }
            if let Some(cue) = want.filter(|c| !self.active.iter().any(|a| a.cue == *c && a.target > 0.0)) {
                if let Some(clip) = self.clips.get(&cue) {
                    let fast = matches!(cue, MusicCue::Dash) || cue.is_stinger();
                    let voice = mixer.play(clip.clone(), VoiceParams { gain: 0.0, pan: 0.0, pitch: 1.0 }, !cue.is_stinger());
                    self.active.push(Active { cue, voice, gain: if fast { 1.0 } else { 0.0 }, target: 1.0 });
                    *self.started.entry(cue).or_default() += 1;
                }
            }
        }
        // after a stinger the result loop takes over
        if f.finished && self.current.is_some_and(MusicCue::is_stinger) && !self.active.iter().any(|a| a.cue == MusicCue::Result) {
            let over = self.active.iter().all(|a| !a.cue.is_stinger() || !mixer.is_playing(a.voice));
            if let (true, Some(clip)) = (over, self.clips.get(&MusicCue::Result)) {
                let voice = mixer.play(clip.clone(), VoiceParams { gain: 0.0, pan: 0.0, pitch: 1.0 }, true);
                self.active.push(Active { cue: MusicCue::Result, voice, gain: 0.0, target: 1.0 });
                *self.started.entry(MusicCue::Result).or_default() += 1;
            }
        }
        for a in &mut self.active {
            let rate = f.dt / if a.target > a.gain { QUICK_FADE_S } else { SLOW_FADE_S };
            a.gain = if a.target > a.gain { (a.gain + rate).min(a.target) } else { (a.gain - rate).max(a.target) };
            mixer.set(a.voice, VoiceParams { gain: a.gain, pan: 0.0, pitch: 1.0 });
        }
        self.active.retain(|a| {
            let keep = mixer.is_playing(a.voice) && !(a.target == 0.0 && a.gain == 0.0);
            if !keep {
                mixer.stop(a.voice);
            }
            keep
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn feed(lap: u8, p: f32) -> Feed {
        Feed { racing: true, lap, laps: 3, lap_progress: p, ..Feed::default() }
    }

    #[test]
    fn sections_follow_the_laps() {
        assert_eq!(MusicCue::wanted(&Feed::default()), None);
        assert_eq!(MusicCue::wanted(&feed(1, 0.5)), Some(MusicCue::Race1));
        assert_eq!(MusicCue::wanted(&feed(2, 0.0)), Some(MusicCue::Race2));
        assert_eq!(MusicCue::wanted(&feed(3, 0.2)), Some(MusicCue::Race3));
        assert_eq!(MusicCue::wanted(&feed(3, 0.9)), Some(MusicCue::Dash));
        assert_eq!(MusicCue::wanted(&Feed { finished: true, place: 2, ..feed(3, 0.0) }), Some(MusicCue::Win2));
        assert_eq!(MusicCue::wanted(&Feed { finished: true, place: 6, ..feed(3, 0.0) }), Some(MusicCue::Lose));
    }

    #[test]
    fn crossfade_and_stinger_then_result() {
        let clip = |n: usize| Clip { data: vec![0.1; n].into(), channels: 1, rate: 100, loop_frames: None };
        let mut m = Music::default();
        for c in [MusicCue::Race1, MusicCue::Race2, MusicCue::Win1, MusicCue::Result] {
            m.clips.insert(c, clip(if c == MusicCue::Win1 { 50 } else { 1000 }));
        }
        let mut mx = Mixer::new(100);
        let mut f = feed(1, 0.1);
        f.dt = 0.1;
        m.update(&mut mx, &f);
        let mut out = [0.0; 20];
        for _ in 0..5 {
            m.update(&mut mx, &f);
            mx.render(&mut out);
        }
        f.lap = 2;
        for _ in 0..40 {
            m.update(&mut mx, &f);
            mx.render(&mut out);
        }
        assert_eq!(m.started[&MusicCue::Race2], 1);
        assert!(m.active.iter().all(|a| a.cue != MusicCue::Race1), "the first section faded out and was freed");
        f.finished = true;
        f.place = 1;
        for _ in 0..60 {
            m.update(&mut mx, &f);
            mx.render(&mut out);
        }
        assert_eq!(m.started[&MusicCue::Win1], 1);
        assert_eq!(m.started[&MusicCue::Result], 1);
    }
}
