//! The settings block of one engine slot: `0x7c8` bytes at `0xd8cd50 + slot * 0x7c8` in the executable.
//!
//! The parser `0x8560e0` fills the first `0x474` bytes from the bundle's float parameters, the constructor `0x853f30` gives every other
//! word its default, and the audio state callbacks keep their working values in the rest (docs/42 section 8.4). Words are kept as the
//! executable has them, so a whole block can be compared bit for bit with the interpreter's.

use super::defaults::DEFAULTS;

pub const WORDS: usize = 0x7c8 / 4;

/// Offsets of the words the callbacks use; names for the parsed ones are the setting names, the others say what the code does with them.
#[allow(dead_code)]
pub mod o {
    // parsed
    pub const BAND_COUNT: usize = 0x4;
    pub const BAND0: usize = 0x8;
    pub const BAND_STRIDE: usize = 0x34;
    pub const CAMERA0: usize = 0xdc;
    pub const CAMERA_STRIDE: usize = 0x34;
    pub const GEAR0: usize = 0x340;
    pub const GEAR_STRIDE: usize = 0x2c;
    pub const GEAR_COUNT: usize = 0x33c;
    pub const TRIGGERS: [usize; 10] = [0x4b0, 0x4d8, 0x500, 0x528, 0x550, 0x578, 0x5a0, 0x5c8, 0x5f0, 0x618];
    pub const POP: usize = 0x4b0;
    pub const UP_GEAR_EXIT: usize = 0x4d8;
    pub const UP_GEAR_ENGAGE: usize = 0x500;
    pub const DOWN_GEAR_EXIT: usize = 0x528;
    pub const DOWN_GEAR_ENGAGE: usize = 0x550;
    pub const BACKFIRE: usize = 0x578;
    pub const ENTER_BOOST: usize = 0x5a0;
    pub const BOOST: usize = 0x5c8;
    pub const EXIT_BOOST: usize = 0x5f0;
    pub const THUMPER: usize = 0x618;
}

const SCALARS: [(&str, usize); 77] = [
    ("SettingsAggressionBandCount", 0x4),
    ("SettingsLostGearMinSpeed", 0x174),
    ("SettingsLostGearRpmDownSpeed", 0x178),
    ("SettingsLostGearFallRpmLow", 0x17c),
    ("SettingsLostGearFallRpmHigh", 0x180),
    ("SettingsLostGearRpmUpSpeed", 0x184),
    ("SettingsLostGearRiseRpmLow", 0x188),
    ("SettingsLostGearRiseRpmHigh", 0x18c),
    ("SettingsLostGearNewGearRpmBoostLow", 0x190),
    ("SettingsLostGearNewGearRpmBoostHigh", 0x194),
    ("SettingsSkidThreshold", 0x198),
    ("SettingsSkidRpmSpeed", 0x19c),
    ("SettingsThumperVolume", 0x1a0),
    ("SettingsThumperVolumeOnLoad", 0x1a4),
    ("SettingsThumperVolumeOffLoad", 0x1a8),
    ("SettingsThumperSequenceCount", 0x1ac),
    ("SettingsBoostVolume", 0x1f0),
    ("SettingsEnterBoostVolume", 0x1f4),
    ("SettingsExitBoostVolume", 0x1f8),
    ("SettingsBoostSequenceCount", 0x1fc),
    ("SettingsLowSpeedBlips", 0x240),
    ("SettingsBlipRpmSpeed", 0x244),
    ("SettingsRevLimiterSpeed", 0x258),
    ("SettingsRevLimiterVolume", 0x25c),
    ("SettingsRevLimiterMinRepeatTime", 0x260),
    ("SettingsRevLimiterMaxRepeatTime", 0x264),
    ("SettingsUseTonicInput", 0x268),
    ("SettingsTonicGrainWindow", 0x26c),
    ("SettingPowerLoadScale", 0x270),
    ("SettingPowerLoadDecay", 0x274),
    ("SettingSteadyPowerLoad", 0x278),
    ("SettingOffPowerLoad", 0x27c),
    ("SettingSteadyPowerLoadDecay", 0x280),
    ("SettingWeightVolumeMin", 0x284),
    ("SettingWeightVolumeMax", 0x288),
    ("SettingHighRpmPopCutoff", 0x294),
    ("SettingPopChanceMinRpm", 0x298),
    ("SettingPopChanceMaxRpm", 0x29c),
    ("SettingPopVolumeMinRpm", 0x2a0),
    ("SettingPopVolumeMaxRpm", 0x2a4),
    ("SettingSpeedPitchUp", 0x2a8),
    ("SettingLowRpmPitchUp", 0x2ac),
    ("SettingHighRpmPitchUp", 0x2b0),
    ("SettingDecelerationRpmBoostScale", 0x2b4),
    ("SettingDecelerationRpmBoostMax", 0x2b8),
    ("SettingLowSpeedRpmDrop", 0x2bc),
    ("SettingLowSpeedRpmDropScale", 0x2c0),
    ("SettingIdleExhaustVolume", 0x2c4),
    ("SettingIdleEngineVolume", 0x2c8),
    ("SettingOverRunExhaustVolume", 0x2cc),
    ("SettingOverRunEngineVolume", 0x2d0),
    ("SettingAccelExhaustVolume", 0x2d4),
    ("SettingAccelEngineVolume", 0x2d8),
    ("SettingExhaustVolume", 0x2dc),
    ("SettingEngineVolume", 0x2e0),
    ("SettingOneShotVolume", 0x2e4),
    ("SettingMasterVolume", 0x2e8),
    ("SettingMasterVolumePostDSP", 0x2ec),
    ("SettingGearUpTimeMin", 0x2f0),
    ("SettingGearUpTimeMax", 0x2f4),
    ("SettingGearUpVolume", 0x2f8),
    ("SettingGearUpLoad", 0x2fc),
    ("SettingGearUpExitPowerLoad", 0x300),
    ("SettingGearDownTimeMin", 0x308),
    ("SettingGearDownTimeMax", 0x30c),
    ("SettingGearDownVolume", 0x310),
    ("SettingGearDownLoad", 0x314),
    ("SettingGearDownExitPowerLoad", 0x318),
    ("SettingGearUpWobbleTimeMin", 0x31c),
    ("SettingGearUpWobbleTimeMax", 0x320),
    ("SettingGearUpWobbleScaleLoadMin", 0x324),
    ("SettingGearUpWobbleScaleLoadMax", 0x328),
    ("SettingGearUpWobbleScaleVolumeMin", 0x32c),
    ("SettingGearUpWobbleScaleVolumeMax", 0x330),
    ("SettingGearUpWobbleScalePitchMin", 0x334),
    ("SettingGearUpWobbleScalePitchMax", 0x338),
    ("SettingsLimiterPitchMin", 0x794),
];

const BAND: [&str; 13] = [
    "SettingsAggressionBand_",
    "SettingsExhaustVolume_",
    "SettingsEngineVolume_",
    "SettingsThumperVolume_",
    "SettingsBoostVolume_",
    "SettingsLowPassFreq_",
    "SettingsLowPassWet_",
    "SettingsLowPassQ_",
    "SettingsBandPassFreq_",
    "SettingsBandPassWet_",
    "SettingsBandPassQ_",
    "SettingsSaturationAmount_",
    "SettingsSaturationMix_",
];

const CAMERA: [&str; 12] = [
    "SettingExhaustVolume_Camera_",
    "SettingEngineVolume_Camera_",
    "SettingOneShotVolume_Camera_",
    "SettingRearVolume_Camera_",
    "SettingLPFScaler_Camera_",
    "SettingLPFAdder_Camera_",
    "SettingBandPassScaler_Camera_",
    "SettingBandPassAdder_Camera_",
    "SettingSaturationScaler_Camera_",
    "SettingSaturationAdder_Camera_",
    "SettingThumperVolume_Camera_",
    "SettingMasterVolume_Camera_",
];

const GEAR: [&str; 11] = ["RpmLowExit", "RpmHighExit", "RpmLowEntry", "RpmLowRnd", "RpmHighRnd", "UpWobbleScale", "AggressionScale", "SpeedLow", "SpeedHigh", "RpmPitchLow", "RpmPitchHigh"];

const TRIGGER_NAMES: [&str; 10] = ["Pop", "UpGearExit", "UpGearEngage", "DownGearExit", "DownGearEngage", "Backfire", "EnterBoost", "Boost", "ExitBoost", "Thumper"];
const TRIGGER_FIELDS: [&str; 8] = ["EngineMixSend", "LFESend", "FrontSend", "RearSend", "RandVolumeLow", "RandVolumeHigh", "DuckerGain", "DuckerRelease"];

#[derive(Clone, PartialEq, Debug)]
pub struct Slot {
    pub w: [u32; WORDS],
}

impl Default for Slot {
    /// The constructor `0x853f30`.
    fn default() -> Self {
        let mut w = [0u32; WORDS];
        for (off, v) in DEFAULTS {
            w[off as usize >> 2] = v;
        }
        Slot { w }
    }
}

impl Slot {
    pub fn f(&self, off: usize) -> f32 {
        f32::from_bits(self.w[off >> 2])
    }

    pub fn set(&mut self, off: usize, v: f32) {
        self.w[off >> 2] = v.to_bits();
    }

    pub fn i(&self, off: usize) -> i32 {
        self.w[off >> 2] as i32
    }

    pub fn set_i(&mut self, off: usize, v: i32) {
        self.w[off >> 2] = v as u32;
    }

    pub fn byte(&self, off: usize) -> u8 {
        (self.w[off >> 2] >> (8 * (off & 3))) as u8
    }

    pub fn set_byte(&mut self, off: usize, v: u8) {
        let sh = 8 * (off & 3);
        let word = &mut self.w[off >> 2];
        *word = (*word & !(0xff << sh)) | (u32::from(v) << sh);
    }

    /// `0x8560e0`: reads the float parameters of a bundle (`get` returns `None` for a missing name, which the machine reads as 0).
    pub fn parse(get: impl Fn(&str) -> Option<f32>) -> Self {
        let g = |n: &str| get(n).unwrap_or(0.0);
        let mut s = Slot::default();
        for k in 0..16 {
            s.set(0x1b0 + 4 * k, g(&format!("SettingsThumperSequence_{}", k + 1)));
            s.set(0x200 + 4 * k, g(&format!("SettingsBoostSequence_{}", k + 1)));
        }
        for b in 0..4 {
            for (k, n) in BAND.iter().enumerate() {
                s.set(o::BAND0 + b * o::BAND_STRIDE + 4 * k, g(&format!("{n}{}", b + 1)));
            }
        }
        for c in 0..3 {
            for (k, n) in CAMERA.iter().enumerate() {
                s.set(o::CAMERA0 + c * o::CAMERA_STRIDE + 4 * k, g(&format!("{n}{}", c + 1)));
            }
        }
        let count = (g("SettingGearCount") as i32).min(7);
        s.set_i(o::GEAR_COUNT, count);
        for n in 0..count.max(0) as usize {
            for (k, f) in GEAR.iter().enumerate() {
                s.set(o::GEAR0 + n * o::GEAR_STRIDE + 4 * k, g(&format!("SettingGear_{}_{f}", n + 1)));
            }
        }
        for (n, off) in SCALARS {
            s.set(off, g(n));
        }
        s.set(0x28c, 0.0);
        s.set(0x290, 0.0);
        s.set_byte(0x248, (g("SettingsEnableRevLimiter") != 0.0) as u8);
        for (n, off) in [("SettingsRevLimiterActivateRpm", 0x24c), ("SettingsRevLimiterRpmLow", 0x250), ("SettingsRevLimiterRpmHigh", 0x254)] {
            s.set(off, super::clamp_rpm(g(n)));
        }
        for (n, off) in [("SettingsSkiddingPitchMax", 0x79c), ("SettingsLimiterPitchMax", 0x798), ("SettingsFakeSpeedMax", 0x7b0)] {
            s.set(off, g(n));
        }
        s.set(0x7b4, g("SettingsDampenSpeedCount").min(10.0));
        s.set(0x7b8, g("SettingsDampenSpeedCountSkidding").min(10.0));
        s.set(0x7bc, g("SettingGearChangeMaxFrequency"));
        for (t, base) in TRIGGER_NAMES.iter().zip(o::TRIGGERS) {
            for (k, f) in TRIGGER_FIELDS.iter().enumerate() {
                s.set(base + 4 * k, g(&format!("Settings{t}{f}")));
            }
        }
        s
    }
}
