//! Objects the mode state machine works on: its own state record (the object at `veh+0x670`), the context record that
//! `0x8c0e30` builds on its stack every update, and the world queries the classifier needs.
//!
//! ```text
//! state record (0x130 bytes, reset by 0x8c9270)          context record (built by 0x8c0e30)
//! +0x00 -> crash-state object (CrashConfig)               +0x00 ground frame row 0   +0x10 row 1 (up)   +0x20 row 2
//! +0x04 -> vehicle-side handle (used by 0x8c9fb0)         +0x30 vec3 (kind 1: start position)  +0x40 vec3
//! +0x08 last context kind   +0x0c state (0x1d = driving)  +0x50 -> contact event (kind 2)       +0x54 dt
//! +0x2c time in state       +0x30 second timer            +0x58 -> body   +0x5c -> other body   +0x60 f32
//! +0x34 wheel friction scale   +0x38..0x40 centre of mass +0x64 u32 (veh+0x1854)  +0x68 f32 (veh+0x1894)  +0x6c u32 (veh+0x1c)
//! +0x48..0x50 copy of config +0x550..0x558                +0x70 kind (0 simple, 1 explosion, 2 collision, 3 crushed,
//! +0x58 friction value        +0x88 -> phantom                           4 drone takedown, 5 remote, 7 none)
//! +0x8c corner flag  +0x90 vec4 chassis centre            +0x74 slot (veh+0x1754)  +0x78 human byte  +0x79 byte
//! +0xa0 vec3 previous velocity  +0xb0 vec3 saved copy
//! +0xc0 three 0x20-byte corner rays (start, end)  +0x120 collision speed (mph)  +0x124 ground-axes flag
//! ```

use crate::contact::ContactEvent;

pub const STATE_SIZE: usize = 0x130;

#[derive(Clone, Debug, PartialEq)]
pub struct CrashState {
    img: [u8; STATE_SIZE],
}

impl Default for CrashState {
    fn default() -> Self {
        Self { img: [0; STATE_SIZE] }
    }
}

impl CrashState {
    pub fn from_bytes(b: &[u8]) -> Self {
        let mut s = Self::default();
        s.img[..b.len()].copy_from_slice(b);
        s
    }

    pub fn bytes(&self) -> &[u8; STATE_SIZE] {
        &self.img
    }

    pub fn f(&self, off: usize) -> f32 {
        f32::from_bits(self.u32(off))
    }

    pub fn u32(&self, off: usize) -> u32 {
        u32::from_le_bytes(self.img[off..off + 4].try_into().unwrap())
    }

    pub fn b(&self, off: usize) -> u8 {
        self.img[off]
    }

    pub fn set_f(&mut self, off: usize, v: f32) {
        self.set_u32(off, v.to_bits());
    }

    pub fn set_u32(&mut self, off: usize, v: u32) {
        self.img[off..off + 4].copy_from_slice(&v.to_le_bytes());
    }

    pub fn set_b(&mut self, off: usize, v: u8) {
        self.img[off] = v;
    }

    pub fn vec3(&self, off: usize) -> [f32; 3] {
        [self.f(off), self.f(off + 4), self.f(off + 8)]
    }

    pub fn set_vec3(&mut self, off: usize, v: [f32; 3]) {
        for (k, x) in v.iter().enumerate() {
            self.set_f(off + 4 * k, *x);
        }
    }

    pub fn state(&self) -> u32 {
        self.u32(0x0c)
    }

    /// `0x8c9270`: the state after a reset (normal driving, timers cleared). The owner pointer, handle and phantom words are kept.
    pub fn reset(&mut self) {
        let (owner, handle, phantom) = (self.u32(0), self.u32(4), self.u32(0x88));
        self.img = [0; STATE_SIZE];
        self.set_u32(0, owner);
        self.set_u32(4, handle);
        self.set_u32(0x88, phantom);
        self.set_u32(8, 7);
        self.set_u32(0x0c, 0x1d);
        self.set_f(0x34, 1.0);
        self.set_f(0x48, 0.5);
        self.set_f(0x4c, 5.0);
        self.set_f(0x50, 0.5);
    }
}

/// Context record of one update. Rows and vectors keep their fourth lane where the code copies it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CrashCtx {
    /// `+0x00`, `+0x10`, `+0x20`: the ground frame (rows 0, 1 = up, 2)
    pub frame: [[f32; 3]; 3],
    /// `+0x30`
    pub v30: [f32; 3],
    /// `+0x40`
    pub v40: [f32; 3],
    /// `+0x50`: the event behind a collision (kind 2)
    pub event: Option<ContactEvent>,
    /// `+0x54`
    pub dt: f32,
    /// `+0x60`
    pub f60: f32,
    /// `+0x64` (`veh+0x1854`, wheels on the ground)
    pub wheels: u32,
    /// `+0x68` (`veh+0x1894`)
    pub f68: f32,
    /// `+0x6c` (`veh+0x1c`, an integer counter)
    pub counter: u32,
    /// `+0x70`
    pub kind: u32,
    /// `+0x74` (`veh+0x1754`)
    pub slot: u32,
    /// `+0x78` (`veh+8`)
    pub human: bool,
    /// `+0x79`
    pub flag79: bool,
}

/// The ray phantom of the classifier's corner test (`0x6300d0` sets its box, `0x6302c0` casts one segment).
pub trait CornerWorld {
    fn set_aabb(&self, lo: [f32; 4], hi: [f32; 4]);
    /// The normal of the surface the segment hits first, or `None`.
    fn cast(&self, from: [f32; 4], to: [f32; 4]) -> Option<[f32; 3]>;
}

/// The congruential generator at `0xd48974` (state, multiplier), shared by every classification.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Lcg {
    pub state: u32,
    pub mult: u32,
}

impl Lcg {
    /// The static initialiser in the executable's data section **[inf]**: no code writes the object, and only `0x8c8e50` reads it.
    pub const AT_START: Lcg = Lcg { state: 0x075b_cd15, mult: 0x01df_5e0d };

    /// `0x576540(scale)`: `state = ((hi(a) lo(b) + hi(b) lo(a)) << 15 & ~0x7fff) + lo(a) lo(b) + 1 & 0x3fffffff`, result `state * scale * 2^-30`
    /// with the product rounded once to 24 bits (x87 precision control).
    pub fn next(&mut self, scale: f32) -> f32 {
        let (a, b) = (self.state as i32, self.mult as i32);
        let (alo, blo) = (a & 0x7fff, b & 0x7fff);
        let mid = (a >> 15).wrapping_mul(blo).wrapping_add((b >> 15).wrapping_mul(alo));
        let s = ((mid << 15) & !0x7fff).wrapping_add(blo.wrapping_mul(alo)).wrapping_add(1) & 0x3fff_ffff;
        self.state = s as u32;
        let (m, e) = decompose(scale);
        let prod = (s as u64 * m as u64) as f32 * e;
        prod * 9.313_225_7e-10
    }
}

/// `scale = m * 2^e` with `m` the 24-bit significand: the exact integer product of `state * m` rounds once to `f32`.
fn decompose(x: f32) -> (u32, f32) {
    let bits = x.to_bits();
    let exp = ((bits >> 23) & 0xff) as i32;
    let frac = bits & 0x7f_ffff;
    let (m, e) = if exp == 0 { (frac, -149) } else { (frac | 0x80_0000, exp - 150) };
    (m, 2f32.powi(e))
}
