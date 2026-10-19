//! Engine sound of the AI cars (docs/42 section 9): a recording picked at random for each car, looped as a 3D FMOD event whose only live inputs
//! are a volume that follows the car's speed, its position and its velocity. Off by default in the director ([`crate::game::GameAudio::use_ai_engines`]).

/// The 22 recordings an AI car can take (`0xd3e428`); each is a project `vehicles/cpu/<name>` holding the event `Tonic/<name>`.
pub const AI_NAMES: [&str; 22] = [
    "Hypercar_03", "Hypercar_04", "Hypercar_06", "Hypercar_07", "Muscle_03", "Muscle_05", "Muscle_08", "Muscle_14", "Muscle_22", "Muscle_24", "Muscle_25",
    "Supercar_04", "Supercar_07", "Supercar_08", "Supercar_09", "Supercar_10", "Supercar_11", "Truck_03", "Truck_06", "Truck_07", "Truck_08", "Truck_09",
];

/// Initial state of the global generator (`0xd3db98`).
pub const SEED: u32 = 123_456_789;
/// Volume that follows the speed: `mph x 0.04`, full from 25 mph (`0xc1d840`).
pub const VOLUME_PER_MPH: f32 = 0.04;
/// The volume reaches its target at this rate per second (`0xc2382c`).
pub const SMOOTHING_PER_S: f32 = 4.0;

/// `s' = (s x 31415821 + 1) mod 2^30` (`0x576500` then the increment of `0x7f3242`).
fn step(s: u32) -> u32 {
    (s.wrapping_mul(31_415_821) & 0x3fff_ffff).wrapping_add(1) & 0x3fff_ffff
}

/// The picks of `0x7f30c0`: for each AI car the running index moves by a random 0..21 and then on by one while the name is taken or equals the
/// `AudioFile` of a human car. The index is not reset between cars. `rng` is the generator state, advanced once per car.
pub fn pick_names(rng: &mut u32, humans: &[&str], count: usize) -> Vec<&'static str> {
    let mut used = [false; 22];
    let mut idx = 0usize;
    let mut out = Vec::with_capacity(count);
    for _ in 0..count.min(AI_NAMES.len()) {
        *rng = step(*rng);
        idx += ((*rng >> 15) as usize * 22) >> 15;
        if idx >= 22 {
            idx -= 22;
        }
        while used[idx] || humans.contains(&AI_NAMES[idx]) {
            idx += 1;
            if idx >= 22 {
                idx -= 22;
            }
        }
        used[idx] = true;
        out.push(AI_NAMES[idx]);
    }
    out
}

/// The FMOD event of a recording (`%s/Tonic/%s`: project, group, event).
pub fn event_path(name: &str) -> String {
    format!("{name}/Tonic/{name}")
}

/// The volume of one AI car's engine event (`0x840160`): it starts at 1, moves towards `min(mph x 0.04, 1)`, or towards 0 while the car is out of
/// its driving state, by `(target - v) x dt x 4` per update.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AiVoice {
    pub smooth: f32,
}

impl Default for AiVoice {
    fn default() -> Self {
        AiVoice { smooth: 1.0 }
    }
}

impl AiVoice {
    /// The value set as the event's volume this update; `muted` zeroes it (`0x85bda0`).
    pub fn update(&mut self, mph: f32, wrecked: bool, muted: bool, dt: f32) -> f32 {
        let target = if wrecked { 0.0 } else { (mph * VOLUME_PER_MPH).clamp(0.0, 1.0) };
        self.smooth = (target - self.smooth) * (dt * SMOOTHING_PER_S) + self.smooth;
        if muted { 0.0 } else { self.smooth }
    }
}

/// The AI engines of a race: one recording and one volume state per AI car, in the order of the feed's `ai_cars`.
#[derive(Clone, Debug, Default)]
pub struct AiEngines {
    pub names: Vec<String>,
    pub voices: Vec<AiVoice>,
    pub muted: bool,
}

impl AiEngines {
    pub fn new(names: Vec<String>) -> Self {
        let voices = vec![AiVoice::default(); names.len()];
        AiEngines { names, voices, muted: false }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_are_distinct_and_skip_the_human_recordings() {
        let mut rng = SEED;
        let p = pick_names(&mut rng, &["Supercar_04", "Truck_06"], 7);
        assert_eq!(p.len(), 7);
        let mut s = p.clone();
        s.sort();
        s.dedup();
        assert_eq!(s.len(), 7);
        assert!(!p.contains(&"Supercar_04") && !p.contains(&"Truck_06"));
        let mut again = SEED;
        assert_eq!(pick_names(&mut again, &["Supercar_04", "Truck_06"], 7), p);
        assert_eq!(pick_names(&mut 1, &[], 40).len(), 22, "at most the 22 recordings");
    }

    const GOLDEN: &str = include_str!("../../../specs/data/audio-ai-pick-golden.tsv");

    /// The executable's own `0x7f30c0` run in the interpreter (`tools/audio/golden_ai_pick.py`) picks the same events.
    #[test]
    fn replays_the_executables_picks() {
        let mut rows = 0;
        for line in GOLDEN.lines() {
            let (head, want) = line.split_once(" | ").unwrap();
            let w: Vec<&str> = head.split_whitespace().collect();
            let humans: Vec<&str> = if w[2] == "-" { Vec::new() } else { w[2].split(',').collect() };
            let mut rng: u32 = w[1].parse().unwrap();
            let got = pick_names(&mut rng, &humans, w[3].parse().unwrap());
            assert_eq!(got.join(","), want, "{line}");
            rows += 1;
        }
        println!("FIG ai_engine.golden rows={rows}");
        assert_eq!(rows, 342);
    }

    const VOLUME_GOLDEN: &str = include_str!("../../../specs/data/audio-ai-volume-golden.tsv");

    /// The executable's controller `0x840160` run in the interpreter (`tools/audio/golden_ai_volume.py`) sets the same volumes, bit for bit.
    #[test]
    fn replays_the_executables_volume_updates() {
        let f = |h: &str| f32::from_bits(u32::from_str_radix(h, 16).unwrap());
        let (mut rows, mut frames) = (0, 0);
        for line in VOLUME_GOLDEN.lines() {
            let parts: Vec<&str> = line.split(" | ").collect();
            let dt = f(parts[0].split_whitespace().nth(1).unwrap());
            let mut v = AiVoice::default();
            let want: Vec<f32> = parts[2].split_whitespace().map(f).collect();
            for (k, fr) in parts[1].split_whitespace().enumerate() {
                let (mph, flag) = fr.split_once(':').unwrap();
                let got = v.update(f(mph), flag == "1", false, dt);
                assert_eq!(got.to_bits(), want[k].to_bits(), "{line} frame {k}: {got} vs {}", want[k]);
                frames += 1;
            }
            rows += 1;
        }
        println!("FIG ai_engine.volume_golden rows={rows} frames={frames}");
        assert_eq!((rows, frames), (40, 7200));
    }

    #[test]
    fn generator_matches_the_documented_first_values() {
        // s1 = (123456789 x 31415821 + 1) mod 2^30
        assert_eq!(step(SEED), ((123_456_789u64 * 31_415_821 + 1) % (1 << 30)) as u32);
    }

    #[test]
    fn volume_starts_full_follows_speed_and_dies_with_the_car() {
        let mut v = AiVoice::default();
        let dt = 1.0 / 60.0;
        let mut x = 0.0;
        for _ in 0..60 {
            x = v.update(0.0, false, false, dt);
        }
        assert!(x < 0.02, "a stopped car fades out within a second: {x}");
        for _ in 0..120 {
            x = v.update(100.0, false, false, dt);
        }
        assert!((x - 1.0).abs() < 1e-3, "above 25 mph the target is 1");
        for _ in 0..120 {
            x = v.update(100.0, true, false, dt);
        }
        assert!(x < 1e-3);
        assert_eq!(v.update(100.0, false, true, dt), 0.0, "muted");
    }
}
