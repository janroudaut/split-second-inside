//! The callbacks of the six audio states (`0x85d610 .. 0x85f610`), each on the settings block of its slot (docs/42 section 8.4).
//!
//! `NormalDriving` is always active and computes the engine speed `rpm` (1000 .. 6000) and the load; `Skidding` and `RevLimiter` are AND
//! states that run beside the others; `GearChangeUp` and `GearChangeDown` replace each other, and `GearUpWobble` follows `GearChangeUp`.
//! Every function here is one slot of a callback vtable (`Enter?`, `Enter`, `Exit?`, `Exit`, `PreUpdate`, `Update`, `PostUpdate`) or a
//! helper of one; the working words keep the executable's offsets so the whole block can be compared with the interpreter's.

use super::slot::{o, Slot};
use super::{clamp01, clamp_rpm, lerp, rand_between, rpm_to_unit, speed_to_unit, trigger, Rngs};

/// Runtime words of the block (the parsed ones are in [`o`]).
#[allow(dead_code)]
pub mod w {
    /// speed of the car in mph, shifted by [`OFFSET`] so that a gear change can rebase it (`0x8576e0`)
    pub const SPEED: usize = 0x474;
    /// throttle 0..1
    pub const GAS: usize = 0x478;
    pub const GAS_PREV: usize = 0x47c;
    pub const COAST: usize = 0x480;
    pub const MIX488: usize = 0x488;
    /// the value `0x85e4a0` copies to `0x6a4`; its edge starts and ends the boost triggers
    pub const BOOST: usize = 0x490;
    pub const KIND: usize = 0x494;
    pub const FORCED_AGGRESSION: usize = 0x498;
    pub const SILENT: usize = 0x49c;
    pub const SWAPPED: usize = 0x49d;
    pub const RPM_UNIT: usize = 0x4a0;
    /// rate limits of the rpm and load filters of the player (`+4`, `+0x18` of its block)
    pub const RPM_RATE: usize = 0x4a4;
    pub const LOAD_ECHO: usize = 0x4a8;
    pub const LOAD_RATE: usize = 0x4ac;
    pub const VOLUME: usize = 0x640;
    pub const PITCH: usize = 0x644;
    pub const F648: usize = 0x648;
    pub const GRAIN_WINDOW: usize = 0x64c;
    pub const F650: usize = 0x650;
    pub const F654: usize = 0x654;
    pub const AGGRESSION: usize = 0x658;
    pub const EXHAUST_MIX: usize = 0x65c;
    pub const ENGINE_MIX: usize = 0x660;
    /// the aggression band blend (`0x85de70`): low-pass base frequency, gain and Q, band-pass base, gain and Q, saturation amount and gain
    pub const LP_FREQ_MIX: usize = 0x664;
    pub const LP_WET_MIX: usize = 0x668;
    pub const LP_Q_MIX: usize = 0x66c;
    pub const BP_FREQ_MIX: usize = 0x670;
    pub const BP_WET_MIX: usize = 0x674;
    pub const BP_Q_MIX: usize = 0x678;
    pub const SAT_AMOUNT_MIX: usize = 0x67c;
    pub const SAT_MIX_MIX: usize = 0x680;
    pub const RPM: usize = 0x684;
    pub const SPEED_PREV: usize = 0x688;
    pub const GAS_PREV2: usize = 0x68c;
    pub const STEADY_LOAD: usize = 0x690;
    pub const POWER_LOAD: usize = 0x694;
    pub const GEAR: usize = 0x698;
    pub const SHIFT_RPM: usize = 0x6a0;
    pub const BOOST_PREV: usize = 0x6a4;
    pub const SHIFT_TIME: usize = 0x6a8;
    pub const SHIFT_LEN: usize = 0x6ac;
    /// jittered `RpmLowExit`, `RpmHighExit`, `RpmLowEntry` of the gear (`0x85d610`)
    pub const RPM_LOW_EXIT: usize = 0x6b0;
    pub const RPM_HIGH_EXIT: usize = 0x6b4;
    pub const RPM_LOW_ENTRY: usize = 0x6b8;
    pub const WOBBLE_SCALE: usize = 0x6bc;
    pub const AGGRESSION_SCALE: usize = 0x6c0;
    pub const SPEED_LOW: usize = 0x6c4;
    pub const SPEED_HIGH: usize = 0x6c8;
    pub const DT: usize = 0x6dc;
    pub const LOAD: usize = 0x6e0;
    pub const AGGRESSION_STEP: usize = 0x6e4;
    pub const FLAG_NEW_GEAR: usize = 0x6f0;
    pub const FLAG_SHIFTED: usize = 0x6f4;
    pub const FLAG_LIMITER: usize = 0x6f8;
    pub const LIMITER_TARGET: usize = 0x6fc;
    pub const LIMITER_START: usize = 0x700;
    pub const LIMITER_ON: usize = 0x704;
    pub const LIMITER_TIME: usize = 0x708;
    pub const LIMITER_COUNT: usize = 0x6d4;
    pub const LIMITER_CHANCE: usize = 0x6d8;
    pub const BOOST_LEVEL: usize = 0x714;
    pub const BOOST_STEP: usize = 0x718;
    pub const THUMPER_STEP: usize = 0x71c;
    pub const WOBBLE_TIME: usize = 0x720;
    pub const WOBBLE_LEN: usize = 0x724;
    pub const WOBBLE_LOAD: usize = 0x728;
    pub const WOBBLE_VOLUME: usize = 0x72c;
    pub const WOBBLE_PITCH: usize = 0x730;
    pub const DUCK: usize = 0x734;
    pub const DUCK_PEAK: usize = 0x738;
    pub const DUCK_RELEASE: usize = 0x73c;
    pub const DUCK_TIME: usize = 0x740;
    pub const SINCE_SHIFT: usize = 0x744;
    pub const FAKE_SPEED: usize = 0x74c;
    pub const FAKE_SPEED_B: usize = 0x750;
    pub const SPEED_SCALE: usize = 0x754;
    pub const WOBBLE_PATTERN: usize = 0x7c4;
    pub const FAKE_SPEED_OFFSET: usize = 0x7ac;
    pub const SPEED_NUM: usize = 0x758;
}

use w::*;

const WOBBLE_TABLE: [[f32; 17]; 6] = [
    [0.0, -0.9, -1.257, -0.786, 0.171, 0.6, 0.258, -0.258, -0.528, -0.57, -0.456, -0.201, 0.08, 0.19, 0.19, 0.05, 0.0],
    [0.0, -0.6, -1.0, -0.7, 0.2, 0.5, 0.5, 0.3, 0.0, -0.2, -0.3, -0.25, -0.1, 0.0, 0.1, 0.05, 0.0],
    [0.0, -0.7, -0.3, 0.2, 0.5, 0.3, -0.1, -0.3, -0.15, 0.1, 0.2, 0.1, -0.1, -0.1, 0.05, 0.05, 0.0],
    [0.0, 0.9, 1.257, 0.786, -0.171, -0.6, -0.258, 0.258, 0.528, 0.57, 0.456, 0.201, -0.08, -0.19, -0.19, -0.05, 0.0],
    [0.0, 0.6, 1.0, 0.7, -0.2, -0.5, -0.5, -0.3, 0.0, 0.2, 0.3, 0.25, 0.1, 0.0, -0.1, -0.05, 0.0],
    [0.0, 0.7, 0.3, -0.2, -0.5, -0.3, 0.1, 0.3, 0.15, -0.1, -0.2, -0.1, 0.1, 0.1, -0.05, -0.05, 0.0],
];


/// What a callback can ask of the machine.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Request {
    /// `GearChangeUp` leaving asks for `GearUpWobble` (`0x8aa3e0`).
    pub wobble: bool,
}

pub struct Ctx<'a> {
    pub s: &'a mut Slot,
    pub rng: &'a mut Rngs,
}

impl Ctx<'_> {
    fn f(&self, off: usize) -> f32 {
        self.s.f(off)
    }

    fn set(&mut self, off: usize, v: f32) {
        self.s.set(off, v);
    }

    /// `0x85d5d0`: a random value between two settings, from the gear generator.
    fn between(&mut self, a: usize, b: usize) -> f32 {
        let (x, y) = (self.f(a), self.f(b));
        rand_between(&mut self.rng.gear, x, y)
    }

    /// `0x85d540`: the rpm a gear change heads for, interpolated over the gear's speed range from its low to its high jittered rpm.
    fn shift_target(&self, x: f32) -> f32 {
        let (c4, c8, jb, jc) = (self.f(SPEED_LOW), self.f(SPEED_HIGH), self.f(RPM_LOW_ENTRY), self.f(RPM_HIGH_EXIT));
        jb + ((x - c4) / (c8 - c4)) * (jc - jb)
    }

    /// `0x85d570`: top speed of gear `g` in the units of `0x74c`.
    fn gear_top(&self, g: i32) -> f32 {
        let off = (0x334 + g as isize * o::GEAR_STRIDE as isize) as usize;
        self.f(off) * self.f(SPEED_SCALE) * (1.0 / 150.0)
    }

    /// `0x85d610`: picks the gear from the speed (when asked to), copies its scales and draws the three jittered rpm marks.
    pub fn gear_setup(&mut self, from_speed: bool) {
        let count = self.s.i(o::GEAR_COUNT);
        if from_speed {
            let speed = (self.f(0x758) * 150.0) / self.f(SPEED_SCALE);
            let mut chosen = 1;
            for g in 1..=count {
                if self.f(o::GEAR0 + (g as usize - 1) * o::GEAR_STRIDE + 0x20) > speed {
                    chosen = g;
                    break;
                }
            }
            self.s.set_i(GEAR, chosen);
        }
        let g = self.s.i(GEAR).max(1).min(count);
        let rec = (0x314 + g as isize * o::GEAR_STRIDE as isize) as usize;
        let (a, b) = (self.f(0x328 + g as usize * o::GEAR_STRIDE), self.f(0x32c + g as usize * o::GEAR_STRIDE));
        self.set(WOBBLE_SCALE, a);
        self.set(AGGRESSION_SCALE, b);
        let jitter = |me: &mut Self, centre: usize, spread: usize| {
            let (c, r) = (me.f(rec + centre), me.f(rec + spread));
            let (mut lo, mut hi) = (c - r, r + c);
            if lo > hi {
                std::mem::swap(&mut lo, &mut hi);
            }
            clamp_rpm(me.rng.gear.unit(hi - lo) + lo)
        };
        let v = jitter(self, 0, 0xc);
        self.set(RPM_LOW_EXIT, v);
        let v = jitter(self, 8, 0xc);
        self.set(RPM_LOW_ENTRY, v);
        let v = jitter(self, 4, 0x10);
        self.set(RPM_HIGH_EXIT, if v > 5970.0 { 5970.0 } else { v });
        let den = self.f(SPEED_SCALE);
        let k = 1.0 / 150.0;
        let (lo, hi) = (self.f(rec + 0x1c) * den * k, self.f(rec + 0x20) * den * k);
        self.set(SPEED_LOW, lo);
        self.set(SPEED_HIGH, hi);
        let (p0, p1) = (self.f(rec + 0x24), self.f(rec + 0x28));
        self.set(0x6cc, p0);
        self.set(0x6d0, p1);
    }
}

/// `NormalDriving`
impl Ctx<'_> {
    /// slot 6 `0x85d910`
    pub fn nd_pre_update(&mut self) {
        if self.f(FLAG_NEW_GEAR) == 0.0 {
            self.gear_setup(true);
            self.set(FLAG_NEW_GEAR, 1.0);
        }
        self.set(PITCH, 0.0);
        for t in [o::POP, o::BACKFIRE, o::UP_GEAR_EXIT, o::UP_GEAR_ENGAGE, o::DOWN_GEAR_EXIT, o::DOWN_GEAR_ENGAGE, o::ENTER_BOOST, o::BOOST, o::EXIT_BOOST, o::THUMPER] {
            trigger::clear(self.s, t);
        }
    }

    /// slot 7 `0x85e850`
    pub fn nd_update(&mut self) {
        if self.s.byte(SILENT) != 0 {
            self.nd_update_silent();
        } else {
            self.nd_update_driving();
        }
        let (gas, rpm) = (self.f(GAS), self.f(RPM));
        let cut = self.f(0x294);
        if 0.2 > gas && rpm > cut {
            let k = (rpm - cut) / (6000.0 - cut);
            let inv = 1.0 - k;
            let chance = self.f(0x298) * inv + self.f(0x29c) * k;
            let r = self.rng.pop.unit(chance);
            if 1.0 > r {
                let vol = self.f(0x2a0) * inv + self.f(0x2a4) * k;
                self.set(o::POP + trigger::LEVEL, vol);
                if vol > 0.0 {
                    self.s.set_byte(o::POP + trigger::ARMED, 1);
                }
            }
        }
    }

    /// `0x85d9e0`: the car is silent (a frozen replay or a menu): the rpm drifts with the throttle only.
    fn nd_update_silent(&mut self) {
        self.set(VOLUME, 0.5);
        let (gas, dt, blip) = (self.f(GAS), self.f(DT), self.f(0x244));
        let d = if gas > 0.2 { blip * dt * gas } else { (((0.2 - gas) * blip) * dt * 5.0) * -0.5 };
        self.set(FLAG_LIMITER, 1.0);
        let rpm = clamp_rpm(self.f(RPM) + d);
        self.set(RPM, rpm);
        self.set(LOAD_ECHO, gas);
        let sq = gas * gas;
        let r = clamp01((1.0 - self.f(LOAD_RATE)) * sq + self.f(LOAD_RATE));
        self.set(LOAD_RATE, r);
        let load = if 0.0 > d {
            let step = if 1500.0 > self.f(RPM) { 0.007 } else { 0.015 };
            self.set(RPM_RATE, step);
            0.5
        } else {
            self.set(RPM_RATE, 0.1);
            sq * 0.3 + 0.5
        };
        self.set(LOAD, load);
        self.set(FLAG_SHIFTED, 1.0);
    }

    /// `0x85e1d0`
    fn nd_update_driving(&mut self) {
        let window = self.f(0x26c);
        self.set(GRAIN_WINDOW, window);
        let (mix, rpm0, gas) = (self.f(MIX488), self.f(RPM), self.f(GAS));
        let dt = self.f(DT);
        self.set(F648, 0.2);
        let t = (gas - self.f(GAS_PREV2)) + self.f(POWER_LOAD);
        let since = dt + self.f(SINCE_SHIFT);
        self.set(SINCE_SHIFT, since);
        self.set(AGGRESSION_STEP, 0.1);
        let v = ((self.f(0x274) * t) - t) * dt + t;
        let c1 = clamp01(v);
        let scale = self.f(0x270);
        let x = if scale > c1 { c1 } else { scale };
        self.set(POWER_LOAD, x);
        let l = lerp(self.f(0x27c), self.f(0x278), gas);
        let d = self.f(STEADY_LOAD) - l;
        let steady = (((self.f(0x280) * d) - d) * dt + d) + l;
        self.set(STEADY_LOAD, steady);
        let total = x + steady;
        let c2 = clamp01(gas - self.f(GAS_PREV));
        let diff = self.shift_target(self.f(FAKE_SPEED)) - rpm0;
        let rm = rpm0 + diff;
        let (rate, echo) = if diff > 0.0 {
            (0.05, 0.05)
        } else if 1500.0 > rm {
            (0.01, 0.025)
        } else {
            (0.025, 0.025)
        };
        self.set(RPM_RATE, rate);
        let rpm = clamp_rpm(rm);
        self.set(RPM, rpm);
        self.set(LOAD_ECHO, c2);
        self.set(LOAD_RATE, echo);
        let (wmin, wmax) = (self.f(0x284), self.f(0x288));
        let volume = (1.0 - mix) * wmin + wmax * mix;
        self.set(LOAD, total);
        self.set(VOLUME, volume);
        self.set(FLAG_SHIFTED, 0.0);
        self.set(FLAG_LIMITER, 0.0);
        self.thumper_and_boost();
        self.low_speed_blip();
        self.set(F650, 0.0);
        self.set(F654, 0.0);
    }

    /// `0x85db70`: below 5 % of the mix the engine blips with the throttle.
    fn low_speed_blip(&mut self) {
        if 0.05 > self.f(MIX488) {
            let (gas, dt) = (self.f(GAS), self.f(DT));
            let rpm = clamp_rpm(dt * self.f(0x244) * gas + self.f(RPM));
            self.set(RPM, rpm);
            let step = clamp01(gas * 0.07 + 0.03);
            self.set(RPM_RATE, step);
            self.set(FLAG_LIMITER, 1.0);
            self.set(LOAD_RATE, 1.0);
            self.set(FLAG_SHIFTED, 1.0);
        }
    }

    /// `0x85dc40`: the thumper and boost one-shots.
    fn thumper_and_boost(&mut self) {
        let (prev_boost, gas, boost) = (self.f(BOOST_PREV), self.f(GAS), self.f(BOOST));
        if self.f(0x1a0) != 0.0 {
            let step = self.f(THUMPER_STEP) - 1.0;
            self.set(THUMPER_STEP, step);
            if !(step > 0.0) {
                let n = self.f(0x1ac);
                self.set(THUMPER_STEP, n);
            }
            let idx = (self.f(THUMPER_STEP) as i32).max(0);
            let seq = self.f(0x1ac + 4 * idx as usize);
            if seq > 0.0 {
                let mut level = ((1.0 - gas) * self.f(0x1a8) + self.f(0x1a4) * gas) * seq;
                let rpm = self.f(RPM);
                if !(2500.0 > rpm) {
                    if 4000.0 > rpm {
                        level = ((rpm - 2500.0) * (1.0 / 1500.0)) * level;
                    }
                    if level > 0.01 {
                        self.set(o::THUMPER + trigger::LEVEL, level);
                        self.s.set_byte(o::THUMPER + trigger::ARMED, 1);
                    }
                }
            }
        }
        if boost != 0.0 && prev_boost == 0.0 {
            trigger::fire(self.s, o::ENTER_BOOST);
        }
        let level = if boost != 0.0 {
            let v = self.f(BOOST_LEVEL) + 0.1;
            if 1.0 > v {
                v
            } else {
                1.0
            }
        } else {
            let v = self.f(BOOST_LEVEL) - 0.05;
            if v > 0.0 {
                v
            } else {
                0.0
            }
        };
        self.set(BOOST_LEVEL, level);
        if level != 0.0 {
            let step = self.f(BOOST_STEP) - 1.0;
            self.set(BOOST_STEP, step);
            if !(step > 0.0) {
                let n = self.f(0x1fc);
                self.set(BOOST_STEP, n);
            }
            let idx = (self.f(BOOST_STEP) as i32).max(0);
            let seq = self.f(0x1fc + 4 * idx as usize);
            if seq > 0.0 {
                self.set(o::BOOST + trigger::LEVEL, seq * level * gas);
                self.s.set_byte(o::BOOST + trigger::ARMED, 1);
            }
        }
        if boost == 0.0 && prev_boost != 0.0 {
            trigger::fire(self.s, o::EXIT_BOOST);
        }
    }

    /// `0x85de70`: the settings of the aggression band the car sits in, blended with the next band.
    fn aggression_blend(&mut self) {
        let a = self.f(LOAD) * self.f(AGGRESSION_SCALE) - self.f(AGGRESSION);
        let step = self.f(AGGRESSION_STEP);
        let lo = -0.0 - step;
        let m = if lo > a { lo } else { a };
        let y = if m > step { step } else { m };
        let aggr0 = clamp01(self.f(AGGRESSION) + y);
        let aggr = if self.f(KIND) != 0.0 { self.f(FORCED_AGGRESSION) } else { aggr0 };
        let n = self.f(o::BAND_COUNT) as i32;
        let band = |i: i32| (o::BAND0 as isize + (i as isize - 1) * o::BAND_STRIDE as isize) as usize;
        let (mut best_i, mut best) = (1, 0.0f32);
        for i in 1..n {
            let thr = self.f(band(i));
            if !(aggr < thr) && !(thr < best) {
                best_i = i;
                best = thr;
            }
        }
        let next = self.f(band(best_i + 1));
        let t = if next > best { 1.0 - (next - aggr) / (next - best) } else { 1.0 };
        let (a_rec, b_rec) = (band(best_i), band(best_i + 1));
        let mix = |me: &Self, field: usize| lerp(me.f(a_rec + field), me.f(b_rec + field), t);
        let v = mix(self, 0xc) * self.f(o::THUMPER + trigger::LEVEL);
        self.set(o::THUMPER + trigger::LEVEL, v);
        let v = mix(self, 0x10) * self.f(o::BOOST + trigger::LEVEL);
        self.set(o::BOOST + trigger::LEVEL, v);
        for (field, dst) in [(4, EXHAUST_MIX), (8, ENGINE_MIX), (0x14, LP_FREQ_MIX), (0x18, LP_WET_MIX), (0x1c, LP_Q_MIX), (0x20, BP_FREQ_MIX), (0x24, BP_WET_MIX), (0x28, BP_Q_MIX), (0x2c, SAT_AMOUNT_MIX), (0x30, SAT_MIX_MIX)] {
            let v = mix(self, field);
            self.set(dst, v);
        }
        self.set(AGGRESSION, aggr);
    }

    /// slot 8 `0x85e4a0`: derived values, the per-frame draw of the one-shot volumes and the ducking of the engine by the strongest of them.
    pub fn nd_post_update(&mut self) {
        let (speed, gas, boost) = (self.f(SPEED), self.f(GAS), self.f(BOOST));
        self.set(SPEED_PREV, speed);
        self.set(GAS_PREV2, gas);
        self.set(BOOST_PREV, boost);
        let e8 = self.f(0x6e8);
        self.set(0x6ec, e8);
        let u = rpm_to_unit(self.f(RPM));
        self.set(RPM_UNIT, u);
        let mix = self.f(MIX488);
        let c = (((1.0 - mix) * self.f(0x28c)) + self.f(0x290) * mix) + self.f(PITCH);
        let sp = speed_to_unit(speed) * self.f(0x2a8);
        let p = (1.0 - u) * self.f(0x2ac) + self.f(0x2b0) * u;
        let pitch = p + (sp + c);
        let vol = self.f(0x2e8) * self.f(VOLUME);
        self.set(PITCH, pitch);
        self.set(VOLUME, vol);
        for t in o::TRIGGERS {
            trigger::roll(self.s, t, &mut self.rng.trigger);
        }
        let mut duck = trigger::Ducker::default();
        for t in o::TRIGGERS {
            trigger::duck(self.s, t, &mut duck);
        }
        if duck.any && duck.gain > self.f(DUCK) {
            self.set(DUCK_PEAK, duck.gain);
            self.set(DUCK_RELEASE, duck.release);
            self.set(DUCK_TIME, 0.0);
        }
        let (time, release) = (self.f(DUCK_TIME), self.f(DUCK_RELEASE));
        if release > time {
            let x = if release > 0.0 { time / release } else { time };
            self.set(DUCK, (1.0 - x) * self.f(DUCK_PEAK));
            self.set(DUCK_TIME, self.f(DT) + time);
        } else {
            self.set(DUCK, 0.0);
        }
        self.aggression_blend();
        let keep = 1.0 - self.f(DUCK);
        let v = (self.f(0x2dc) * keep) * self.f(EXHAUST_MIX);
        self.set(EXHAUST_MIX, v);
        let v = (self.f(0x2e0) * keep) * self.f(ENGINE_MIX);
        self.set(ENGINE_MIX, v);
        if self.s.byte(SWAPPED) != 0 {
            self.set(FLAG_SHIFTED, 1.0);
        }
    }
}

/// `RevLimiter` (AND state)
impl Ctx<'_> {
    /// slot 2 `0x85e970`
    pub fn limiter_can_enter(&mut self) -> bool {
        if self.f(FLAG_LIMITER) == 1.0 {
            return true;
        }
        self.set(LIMITER_ON, 0.0);
        false
    }

    /// slot 4 `0x85e9c0`
    pub fn limiter_can_exit(&self) -> bool {
        self.f(FLAG_LIMITER) != 1.0 && self.f(0x70c) == 0.0
    }

    /// slot 7 `0x85ea20`: above the activation rpm the engine hits the limiter at a random rpm, falls back and hits it again.
    pub fn limiter_update(&mut self) {
        if self.f(LIMITER_ON) == 1.0 {
            let dt = self.f(DT);
            let time = self.f(LIMITER_TIME) - dt;
            self.set(LIMITER_TIME, time);
            if 0.0 > time {
                let a = self.f(LIMITER_START);
                if a < self.f(LIMITER_TARGET) {
                    self.set(LIMITER_ON, 0.0);
                    return;
                }
                let rpm = clamp_rpm(a - self.f(0x258) * dt);
                self.set(LIMITER_START, rpm);
                self.set(RPM, rpm);
                self.set(LOAD_ECHO, 0.0);
                self.set(LOAD_RATE, 0.05);
                let v = self.f(0x25c) * self.f(VOLUME);
                self.set(VOLUME, v);
                self.set(RPM_RATE, 0.1);
                self.set(LOAD, 0.8);
                self.set(AGGRESSION_STEP, 0.1);
            }
            return;
        }
        if self.s.byte(0x248) == 0 || self.f(RPM) < self.f(0x24c) {
            return;
        }
        let count = self.f(LIMITER_COUNT) - self.f(DT);
        self.set(LIMITER_COUNT, count);
        if count > 0.0 {
            self.set(LOAD, 0.8);
            self.set(AGGRESSION_STEP, 0.005);
            self.set(LOAD_ECHO, 1.0);
            self.set(LOAD_RATE, 0.2);
            if 0.0 > self.f(COAST) {
                self.set(LIMITER_COUNT, 0.0);
            }
        }
        if 0.0 < self.f(LIMITER_COUNT) {
            return;
        }
        self.set(0x748, 6000.0);
        let target = self.between(0x250, 0x254);
        self.set(LIMITER_TARGET, target);
        self.set(LIMITER_ON, 1.0);
        let rpm = self.f(RPM);
        self.set(LIMITER_START, rpm);
        let time = self.between(0x260, 0x264);
        self.set(LIMITER_TIME, time);
        let chance = self.f(LIMITER_CHANCE);
        if 1.0 > self.rng.limiter.unit(chance) {
            let add = self.rng.limiter.unit(0.5) + 0.5;
            self.set(LIMITER_COUNT, add);
            self.set(LIMITER_CHANCE, chance + 10.0);
        }
        let c = self.f(LIMITER_CHANCE) - 5.0;
        let c = if 10.0 > c { 10.0 } else { c };
        let c = if c > 30.0 { 30.0 } else { c };
        self.set(LIMITER_CHANCE, c);
        if 1.0 > self.rng.limiter.unit(10.0) {
            let drop = self.rng.limiter.unit(700.0);
            let t = self.f(LIMITER_TARGET) - drop;
            self.set(LIMITER_TARGET, t);
            let extra = self.rng.limiter.unit(0.5);
            let tt = extra + self.f(LIMITER_TIME);
            self.set(LIMITER_TIME, tt);
        }
        let t = clamp_rpm(self.f(LIMITER_TARGET));
        self.set(LIMITER_TARGET, t);
        self.set(LOAD, 0.85);
        self.set(AGGRESSION_STEP, 0.05);
    }
}

/// `Skidding` (AND state)
impl Ctx<'_> {
    /// slot 2 `0x85ed80`
    pub fn skid_can_enter(&self) -> bool {
        self.f(FAKE_SPEED) > self.f(SPEED) + 5.0
    }

    /// slot 7 `0x85edd0`
    pub fn skid_update(&mut self) {
        self.set(RPM_RATE, 0.1);
        self.set(FLAG_LIMITER, 1.0);
        self.set(LOAD_RATE, 0.3);
        self.set(FLAG_SHIFTED, 1.0);
    }

    /// slot 4 `0x85ee30`
    pub fn skid_can_exit(&self) -> bool {
        self.f(SPEED) + 3.0 > self.f(FAKE_SPEED)
    }
}

/// `GearChangeUp`
impl Ctx<'_> {
    /// slot 2 `0x85ee70`
    pub fn up_can_enter(&self) -> bool {
        if self.f(SINCE_SHIFT) > self.f(0x7bc) {
            let mut late = false;
            if self.f(FLAG_SHIFTED) != 1.0 && self.f(FAKE_SPEED) > self.f(SPEED_HIGH) {
                late = true;
            }
            let top = self.f(SPEED_HIGH) * 1.2;
            if self.f(SPEED) > top && self.s.byte(SWAPPED) == 0 {
                return true;
            }
            return late;
        }
        false
    }

    /// slot 3 `0x85ef00`
    pub fn up_enter(&mut self) {
        let count = self.s.i(o::GEAR_COUNT);
        if self.s.i(GEAR) >= count {
            let delta = self.f(FAKE_SPEED) - self.f(SPEED_LOW);
            let v = self.f(0x7ac) - delta;
            self.set(0x7ac, v);
            let v = self.f(FAKE_SPEED) - delta;
            self.set(FAKE_SPEED, v);
            let v = self.f(SPEED) - delta;
            self.set(SPEED, v);
            let v = self.f(FAKE_SPEED_B) - delta;
            self.set(FAKE_SPEED_B, v);
        }
        let len = self.between(0x2f0, 0x2f4);
        self.set(SHIFT_LEN, len);
        self.set(SHIFT_TIME, 0.0);
        let g = self.s.i(GEAR);
        if g < count {
            self.s.set_i(GEAR, g + 1);
        }
        let rpm = self.f(RPM);
        self.set(SHIFT_RPM, rpm);
        self.gear_setup(false);
        self.set(SINCE_SHIFT, 0.0);
        trigger::fire(self.s, o::UP_GEAR_EXIT);
        let gas = self.f(GAS);
        self.set(o::UP_GEAR_EXIT + trigger::LEVEL, gas);
    }

    /// slot 7 `0x85f010`
    pub fn up_update(&mut self) {
        let t = self.f(DT) + self.f(SHIFT_TIME);
        let frac = t / self.f(SHIFT_LEN);
        self.set(SHIFT_TIME, t);
        let rpm = clamp_rpm((1.0 - frac) * self.f(SHIFT_RPM) + self.f(RPM_LOW_ENTRY) * frac);
        self.set(RPM, rpm);
        self.set(RPM_RATE, 0.1);
        let v = self.f(0x2fc);
        self.set(LOAD, v);
        self.set(LOAD_ECHO, 0.0);
        let v = self.f(0x2f8);
        self.set(VOLUME, v);
        self.set(LOAD_RATE, 0.2);
        self.set(AGGRESSION_STEP, 0.3);
        self.set(F650, 1.0);
        self.s.set_byte(o::POP + trigger::ARMED, 0);
        self.s.set_byte(o::THUMPER + trigger::ARMED, 0);
        self.s.set_byte(o::BOOST + trigger::ARMED, 0);
    }

    /// slot 4 `0x85f110` (shared with `GearChangeDown`)
    pub fn shift_can_exit(&self) -> bool {
        self.f(SHIFT_TIME) > self.f(SHIFT_LEN)
    }

    /// slot 5 `0x85f150`
    pub fn up_exit(&mut self) -> Request {
        trigger::fire(self.s, o::UP_GEAR_ENGAGE);
        let gas = self.f(GAS);
        let steady = self.f(0x300) * gas + self.f(STEADY_LOAD);
        self.set(o::UP_GEAR_ENGAGE + trigger::LEVEL, gas);
        self.set(STEADY_LOAD, steady);
        Request { wobble: true }
    }
}

/// `GearChangeDown`
impl Ctx<'_> {
    /// slot 2 `0x85f1c0`
    pub fn down_can_enter(&self) -> bool {
        if !(self.f(SINCE_SHIFT) > self.f(0x7bc)) || self.s.i(GEAR) <= 1 {
            return false;
        }
        let g = self.s.i(GEAR);
        if !(self.f(GAS) < 0.9) {
            let a = self.gear_top(g - 1) - (self.f(FAKE_SPEED) - self.f(FAKE_SPEED_B)) * 0.2;
            if a > self.f(FAKE_SPEED) {
                return true;
            }
        }
        if self.f(RPM_LOW_EXIT) > self.f(RPM) {
            return true;
        }
        if self.s.i(GEAR) < 2 {
            return false;
        }
        self.gear_top(1) * 0.5 > self.f(FAKE_SPEED)
    }

    /// slot 3 `0x85f290`
    pub fn down_enter(&mut self) {
        self.set(SHIFT_TIME, 0.0);
        let len = self.between(0x308, 0x30c);
        self.set(SHIFT_LEN, len);
        let rpm = self.f(RPM);
        self.set(SHIFT_RPM, rpm);
        self.gear_setup(true);
        self.s.set_byte(o::DOWN_GEAR_EXIT + trigger::ARMED, 1);
        let level = if 0.5 > self.f(GAS) { 0.5 } else { 1.0 };
        self.set(o::DOWN_GEAR_EXIT + trigger::LEVEL, level);
        self.set(SINCE_SHIFT, 0.0);
    }

    /// slot 7 `0x85f330`
    pub fn down_update(&mut self) {
        let t = self.f(DT) + self.f(SHIFT_TIME);
        let frac = t / self.f(SHIFT_LEN);
        let target = self.shift_target(self.f(FAKE_SPEED));
        self.set(SHIFT_TIME, t);
        let rpm = clamp_rpm((1.0 - frac) * self.f(SHIFT_RPM) + target * frac);
        self.set(RPM, rpm);
        let v = self.f(0x314);
        self.set(LOAD, v);
        let v = self.f(0x310);
        self.set(VOLUME, v);
        self.set(RPM_RATE, 0.1);
        self.set(LOAD_ECHO, 1.0);
        self.set(LOAD_RATE, 0.3);
        self.set(AGGRESSION_STEP, 0.3);
        self.set(F654, 1.0);
        self.s.set_byte(o::POP + trigger::ARMED, 0);
        self.s.set_byte(o::THUMPER + trigger::ARMED, 0);
        self.s.set_byte(o::BOOST + trigger::ARMED, 0);
    }

    /// slot 5 `0x85f460`
    pub fn down_exit(&mut self) {
        let gas = self.f(GAS);
        self.s.set_byte(o::DOWN_GEAR_ENGAGE + trigger::ARMED, 1);
        if 0.5 > gas {
            self.set(o::DOWN_GEAR_ENGAGE + trigger::LEVEL, 0.5);
            let v = (1.0 - gas) * self.f(0x318) + self.f(STEADY_LOAD);
            self.set(STEADY_LOAD, v);
        } else {
            self.set(o::DOWN_GEAR_ENGAGE + trigger::LEVEL, 1.0);
            let v = self.f(0x300) * gas + self.f(STEADY_LOAD);
            self.set(STEADY_LOAD, v);
        }
    }
}

/// `GearUpWobble`
impl Ctx<'_> {
    /// slot 3 `0x85f500`
    pub fn wobble_enter(&mut self) {
        let v = self.between(0x31c, 0x320);
        self.set(WOBBLE_LEN, v);
        let v = self.between(0x324, 0x328);
        self.set(WOBBLE_LOAD, v);
        let v = self.between(0x32c, 0x330);
        self.set(WOBBLE_VOLUME, v);
        let v = self.between(0x334, 0x338) * self.f(WOBBLE_SCALE);
        self.set(WOBBLE_TIME, 0.0);
        self.set(WOBBLE_PITCH, v);
    }

    /// slot 4 `0x85f5b0`: the six patterns of the table are used in turn.
    pub fn wobble_can_exit(&mut self) -> bool {
        if self.f(WOBBLE_TIME) < self.f(WOBBLE_LEN) {
            return false;
        }
        let n = self.s.i(WOBBLE_PATTERN) + 1;
        self.s.set_i(WOBBLE_PATTERN, if n < 6 { n } else { 0 });
        true
    }

    /// slot 7 `0x85f610`: a short pitch wobble read from one of six 17-point curves.
    pub fn wobble_update(&mut self) {
        let len = self.f(WOBBLE_LEN);
        if !(0.001 < len) {
            self.set(WOBBLE_TIME, len);
            return;
        }
        let t = self.f(DT) + self.f(WOBBLE_TIME);
        let pos = (t / len) * 16.0;
        let lo = ((pos as i64) as u32).min(16) as usize;
        let hi = (lo + 1).min(16);
        let w = pos - lo as f32;
        let table = &WOBBLE_TABLE[(self.s.i(WOBBLE_PATTERN).max(0) as usize).min(5)];
        let v = (1.0 - w) * table[lo] + table[hi] * w;
        let pitch = self.f(WOBBLE_PITCH) * v + self.f(PITCH);
        self.set(WOBBLE_TIME, t);
        self.set(PITCH, pitch);
        self.set(RPM_RATE, 0.1);
        self.set(LOAD_RATE, 0.3);
    }
}
