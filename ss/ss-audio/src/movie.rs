//! Sound of a Bink movie (docs/42 section 10): one audio track decoded packet by packet as the output pulls samples, mixed as stereo at
//! the output rate. The sample count played is the clock; [`MovieSound::frame`] gives the video frame that belongs to it.
use ss_audio_formats::BinkAudio;
use ss_gfx_formats::bink::Bink;
use std::collections::VecDeque;

pub struct MovieSound {
    bytes: Vec<u8>,
    track: usize,
    flags: u16,
    dec: BinkAudio,
    next_packet: usize,
    frames: usize,
    fps: f64,
    queue: VecDeque<[f32; 2]>,
    /// Source samples consumed whole, and the fractional position between the front of the queue and its successor.
    consumed: u64,
    phase: f64,
}

impl MovieSound {
    /// `track` indexes the audio tracks of the file in header order.
    pub fn open(bytes: Vec<u8>, track: usize) -> Result<MovieSound, String> {
        let (dec, flags, frames, fps) = {
            let b = Bink::parse(&bytes).map_err(|e| e.to_string())?;
            let t = *b.header.audio.get(track).ok_or_else(|| format!("track {track} of {}", b.header.audio.len()))?;
            let dec = BinkAudio::new(u32::from(t.sample_rate), t.flags).ok_or("not a DCT track")?;
            (dec, t.flags, b.header.frames as usize, b.fps())
        };
        Ok(MovieSound { bytes, track, flags, dec, next_packet: 0, frames, fps, queue: VecDeque::new(), consumed: 0, phase: 0.0 })
    }

    pub fn source_rate(&self) -> u32 {
        self.dec.sample_rate
    }

    pub fn fps(&self) -> f64 {
        self.fps
    }

    pub fn frames(&self) -> usize {
        self.frames
    }

    /// Seconds of movie sound played so far.
    pub fn position(&self) -> f64 {
        (self.consumed as f64 + self.phase) / f64::from(self.dec.sample_rate)
    }

    /// Video frame to show now: the audio clock decides, the last frame is held once the sound runs out.
    pub fn frame(&self) -> usize {
        ((self.position() * self.fps) as usize).min(self.frames.saturating_sub(1))
    }

    pub fn finished(&self) -> bool {
        self.next_packet >= self.frames && self.queue.len() < 2
    }

    pub fn rewind(&mut self) {
        self.dec = BinkAudio::new(self.dec.sample_rate, self.flags).expect("same track");
        (self.next_packet, self.consumed, self.phase) = (0, 0, 0.0);
        self.queue.clear();
    }

    fn refill(&mut self) {
        let Ok(b) = Bink::parse(&self.bytes) else { return };
        let ch = self.dec.channels;
        while self.queue.len() < 2 + 4096 && self.next_packet < self.frames {
            let Some((audio, _)) = b.packets(self.next_packet) else { self.next_packet = self.frames; return };
            self.next_packet += 1;
            let pcm = self.dec.decode_packet(audio[self.track]);
            self.queue.extend(pcm.chunks(ch).map(|s| [s[0], s[ch - 1]]));
        }
    }

    /// Adds `gain` times the movie sound to interleaved stereo `out` at `rate` Hz (linear resampling); silence once finished.
    pub fn render(&mut self, out: &mut [f32], rate: u32, gain: f32) {
        let step = f64::from(self.dec.sample_rate) / f64::from(rate);
        for o in out.chunks_exact_mut(2) {
            if self.queue.len() < 2 {
                self.refill();
                if self.queue.len() < 2 {
                    return;
                }
            }
            let (a, b) = (self.queue[0], self.queue[1]);
            let f = self.phase as f32;
            o[0] += gain * (a[0] + (b[0] - a[0]) * f);
            o[1] += gain * (a[1] + (b[1] - a[1]) * f);
            self.phase += step;
            while self.phase >= 1.0 && !self.queue.is_empty() {
                self.phase -= 1.0;
                self.queue.pop_front();
                self.consumed += 1;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tiny(frames: u32) -> Vec<u8> {
        // one mono 22,050 Hz DCT track whose packets are a zero PCM count followed by a silent block
        let mut d = b"BIKi".to_vec();
        for v in [0u32, frames, 0, frames, 8, 8, 30, 1, 0, 1, 0, 0x1000 << 16 | 22050, 7] {
            d.extend_from_slice(&v.to_le_bytes());
        }
        let table = d.len() + 4 * (frames as usize + 1);
        let packet = 4 + 4 + 4 * 40;
        for i in 0..=frames as usize {
            d.extend_from_slice(&((table + i * (packet + 4 + 2)) as u32 | 1).to_le_bytes());
        }
        for _ in 0..frames {
            d.extend_from_slice(&(packet as u32).to_le_bytes());
            d.extend(vec![0u8; packet]);
            d.extend_from_slice(&[0, 0]);
        }
        d
    }

    #[test]
    fn the_audio_clock_gives_the_video_frame_and_the_movie_ends_in_silence() {
        let mut m = MovieSound::open(tiny(4), 0).unwrap();
        assert_eq!((m.source_rate(), m.frames()), (22050, 4));
        let mut out = vec![0.0f32; 2 * 22050 / 30 * 2];
        m.render(&mut out, 22050, 1.0);
        assert_eq!(m.frame(), 2);
        let mut rest = vec![0.0f32; 2 * 44100];
        m.render(&mut rest, 22050, 1.0);
        assert!(m.finished() && m.frame() == 3);
        assert!(MovieSound::open(tiny(1), 1).is_err());
    }
}
