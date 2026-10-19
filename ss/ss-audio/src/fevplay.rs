//! Evaluation of an FMOD Designer event (FEV1) into the sounds that play for given parameter values (docs/42 section 7).
//!
//! A *layer* is driven by one parameter; each of its sound instances occupies a stretch `[start, start + length]` of the parameter's
//! normalised range, with linear fades `fade_in` / `fade_out` at its ends [inf from the 18 layers with several instances: the stretches tile
//! 0..1 with 0.001..0.15 overlaps]. Layer volume envelopes (`target` 12) map the normalised value of their own controlling parameter to a gain
//! (points are linear, the `shape` of 65 of 918 points is not applied [?]); pitch envelopes (`target` 20) are read as `(y - 0.5) * 4` octaves [?]
//! and DSP envelopes (`target` 4) are not applied. Nothing is randomised except the choice among the waves of a sound definition (by weight).
use crate::bank::bank_stem;
use crate::event::Curve;
use ss_audio_formats::{Event, Fev};

#[derive(Clone, Debug, PartialEq)]
pub struct WaveRef {
    pub weight: u32,
    pub bank: String,
    pub index: usize,
    pub file: String,
}

#[derive(Clone, Debug)]
pub struct Instance {
    pub waves: Vec<WaveRef>,
    pub start: f32,
    pub length: f32,
    pub volume: f32,
    pub fade_in: f32,
    pub fade_out: f32,
    pub looped: bool,
}

#[derive(Clone, Debug)]
pub struct LayerPlan {
    pub param: Option<usize>,
    pub instances: Vec<Instance>,
    /// `(controlling parameter, curve of the normalised value)`.
    pub volume: Vec<(usize, Curve)>,
    pub pitch: Vec<(usize, Curve)>,
}

#[derive(Clone, Debug)]
pub struct ParamPlan {
    pub name: String,
    pub min: f32,
    pub max: f32,
}

#[derive(Clone, Debug)]
pub struct EventPlan {
    pub name: String,
    pub volume: f32,
    /// Event pitch in octaves.
    pub pitch: f32,
    pub min_distance: f32,
    pub max_distance: f32,
    /// Fades of looping events in ms.
    pub fade_in_ms: u32,
    pub fade_out_ms: u32,
    pub one_shot: bool,
    pub max_playbacks: u32,
    pub params: Vec<ParamPlan>,
    pub layers: Vec<LayerPlan>,
}

/// One recording to start.
#[derive(Clone, Debug, PartialEq)]
pub struct Shot {
    pub wave: WaveRef,
    pub gain: f32,
    /// Playback-rate ratio.
    pub pitch: f32,
    pub looped: bool,
}

/// LCG step shared by the picks (`rng` is any `u32` state).
fn next(rng: &mut u32) -> u32 {
    *rng = rng.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
    *rng >> 8
}

impl EventPlan {
    pub fn from_event(fev: &Fev, e: &Event) -> EventPlan {
        let params: Vec<ParamPlan> = e.params.iter().map(|p| ParamPlan { name: p.name.clone(), min: p.min, max: p.max }).collect();
        let instance = |s: &ss_audio_formats::SoundInstance| {
            let waves = fev
                .sound_defs
                .get(s.sound_def as usize)
                .map(|d| d.waves.iter().filter(|w| w.is_bank_sample()).map(|w| WaveRef { weight: w.weight.max(1), bank: bank_stem(w), index: w.fsb_index as usize, file: w.file.rsplit(['/', '\\']).next().unwrap_or("").to_owned() }).collect())
                .unwrap_or_default();
            let (fi, fo) = s.crossfade();
            Instance { waves, start: s.start(), length: s.length(), volume: s.volume(), fade_in: fi.max(0.0), fade_out: fo.max(0.0), looped: s.loop_mode() == 0 }
        };
        let mut layers: Vec<LayerPlan> = e
            .layers
            .iter()
            .map(|l| {
                let curve = |v: &ss_audio_formats::Envelope| Curve(v.points.iter().map(|p| (p.x, p.y)).collect());
                let ctl = |v: &ss_audio_formats::Envelope| (v.control as usize).min(params.len().saturating_sub(1));
                LayerPlan {
                    param: l.param.map(usize::from),
                    instances: l.sounds.iter().map(instance).collect(),
                    volume: l.envelopes.iter().filter(|v| v.target == 12 && !params.is_empty()).map(|v| (ctl(v), curve(v))).collect(),
                    pitch: l.envelopes.iter().filter(|v| v.target == 20 && !params.is_empty()).map(|v| (ctl(v), curve(v))).collect(),
                }
            })
            .collect();
        if let Some(s) = &e.simple {
            layers.push(LayerPlan { param: None, instances: vec![instance(s)], volume: Vec::new(), pitch: Vec::new() });
        }
        EventPlan {
            name: e.name.clone(),
            volume: e.props.volume(),
            pitch: e.props.pitch(),
            min_distance: e.props.min_distance(),
            max_distance: e.props.max_distance(),
            fade_in_ms: e.props.fade_in_ms(),
            fade_out_ms: e.props.fade_out_ms(),
            one_shot: e.props.raw[10] & 0x80000 != 0,
            max_playbacks: e.props.max_playbacks(),
            params,
            layers,
        }
    }

    pub fn param(&self, name: &str) -> Option<usize> {
        self.params.iter().position(|p| p.name.eq_ignore_ascii_case(name))
    }

    fn norm(&self, i: usize, values: &[f32]) -> f32 {
        let p = &self.params[i];
        let v = values.get(i).copied().unwrap_or(p.min);
        ((v - p.min) / (p.max - p.min).max(1e-9)).clamp(0.0, 1.0)
    }

    /// The recordings that play for `values` (one per parameter, in order), each with its gain and pitch.
    pub fn shots(&self, values: &[f32], rng: &mut u32) -> Vec<Shot> {
        let mut out = Vec::new();
        for l in &self.layers {
            let v = l.param.filter(|&p| p < self.params.len()).map(|p| self.norm(p, values));
            let env_gain: f32 = l.volume.iter().map(|(c, k)| k.eval(self.norm(*c, values))).product();
            let octaves: f32 = l.pitch.iter().map(|(c, k)| (k.eval(self.norm(*c, values)) - 0.5) * 4.0).sum();
            for ins in &l.instances {
                let fade = match v {
                    None => 1.0,
                    Some(v) if v < ins.start || v > ins.start + ins.length => continue,
                    Some(v) => {
                        let fi = if ins.fade_in > 0.0 { ((v - ins.start) / ins.fade_in).min(1.0) } else { 1.0 };
                        let fo = if ins.fade_out > 0.0 { ((ins.start + ins.length - v) / ins.fade_out).min(1.0) } else { 1.0 };
                        fi * fo
                    }
                };
                let gain = self.volume * ins.volume * fade * env_gain;
                let total: u32 = ins.waves.iter().map(|w| w.weight).sum();
                if gain <= 0.0 || total == 0 {
                    continue;
                }
                let mut r = next(rng) % total;
                let wave = ins.waves.iter().find(|w| {
                    let hit = r < w.weight;
                    r = r.saturating_sub(w.weight);
                    hit
                });
                if let Some(w) = wave {
                    out.push(Shot { wave: w.clone(), gain, pitch: 2f32.powf(self.pitch + octaves), looped: ins.looped && !self.one_shot });
                }
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wave(i: usize) -> Vec<WaveRef> {
        vec![WaveRef { weight: 1, bank: "collision".into(), index: i, file: format!("w{i}.wav") }]
    }

    /// `Collision/Generic/Generic` as the data lays it out: layer 0 tiles 0..1 with two instances, layer 1 fades in from 0.708.
    fn generic() -> EventPlan {
        let inst = |i, s, l, v, fi, fo| Instance { waves: wave(i), start: s, length: l, volume: v, fade_in: fi, fade_out: fo, looped: false };
        EventPlan {
            name: "Generic".into(),
            volume: 1.0,
            pitch: 0.0,
            min_distance: 1.0,
            max_distance: 10000.0,
            fade_in_ms: 0,
            fade_out_ms: 0,
            one_shot: true,
            max_playbacks: 5,
            params: vec![ParamPlan { name: "size".into(), min: 0.0, max: 1.0 }],
            layers: vec![
                LayerPlan {
                    param: Some(0),
                    instances: vec![inst(0, 0.0, 0.512, 0.652, 0.0, 0.001), inst(2, 0.511, 0.489, 1.0, 0.002, 0.0)],
                    volume: vec![(0, Curve(vec![(0.0, 0.0), (0.172, 0.809), (0.811, 1.0)]))],
                    pitch: vec![],
                },
                LayerPlan { param: Some(0), instances: vec![inst(1, 0.0, 1.0, 1.0, 0.0, 0.0)], volume: vec![(0, Curve(vec![(0.0, 0.0), (0.708, 0.0), (1.0, 1.0)]))], pitch: vec![] },
            ],
        }
    }

    #[test]
    fn size_selects_and_crossfades_the_layers() {
        let p = generic();
        let mut rng = 1;
        assert!(p.shots(&[0.0], &mut rng).is_empty(), "size 0: the volume curves are 0");
        let small = p.shots(&[0.172], &mut rng);
        assert_eq!(small.len(), 1);
        assert_eq!((small[0].wave.index, small[0].gain), (0, 0.809 * 0.652));
        let big = p.shots(&[1.0], &mut rng);
        assert_eq!(big.iter().map(|s| s.wave.index).collect::<Vec<_>>(), [2, 1], "the medium instance and the large layer");
        assert!((big[0].gain - 1.0).abs() < 1e-6 && (big[1].gain - 1.0).abs() < 1e-6);
        let mid = p.shots(&[0.85], &mut rng);
        assert_eq!(mid.iter().map(|s| s.wave.index).collect::<Vec<_>>(), [2, 1]);
        assert!((mid[1].gain - (0.85 - 0.708) / (1.0 - 0.708)).abs() < 1e-5);
    }

    #[test]
    fn waves_are_picked_by_weight() {
        let mut p = generic();
        p.layers[0].instances[0].waves = vec![WaveRef { weight: 1, bank: "b".into(), index: 7, file: "a".into() }, WaveRef { weight: 3, bank: "b".into(), index: 8, file: "b".into() }];
        let mut rng = 5;
        let mut n = [0u32; 2];
        for _ in 0..400 {
            for s in p.shots(&[0.2], &mut rng) {
                n[(s.wave.index == 8) as usize] += 1;
            }
        }
        assert!(n[1] > 2 * n[0] && n[0] > 40, "{n:?}");
    }
}
