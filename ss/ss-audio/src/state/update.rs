//! The per-frame update of the engine slot (`0x8576e0`) and the intake of the car's data it starts with (`0x856fd0`, `0x855470`).
//!
//! A frame takes the car's `Input` (speed, pedals, steering, grip), the time step and the rpm the player is playing, lets the state
//! machine run (`machine`), and hands back the parameter block the grain player is driven with (`0x260` bytes, `Block`).

use super::block_defaults::BLOCK_DEFAULTS;
use super::callbacks::{w, Ctx};
use super::machine::Machine;
use super::slot::{o, Slot};
use super::{clamp01, trigger, unit_to_rpm, Rngs};

const BLOCK_WORDS: usize = 0x260 / 4;
const RING: usize = 10;

/// What the car tells the engine every frame: the fields of the structure `0x85bda0` fills at `cEngine + 0x2c`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Input {
    /// `+0x00`: 0 chase camera, 1 bumper camera, 2 the third camera mode of the car (`[car + 0x578]`, clamped to 0..3)
    pub camera: u32,
    /// `+0x04`, `+0x08`, `+0x0c`: gas, brake and steering of the input state (`veh + 0x538`, `0x518`, `0x500`)
    pub gas: f32,
    pub brake: f32,
    pub steer: f32,
    /// `+0x10`: speed in mph
    pub speed_mph: f32,
    /// `+0x14`, `+0x18`: constants 200 and 0 in the message the car builds
    pub f14: f32,
    pub f18: f32,
    /// `+0x1c`: 130 from the constructor, never written afterwards
    pub speed_scale: f32,
    /// `+0x20`: largest wheel slip, 0..1 (`clamp01`)
    pub slip: f32,
    /// `+0x24`: `(1 - slip) * sum + slip * 0.5`, the blend that selects the aggression
    pub grip: f32,
    /// `+0x28`: boost, always 0 in the message
    pub boost: f32,
    /// `+0x2c`: first output of the engine holder `0x8d0940`
    pub coast: f32,
    /// `+0x30`: 1 while the car reverses
    pub reverse: f32,
    /// `+0x38`: the car is not in a live race (menu, replay)
    pub silent: bool,
    /// `+0x39`, `+0x3a`
    pub kind: u8,
    pub no_rear: bool,
    /// `+0x3c`: aggression forced when `kind` is not 0 (0.5 from the constructor)
    pub forced_aggression: f32,
}

impl Default for Input {
    fn default() -> Self {
        Input {
            camera: 0,
            gas: 0.0,
            brake: 0.0,
            steer: 0.0,
            speed_mph: 0.0,
            f14: 200.0,
            f18: 0.0,
            speed_scale: 130.0,
            slip: 0.0,
            grip: 0.5,
            boost: 0.0,
            coast: 0.0,
            reverse: 0.0,
            silent: false,
            kind: 0,
            no_rear: false,
            forced_aggression: 0.5,
        }
    }
}

/// The object that owns a slot (`this` of `0x8576e0`): the ring of the last speed changes and what is derived from them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Owner {
    /// `+0x00`: set by the creator; doubles the post-DSP master
    pub doubled: bool,
    /// changes of speed, `0x14` input and `0x18` input over the last ten frames (`+0x04`, `+0x2c`, `+0x54`)
    pub ring: [[f32; RING]; 3],
    /// `+0x7c`
    pub ring_at: usize,
    /// `+0x80 .. +0x8c`: speed, `0x14`, `0x18` and steering of the previous frame
    pub last: [f32; 4],
    /// `+0x90`, `+0x94`, `+0x98`: the three smoothed values
    pub smooth: [f32; 3],
    /// `+0x9c`, `+0xa0`
    pub grip_acc: f32,
    pub slide_acc: f32,
}

impl Owner {
    /// The words of the object at offsets `0 .. 0xa4` (the first byte is [`Owner::doubled`]), as the executable keeps them.
    pub fn words(&self) -> [u32; 0xa4 / 4] {
        let mut w = [0u32; 0xa4 / 4];
        w[0] = self.doubled as u32;
        for k in 0..RING {
            w[1 + k] = self.ring[0][k].to_bits();
            w[0xb + k] = self.ring[1][k].to_bits();
            w[0x15 + k] = self.ring[2][k].to_bits();
        }
        w[0x1f] = self.ring_at as u32;
        for k in 0..4 {
            w[0x20 + k] = self.last[k].to_bits();
        }
        for k in 0..3 {
            w[0x24 + k] = self.smooth[k].to_bits();
        }
        w[0x27] = self.grip_acc.to_bits();
        w[0x28] = self.slide_acc.to_bits();
        w
    }

    /// `0x855470`: every accumulator back to 0 (the car is silent) and the fake speed with them.
    pub fn reset(&mut self, s: &mut Slot) {
        *self = Owner { doubled: self.doubled, ..Default::default() };
        s.set(w::FAKE_SPEED_OFFSET, 0.0);
    }

    /// `0x856fd0`
    pub fn intake(&mut self, s: &mut Slot, inp: &Input) {
        let at = self.ring_at;
        let deltas = [inp.speed_mph - self.last[0], inp.f14 - self.last[1], inp.f18 - self.last[2]];
        let d_steer = inp.steer - self.last[3];
        for k in 0..3 {
            self.ring[k][at] = deltas[k];
        }
        if inp.reverse == 0.0 {
            self.grip_acc = ((inp.gas - inp.brake) * d_steer.abs()) * 3.0 + self.grip_acc;
        }
        self.grip_acc = clamp01(self.grip_acc);
        self.slide_acc = clamp01(self.slide_acc);
        if 0.0 > deltas[2] {
            let v = -0.0 - self.grip_acc * deltas[2];
            s.set(w::FAKE_SPEED_OFFSET, v + s.f(w::FAKE_SPEED_OFFSET));
        }
        let m = (inp.slip + inp.reverse) * 0.5;
        let n = ((1.0 - m) * s.f(0x7b4) + s.f(0x7b8) * m) as i32;
        let mut k = at as i32 - n;
        if k < 0 {
            k += RING as i32;
        }
        let k = (k as usize).min(RING - 1);
        let mut sum = [0.0f32; 3];
        for r in 0..3 {
            sum[r] = self.ring[r][at] + self.ring[r][k];
            for _ in 0..8 {
                sum[r] = self.ring[r][at] + sum[r];
            }
        }
        for r in 0..3 {
            self.smooth[r] = sum[r] * 0.1 + self.smooth[r];
        }
        let target = [inp.speed_mph, inp.f14, inp.f18];
        for r in 0..3 {
            self.smooth[r] = (target[r] - self.smooth[r]) * 0.05 + self.smooth[r];
        }
        let x = inp.speed_mph.abs();
        let offset = if 50.0 > x {
            (x * 0.02) * s.f(w::FAKE_SPEED_OFFSET)
        } else {
            let t = (x - 50.0) * 0.025;
            let f = if 1.0 > t { 1.0 } else { t };
            (((inp.gas - inp.brake) * (1.0 - inp.slip)) * s.f(0x7b0)) * f * s.f(w::DT) + s.f(w::FAKE_SPEED_OFFSET)
        };
        s.set(w::FAKE_SPEED_OFFSET, offset);
        self.last = [inp.speed_mph, inp.f14, inp.f18, inp.steer];
        self.grip_acc = self.grip_acc * 0.9 - 0.05;
        self.slide_acc = self.slide_acc * 0.9 - 0.05;
        self.ring_at = (at + 1) % RING;
    }
}

/// Offsets inside the block the grain player takes (`0x8a0ed0` copies it to `player + 0x3e70`).
pub mod bo {
    pub const RPM: usize = 0x00;
    pub const RPM_RATE: usize = 0x04;
    pub const EXHAUST: usize = 0x08;
    pub const ENGINE: usize = 0x0c;
    pub const MASTER: usize = 0x10;
    pub const LOAD: usize = 0x14;
    pub const LOAD_RATE: usize = 0x18;
    pub const GAS: usize = 0x1c;
    pub const PITCH: usize = 0x20;
    pub const PITCH_RATE: usize = 0x24;
    /// ten trigger structures of `0x30` bytes: armed byte, then `STRENGTH` (+4), random-pick byte (+8), fraction (+0xc), kind (+0x10),
    /// six speaker gains (+0x14), send to the engine bus (+0x2c)
    pub const TRIGGERS: usize = 0x28;
    pub const TRIGGER_SIZE: usize = 0x30;
    pub const ACCEL: usize = 0x208;
    pub const OVER_RUN: usize = 0x210;
    pub const IDLE: usize = 0x218;
    pub const WINDOW: usize = 0x220;
    pub const AGGRESSION: usize = 0x224;
    pub const LP_GAIN: usize = 0x228;
    pub const LP_DRY: usize = 0x22c;
    pub const LP_Q: usize = 0x230;
    pub const LP_BASE: usize = 0x234;
    pub const BP_GAIN: usize = 0x238;
    pub const BP_DRY: usize = 0x23c;
    pub const BP_Q: usize = 0x240;
    pub const BP_BASE: usize = 0x244;
    pub const SAT_GAIN: usize = 0x248;
    pub const SAT_MIX: usize = 0x24c;
    pub const SAT_AMOUNT: usize = 0x250;
    pub const MASTER_POST: usize = 0x258;
    pub const BUMPER: usize = 0x25c;
}

#[derive(Clone, Debug, PartialEq)]
pub struct Block {
    pub w: [u32; BLOCK_WORDS],
}

impl Default for Block {
    /// The constructor `0x89fa30`.
    fn default() -> Self {
        let mut w = [0u32; BLOCK_WORDS];
        for (off, v) in BLOCK_DEFAULTS {
            w[off as usize >> 2] = v;
        }
        Block { w }
    }
}

impl Block {
    pub fn f(&self, off: usize) -> f32 {
        f32::from_bits(self.w[off >> 2])
    }

    pub fn set(&mut self, off: usize, v: f32) {
        self.w[off >> 2] = v.to_bits();
    }

    pub fn byte(&self, off: usize) -> u8 {
        (self.w[off >> 2] >> (8 * (off & 3))) as u8
    }

    pub fn set_byte(&mut self, off: usize, v: u8) {
        let sh = 8 * (off & 3);
        let word = &mut self.w[off >> 2];
        *word = (*word & !(0xff << sh)) | (u32::from(v) << sh);
    }

    /// The block as the player reads it (`0x8a0ed0`).
    pub fn player_params(&self) -> crate::grain::PlayerParams {
        use crate::grain::{PlayerParams, Trigger};
        let pair = |o: usize| [self.f(o), self.f(o + 4)];
        let triggers = std::array::from_fn(|k| {
            let t = self.trigger(k);
            Trigger {
                armed: self.byte(t) != 0,
                strength: self.f(t + 4),
                random: self.byte(t + 8) != 0,
                fraction: self.f(t + 0xc),
                kind: self.w[(t + 0x10) >> 2],
                front: self.f(t + 0x14),
                send: self.f(t + 0x2c),
            }
        });
        PlayerParams {
            rpm: self.f(bo::RPM),
            rpm_rate: self.f(bo::RPM_RATE),
            load: self.f(bo::LOAD),
            load_rate: self.f(bo::LOAD_RATE),
            exhaust: self.f(bo::EXHAUST),
            engine: self.f(bo::ENGINE),
            master: self.f(bo::MASTER),
            pitch: self.f(bo::PITCH),
            pitch_rate: self.f(bo::PITCH_RATE),
            accel: pair(bo::ACCEL),
            over_run: pair(bo::OVER_RUN),
            idle: pair(bo::IDLE),
            window: self.w[bo::WINDOW >> 2] as i32,
            dsp: crate::tonic_dsp::DspSettings {
                lp_gain: self.f(bo::LP_GAIN),
                lp_dry: self.f(bo::LP_DRY),
                lp_q: self.f(bo::LP_Q),
                lp_base: self.f(bo::LP_BASE),
                bp_gain: self.f(bo::BP_GAIN),
                bp_dry: self.f(bo::BP_DRY),
                bp_q: self.f(bo::BP_Q),
                bp_base: self.f(bo::BP_BASE),
                sat_gain: self.f(bo::SAT_GAIN),
                sat_mix: self.f(bo::SAT_MIX),
                sat_amount: self.f(bo::SAT_AMOUNT),
            },
            master_post: self.f(bo::MASTER_POST),
            bumper: self.byte(bo::BUMPER) != 0,
            triggers,
        }
    }

    pub fn trigger(&self, k: usize) -> usize {
        bo::TRIGGERS + k * bo::TRIGGER_SIZE
    }

    /// `0x853c80`: scales the block by a record of per-camera factors (`rec[0]` is the weight of the blend, `rec[1..13]` the factors).
    fn scale_by(&mut self, rec: [f32; 13]) {
        let blend = |t: f32, x: f32| {
            if t >= 1.0 {
                x
            } else if 0.0 >= t {
                1.0
            } else {
                (1.0 - t) * 1.0 + t * x
            }
        };
        let t = rec[0];
        let v = blend(t, rec[1]) * self.f(bo::EXHAUST);
        self.set(bo::EXHAUST, v);
        let v = blend(t, rec[2]) * self.f(bo::ENGINE);
        self.set(bo::ENGINE, v);
        let v = blend(t, rec[5]) * self.f(bo::LP_GAIN);
        self.set(bo::LP_GAIN, v);
        let v = rec[6] * t + self.f(bo::LP_BASE);
        self.set(bo::LP_BASE, v);
        let v = blend(t, rec[7]) * self.f(bo::BP_GAIN);
        self.set(bo::BP_GAIN, v);
        let v = rec[8] * t + self.f(bo::BP_BASE);
        self.set(bo::BP_BASE, v);
        let v = blend(t, rec[9]) * self.f(bo::SAT_GAIN);
        self.set(bo::SAT_GAIN, v);
        let v = rec[10] * t + self.f(bo::SAT_AMOUNT);
        self.set(bo::SAT_AMOUNT, v);
        let th = self.trigger(9) + 4;
        let v = blend(t, rec[11]) * self.f(th);
        self.set(th, v);
        let v = rec[12] * self.f(bo::MASTER_POST);
        self.set(bo::MASTER_POST, v);
    }
}

/// One slot of the state engine: the block of settings, the generators, the machine and the owner.
#[derive(Clone, Debug)]
pub struct Engine {
    pub slot: Slot,
    pub rng: Rngs,
    pub machine: Machine,
    pub owner: Owner,
    pub block: Block,
}

fn record(s: &Slot, at: usize) -> [f32; 13] {
    std::array::from_fn(|k| s.f(at + 4 * k))
}

impl Engine {
    pub fn new(slot: Slot) -> Self {
        Engine { slot, rng: Rngs::default(), machine: Machine::default(), owner: Owner::default(), block: Block::default() }
    }

    /// `0x8576e0` after the guard: `player_rpm` is the player's filtered rpm in 0..1 (`0x89f870`), `dt` the time step in seconds.
    pub fn update(&mut self, inp: &Input, dt: f32, player_rpm: f32) -> &Block {
        let s = &mut self.slot;
        s.set(w::DT, dt);
        if inp.silent {
            self.owner.reset(s);
        } else {
            self.owner.intake(s, inp);
        }
        s.set(w::RPM, unit_to_rpm(player_rpm));
        let clamp150 = |v: f32| if 0.0 > v { 0.0 } else if v > 150.0 { 150.0 } else { v };
        let offset = s.f(w::FAKE_SPEED_OFFSET);
        let speed = offset + clamp150(self.owner.smooth[0]);
        s.set(w::SPEED, speed);
        s.set(w::SPEED_NUM, offset + clamp150(inp.speed_mph));
        let fake_b = self.owner.smooth[1] + offset;
        s.set(w::FAKE_SPEED_B, fake_b);
        s.set(w::FAKE_SPEED, self.owner.smooth[2] + offset);
        s.set(w::SPEED_SCALE, inp.speed_scale);
        s.set(w::GAS, inp.gas);
        s.set(w::GAS_PREV, inp.brake);
        s.set(w::COAST, inp.coast);
        s.set(0x484, inp.reverse);
        s.set(w::MIX488, inp.grip);
        s.set(0x48c, inp.slip);
        s.set(w::BOOST, inp.boost);
        s.set(w::KIND, inp.kind as f32);
        s.set(w::FORCED_AGGRESSION, inp.forced_aggression);
        s.set_byte(w::SILENT, inp.silent as u8);
        if 0.0 > fake_b {
            s.set(w::FAKE_SPEED, speed);
            let (g, b) = (s.f(w::GAS), s.f(w::GAS_PREV));
            s.set(w::GAS, b);
            s.set(w::GAS_PREV, g);
            s.set_byte(w::SWAPPED, 1);
        } else {
            s.set_byte(w::SWAPPED, 0);
        }
        self.machine.frame(&mut Ctx { s: &mut self.slot, rng: &mut self.rng });
        self.block = self.build(inp);
        &self.block
    }

    /// The block `0x8576e0` fills from the slot after the machine ran, then scales by the camera's record and by the slot's own (`0x853c80`).
    fn build(&self, inp: &Input) -> Block {
        let s = &self.slot;
        let mut b = Block::default();
        b.set(bo::RPM, s.f(w::RPM_UNIT));
        b.set(bo::RPM_RATE, s.f(w::RPM_RATE));
        b.set(bo::LOAD, s.f(w::LOAD_ECHO));
        b.set(bo::LOAD_RATE, s.f(w::LOAD_RATE));
        b.set(bo::GAS, inp.gas);
        b.set(bo::PITCH, s.f(w::PITCH));
        b.set(bo::PITCH_RATE, s.f(w::F648));
        let mut post = s.f(0x2ec) * super::super::tonic_dsp::MASTER_VOLUME;
        if self.owner.doubled {
            post *= 2.0;
        }
        b.set(bo::MASTER_POST, post);
        let cam = inp.camera as usize * 0x34;
        let level = s.f(0x2e8) * s.f(0x2e4) * s.f(o::CAMERA0 + cam + 8);
        let rear = if inp.no_rear { 0.0 } else { s.f(o::CAMERA0 + cam + 0xc) };
        let front = 1.0 - rear;
        for (k, t) in o::TRIGGERS.into_iter().enumerate() {
            let at = b.trigger(k);
            let (front_send, rear_send) = (s.f(t + 8), s.f(t + 0xc));
            b.set_byte(at, s.byte(t + trigger::ARMED));
            b.set(at + 4, s.f(t + trigger::LEVEL) * level);
            let f = rear_send * front * 0.75 + front_send;
            for g in [0x14, 0x18, 0x1c] {
                b.set(at + g, f);
            }
            b.set(at + 0x20, 0.0);
            let r = rear_send * rear;
            b.set(at + 0x24, r);
            b.set(at + 0x28, r);
            b.set(at + 0x2c, s.f(t));
        }
        let cap = |v: f32| if v > 2.0 { 2.0 } else { v };
        b.set(bo::MASTER, cap(s.f(w::VOLUME)));
        b.set(bo::EXHAUST, cap(s.f(w::EXHAUST_MIX)));
        b.set(bo::ENGINE, cap(s.f(w::ENGINE_MIX)));
        for (dst, src) in [(bo::ACCEL, 0x2d4), (bo::ACCEL + 4, 0x2d8), (bo::OVER_RUN, 0x2cc), (bo::OVER_RUN + 4, 0x2d0), (bo::IDLE, 0x2c4), (bo::IDLE + 4, 0x2c8)] {
            b.set(dst, s.f(src));
        }
        b.w[bo::WINDOW >> 2] = s.f(w::GRAIN_WINDOW) as i32 as u32;
        b.set(bo::AGGRESSION, s.f(w::AGGRESSION));
        b.set(bo::LP_GAIN, s.f(w::LP_WET_MIX));
        b.set(bo::LP_Q, s.f(w::LP_Q_MIX));
        b.set(bo::LP_BASE, s.f(w::LP_FREQ_MIX));
        b.set(bo::BP_GAIN, s.f(w::BP_WET_MIX));
        b.set(bo::BP_Q, s.f(w::BP_Q_MIX));
        b.set(bo::BP_BASE, s.f(w::BP_FREQ_MIX));
        b.set(bo::SAT_GAIN, s.f(w::SAT_MIX_MIX));
        b.set(bo::SAT_AMOUNT, s.f(w::SAT_AMOUNT_MIX));
        b.scale_by(record(s, 0xd8 + cam));
        b.scale_by(record(s, 0x760));
        let bumper = inp.camera == 1;
        if bumper {
            let v = b.f(bo::MASTER_POST) * 1.2;
            b.set(bo::MASTER_POST, v);
        }
        b.set_byte(bo::BUMPER, bumper as u8);
        let amount = b.f(bo::SAT_AMOUNT);
        if amount > 0.9 {
            b.set(bo::SAT_AMOUNT, 0.9);
        }
        b
    }
}
