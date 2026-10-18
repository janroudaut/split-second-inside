//! Renders a 10 s engine sweep (0 to 130 mph, full throttle) to out/audio/engine_sweep.wav and its control track to
//! out/audio/engine_sweep.tsv. Recording: `TruckEngine` of the generic power-play bank, the only engine recording in the banks.
use ss_audio::engine::{EngineModel, EngineSound, EngineVoiceMap, GearTable};
use ss_audio::mixer::{Clip, Mixer, VoiceParams};
use ss_audio::wav::wav_bytes;
use ss_audio_formats::{decode_mpeg, EngineStates, Fsb};
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

const BANK: &str = "/mnt/c/Program Files (x86)/Disney Interactive Studios/Split Second/data/audio/release/genericpowerplays/debug_genericpowerplays.fsb";
const RATE: u32 = 44100;

fn main() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut f = File::open(BANK).unwrap();
    let mut head = vec![0u8; 0x30];
    f.read_exact(&mut head).unwrap();
    let mut buf = vec![0u8; Fsb::headers_len(&head).unwrap()];
    f.seek(SeekFrom::Start(0)).unwrap();
    f.read_exact(&mut buf).unwrap();
    let fsb = Fsb::parse(&buf).unwrap();
    let i = fsb.samples.iter().position(|s| s.name == "TruckEngine.wav").unwrap();
    let r = fsb.sample_range(i).unwrap();
    let mut p = vec![0u8; (r.end - r.start) as usize];
    f.seek(SeekFrom::Start(r.start)).unwrap();
    f.read_exact(&mut p).unwrap();
    let d = decode_mpeg(&p).unwrap();
    let clip = Clip { data: d.samples.into(), channels: d.channels, rate: d.sample_rate, loop_frames: None }.crossfade_looped(4000);

    let mut settings: Vec<(String, f32)> = Vec::new();
    for h in ["6c69a975", "49ebf99e"] {
        let x = fs::read_to_string(root.join(format!("out/resident/_unnamed/{h}.txt"))).unwrap_or_else(|_| fs::read(root.join(format!("out/resident/_unnamed/{h}.txt"))).unwrap().iter().map(|&c| c as char).collect());
        for s in EngineStates::parse(&x).unwrap().states.iter() {
            settings.extend(s.float_parameters.iter().map(|p| (p.name.clone(), p.value)));
        }
    }
    let table = GearTable::from_settings(|n| settings.iter().rev().find(|(k, _)| k == n).map(|x| x.1)).unwrap();
    let map = EngineVoiceMap { ref_rpm: 1000.0, idle_rpm: table.idle_rpm, max_rpm: 6500.0, min_pitch: 0.5, max_pitch: 6.5, off_load_gain: 0.6, full_load_gain: 1.0 };
    let mut mixer = Mixer::new(RATE);
    let voice = mixer.play(clip, VoiceParams::default(), true);
    let mut eng = EngineSound::new(EngineModel::new(table), &map, voice);

    let (secs, block) = (10usize, 500usize);
    let mut pcm = Vec::with_capacity(secs * RATE as usize * 2);
    let mut out = vec![0f32; block * 2];
    let mut tsv = String::from("t\tmph\tgear\trpm\tpitch\tgain\n");
    let blocks = secs * RATE as usize / block;
    for b in 0..blocks {
        let t = (b * block) as f32 / RATE as f32;
        let mph = 130.0 * t / secs as f32;
        let s = eng.update(&mut mixer, mph, 1.0, block as f32 / RATE as f32);
        if b % 50 == 0 {
            tsv += &format!("{t:.3}\t{mph:.1}\t{}\t{:.0}\t{:.3}\t{:.3}\n", s.gear + 1, s.rpm, eng.event.pitch(), eng.event.volume());
        }
        mixer.render(&mut out);
        pcm.extend_from_slice(&out);
    }
    let dir = root.join("out/audio");
    fs::write(dir.join("engine_sweep.wav"), wav_bytes(&pcm, 2, RATE)).unwrap();
    fs::write(dir.join("engine_sweep.tsv"), tsv).unwrap();
    println!("rendered {} frames, {} gears, idle {} limiter {}", pcm.len() / 2, eng.model.table.gears.len(), eng.model.table.idle_rpm, eng.model.table.limiter_rpm);
}
