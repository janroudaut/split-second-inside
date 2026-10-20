//! The post chain of the sandbox view (docs/40 section 7): `ss_render::PostChain` on the lit `color` target, with the settings of the rig's
//! `PostProcess_<Level>_<Rig>.params`. The mapping of the settings onto the shader registers is read from `0x48d8f0`, `0x491b10` and `0xae0f80` (docs/40 section 26).
use crate::archives::{entry, Archives};
use crate::rig::{get, Rig};
use ss_assets::params::{parse, Params, Value};
use ss_assets::texture::Sxet;
use ss_render::graph::PostParams;
use ss_render::post::{Bright, Curve, ExpLum, Exposure, Grade, LogLum, PostChain, Tone};
use ss_render::targets::{Caps, RenderTargets, TargetId};

pub struct Post {
    chain: PostChain,
    rt: RenderTargets,
    pub params: PostParams,
    primed: bool,
    /// The level's settings, the database and the state machine of the view (docs/40 section 19); `None` without a database.
    base: Params,
    db: Option<Params>,
    machine: StateMachine,
    /// The level's default cube and the cube of each database state that has its own file.
    default_cube: Option<wgpu::TextureView>,
    state_cubes: Vec<(String, wgpu::TextureView)>,
    skip: Vec<String>,
}

/// Group prefix of the front-end's post-process database (`0x4535c0`, `0x48ba40`).
pub const FRONTEND_DB: &str = "UI/Frontend/PostProcessingDatabase";

/// The names of the 36 slots of the exe's state table (`0xd6fcb8`, 0x4c bytes each), in table order: the order of the static initialisers.
pub const SLOTS: [&str; 36] = [
    "Crash",
    "Hud Message",
    "Area Of Effect",
    "Powerplay Button Active",
    "Respot",
    "High_Speed",
    "Jump",
    "Start Grid",
    "Race Finished",
    "PowerPlay Triggered Small Explosion",
    "PowerPlay Triggered Large Explosion",
    "PowerPlay Triggered Non Explosive",
    "Powerplay Takedown",
    "Rubberneck",
    "Powerplay Route Changer",
    "Pause Menu",
    "Results Screen",
    "Danger State",
    "Damage",
    "Explosion Flash",
    "Car Porn Mode",
    "Frontend 01",
    "Frontend 02",
    "Frontend 03",
    "Frontend 04",
    "Frontend 05",
    "Frontend 06",
    "Frontend 07",
    "Frontend 08",
    "Frontend 09",
    "Frontend 10",
    "Frontend 11",
    "Frontend 12",
    "Frontend 13",
    "Frontend 14",
    "Frontend 15",
];

/// Target weight of each state this frame, by name (`0x4a8550` fills them from the game state: 1 while a condition holds).
#[derive(Clone, Debug, Default)]
pub struct PostWeights(pub Vec<(&'static str, f32)>);

#[derive(Clone, Copy, Debug, Default)]
struct Timing {
    fade_in: f32,
    fade_out: f32,
    wait_in: f32,
    wait_out: f32,
}

/// Phase of one state of one view (`+0x428`) and its timer (`+0x424`): 0 idle, 1 wait before fading in, 2 fading in, 3 on, 4 wait before fading out,
/// 5 fading out; `hold` is the weight kept while on (`0x54da10`, `0x54daf0`, `0x54ffa0`).
#[derive(Clone, Copy, Debug, Default)]
struct Fade {
    phase: u8,
    timer: f32,
    hold: f32,
}

#[derive(Debug, Clone)]
pub struct StateMachine {
    timing: [Timing; 36],
    fade: [Fade; 36],
    /// The target weights of the last step (the colour cube choice reads them).
    weight: [f32; 36],
}

impl StateMachine {
    /// Fade and wait times of the database's states.
    pub fn new(db: &Params) -> StateMachine {
        let mut timing = [Timing::default(); 36];
        for (i, name) in SLOTS.iter().enumerate() {
            let g = format!("PostProcessDatabase/{name}");
            let f = |k: &str| get(db, &g, k).unwrap_or(0.0);
            timing[i] = Timing { fade_in: f("b; Fade In Time"), fade_out: f("c; Fade Out Time"), wait_in: f("ca; Wait In Time"), wait_out: f("ca; Wait Out Time") };
        }
        StateMachine { timing, fade: [Fade::default(); 36], weight: [0.0; 36] }
    }

    fn request_in(t: &Timing, f: &mut Fade) {
        let on = |f: &mut Fade| {
            f.phase = 3;
            f.timer = 0.0;
        };
        let after_wait = |f: &mut Fade| {
            if t.fade_in > 0.0 {
                f.phase = 2;
                f.timer = 0.0;
            } else {
                on(f);
            }
        };
        let start = |f: &mut Fade| {
            if t.wait_in > 0.0 {
                f.phase = 1;
                f.timer = 0.0;
            } else {
                after_wait(f);
            }
        };
        match f.phase {
            0 => start(f),
            1 if f.timer >= t.wait_in => after_wait(f),
            2 if f.timer >= t.fade_in => on(f),
            4 if f.timer >= t.wait_out => start(f),
            5 if f.timer >= t.fade_out => start(f),
            _ => {}
        }
    }

    fn request_out(t: &Timing, f: &mut Fade) {
        let fade_out = |f: &mut Fade| {
            f.timer = 0.0;
            f.phase = if t.fade_out > 0.0 { 5 } else { 0 };
        };
        match f.phase {
            2 if f.timer < t.fade_in => {
                if t.fade_out > 0.0 {
                    f.phase = 5;
                    f.timer = (1.0 - f.timer / t.fade_in) * t.fade_out;
                } else {
                    f.phase = 0;
                    f.timer = 0.0;
                }
            }
            2 => fade_out(f),
            3 if t.wait_out > 0.0 => {
                f.phase = 4;
                f.timer = 0.0;
            }
            3 => fade_out(f),
            4 if t.wait_out <= f.timer => {
                f.phase = 5;
                f.timer = 0.0;
            }
            5 if f.timer >= t.fade_out => {
                f.phase = 0;
                f.timer = 0.0;
            }
            1 => {
                f.phase = 0;
                f.timer = 0.0;
            }
            _ => {}
        }
    }

    /// One frame of `dt` seconds: the factor each state is blended in by (0 when idle). `weights` are target weights by slot name.
    pub fn step(&mut self, dt: f32, weights: &PostWeights) -> [f32; 36] {
        let mut out = [0.0; 36];
        for i in 0..36 {
            let w = weights.0.iter().find(|(n, _)| *n == SLOTS[i]).map_or(0.0, |x| x.1);
            self.weight[i] = w;
            let (t, f) = (&self.timing[i], &mut self.fade[i]);
            if w <= 0.0 {
                Self::request_out(t, f);
            } else {
                Self::request_in(t, f);
            }
            f.timer += dt;
            out[i] = match f.phase {
                2 => (f.timer / t.fade_in).min(1.0),
                3 | 4 => {
                    if f.phase == 3 {
                        f.hold = w;
                    }
                    f.hold.max(0.0).min(1.0)
                }
                5 => ((t.fade_out - f.timer) / t.fade_out).clamp(0.0, 1.0),
                _ => 0.0,
            };
        }
        out
    }

    /// The state whose colour cube is shown (`0x48e680`): scanning from the last slot to the first, a state that overwrites the cube takes over when its
    /// target weight is above the best so far or when it is fading out.
    pub fn dominant(&self, has_cube: impl Fn(usize) -> bool) -> Option<usize> {
        let (mut best, mut at) = (0.0f32, None);
        for i in (0..36).rev().filter(|&i| has_cube(i)) {
            if best < self.weight[i] || self.fade[i].phase == 5 {
                best = self.weight[i];
                at = Some(i);
            }
        }
        at
    }
}

/// A `PostProcessDatabase` state at the end of its fade-in; its `Overwrite ... Configuration` flags choose the groups taken from the database.
pub struct State<'a> {
    pub name: &'a str,
    pub db: &'a Params,
    /// Overwrite flags (`TONE`, `BLOOM`, `CUBE`, ...) to ignore: lets a measurement take one group of a state at a time.
    pub skip: Vec<String>,
}

/// The states in force over the level's settings, in the order the exe applies them (`0x48e680`: from the last table slot down to the first), with
/// the factor each one is blended in by (`0x54ffa0`).
struct Src<'a> {
    prefix: &'a str,
    base: &'a Params,
    db: Option<&'a Params>,
    states: Vec<(&'a str, f32)>,
    skip: &'a [String],
}

impl Src<'_> {
    fn overwrites(&self, state: &str, overwrite: &str) -> bool {
        let Some(db) = self.db else { return false };
        !self.skip.iter().any(|k| overwrite.starts_with(k.as_str()))
            && db.entries.iter().any(|e| e.group == format!("{}/{state}", self.prefix) && e.name.ends_with(overwrite) && e.value == Value::Bool(true))
    }

    /// The level's value, blended towards each overwriting state by its factor (`0x54e5c0`: floats lerp).
    fn get(&self, group: &str, overwrite: &str, name: &str) -> Option<f32> {
        let mut v = get(self.base, &format!("PostProcess/{group}"), name);
        for &(s, f) in &self.states {
            if !self.overwrites(s, overwrite) {
                continue;
            }
            if let Some(sv) = self.db.and_then(|db| get(db, &format!("{}/{s}/{group}", self.prefix), name)) {
                v = Some(v.map_or(sv, |b| b + (sv - b) * f));
            }
        }
        v
    }

    /// Integer settings (blur pass counts) are copied from the state, not blended (`0x54e5c0`).
    fn get_int(&self, group: &str, overwrite: &str, name: &str) -> Option<f32> {
        let mut v = get(self.base, &format!("PostProcess/{group}"), name);
        for &(s, f) in &self.states {
            if f > 0.0 && self.overwrites(s, overwrite) {
                if let Some(sv) = self.db.and_then(|db| get(db, &format!("{}/{s}/{group}", self.prefix), name)) {
                    v = Some(sv);
                }
            }
        }
        v
    }

    fn colour(&self, group: &str, overwrite: &str, base: &str) -> Option<[f32; 3]> {
        Some(["r", "g", "b"].map(|c| self.get(group, overwrite, &format!("{base}_{c}")).unwrap_or(0.0)))
    }
}

const TONE: &str = "Tone Mapping Configuration";
const BLOOM: &str = "Bloom Configuration";
const CUBE: &str = "Color Cube Configuration";
const GRAD: &str = "Gradient Configuration";
const VIG: &str = "Vignette Configuration";

/// Tone mapper, bloom, colour cube blend, gradient and vignette settings of a level file, under an optional state at full strength.
pub fn params_of(base: &Params, state: Option<State>) -> Option<PostParams> {
    match &state {
        Some(s) => blended(base, Some(s.db), &[(s.name, 1.0)], &s.skip),
        None => blended(base, None, &[], &[]),
    }
}

/// [`params_of`] with several states blended in; `states` lists them in the order they are applied.
pub fn blended(base: &Params, db: Option<&Params>, states: &[(&str, f32)], skip: &[String]) -> Option<PostParams> {
    blended_in("PostProcessDatabase", base, db, states, skip)
}

/// [`blended`] over a database whose groups are `<prefix>/<state>/<group>` (the front-end's is `UI/Frontend/PostProcessingDatabase`).
pub fn blended_in(prefix: &str, base: &Params, db: Option<&Params>, states: &[(&str, f32)], skip: &[String]) -> Option<PostParams> {
    let src = Src { prefix, base, db, states: states.to_vec(), skip };
    let t = |n: &str| src.get("SSToneMapper", TONE, n);
    let b = |n: &str| src.get("SSBloom", BLOOM, n);
    let (key, scale, speed) = (t("c; Exposure Key")?, t("e; Exposure Scale")?, t("d; Exposure Speed")?);
    let (lo, hi, white) = (t("f; Min Average Luminance")?, t("g; Max Average Luminance")?, t("b; White Luminance")?);
    let (g, w) = (t("j; Filmic Toe").unwrap_or(1.0), t("k; Filmic Shoulder").unwrap_or(1.0));
    let k = (white.powf(g) + w) / white.powf(g);
    let exposure = Exposure { a: key, b: scale };
    let q = 1.0 / 32.0;
    let curve = Curve::Filmic { g, w, k };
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
        log: LogLum { taps: [[-q, -q], [q, -q], [-q, q], [q, q]], lo, hi, rect: [1.0 / 16.0, 1.0 / 16.0, 0.875, 0.875] },
        exp: ExpLum { rate: speed, mix: scale, mul: 1.0, add: 0.0 },
        bright: Bright { exposure: Exposure { a: exposure.a, b: b("g; Exposure Scale").unwrap_or(1.0) }, threshold: b("b; Threshold")?, tone: [b("c; Tone_r")?, b("c; Tone_g")?, b("c; Tone_b")?] },
        tone: Tone { exposure, curve, bloom_curve: Some(b("f; Curve")?.max(1.0)), gamma: true },
        grade: Some(grade),
        blur_passes: src.get_int("SSBloom", BLOOM, "d; Blur Passes")? as u32,
        blur_sigma: b("e; Blur Amount")?,
        lum_blur_passes: src.get_int("SSToneMapper", TONE, "h; Average Luminance Blur Passes").unwrap_or(4.0) as u32,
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

/// The colour-cube set of a rig: its `Set Name` (docs/40 section 28), else its own name, else the set the level ships for that time of day (`Morning` for `sunrise`) **[inf]**.
fn cube_set(a: &Archives, rig: &Rig) -> String {
    let has = |set: &str| entry(a.main, &format!("colorcubes/{}/default.textures", set.to_ascii_lowercase())).is_some();
    if !rig.cube_set.is_empty() && has(&rig.cube_set) {
        return rig.cube_set.to_ascii_lowercase();
    }
    if !has(&rig.name) && rig.name.eq_ignore_ascii_case("sunrise") && has("morning") {
        return "morning".into();
    }
    rig.name.clone()
}

async fn load_cube(device: &wgpu::Device, queue: &wgpu::Queue, container: &[u8]) -> Option<wgpu::TextureView> {
    let sx = Sxet::parse(container).ok()?;
    let dds = sx.dds(container, sx.image_of_entry(0)?).ok()?;
    (dds.width == 1024 && dds.height == 32).then_some(())?;
    Some(ss_scene::texture::upload(device, queue, &dds, false).await?.view)
}

/// Sub-steps of 1/60 s for `dt`: between 1 and 600 for any `dt`, NaN and infinity included.
fn substeps(dt: f32) -> u32 {
    (dt * 60.0).ceil().max(1.0).min(600.0) as u32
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
        let set = std::env::var("SS_CUBE_SET").unwrap_or_else(|_| cube_set(a, rig));
        let cube = match cube_entry(a, &set, std::env::var("SS_CUBE").ok().as_deref().or(state)) {
            Some(c) => load_cube(device, queue, &c).await,
            None => None,
        };
        let db = match db {
            Some(d) => Some(d),
            None => entry(a.resident, "postprocessdatabase/postprocessdatabase.params").map(|t| parse(&t)),
        };
        let mut state_cubes = Vec::new();
        let mut default_cube = None;
        if let (Some(db), None) = (&db, state) {
            default_cube = match cube_entry(a, &set, None) {
                Some(c) => load_cube(device, queue, &c).await,
                None => None,
            };
            for name in SLOTS {
                let file = format!("colorcubes/{}/{}.textures", set.to_ascii_lowercase(), name.to_ascii_lowercase().replace(' ', "_"));
                let wanted = db.entries.iter().any(|e| e.group == format!("PostProcessDatabase/{name}") && e.name.ends_with("Overwrite Color Cube Configuration") && e.value == Value::Bool(true));
                if let (true, Some(c)) = (wanted, entry(a.main, &file)) {
                    if let Some(v) = load_cube(device, queue, &c).await {
                        state_cubes.push((name.to_owned(), v));
                    }
                }
            }
        }
        match &cube {
            Some(v) => chain.set_cubes(Some((v.clone(), v.clone()))),
            None => params.grade = params.grade.map(|g| Grade { input_blend: 0.0, ..g }),
        }
        if std::env::var("SS_GRADE_OFF").is_ok() {
            params.grade = None;
        }
        if let (Some(g), Some(w)) = (params.grade.as_mut(), std::env::var("SS_CUBE_BLEND").ok().and_then(|v| v.parse().ok())) {
            g.input_blend = w;
        }
        let rt = RenderTargets::new(device, adapter_caps, size.0, size.1).map_err(|e| e.0)?;
        let machine = StateMachine::new(&db.clone().unwrap_or_else(|| parse(b"")));
        let skip = std::env::var("SS_POST_SKIP").map(|v| v.split(',').map(str::to_owned).collect()).unwrap_or_default();
        Ok(Post { chain, rt, params, primed: false, base, db: if state.is_none() { db } else { None }, machine, default_cube, state_cubes, skip })
    }

    /// Advances the state machine by `dt` seconds of game time and rebuilds the settings from the level's file and the states in force.
    /// No-op when a fixed state was chosen with `SS_POST_STATE` or the database is missing.
    pub fn step(&mut self, dt: f32, weights: &PostWeights) {
        let Some(db) = &self.db else { return };
        let n = substeps(dt);
        let mut factors = [0.0; 36];
        for _ in 0..n {
            factors = self.machine.step(dt / n as f32, weights);
        }
        let order: Vec<(&str, f32)> = (0..36).rev().filter(|&i| factors[i] > 0.0).map(|i| (SLOTS[i], factors[i])).collect();
        let has_cube = |i: usize| self.state_cubes.iter().any(|(n, _)| n == SLOTS[i]);
        let dominant = self.machine.dominant(has_cube).filter(|&i| factors[i] > 0.0);
        let Some(mut p) = blended(&self.base, Some(db), &order, &self.skip) else { return };
        match (p.grade.as_mut(), &self.default_cube) {
            (Some(c), Some(base_cube)) => {
                let state = dominant.and_then(|i| self.state_cubes.iter().find(|(n, _)| n == SLOTS[i]).map(|(_, v)| v.clone()));
                c.cube_blend = dominant.map_or(0.0, |i| factors[i]);
                self.chain.set_cubes(Some((base_cube.clone(), state.unwrap_or_else(|| base_cube.clone()))));
            }
            (Some(c), None) => c.input_blend = 0.0,
            _ => {}
        }
        if let (Some(g), Some(w)) = (p.grade.as_mut(), std::env::var("SS_CUBE_BLEND").ok().and_then(|v| v.parse().ok())) {
            g.input_blend = w;
        }
        self.params = p;
    }

    /// The front-end's chain: `ui/frontend/params/postprocess.params` under one state of `postprocessdb.params` at full strength (no colour cube
    /// ships with the front-end, so the grade keeps its gradient and vignette only).
    pub fn frontend(device: &wgpu::Device, caps: Caps, base: Params, db: &Params, state: &str, size: (u32, u32)) -> Result<Post, String> {
        let mut params = blended_in(FRONTEND_DB, &base, Some(db), &[(state, 1.0)], &[]).ok_or("front-end post-process file without tone mapper or bloom settings")?;
        params.grade = params.grade.map(|g| Grade { input_blend: 0.0, ..g });
        let rt = RenderTargets::new(device, caps, size.0, size.1).map_err(|e| e.0)?;
        Ok(Post { chain: PostChain::new(device), rt, params, primed: false, base, db: None, machine: StateMachine::new(&parse(b"")), default_cube: None, state_cubes: Vec::new(), skip: Vec::new() })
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
            let first = PostParams { exp: ExpLum { rate: 1.0, ..self.params.exp }, ..self.params };
            self.chain.adapt(enc, &self.rt, &first, 1);
            self.primed = true;
        }
        self.chain.frame(enc, &self.rt, &self.params, out, format).map_err(|e| e.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn db() -> Params {
        parse(
            b"/PostProcessDatabase/Start Grid:\n\t'b; Fade In Time' = 0.0 (0.0, 30.0);\n\t'c; Fade Out Time' = 1.0 (0.0, 30.0);\n\
              /PostProcessDatabase/Area Of Effect:\n\t'b; Fade In Time' = 0.5 (0.0, 30.0);\n\t'c; Fade Out Time' = 0.5 (0.0, 30.0);\n",
        )
    }

    fn weights(name: &'static str, w: f32) -> PostWeights {
        PostWeights(vec![(name, w)])
    }

    fn factor(m: &mut StateMachine, slot: usize, dt: f32, w: &PostWeights) -> f32 {
        m.step(dt, w)[slot]
    }

    #[test]
    fn the_substep_count_is_bounded_for_any_frame_time() {
        for dt in [0.0, 1e-30, 1.0 / 60.0, 1.0 / 30.0, 5.0 / 3.0, 100.0, 1e9, f32::MAX, f32::INFINITY, f32::NAN, -1.0] {
            let n = substeps(dt);
            assert!((1..=600).contains(&n), "dt {dt}: {n}");
        }
        let mut m = StateMachine::new(&db());
        let on = weights("Start Grid", 1.0);
        for dt in [100.0 / 60.0, f32::INFINITY, f32::NAN] {
            let n = substeps(dt);
            for _ in 0..n {
                let _ = m.step(dt / n as f32, &on);
            }
        }
    }

    #[test]
    fn a_state_without_fade_in_is_fully_on_at_once_and_fades_out_linearly() {
        let mut m = StateMachine::new(&db());
        let on = weights("Start Grid", 1.0);
        assert_eq!(factor(&mut m, 7, 1.0 / 60.0, &on), 1.0);
        let off = weights("Start Grid", 0.0);
        let half = (0..30).map(|_| factor(&mut m, 7, 1.0 / 60.0, &off)).last().unwrap();
        assert!((half - 0.5).abs() < 0.03, "half way through the 1 s fade-out: {half}");
        let gone = (0..40).map(|_| factor(&mut m, 7, 1.0 / 60.0, &off)).last().unwrap();
        assert_eq!(gone, 0.0);
    }

    #[test]
    fn a_fade_in_cut_short_fades_out_from_where_it_was() {
        let mut m = StateMachine::new(&db());
        let on = weights("Area Of Effect", 1.0);
        let at = (0..15).map(|_| factor(&mut m, 2, 1.0 / 60.0, &on)).last().unwrap();
        assert!((at - 0.5).abs() < 0.04, "{at}");
        let off = weights("Area Of Effect", 0.0);
        let first = factor(&mut m, 2, 1.0 / 60.0, &off);
        assert!((first - (at - 1.0 / 30.0)).abs() < 0.05, "the fade-out starts at the factor reached: {first} from {at}");
    }

    #[test]
    fn the_frontend_state_overwrites_tone_and_bloom_under_its_own_prefix() {
        let base = parse(b"/PostProcess/SSToneMapper:\n\t'c; Exposure Key' = 0.25 (0.0, 5.0);\n\t'e; Exposure Scale' = 1.0 (0.0, 1.0);\n\t'd; Exposure Speed' = 0.4 (0.0, 1.0);\n\t'f; Min Average Luminance' = 0.5 (0.0, 1.0);\n\t'g; Max Average Luminance' = 5.0 (0.0, 5.0);\n\t'b; White Luminance' = 1.0 (0.0, 5.0);\n/PostProcess/SSBloom:\n\t'b; Threshold' = 1.0 (0.0, 5.0);\n\t'c; Tone_r' = 1.0 (0.0, 5.0);\n\t'c; Tone_g' = 1.0 (0.0, 5.0);\n\t'c; Tone_b' = 1.0 (0.0, 5.0);\n\t'd; Blur Passes' = 6 (1, 6);\n\t'e; Blur Amount' = 8.0 (1.0, 10.0);\n\t'f; Curve' = 2.0 (1.0, 10.0);\n\t'g; Exposure Scale' = 0.3 (0.0, 1.0);\n");
        let db = parse(b"/UI/Frontend/PostProcessingDatabase/Frontend 10:\n\t'd; Overwrite Tone Mapping Configuration' = true;\n/UI/Frontend/PostProcessingDatabase/Frontend 10/SSToneMapper:\n\t'c; Exposure Key' = 0.125 (0.0, 5.0);\n");
        let p = blended_in(FRONTEND_DB, &base, Some(&db), &[("Frontend 10", 1.0)], &[]).unwrap();
        assert_eq!(p.tone.exposure.a, 0.125);
        assert_eq!(p.blur_passes, 6);
        let none = blended(&base, Some(&db), &[("Frontend 10", 1.0)], &[]).unwrap();
        assert_eq!(none.tone.exposure.a, 0.25);
    }

    #[test]
    fn the_cube_goes_to_the_heaviest_state_and_the_higher_slot_wins_a_tie() {
        let mut m = StateMachine::new(&db());
        let both = PostWeights(vec![("Start Grid", 1.0), ("Area Of Effect", 1.0)]);
        m.step(1.0 / 60.0, &both);
        let d = m.dominant(|i| i == 2 || i == 7);
        assert_eq!(d, Some(7), "equal weights: the scan goes from the last slot down and only a strictly larger weight takes over");
        let heavy = PostWeights(vec![("Start Grid", 0.5), ("Area Of Effect", 1.0)]);
        m.step(1.0 / 60.0, &heavy);
        assert_eq!(m.dominant(|i| i == 2 || i == 7), Some(2));
    }
}
