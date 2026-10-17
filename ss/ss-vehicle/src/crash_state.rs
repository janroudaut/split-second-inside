//! The crash-state object (0x23d0 bytes, built by `0x8d9cf0` = constructor `0x8d5500` + registrar `0x8d9b50`, data file
//! `Vehicles/CrashState/Generic.params`), kept as the byte image the executable uses so that every handler reads its
//! fields at the original offsets.
//!
//! ```text
//! +0x000  selection weights "Human": 6 kinds x 28 states of f32, row stride 0x70
//! +0x2a0  selection weights "AI"   (same shape)
//! +0x540  Common block (centre of mass, default revs limits, corner-detection rays), ends at 0x59c
//! +0x59c  state record s at 0x59c + 0xb4 * s, s = 0..26: ramps, Restitution (+0x94), speed limits (+0x98, +0x9c),
//!         trigger window (+0xa0..+0xac) and hit-kind bytes (+0xb0 glancing, +0xb1 head-on, +0xb2 corner)
//! +0x194c per-state extension of 0x48 bytes (RevLimits ramp and the state's own scalars), laid out by its registrar
//! ```
//!
//! Fields the data file does not carry keep the constructor's value ([`crate::crash_registry::DEFAULTS`]).

use crate::crash_registry::{DEFAULTS, REGISTRY};

pub const SIZE: usize = 0x23d0;
pub const COMMON: usize = 0x540;
pub const RECORDS: usize = 0x59c;
pub const RECORD_SIZE: usize = 0xb4;
pub const SELECTION_ROW: usize = 0x70;
pub const AI_TABLE: usize = 0x2a0;
/// Number of selectable states (the classifier's loop bound).
pub const STATES: usize = 0x1c;
pub const NORMAL: u32 = 0x1d;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Float,
    Bool,
    Int,
}

pub struct Entry {
    pub kind: Kind,
    pub group: &'static str,
    pub name: &'static str,
    pub offset: u16,
    pub min: f32,
    pub max: f32,
}

/// Values of the parsed `Vehicles/CrashState/Generic.params`: `group` is the section path under `.../Config/Generic/`
/// (`Backward flip/AngularDamping`), `name` the leaf (`Initial value.x`); booleans are 0.0 or 1.0.
pub trait CrashParams {
    fn value(&self, group: &str, name: &str) -> Option<f32>;
}

#[derive(Clone, Debug, PartialEq)]
pub struct CrashConfig {
    img: Vec<u8>,
}

impl Default for CrashConfig {
    fn default() -> Self {
        let mut img = vec![0u8; SIZE];
        for &(off, bits) in DEFAULTS {
            img[off as usize..off as usize + 4].copy_from_slice(&bits.to_le_bytes());
        }
        Self { img }
    }
}

impl CrashConfig {
    /// An image taken from the original (the golden tests start from the loaded real file).
    pub fn from_image(img: &[u8]) -> Self {
        assert_eq!(img.len(), SIZE);
        Self { img: img.to_vec() }
    }

    /// Constructor defaults overridden by every registered setting that `p` carries. Returns the names it lacks.
    pub fn load(p: &dyn CrashParams) -> (Self, Vec<&'static Entry>) {
        let mut c = Self::default();
        let mut missing = Vec::new();
        for e in REGISTRY {
            match p.value(e.group, e.name) {
                Some(v) => match e.kind {
                    Kind::Float => c.set_f(e.offset as usize, v),
                    Kind::Bool => c.img[e.offset as usize] = (v != 0.0) as u8,
                    Kind::Int => c.set_u32(e.offset as usize, v as i32 as u32),
                },
                None => missing.push(e),
            }
        }
        (c, missing)
    }

    pub fn f(&self, off: usize) -> f32 {
        f32::from_bits(self.u32(off))
    }

    pub fn u32(&self, off: usize) -> u32 {
        u32::from_le_bytes(self.img[off..off + 4].try_into().unwrap())
    }

    pub fn b(&self, off: usize) -> bool {
        self.img[off] != 0
    }

    pub fn set_f(&mut self, off: usize, v: f32) {
        self.set_u32(off, v.to_bits());
    }

    pub fn set_u32(&mut self, off: usize, v: u32) {
        self.img[off..off + 4].copy_from_slice(&v.to_le_bytes());
    }

    pub fn set_b(&mut self, off: usize, v: bool) {
        self.img[off] = v as u8;
    }

    /// Offset of state `s`'s record.
    pub fn record(s: u32) -> usize {
        RECORDS + RECORD_SIZE * s as usize
    }

    pub fn ramp(&self, off: usize) -> Ramp {
        Ramp { initial: self.f(off), fin: self.f(off + 4), hold: self.f(off + 8), change: self.f(off + 12) }
    }

    /// `0x8d5410`: three ramps at `off`, `off + 0x10`, `off + 0x20` evaluated at `t`.
    pub fn ramp3(&self, off: usize, t: f32) -> [f32; 3] {
        [self.ramp(off).eval(t), self.ramp(off + 0x10).eval(t), self.ramp(off + 0x20).eval(t)]
    }
}

/// A timed ramp (`0x8d5290`): `initial` for `hold` seconds, then a linear change to `fin` over `change` seconds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ramp {
    pub initial: f32,
    pub fin: f32,
    pub hold: f32,
    pub change: f32,
}

impl Ramp {
    pub fn eval(&self, t: f32) -> f32 {
        if self.hold >= t {
            return self.initial;
        }
        let x = t - self.hold;
        if self.change > x {
            let u = x / self.change;
            (1.0 - u) * self.initial + self.fin * u
        } else {
            self.fin
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Nothing;
    impl CrashParams for Nothing {
        fn value(&self, _: &str, _: &str) -> Option<f32> {
            None
        }
    }

    #[test]
    fn defaults_survive_an_empty_file() {
        let (c, missing) = CrashConfig::load(&Nothing);
        assert_eq!(missing.len(), REGISTRY.len());
        assert_eq!(c, CrashConfig::default());
        assert_eq!(c.f(0), 1.0);
    }

    #[test]
    fn registry_offsets_fit_the_object() {
        assert!(REGISTRY.iter().all(|e| (e.offset as usize) < SIZE));
    }

    #[test]
    fn ramps_replay_the_original() {
        use crate::golden::{parse, Row};
        for (i, r) in parse(include_str!("../../../specs/data/vehicle-golden-crashramps.tsv")).iter().enumerate() {
            let mut c = CrashConfig::default();
            let w = Row::fv::<12>(&r.inp, "fw");
            for (k, x) in w.iter().enumerate() {
                c.set_f(4 * k, *x);
            }
            let t = Row::f(&r.inp, "ft");
            if i % 2 == 0 {
                assert_eq!(c.ramp(0).eval(t).to_bits(), Row::f(&r.out, "fr").to_bits(), "row {i}");
            } else {
                let got = c.ramp3(0, t).map(f32::to_bits);
                assert_eq!(got, Row::fv::<3>(&r.out, "fv").map(f32::to_bits), "row {i}");
            }
        }
    }

    #[test]
    fn ramp_holds_then_blends_then_stays() {
        let r = Ramp { initial: 2.0, fin: 4.0, hold: 1.0, change: 2.0 };
        assert_eq!(r.eval(0.5), 2.0);
        assert_eq!(r.eval(1.0), 2.0);
        assert_eq!(r.eval(2.0), 3.0);
        assert_eq!(r.eval(3.0), 4.0);
    }
}
