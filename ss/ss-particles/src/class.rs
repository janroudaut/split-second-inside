//! A particle class decoded from its record: emission, motion, envelopes, modulation and the draw block (docs/48 section 3).
//! Field offsets come from the exe's own visitors (`fields.tsv`); the meaning of the envelope times and of the modulations is **[inf]**.
use crate::data::{self, Field, FieldType, Layout};
use std::collections::HashMap;

/// Start / hold / end values and three cumulative times in `[0, 1]` (attack <= hold <= decay held for every envelope of the 29 vehicle classes).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Env {
    pub start: f32,
    pub hold: f32,
    pub end: f32,
    pub attack: f32,
    pub hold_t: f32,
    pub decay: f32,
}

impl Env {
    /// start -> hold over `[0, attack]`, hold until `hold_t`, hold -> end until `decay`, end afterwards; attack 0 starts at the hold value.
    pub fn eval(&self, t: f32) -> f32 {
        let lerp = |a: f32, b: f32, x: f32| a + (b - a) * x.clamp(0.0, 1.0);
        if t <= self.attack {
            if self.attack <= 0.0 { self.hold } else { lerp(self.start, self.hold, t / self.attack) }
        } else if t <= self.hold_t {
            self.hold
        } else if t < self.decay {
            lerp(self.hold, self.end, (t - self.hold_t) / (self.decay - self.hold_t))
        } else {
            self.end
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Lfo {
    /// Index into `LFO_DEST` (0 = off).
    pub dest: usize,
    pub ty: usize,
    pub rate: f32,
    pub amount: f32,
    pub amplitude: f32,
    pub phase: f32,
}

pub const LFO_DEST: [&str; 39] = [
    "off", "life span", "rate", "emitter surface variance", "initial velocity base", "initial velocity rand", "velocity from emitter", "spread", "lfo rate 1", "lfo amount 1", "lfo rate 2", "lfo amount 2",
    "lfo rate 3", "lfo amount 3", "size range x", "size range y", "rotation range", "accel", "fixed velocity", "drag", "drag direction", "size envelope x start", "size envelope x hold", "size envelope x end",
    "size envelope y start", "size envelope y hold", "size envelope y end", "rotation envelope start", "rotation envelope hold", "rotation envelope end", "alpha envelope start", "alpha envelope hold",
    "alpha envelope end", "emissivity envelope start", "emissivity envelope hold", "emissivity envelope end", "tint amount start", "tint amount hold", "tint amount end",
];
pub const MOD_SRC: [&str; 6] = ["off", "wheel speed", "wheel spin", "wheel slide", "engine rpm", "boost time"];
/// The destinations of a modulation and of an LFO are the same 39 names (`LFO_DEST`).
#[derive(Clone, Debug, Default)]
pub struct Modulation {
    pub src: usize,
    pub dst: usize,
    pub env: Env,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Blend {
    Alpha,
    AlphaTest,
    Additive,
    Subtractive,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sprite {
    ViewplaneAligned,
    ViewpointAligned,
    AxisAligned,
    ControllerAligned,
    WorldVelAligned,
    WorldVel3dAligned,
    ScreenVelAligned,
    ScreenSpace,
}

#[derive(Clone, Debug)]
pub struct Params {
    pub name: String,
    pub life: f32,
    pub life_rand: f32,
    pub rate: f32,
    pub emit_on_construction: bool,
    /// 0 point, 1 box, 2 sphere
    pub volume_type: usize,
    pub volume: [f32; 3],
    /// 0 face normal, 1 controller up
    pub surface_vel: usize,
    pub surface_var: f32,
    pub v_base: f32,
    pub v_rand: f32,
    pub v_from_emitter: f32,
    pub spread: [f32; 2],
    pub lfo: [Lfo; 3],
    pub size_x: [f32; 2],
    pub size_y: [f32; 2],
    pub rot_range: [f32; 2],
    /// 0 random, 1 clockwise, 2 counter clockwise, 3 velocity
    pub rot_dir: usize,
    pub accel: [f32; 3],
    pub fixed_vel: [f32; 3],
    pub drag: f32,
    pub drag_dir: [f32; 3],
    pub size_env: [Env; 2],
    pub rot_env: Env,
    pub alpha_env: Env,
    pub color_env: [Env; 3],
    pub emissivity_env: Env,
    pub tint_mode: usize,
    pub tint_env: Env,
    pub light_mode: usize,
    pub anim_tex_over_life: bool,
    pub light_amount: f32,
    pub fade_in: f32,
    pub fade_out: f32,
    pub near_clip: f32,
    pub far_clip: f32,
    pub soft: bool,
    pub soft_scale: f32,
    pub low_res: bool,
    pub blend: Blend,
    pub sort: usize,
    pub sprite: Sprite,
    pub modulation: Vec<Modulation>,
    /// Fields of the table that were not zero but are not simulated (counted for the doc).
    pub unsimulated: usize,
}

struct Reader<'a> {
    rec: &'a [u8],
    layout: Layout,
    map: HashMap<&'static str, &'a Field>,
}

impl Reader<'_> {
    fn at(&self, name: &str) -> Option<usize> {
        self.layout.shift(self.map.get(name)?.offset)
    }
    fn word(&self, name: &str) -> u32 {
        self.at(name).and_then(|o| self.rec.get(o..o + 4)).map_or(0, |b| u32::from_le_bytes(b.try_into().unwrap()))
    }
    fn f(&self, name: &str) -> f32 {
        f32::from_bits(self.word(name))
    }
    fn b(&self, name: &str) -> bool {
        self.at(name).is_some_and(|o| self.rec[o] != 0)
    }
    fn e(&self, name: &str) -> usize {
        self.word(name) as usize
    }
    fn f3(&self, base: &str) -> [f32; 3] {
        [self.f(&format!("{base}_x")), self.f(&format!("{base}_y")), self.f(&format!("{base}_z"))]
    }
    fn f2(&self, base: &str) -> [f32; 2] {
        [self.f(&format!("{base}_x")), self.f(&format!("{base}_y"))]
    }
    fn env(&self, p: &str) -> Env {
        Env { start: self.f(&format!("{p}_StartVal")), hold: self.f(&format!("{p}_HoldVal")), end: self.f(&format!("{p}_EndVal")), attack: self.f(&format!("{p}_Attack")), hold_t: self.f(&format!("{p}_Hold")), decay: self.f(&format!("{p}_Decay")) }
    }
    fn color(&self, which: &str) -> [f32; 3] {
        [self.f(&format!("ColorEnvelope_{which}_r")), self.f(&format!("ColorEnvelope_{which}_g")), self.f(&format!("ColorEnvelope_{which}_b"))]
    }
}

impl Params {
    pub fn from_record(layout: Layout, rec: &[u8]) -> Params {
        let table = data::fields();
        let map: HashMap<&'static str, &Field> = table.iter().map(|f| (f.name, f)).collect();
        let r = Reader { rec, layout, map };
        let (cs, ch, ce) = (r.color("StartVal"), r.color("HoldVal"), r.color("EndVal"));
        let (ca, cho, cd) = (r.f("ColorEnvelope_Attack"), r.f("ColorEnvelope_Hold"), r.f("ColorEnvelope_Decay"));
        let color_env = std::array::from_fn(|i| Env { start: cs[i], hold: ch[i], end: ce[i], attack: ca, hold_t: cho, decay: cd });
        let lfo = std::array::from_fn(|i| {
            let n = i + 1;
            Lfo { dest: r.e(&format!("LFO_{n}_Dest")), ty: r.e(&format!("LFO_{n}_Type")), rate: r.f(&format!("LFO_{n}_Rate")), amount: r.f(&format!("LFO_{n}_Amount")), amplitude: r.f(&format!("LFO_{n}_Amplitude")), phase: r.f(&format!("LFO_{n}_PhaseOffset")) }
        });
        let modulation = if layout == Layout::Vehicle {
            (1..=5)
                .filter_map(|n| {
                    let src = r.e(&format!("Modulation_{n}_Src"));
                    (src != 0).then(|| Modulation { src, dst: r.e(&format!("Modulation_{n}_Dst")), env: r.env(&format!("Modulation_{n}_Envelope")) })
                })
                .collect()
        } else {
            vec![]
        };
        let blend = match r.e("BlendMode") {
            1 => Blend::AlphaTest,
            2 => Blend::Additive,
            3 => Blend::Subtractive,
            _ => Blend::Alpha,
        };
        let sprite = match r.e("SpriteType") {
            1 => Sprite::ViewpointAligned,
            2 => Sprite::AxisAligned,
            3 => Sprite::ControllerAligned,
            4 => Sprite::WorldVelAligned,
            5 => Sprite::WorldVel3dAligned,
            6 => Sprite::ScreenVelAligned,
            7 => Sprite::ScreenSpace,
            _ => Sprite::ViewplaneAligned,
        };
        Params {
            name: data::record_name(layout, rec),
            life: r.f("LifeSpan"),
            life_rand: r.f("LifeSpanRandomise"),
            rate: r.f("Rate"),
            emit_on_construction: r.b("EmitOnConstruction"),
            volume_type: r.e("EmitterVolumeType"),
            volume: r.f3("EmitterVolume"),
            surface_vel: r.e("EmitterSurfaceVel"),
            surface_var: r.f("EmitterSurfaceVariance"),
            v_base: r.f("InitialVelocityBase"),
            v_rand: r.f("InitialVelocityRand"),
            v_from_emitter: r.f("VelocityFromEmitter"),
            spread: r.f2("Spread"),
            lfo,
            size_x: r.f2("SizeRangeX"),
            size_y: r.f2("SizeRangeY"),
            rot_range: r.f2("RotationRange"),
            rot_dir: r.e("RotationDir"),
            accel: r.f3("Accel"),
            fixed_vel: r.f3("FixedVelocity"),
            drag: r.f("Drag"),
            drag_dir: r.f3("DragDirection"),
            size_env: [r.env("SizeEnvelopeX"), r.env("SizeEnvelopeY")],
            rot_env: r.env("RotationEnvelope"),
            alpha_env: r.env("AlphaEnvelope"),
            color_env,
            emissivity_env: r.env("EmissivityEnvelope"),
            tint_mode: r.e("TintMode"),
            tint_env: r.env("TintAmount"),
            light_mode: r.e("LightMode"),
            anim_tex_over_life: r.b("AnimTexOverLife"),
            light_amount: r.f("LightAmount"),
            fade_in: r.f("FadeInDistance"),
            fade_out: r.f("FadeOutDistance"),
            near_clip: r.f("NearClipDistance"),
            far_clip: r.f("FarClipDistance"),
            soft: r.b("SoftRendered"),
            soft_scale: r.f("SoftScale"),
            low_res: r.b("RenderLowRes"),
            blend,
            sort: r.e("SortType"),
            sprite,
            modulation,
            unsimulated: 0,
        }
    }

    /// Every class of a file.
    pub fn all(f: &data::ClassFile) -> Vec<Params> {
        f.records.iter().map(|r| Params::from_record(f.layout, r)).collect()
    }
}

pub fn field_type_name(t: FieldType) -> &'static str {
    match t {
        FieldType::Float => "float",
        FieldType::Bool => "bool",
        FieldType::Int => "int",
        FieldType::Enum => "enum",
    }
}
