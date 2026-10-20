//! Software mixer: pitched, looped, panned voices summed into an interleaved stereo buffer.
use std::f32::consts::FRAC_PI_4;
use std::sync::Arc;

/// Decoded PCM. `loop_frames` is `[start, end]` with `end` inclusive, as in the FSB headers.
#[derive(Clone)]
pub struct Clip {
    pub data: Arc<[f32]>,
    pub channels: u8,
    pub rate: u32,
    pub loop_frames: Option<(usize, usize)>,
}

impl Clip {
    pub fn frames(&self) -> usize {
        self.data.len() / self.channels as usize
    }

    /// Whole-clip loop made seamless by overlapping the last `n` frames onto the first `n` (equal power).
    pub fn crossfade_looped(&self, n: usize) -> Clip {
        let ch = self.channels as usize;
        let len = self.frames();
        let n = n.min(len / 2);
        let keep = len - n;
        let mut v = self.data[..keep * ch].to_vec();
        for i in 0..n {
            let t = (i as f32 + 0.5) / n as f32;
            let (win, wout) = ((t * std::f32::consts::FRAC_PI_2).sin(), (t * std::f32::consts::FRAC_PI_2).cos());
            for c in 0..ch {
                v[i * ch + c] = v[i * ch + c] * win + self.data[(keep + i) * ch + c] * wout;
            }
        }
        Clip { data: v.into(), channels: self.channels, rate: self.rate, loop_frames: Some((0, keep - 1)) }
    }

    fn at(&self, i: usize, c: usize) -> f32 {
        self.data[i * self.channels as usize + c.min(self.channels as usize - 1)]
    }
}

/// Targets of a voice; the mixer ramps to them across each rendered block.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VoiceParams {
    pub gain: f32,
    /// -1 left, +1 right.
    pub pan: f32,
    /// Playback-rate ratio.
    pub pitch: f32,
}

impl Default for VoiceParams {
    fn default() -> Self {
        VoiceParams { gain: 1.0, pan: 0.0, pitch: 1.0 }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VoiceId(usize);

struct Voice {
    clip: Clip,
    pos: f64,
    looped: bool,
    p: VoiceParams,
    cur: [f32; 2],
}

/// A generator that adds mono frames to `out` (e.g. [`crate::grain::GrainEngine`]).
pub type Source = Box<dyn FnMut(&mut [f32]) + Send>;

pub struct Mixer {
    rate: u32,
    voices: Vec<Option<Voice>>,
    sources: Vec<Source>,
    pub master: f32,
    /// Samples whose level before the final clamp exceeded full scale, and the largest such level; both are read and reset by `take_clip_stats`.
    clipped: u64,
    peak: f32,
    mono: Vec<f32>,
    limiter: Option<crate::limiter::Limiter>,
}

/// Constant-power pan; a stereo clip is rescaled so that a centred voice passes unchanged.
fn channel_gains(p: &VoiceParams, stereo: bool) -> [f32; 2] {
    let a = (p.pan.clamp(-1.0, 1.0) + 1.0) * FRAC_PI_4;
    let k = if stereo { std::f32::consts::SQRT_2 } else { 1.0 };
    [p.gain * a.cos() * k, p.gain * a.sin() * k]
}

impl Mixer {
    pub fn new(rate: u32) -> Self {
        Mixer { rate, voices: Vec::new(), sources: Vec::new(), master: 1.0, clipped: 0, peak: 0.0, mono: Vec::new(), limiter: None }
    }

    pub fn sample_rate(&self) -> u32 {
        self.rate
    }

    pub fn play(&mut self, clip: Clip, p: VoiceParams, looped: bool) -> VoiceId {
        let cur = channel_gains(&p, clip.channels > 1);
        let v = Voice { clip, pos: 0.0, looped, p, cur };
        match self.voices.iter().position(Option::is_none) {
            Some(i) => {
                self.voices[i] = Some(v);
                VoiceId(i)
            }
            None => {
                self.voices.push(Some(v));
                VoiceId(self.voices.len() - 1)
            }
        }
    }

    /// Mono generator mixed to both channels at the mixer's rate, for as long as the mixer lives.
    pub fn add_source(&mut self, s: Source) {
        self.sources.push(s);
    }

    pub fn set(&mut self, id: VoiceId, p: VoiceParams) {
        if let Some(Some(v)) = self.voices.get_mut(id.0) {
            v.p = p;
        }
    }

    pub fn stop(&mut self, id: VoiceId) {
        if let Some(s) = self.voices.get_mut(id.0) {
            *s = None;
        }
    }

    pub fn is_playing(&self, id: VoiceId) -> bool {
        matches!(self.voices.get(id.0), Some(Some(_)))
    }

    /// Overwrites `out` (interleaved stereo) with the mix of every voice; finished one-shots are freed.
    pub fn render(&mut self, out: &mut [f32]) {
        out.fill(0.0);
        let frames = out.len() / 2;
        if frames == 0 {
            return;
        }
        let rate = self.rate as f64;
        for slot in &mut self.voices {
            let Some(v) = slot else { continue };
            let stereo = v.clip.channels > 1;
            let target = channel_gains(&v.p, stereo);
            let step = v.p.pitch.max(0.0) as f64 * v.clip.rate as f64 / rate;
            let len = v.clip.frames();
            let lp = if v.looped { Some(v.clip.loop_frames.unwrap_or((0, len - 1))) } else { None };
            let mut done = false;
            for f in 0..frames {
                let i = v.pos as usize;
                let nxt = match lp {
                    Some((s, e)) if i >= e => s,
                    _ => (i + 1).min(len - 1),
                };
                let fr = (v.pos - i as f64) as f32;
                let t = (f + 1) as f32 / frames as f32;
                let g = [v.cur[0] + (target[0] - v.cur[0]) * t, v.cur[1] + (target[1] - v.cur[1]) * t];
                for (c, gc) in g.iter().enumerate() {
                    let s = v.clip.at(i, c) * (1.0 - fr) + v.clip.at(nxt, c) * fr;
                    out[f * 2 + c] += s * gc;
                }
                v.pos += step;
                match lp {
                    Some((s, e)) if v.pos >= (e + 1) as f64 => v.pos -= (e + 1 - s) as f64,
                    None if v.pos >= (len - 1) as f64 => {
                        done = true;
                        break;
                    }
                    _ => {}
                }
            }
            v.cur = target;
            if done {
                *slot = None;
            }
        }
        if !self.sources.is_empty() {
            self.mono.clear();
            self.mono.resize(frames, 0.0);
            for src in &mut self.sources {
                src(&mut self.mono);
            }
            for (f, m) in self.mono.iter().enumerate() {
                out[f * 2] += m;
                out[f * 2 + 1] += m;
            }
        }
        for s in out.iter_mut() {
            let v = *s * self.master;
            self.peak = self.peak.max(v.abs());
            self.clipped += u64::from(v.abs() > 1.0);
            *s = v;
        }
        if let Some(l) = &mut self.limiter {
            l.process(out);
        }
        for s in out.iter_mut() {
            *s = s.clamp(-1.0, 1.0);
        }
    }

    /// Opt-in output limiter, applied after the master gain and before the final clamp; `take_clip_stats` keeps counting the mix as it enters it.
    pub fn set_limiter(&mut self, l: Option<crate::limiter::Limiter>) {
        self.limiter = l;
    }

    pub fn take_limiter_stats(&mut self) -> Option<crate::limiter::LimiterStats> {
        self.limiter.as_mut().map(|l| l.take_stats())
    }

    /// `(samples beyond full scale before the clamp, largest pre-clamp magnitude)` since the last call.
    pub fn take_clip_stats(&mut self) -> (u64, f32) {
        (std::mem::take(&mut self.clipped), std::mem::take(&mut self.peak))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ramp(n: usize) -> Clip {
        Clip { data: (0..n).map(|i| i as f32 * 0.01).collect::<Vec<_>>().into(), channels: 1, rate: 100, loop_frames: None }
    }

    #[test]
    fn pitch_doubles_the_step() {
        let mut m = Mixer::new(100);
        m.play(ramp(100), VoiceParams { gain: 1.0, pan: -1.0, pitch: 2.0 }, false);
        let mut out = [0.0; 8];
        m.render(&mut out);
        let left: Vec<f32> = out.iter().step_by(2).map(|x| (x * 100.0).round()).collect();
        assert_eq!(left, [0.0, 2.0, 4.0, 6.0]);
        assert!(out[1].abs() < 1e-5, "hard left leaves the right channel silent");
    }

    #[test]
    fn loop_wraps_and_oneshot_frees() {
        let mut m = Mixer::new(100);
        let mut c = ramp(4);
        c.loop_frames = Some((0, 3));
        let a = m.play(c, VoiceParams { gain: 1.0, pan: 0.0, pitch: 1.0 }, true);
        let b = m.play(ramp(4), VoiceParams::default(), false);
        let mut out = [0.0; 40];
        m.render(&mut out);
        assert!(m.is_playing(a) && !m.is_playing(b));
    }

    #[test]
    fn crossfade_is_continuous_at_the_wrap() {
        let sine: Vec<f32> = (0..4000).map(|i| (i as f32 * 0.05).sin()).collect();
        let c = Clip { data: sine.into(), channels: 1, rate: 100, loop_frames: None }.crossfade_looped(400);
        let (s, e) = c.loop_frames.unwrap();
        assert_eq!(e + 1, 3600);
        assert!((c.data[e] - c.data[s]).abs() < 0.2);
    }

    #[test]
    fn counts_what_the_clamp_cuts() {
        let mut m = Mixer::new(100);
        m.add_source(Box::new(|b: &mut [f32]| b.fill(1.5)));
        let mut out = [0.0; 8];
        m.render(&mut out);
        assert!(out.iter().all(|&x| x == 1.0));
        assert_eq!(m.take_clip_stats(), (8, 1.5));
        assert_eq!(m.take_clip_stats(), (0, 0.0));
    }

    #[test]
    fn the_limiter_is_off_by_default_and_holds_the_ceiling_when_set() {
        let mut m = Mixer::new(48_000);
        m.add_source(Box::new(|b: &mut [f32]| b.fill(1.5)));
        let mut out = [0.0; 2 * 480];
        m.render(&mut out);
        assert!(out.iter().all(|&x| x == 1.0) && m.take_limiter_stats().is_none());
        m.set_limiter(Some(crate::limiter::Limiter::new(48_000, false)));
        for _ in 0..4 {
            m.render(&mut out);
        }
        assert!(out.iter().all(|&x| (0.0..=crate::limiter::THRESHOLD * 1.0001).contains(&x)));
        assert_eq!(m.take_clip_stats().1, 1.5);
        assert!(m.take_limiter_stats().unwrap().max_db > 4.0);
    }
}
