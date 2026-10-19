//! Pass list of the post-processing chain. Order is the data-dependency order of the shader inputs [inf]:
//! chapter 3 section 6.1 shows that the update never draws, so the exe's own draw order is not established.
use crate::post::{Grade, Bright, ExpLum, Inputs, LogLum, Pass, PostChain, Tone, gaussian, lum_box};
use crate::targets::{RenderTargets, TargetId as T};
use crate::{RenderError, post};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PassId {
    DownHalf,
    DownQuart,
    DownEight,
    LogLum,
    LumBlur,
    ExpLum,
    CopyLast,
    Bright,
    Blur,
    ToneMap,
}

#[derive(Clone, Copy, Debug)]
pub struct PassSpec {
    pub id: PassId,
    pub shader: &'static str,
    pub reads: &'static [T],
    pub writes: T,
}

#[derive(Clone, Copy, Debug)]
pub enum Slot {
    Pass(PassSpec),
    /// Pass or stage that exists in the exe but whose place in the frame is not established.
    Todo(&'static str),
}

/// Targets that carry their value from the previous frame.
pub const PERSISTENT: [T; 1] = [T::LastAvgLuminance];

pub const SLOTS: [Slot; 14] = [
    Slot::Todo("scene: G-buffer, deferred lighting, transparency and low-res composite into TargetId::Scene (order [?], the full-resolution HDR target is unidentified [?])"),
    Slot::Pass(PassSpec { id: PassId::DownHalf, shader: "DownSample2x2", reads: &[T::Scene], writes: T::HalfHdr }),
    Slot::Pass(PassSpec { id: PassId::DownQuart, shader: "DownSample2x2", reads: &[T::HalfHdr], writes: T::QuartHdr }),
    Slot::Pass(PassSpec { id: PassId::DownEight, shader: "DownSample2x2", reads: &[T::QuartHdr], writes: T::EightHdr }),
    Slot::Pass(PassSpec { id: PassId::LogLum, shader: "LogLuminance", reads: &[T::EightHdr], writes: T::AlZero }),
    Slot::Pass(PassSpec { id: PassId::LumBlur, shader: "GaussianFilter (13-tap box), H+V pairs in place on the 16x16 target; scratch is AL_Two_ here, AL_One_ in the exe", reads: &[T::AlZero], writes: T::AlTwo }),
    Slot::Pass(PassSpec { id: PassId::ExpLum, shader: "ExpLuminance", reads: &[T::AlZero, T::LastAvgLuminance], writes: T::AlOne }),
    Slot::Pass(PassSpec { id: PassId::CopyLast, shader: "(texture copy)", reads: &[T::AlOne], writes: T::LastAvgLuminance }),
    Slot::Pass(PassSpec { id: PassId::Bright, shader: "SSBloomBrightPassExp", reads: &[T::EightHdr, T::AlOne], writes: T::EightHdr1 }),
    Slot::Pass(PassSpec { id: PassId::Blur, shader: "GaussianFilter", reads: &[T::EightHdr1], writes: T::EightHdr1 }),
    Slot::Todo("optional effects between scene and tone mapper: depth of field, motion blur, lens flare, light shafts, colour cube (order [?])"),
    Slot::Pass(PassSpec { id: PassId::ToneMap, shader: "SSToneMapper / SSFilmicToneMapper", reads: &[T::Scene, T::AlOne, T::EightHdr1], writes: T::FullScreenPingPong }),
    Slot::Todo("overlays after the tone mapper: letterbox, vignette, colour gradient, sprites, interface (order [?])"),
    Slot::Todo("present: back buffer is A8R8G8B8 + D24S8 (chapter 4 section 3.5)"),
];

/// Tone-map output goes to the caller's view; `FullScreenPingPong` stands for "an LDR full-resolution target" in the dataflow check.
pub fn dataflow_errors() -> Vec<String> {
    let mut written = vec![T::Scene];
    written.extend(PERSISTENT);
    let mut errs = vec![];
    for s in SLOTS {
        if let Slot::Pass(p) = s {
            for r in p.reads {
                if !written.contains(r) {
                    errs.push(format!("{:?} reads {} before it is written", p.id, r.name()));
                }
            }
            written.push(p.writes);
        }
    }
    errs
}

/// Per-frame settings of the post chain.
#[derive(Clone, Copy, Debug)]
pub struct PostParams {
    pub log: LogLum,
    pub exp: ExpLum,
    pub bright: Bright,
    pub tone: Tone,
    /// Colour cube, gradient and vignette after the tone mapper; `None` writes the tone mapper straight to the output.
    pub grade: Option<Grade>,
    /// Horizontal+vertical Gaussian pairs of the bloom (`SSBloom/Blur Passes`).
    pub blur_passes: u32,
    pub blur_sigma: f32,
    /// Horizontal+vertical box pairs on the 16 x 16 log-luminance target (`SSToneMapper/Average Luminance Blur Passes`).
    pub lum_blur_passes: u32,
}

impl PostChain {
    /// Runs the chain from `Scene` to `out`. `out_format` must not be sRGB (decision C3).
    pub fn frame(&mut self, enc: &mut wgpu::CommandEncoder, rt: &RenderTargets, p: &PostParams, out: &wgpu::TextureView, out_format: wgpu::TextureFormat) -> Result<(), RenderError> {
        post::check_output_format(out_format)?;
        self.run(enc, rt, p, Some((out, out_format)));
        Ok(())
    }

    /// Only the luminance adaptation of `frame`, `steps` times over the same `Scene`: the exposure a viewer would have after that many frames (the first frame has no previous luminance).
    pub fn adapt(&mut self, enc: &mut wgpu::CommandEncoder, rt: &RenderTargets, p: &PostParams, steps: u32) {
        for _ in 0..steps {
            self.run(enc, rt, p, None);
        }
    }

    fn run(&mut self, enc: &mut wgpu::CommandEncoder, rt: &RenderTargets, p: &PostParams, out: Option<(&wgpu::TextureView, wgpu::TextureFormat)>) {
        let none = post::Uniforms::default();
        let v = |id| Some(rt.view(id));
        let texel = |id: T| {
            let s = rt.texture(id).size();
            [1.0 / s.width as f32, 1.0 / s.height as f32]
        };
        for slot in SLOTS {
            let Slot::Pass(s) = slot else { continue };
            match s.id {
                PassId::DownHalf | PassId::DownQuart | PassId::DownEight => {
                    let (to, from) = (s.writes, s.reads[0]);
                    self.draw(enc, Pass::Copy { unpack: false }, &none, &Inputs { a: v(from), ..Default::default() }, rt.view(to), rt.format(to));
                }
                PassId::LogLum => {
                    self.draw(enc, Pass::LogLum, &p.log.pack(), &Inputs { a: v(T::EightHdr), ..Default::default() }, rt.view(T::AlZero), rt.format(T::AlZero));
                }
                PassId::LumBlur => {
                    for _ in 0..p.lum_blur_passes {
                        for (dir, from, to) in [([1.0, 0.0], T::AlZero, T::AlTwo), ([0.0, 1.0], T::AlTwo, T::AlZero)] {
                            self.draw(enc, Pass::LumBox, &lum_box(dir), &Inputs { lum_a: v(from), ..Default::default() }, rt.view(to), rt.format(to));
                        }
                    }
                }
                PassId::ExpLum => {
                    let inp = Inputs { lum_a: v(T::AlZero), lum_b: v(T::LastAvgLuminance), ..Default::default() };
                    self.draw(enc, Pass::ExpLum, &p.exp.pack(), &inp, rt.view(T::AlOne), rt.format(T::AlOne));
                }
                PassId::CopyLast => {
                    let size = rt.texture(T::AlOne).size();
                    enc.copy_texture_to_texture(rt.texture(T::AlOne).as_image_copy(), rt.texture(T::LastAvgLuminance).as_image_copy(), size);
                }
                PassId::Bright | PassId::Blur | PassId::ToneMap if out.is_none() => {}
                PassId::Bright => {
                    let inp = Inputs { a: v(T::EightHdr), lum_a: v(T::AlOne), ..Default::default() };
                    self.draw(enc, Pass::Bright, &p.bright.pack(), &inp, rt.view(T::EightHdr1), rt.format(T::EightHdr1));
                }
                PassId::Blur => {
                    let t = texel(T::EightHdr1);
                    for _ in 0..p.blur_passes {
                        for (dir, from, to) in [([1.0, 0.0], T::EightHdr1, T::EightHdr), ([0.0, 1.0], T::EightHdr, T::EightHdr1)] {
                            self.draw(enc, Pass::Gauss, &gaussian(t, dir, p.blur_sigma), &Inputs { a: v(from), ..Default::default() }, rt.view(to), rt.format(to));
                        }
                    }
                }
                PassId::ToneMap => {
                    let (out, out_format) = out.expect("guarded above");
                    let inp = Inputs { a: v(T::Scene), b: v(T::EightHdr1), lum_a: v(T::AlOne), ..Default::default() };
                    let Some(g) = p.grade else {
                        self.draw(enc, Pass::Tonemap(p.tone), &p.tone.pack(), &inp, out, out_format);
                        continue;
                    };
                    self.draw(enc, Pass::Tonemap(p.tone), &p.tone.pack(), &inp, rt.view(T::FullScreenPingPong), rt.format(T::FullScreenPingPong));
                    let cube = match self.cubes().cloned() {
                        Some((one, two)) => {
                            let inp = Inputs { a: Some(&one), b: Some(&two), ..Default::default() };
                            self.draw(enc, Pass::CubeBlend, &g.pack_blend(), &inp, rt.view(T::ColorCube), rt.format(T::ColorCube));
                            Some(rt.view(T::ColorCube))
                        }
                        None => None,
                    };
                    let inp = Inputs { a: v(T::FullScreenPingPong), b: cube, ..Default::default() };
                    self.draw(enc, Pass::Grade, &g.pack(), &inp, out, out_format);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dataflow_is_closed() {
        assert_eq!(dataflow_errors(), Vec::<String>::new());
    }

    #[test]
    fn unknown_order_is_explicit() {
        assert!(SLOTS.iter().filter(|s| matches!(s, Slot::Todo(_))).count() >= 3);
        let order: Vec<PassId> = SLOTS.iter().filter_map(|s| if let Slot::Pass(p) = s { Some(p.id) } else { None }).collect();
        let at = |i| order.iter().position(|&x| x == i).unwrap();
        assert!(at(PassId::LogLum) < at(PassId::ExpLum) && at(PassId::ExpLum) < at(PassId::Bright));
        assert!(at(PassId::Blur) < at(PassId::ToneMap));
    }
}
