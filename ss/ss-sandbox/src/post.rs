//! The post chain of the sandbox view (docs/40 section 7): `ss_render::PostChain` on the lit `color` target, with the settings of the rig's
//! `PostProcess_<Level>_<Rig>.params`. The mapping of the settings onto the shader registers is an inference (docs/29 section 4, docs/40).
use crate::archives::{entry, Archives};
use crate::rig::{get, Rig};
use ss_assets::params::{parse, Params, Value};
use ss_assets::texture::Sxet;
use ss_render::graph::PostParams;
use ss_render::post::{Bright, Curve, ExpLum, Exposure, Grade, LogLum, PostChain, Tone};
use ss_render::targets::{Caps, RenderTargets, TargetId};

/// Frames of adaptation run before the first picture, so that a still frame shows the settled exposure.
const PRIME_FRAMES: u32 = 90;

pub struct Post {
    chain: PostChain,
    rt: RenderTargets,
    pub params: PostParams,
    primed: bool,
}

/// A `PostProcessDatabase` state at the end of its fade-in; its `Overwrite ... Configuration` flags choose the groups taken from the database.
pub struct State<'a> {
    pub name: &'a str,
    pub db: &'a Params,
    /// Overwrite flags (`TONE`, `BLOOM`, `CUBE`, ...) to ignore: lets a measurement take one group of a state at a time.
    pub skip: Vec<String>,
}

/// A group of the level's settings file, or of the state when the state overwrites it.
struct Src<'a> {
    base: &'a Params,
    state: Option<State<'a>>,
}

impl Src<'_> {
    fn from_state(&self, overwrite: &str) -> Option<&State<'_>> {
        let s = self.state.as_ref()?;
        if s.skip.iter().any(|k| overwrite.starts_with(k.as_str())) {
            return None;
        }
        s.db.entries.iter().any(|e| e.group == format!("PostProcessDatabase/{}", s.name) && e.name.ends_with(overwrite) && e.value == Value::Bool(true)).then_some(s)
    }

    fn get(&self, group: &str, overwrite: &str, name: &str) -> Option<f32> {
        match self.from_state(overwrite) {
            Some(s) => get(s.db, &format!("PostProcessDatabase/{}/{group}", s.name), name),
            None => get(self.base, &format!("PostProcess/{group}"), name),
        }
    }

    fn colour(&self, group: &str, overwrite: &str, base: &str) -> Option<[f32; 3]> {
        Some(["r", "g", "b"].map(|c| self.get(group, overwrite, &format!("{base}_{c}")).unwrap_or(0.0)))
    }

    fn filmic(&self) -> bool {
        self.from_state("Tone Mapping Configuration").is_none_or(|s| {
            let g = format!("PostProcessDatabase/{}/SSToneMapper", s.name);
            s.db.entries.iter().find(|e| e.group == g && e.name.ends_with("Filmic Enabled")).is_none_or(|e| e.value != Value::Bool(false))
        })
    }
}

const TONE: &str = "Tone Mapping Configuration";
const BLOOM: &str = "Bloom Configuration";
const CUBE: &str = "Color Cube Configuration";
const GRAD: &str = "Gradient Configuration";
const VIG: &str = "Vignette Configuration";

/// Tone mapper, bloom, colour cube blend, gradient and vignette settings of a level file, under an optional state.
pub fn params_of(base: &Params, state: Option<State>) -> Option<PostParams> {
    let src = Src { base, state };
    let t = |n: &str| src.get("SSToneMapper", TONE, n);
    let b = |n: &str| src.get("SSBloom", BLOOM, n);
    let (key, scale, speed) = (t("c; Exposure Key")?, t("e; Exposure Scale")?, t("d; Exposure Speed")?);
    let (lo, hi, white) = (t("f; Min Average Luminance")?, t("g; Max Average Luminance")?, t("b; White Luminance")?);
    // Filmic curve: with White Luminance 1 the extended Reinhard curve is the identity [inf]; toe is g, shoulder is w, K maps `white` to 1.
    let (g, w) = (t("j; Filmic Toe").unwrap_or(1.0), t("k; Filmic Shoulder").unwrap_or(1.0));
    let k = (white.powf(g) + w) / white.powf(g);
    // ExpLuminance feeds its previous texel back as a log luminance, so its fixed point is mul^(1/rate) times the average: mul = Max^-rate maps
    // the average range [0, Max Average Luminance] onto the [0, 1] clamp and a = key / Max keeps the exposure at key / average [inf].
    let exposure = Exposure { a: key / hi, b: scale };
    let q = 1.0 / 64.0;
    let curve = if src.filmic() { Curve::Filmic { g, w, k } } else { Curve::Reinhard { white } };
    let c = |n: &str| src.get("ColorCube", CUBE, n);
    let gr = |n: &str| src.get("Gradient", GRAD, n).unwrap_or(0.0);
    let vg = |n: &str| src.get("Vignette", VIG, n).unwrap_or(0.0);
    let gc = src.colour("Gradient", GRAD, "f; Gradient Colour")?;
    let grade = Grade {
        input_blend: c("c; Color Cube Input Blending").unwrap_or(1.0),
        cube_blend: c("b; Color Cube Blending").unwrap_or(0.0),
        gradient: [gc[0], gc[1], gc[2], gr("a; Gradient Alpha")],
        gradient_band: [gr("a; Gradient Height"), gr("a; Gradient Power")],
        vignette_colour: src.colour("Vignette", VIG, "f; Vignette Colour")?,
        vignette: [vg("a; Vignette U Scale"), vg("a; Vignette V Scale"), vg("a; Vignette Inner Distance"), vg("a; Vignette Outer Distance")],
    };
    Some(PostParams {
        log: LogLum { taps: [[-q, -q], [q, -q], [-q, q], [q, q]], lo, hi },
        exp: ExpLum { rate: speed, mix: 1.0, mul: hi.powf(-speed), add: 0.0 },
        bright: Bright { exposure: Exposure { a: exposure.a, b: b("g; Exposure Scale").unwrap_or(1.0) }, threshold: b("b; Threshold")?, tone: [b("c; Tone_r")?, b("c; Tone_g")?, b("c; Tone_b")?] },
        tone: Tone { exposure, curve, bloom_curve: Some(b("f; Curve")?), gamma: true },
        grade: Some(grade),
        blur_passes: b("d; Blur Passes")? as u32,
        blur_sigma: b("e; Blur Amount")? * 0.5,
    })
}

/// `colorcubes/<set>/<state>.textures` of the level archive (`<set>` is the rig's name); the crash cube has no set. Falls back to `default`.
fn cube_entry(a: &Archives, rig: &str, state: Option<&str>) -> Option<Vec<u8>> {
    let stem = state.map(|s| s.to_ascii_lowercase().replace(' ', "_"));
    let rig = rig.to_ascii_lowercase();
    let mut names = vec![];
    if let Some(s) = &stem {
        names.extend([format!("colorcubes/{rig}/{s}.textures"), format!("colorcubes/{s}.textures")]);
    }
    names.extend([format!("colorcubes/{rig}/default.textures"), "colorcubes/default.textures".to_owned()]);
    names.iter().find_map(|n| entry(a.main, n))
}

async fn load_cube(device: &wgpu::Device, queue: &wgpu::Queue, container: &[u8]) -> Option<wgpu::TextureView> {
    let sx = Sxet::parse(container).ok()?;
    let dds = sx.dds(container, sx.image_of_entry(0)?).ok()?;
    (dds.width == 1024 && dds.height == 32).then_some(())?;
    Some(ss_scene::texture::upload(device, queue, &dds).await?.view)
}

impl Post {
    /// `state` names a `PostProcessDatabase` state (`SS_POST_STATE` in the sandbox), `None` the level's own settings.
    pub async fn new(device: &wgpu::Device, queue: &wgpu::Queue, adapter_caps: Caps, a: &Archives<'_>, rig: &Rig, size: (u32, u32), state: Option<&str>) -> Result<Post, String> {
        let text = entry(a.main, &format!("params/{}", rig.post_file.to_ascii_lowercase())).ok_or_else(|| format!("no post-process file {}", rig.post_file))?;
        let base = parse(&text);
        let db = state.map(|_| entry(a.resident, "postprocessdatabase/postprocessdatabase.params").map(|t| parse(&t)).ok_or("no postprocessdatabase.params")).transpose()?;
        let st = state.zip(db.as_ref()).map(|(name, db)| State { name, db, skip: std::env::var("SS_POST_SKIP").map(|v| v.split(',').map(str::to_owned).collect()).unwrap_or_default() });
        let mut params = params_of(&base, st).ok_or("post-process file without tone mapper or bloom settings")?;
        let mut chain = PostChain::new(device);
        let cube = match cube_entry(a, &std::env::var("SS_CUBE_SET").unwrap_or_else(|_| rig.name.clone()), std::env::var("SS_CUBE").ok().as_deref().or(state)) {
            Some(c) => load_cube(device, queue, &c).await,
            None => None,
        };
        match cube {
            Some(v) => chain.set_cubes(Some((v.clone(), v))),
            None => params.grade = params.grade.map(|g| Grade { input_blend: 0.0, ..g }),
        }
        if std::env::var("SS_GRADE_OFF").is_ok() {
            params.grade = None;
        }
        if let (Some(g), Some(w)) = (params.grade.as_mut(), std::env::var("SS_CUBE_BLEND").ok().and_then(|v| v.parse().ok())) {
            g.input_blend = w;
        }
        let rt = RenderTargets::new(device, adapter_caps, size.0, size.1).map_err(|e| e.0)?;
        Ok(Post { chain, rt, params, primed: false })
    }

    pub fn resize(&mut self, device: &wgpu::Device, size: (u32, u32)) {
        if let Ok(rt) = RenderTargets::new(device, self.rt.caps, size.0, size.1) {
            self.rt = rt;
            self.primed = false;
        }
    }

    /// Copies `hdr` into the chain's `Scene` target and tone-maps it into `out`.
    pub fn encode(&mut self, enc: &mut wgpu::CommandEncoder, hdr: &wgpu::Texture, out: &wgpu::TextureView, format: wgpu::TextureFormat) -> Result<(), String> {
        let (w, h) = self.rt.size;
        enc.copy_texture_to_texture(hdr.as_image_copy(), self.rt.texture(TargetId::Scene).as_image_copy(), wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 });
        if !self.primed {
            self.chain.adapt(enc, &self.rt, &self.params, PRIME_FRAMES);
            self.primed = true;
        }
        self.chain.frame(enc, &self.rt, &self.params, out, format).map_err(|e| e.0)
    }
}
