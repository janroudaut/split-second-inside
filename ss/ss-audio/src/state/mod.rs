//! The state engine of the Tonic player: from a car's speed, throttle and skid to the `rpm`, `load`, pitch and one-shot triggers the
//! grain player (`grain`) is driven with. Transcribed from the executable (docs/42 section 8): the settings block `0xd8cd50 + 0x7c8 * slot`,
//! the six callbacks of the `AudioStateMachine` (`0x85d610 .. 0x85f5b0`) and the per-frame update `0x8576e0`.

mod defaults;
mod block_defaults;
pub mod callbacks;
pub mod machine;
pub mod slot;
pub mod update;

pub use slot::Slot;

/// `0x85d440`.
pub fn clamp01(x: f32) -> f32 {
    if 0.0 > x {
        0.0
    } else if x > 1.0 {
        1.0
    } else {
        x
    }
}

/// `0x85d470`: engine speed in rpm (1000 .. 6000) to the player's 0..1.
pub fn rpm_to_unit(rpm: f32) -> f32 {
    clamp01((rpm - 1000.0) * 0.0002)
}

/// `0x85d4c0`.
pub fn unit_to_rpm(u: f32) -> f32 {
    u * 5000.0 + 1000.0
}

/// `0x85d4e0`: speed in mph to 0..1 over 150 mph.
pub fn speed_to_unit(mph: f32) -> f32 {
    clamp01(mph * (1.0 / 150.0))
}

/// `0x85d520`.
pub fn lerp(a: f32, b: f32, t: f32) -> f32 {
    (1.0 - t) * a + t * b
}

/// `0x85d590`: the rpm range of the model.
pub fn clamp_rpm(r: f32) -> f32 {
    let r = if r > 1000.0 { r } else { 1000.0 };
    if 6000.0 > r {
        r
    } else {
        6000.0
    }
}

use crate::grain::Lcg;

/// The four generators of the callbacks (`0xd427dc`, `0xd427e4`, `0xd427ec`, `0xd42120`), all seeded like the grain player's.
#[derive(Clone, Debug)]
pub struct Rngs {
    /// gear-change jitter of the rpm (`0x85d610`)
    pub gear: Lcg,
    /// chance of a pop (`0x85e850`)
    pub pop: Lcg,
    /// rev limiter (`0x85ea20`)
    pub limiter: Lcg,
    /// volume of a triggered one-shot (`0x855fb0`)
    pub trigger: Lcg,
}

impl Default for Rngs {
    fn default() -> Self {
        Rngs { gear: Lcg(Lcg::SEED), pop: Lcg(Lcg::SEED), limiter: Lcg(Lcg::SEED), trigger: Lcg(Lcg::SEED) }
    }
}

/// `0x85d5d0`: a random rpm between two values.
pub fn rand_between(rng: &mut Lcg, a: f32, b: f32) -> f32 {
    let (lo, hi) = if a > b { (b, a) } else { (a, b) };
    rng.unit(hi - lo) + lo
}

/// A one-shot trigger of the block (`0x28` bytes): the eight parsed sends and volumes, then `+0x20` armed and `+0x24` its level.
pub mod trigger {
    use super::{Lcg, Slot};

    pub const ARMED: usize = 0x20;
    pub const LEVEL: usize = 0x24;
    pub const DUCKER_GAIN: usize = 0x18;
    pub const DUCKER_RELEASE: usize = 0x1c;
    pub const RAND_LOW: usize = 0x10;
    pub const RAND_HIGH: usize = 0x14;

    /// `0x853f00`.
    pub fn fire(s: &mut Slot, t: usize) {
        s.set_byte(t + ARMED, 1);
        s.set(t + LEVEL, 1.0);
    }

    /// `0x853f20`.
    pub fn clear(s: &mut Slot, t: usize) {
        s.set_byte(t + ARMED, 0);
        s.set(t + LEVEL, 0.0);
    }

    /// `0x855fb0`: an armed trigger draws its random volume once per frame.
    pub fn roll(s: &mut Slot, t: usize, rng: &mut Lcg) {
        if s.byte(t + ARMED) != 0 {
            let (lo, hi) = (s.f(t + RAND_LOW), s.f(t + RAND_HIGH));
            let v = (rng.unit(hi - lo) + lo) * s.f(t + LEVEL);
            s.set(t + LEVEL, v);
        }
    }

    /// The strongest ducking among the armed triggers: gain and release time (`0x855fe0`).
    #[derive(Clone, Copy, Debug, Default, PartialEq)]
    pub struct Ducker {
        pub gain: f32,
        pub release: f32,
        pub any: bool,
    }

    pub fn duck(s: &Slot, t: usize, d: &mut Ducker) {
        if s.byte(t + ARMED) != 0 {
            let v = s.f(t + LEVEL) * s.f(t + DUCKER_GAIN);
            let w = if v > 0.0 { v } else { 0.0 };
            let w = if 1.0 > w { w } else { 1.0 };
            if w > d.gain {
                *d = Ducker { gain: w, release: s.f(t + DUCKER_RELEASE), any: true };
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GOLDEN: &str = include_str!("../../../../specs/data/audio-state-golden.tsv");

    fn hx(s: &str) -> u32 {
        u32::from_str_radix(s, 16).unwrap()
    }

    fn f(s: &str) -> f32 {
        f32::from_bits(hx(s))
    }

    #[test]
    fn helpers_match_the_executable() {
        let mut n = 0;
        for l in GOLDEN.lines().filter(|l| l.starts_with("leaf ")) {
            let t: Vec<&str> = l.split(' ').collect();
            let got = match t[1] {
                "clamp01" => clamp01(f(t[2])),
                "rpm_to_unit" => rpm_to_unit(f(t[2])),
                "unit_to_rpm" => unit_to_rpm(f(t[2])),
                "speed_to_unit" => speed_to_unit(f(t[2])),
                "clamp_rpm" => clamp_rpm(f(t[2])),
                "lerp" => lerp(f(t[2]), f(t[3]), f(t[4])),
                other => panic!("{other}"),
            };
            assert_eq!(got.to_bits(), hx(t[t.len() - 1]), "{l}");
            n += 1;
        }
        assert_eq!(n, 260);
    }

    /// Every callback of the six states, run on the executable's bytes with random working values, against the transcription: the whole block,
    /// the four generators and the answer must be identical.
    #[test]
    fn callbacks_match_the_executable() {
        use callbacks::Ctx;
        let words = |line: &str, skip: usize| -> Vec<u32> { line.split(' ').skip(skip).map(hx).collect() };
        let bases: Vec<(&str, Vec<u32>)> = ["supercar_04", "muscle_03", "truck_03"]
            .iter()
            .map(|c| (*c, words(GOLDEN.lines().find(|l| l.starts_with(&format!("base {c} "))).unwrap(), 2)))
            .collect();
        let mut counts = std::collections::BTreeMap::<&str, usize>::new();
        for l in GOLDEN.lines().filter(|l| l.starts_with("case ")) {
            let p: Vec<&str> = l.split(" | ").collect();
            let head: Vec<&str> = p[0].split(' ').collect();
            let base = &bases.iter().find(|b| b.0 == head[2]).unwrap().1;
            let pairs = |s: &str| -> Vec<(usize, u32)> { s.strip_prefix("in ").or_else(|| s.strip_prefix("out ")).unwrap().split(',').filter(|x| !x.is_empty()).map(|kv| kv.split_once('=').unwrap()).map(|(k, v)| (usize::from_str_radix(k, 16).unwrap(), hx(v))).collect() };
            let mut slot = Slot::default();
            slot.w.copy_from_slice(base);
            for (off, v) in pairs(p[1]) {
                slot.w[off / 4] = v;
            }
            let mut want = slot.clone();
            for (off, v) in pairs(p[2]) {
                want.w[off / 4] = v;
            }
            let seeds: Vec<u32> = p[3].strip_prefix("rng ").unwrap().split(',').map(hx).collect();
            let after: Vec<u32> = p[4].strip_prefix("rng2 ").unwrap().split(',').map(hx).collect();
            let ret: Vec<u32> = p[5].strip_prefix("ret ").unwrap().split(' ').map(|x| x.parse().unwrap()).collect();
            let mut rng = Rngs { gear: Lcg(seeds[0]), pop: Lcg(seeds[1]), limiter: Lcg(seeds[2]), trigger: Lcg(seeds[3]) };
            let mut c = Ctx { s: &mut slot, rng: &mut rng };
            let (mut got, mut req) = (None, false);
            match head[1] {
                "nd_pre_update" => c.nd_pre_update(),
                "nd_update" => c.nd_update(),
                "nd_post_update" => c.nd_post_update(),
                "gear_setup0" => c.gear_setup(false),
                "gear_setup1" => c.gear_setup(true),
                "limiter_can_enter" => got = Some(c.limiter_can_enter()),
                "limiter_can_exit" => got = Some(c.limiter_can_exit()),
                "limiter_update" => c.limiter_update(),
                "skid_can_enter" => got = Some(c.skid_can_enter()),
                "skid_update" => c.skid_update(),
                "skid_can_exit" => got = Some(c.skid_can_exit()),
                "up_can_enter" => got = Some(c.up_can_enter()),
                "up_enter" => c.up_enter(),
                "up_update" => c.up_update(),
                "shift_can_exit" => got = Some(c.shift_can_exit()),
                "up_exit" => req = c.up_exit().wobble,
                "down_can_enter" => got = Some(c.down_can_enter()),
                "down_enter" => c.down_enter(),
                "down_update" => c.down_update(),
                "down_exit" => c.down_exit(),
                "wobble_enter" => c.wobble_enter(),
                "wobble_can_exit" => got = Some(c.wobble_can_exit()),
                "wobble_update" => c.wobble_update(),
                other => panic!("{other}"),
            }
            if let Some(b) = got {
                assert_eq!(b as u32, ret[0], "{}: answer", &l[..60]);
            }
            assert_eq!(req as u32, ret[1], "{}: request", &l[..60]);
            let diff: Vec<String> = slot.w.iter().zip(&want.w).enumerate().filter(|(_, (a, b))| a != b).map(|(i, (a, b))| format!("{:#x}: got {a:08x} want {b:08x}", i * 4)).collect();
            assert!(diff.is_empty(), "{}: {diff:?}", &l[..60]);
            let states = [rng.gear.0, rng.pop.0, rng.limiter.0, rng.trigger.0];
            assert_eq!(states.to_vec(), after, "{}: generators", &l[..60]);
            *counts.entry(Box::leak(head[1].to_string().into_boxed_str())).or_default() += 1;
        }
        assert_eq!(counts.len(), 23, "{counts:?}");
        assert!(counts.values().all(|&n| n >= 40), "{counts:?}");
    }

    /// The machine over 16 driving sequences: the executable's own passes on a hand-laid tree against the transcription, frame by frame.
    #[test]
    fn machine_matches_the_executable_frame_by_frame() {
        use callbacks::Ctx;
        let pairs = |s: &str| -> Vec<(usize, u32)> { s.split_once(' ').unwrap().1.split(',').filter(|x| !x.is_empty()).map(|kv| kv.split_once('=').unwrap()).map(|(k, v)| (usize::from_str_radix(k, 16).unwrap(), hx(v))).collect() };
        let base_of = |c: &str| -> Vec<u32> { GOLDEN.lines().find(|l| l.starts_with(&format!("base {c} "))).unwrap().split(' ').skip(2).map(hx).collect() };
        let (mut frames, mut seen) = (0, [false; 6]);
        let mut slot = Slot::default();
        let (mut rng, mut machine) = (Rngs::default(), machine::Machine::default());
        for l in GOLDEN.lines().filter(|l| l.starts_with("seq ") || l.starts_with("frame ")) {
            let p: Vec<&str> = l.split(" | ").collect();
            if l.starts_with("seq ") {
                slot.w.copy_from_slice(&base_of(p[0].split(' ').nth(2).unwrap()));
                for (off, v) in pairs(p[1]) {
                    slot.w[off / 4] = v;
                }
                let s: Vec<u32> = p[2].strip_prefix("rng ").unwrap().split(',').map(hx).collect();
                rng = Rngs { gear: Lcg(s[0]), pop: Lcg(s[1]), limiter: Lcg(s[2]), trigger: Lcg(s[3]) };
                machine = machine::Machine::default();
                continue;
            }
            for (off, v) in pairs(p[1]) {
                slot.w[off / 4] = v;
            }
            let mut want = slot.clone();
            for (off, v) in pairs(p[2]) {
                want.w[off / 4] = v;
            }
            machine.frame(&mut Ctx { s: &mut slot, rng: &mut rng });
            let diff: Vec<String> = slot.w.iter().zip(&want.w).enumerate().filter(|(_, (a, b))| a != b).map(|(i, (a, b))| format!("{:#x}: got {a:08x} want {b:08x}", i * 4)).collect();
            assert!(diff.is_empty(), "{}: {diff:?}", &l[..20]);
            let active: Vec<usize> = machine.active.iter().map(|&s| s as usize).collect();
            let want_active: Vec<usize> = p[3].strip_prefix("active ").unwrap().split(',').map(|x| x.parse().unwrap()).collect();
            assert_eq!(active, want_active, "{}", &l[..20]);
            let flags: String = machine.flag.iter().map(|&b| if b { '1' } else { '0' }).collect();
            assert_eq!(flags, p[4].strip_prefix("flags ").unwrap(), "{}", &l[..20]);
            let states: Vec<u32> = vec![rng.gear.0, rng.pop.0, rng.limiter.0, rng.trigger.0];
            assert_eq!(states, p[5].strip_prefix("rng ").unwrap().split(',').map(hx).collect::<Vec<_>>(), "{}", &l[..20]);
            active.iter().for_each(|&a| seen[a] = true);
            frames += 1;
        }
        assert_eq!(frames, 800);
        assert!(seen.iter().all(|&b| b), "{seen:?}");
    }

    /// The whole frame `0x8576e0` on a hand-laid owner object: intake, machine and block, eight driving sequences of fifty frames.
    #[test]
    fn frame_matches_the_executable() {
        use update::{Engine, Input};
        let base_of = |c: &str| -> Vec<u32> { GOLDEN.lines().find(|l| l.starts_with(&format!("base {c} "))).unwrap().split(' ').skip(2).map(hx).collect() };
        let pairs = |s: &str| -> Vec<(usize, u32)> { s.split_once(' ').unwrap().1.split(',').filter(|x| !x.is_empty()).map(|kv| kv.split_once('=').unwrap()).map(|(k, v)| (usize::from_str_radix(k, 16).unwrap(), if v.len() == 8 { hx(v) } else { v.parse().unwrap() })).collect() };
        let mut engine = update::Engine::new(Slot::default());
        let (mut want_slot, mut want_owner, mut frames) = (Slot::default(), [0u32; 0xa4 / 4], 0);
        let _ = Engine::new;
        for l in GOLDEN.lines().filter(|l| l.starts_with("useq ") || l.starts_with("uframe ")) {
            let p: Vec<&str> = l.split(" | ").collect();
            if l.starts_with("useq ") {
                let car = p[0].split(' ').nth(2).unwrap();
                let mut slot = Slot::default();
                slot.w.copy_from_slice(&base_of(car));
                want_slot = slot.clone();
                engine = Engine::new(slot);
                engine.owner.doubled = p[1] == "doubled 1";
                let s: Vec<u32> = p[2].strip_prefix("rng ").unwrap().split(',').map(hx).collect();
                engine.rng = Rngs { gear: Lcg(s[0]), pop: Lcg(s[1]), limiter: Lcg(s[2]), trigger: Lcg(s[3]) };
                want_owner = [0; 0xa4 / 4];
                want_owner[0] = engine.owner.doubled as u32;
                continue;
            }
            let mut inp = Input::default();
            for (off, v) in pairs(p[1]) {
                let f = f32::from_bits(v);
                match off {
                    0x00 => inp.camera = v,
                    0x04 => inp.gas = f,
                    0x08 => inp.brake = f,
                    0x0c => inp.steer = f,
                    0x10 => inp.speed_mph = f,
                    0x14 => inp.f14 = f,
                    0x18 => inp.f18 = f,
                    0x1c => inp.speed_scale = f,
                    0x20 => inp.slip = f,
                    0x24 => inp.grip = f,
                    0x28 => inp.boost = f,
                    0x2c => inp.coast = f,
                    0x30 => inp.reverse = f,
                    0x3c => inp.forced_aggression = f,
                    other => panic!("{other:#x}"),
                }
            }
            for (off, v) in pairs(p[2].replace("bytes ", "bytes ").as_str()) {
                match off {
                    0x38 => inp.silent = v != 0,
                    0x39 => inp.kind = v as u8,
                    0x3a => inp.no_rear = v != 0,
                    _ => {}
                }
            }
            let dt = f(p[3].strip_prefix("dt ").unwrap());
            let rpm = f(p[4].strip_prefix("rpm ").unwrap());
            for (off, v) in pairs(p[5]) {
                want_slot.w[off / 4] = v;
            }
            for (off, v) in pairs(p[6]) {
                want_owner[off / 4] = v;
            }
            let mut want_block = update::Block::default();
            for (off, v) in pairs(p[7]) {
                want_block.w[off / 4] = v;
            }
            engine.update(&inp, dt, rpm);
            let diff: Vec<String> = engine.slot.w.iter().zip(&want_slot.w).enumerate().filter(|(_, (a, b))| a != b).map(|(i, (a, b))| format!("{:#x}: got {a:08x} want {b:08x}", i * 4)).collect();
            assert!(diff.is_empty(), "{}: slot {diff:?}", &l[..14]);
            let got = engine.owner.words();
            let diff: Vec<String> = got.iter().zip(&want_owner).enumerate().filter(|(_, (a, b))| a != b).map(|(i, (a, b))| format!("{:#x}: got {a:08x} want {b:08x}", i * 4)).collect();
            assert!(diff.is_empty(), "{}: owner {diff:?}", &l[..14]);
            let diff: Vec<String> = engine.block.w.iter().zip(&want_block.w).enumerate().filter(|(_, (a, b))| a != b).map(|(i, (a, b))| format!("{:#x}: got {a:08x} want {b:08x}", i * 4)).collect();
            assert!(diff.is_empty(), "{}: block {diff:?}", &l[..14]);
            let active: Vec<usize> = engine.machine.active.iter().map(|&s| s as usize).collect();
            assert_eq!(active, p[8].strip_prefix("active ").unwrap().split(',').map(|x| x.parse::<usize>().unwrap()).collect::<Vec<_>>(), "{}", &l[..14]);
            let states = vec![engine.rng.gear.0, engine.rng.pop.0, engine.rng.limiter.0, engine.rng.trigger.0];
            assert_eq!(states, p[10].strip_prefix("rng ").unwrap().split(',').map(hx).collect::<Vec<_>>(), "{}", &l[..14]);
            frames += 1;
        }
        assert_eq!(frames, 400);
    }

    /// The block the executable's parser builds from a car's bundle equals the transcription's, word for word.
    #[test]
    fn parser_matches_the_executable_on_three_bundles() {
        let mut checked = 0;
        for car in ["supercar_04", "muscle_03", "truck_03"] {
            let params: Vec<(&str, f32)> = GOLDEN
                .lines()
                .find(|l| l.starts_with(&format!("params {car} ")))
                .unwrap()
                .split(' ')
                .skip(2)
                .map(|kv| kv.split_once('=').unwrap())
                .map(|(k, v)| (k, f(v)))
                .collect();
            let base: Vec<u32> = GOLDEN.lines().find(|l| l.starts_with(&format!("base {car} "))).unwrap().split(' ').skip(2).map(hx).collect();
            let slot = Slot::parse(|n| params.iter().find(|(k, _)| *k == n).map(|p| p.1));
            for (i, (a, b)) in slot.w.iter().zip(&base).enumerate() {
                assert_eq!(a, b, "{car} word {:#x}", i * 4);
            }
            checked += 1;
        }
        assert_eq!(checked, 3);
    }
}
