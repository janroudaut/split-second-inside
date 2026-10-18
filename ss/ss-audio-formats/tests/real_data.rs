//! Tests on the shipped data; they skip when the game folder or `out/resident` is absent.
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use ss_audio_formats::*;

const GAME: &str = "/mnt/c/Program Files (x86)/Disney Interactive Studios/Split Second/data/audio/release";

fn audio(rel: &str) -> Option<PathBuf> {
    let p = Path::new(GAME).join(rel);
    p.exists().then_some(p)
}

fn out(rel: &str) -> Option<String> {
    let p = Path::new(env!("CARGO_MANIFEST_DIR")).canonicalize().unwrap().join("../../out/resident").join(rel);
    std::fs::read_to_string(p).ok().or_else(|| {
        let b = std::fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).canonicalize().unwrap().join("../../out/resident").join(rel)).ok()?;
        Some(b.iter().map(|&c| c as char).collect())
    })
}

const BANKS: [&str; 15] = [
    "collision/debug_collision.fsb",
    "genericpowerplays/debug_genericpowerplays.fsb",
    "global/global_streamed.fsb",
    "locales/airport/airport_streamed.fsb",
    "locales/docks/docks_streamed.fsb",
    "locales/downtown/downtown_streamed.fsb",
    "locales/end/end_streamed.fsb",
    "locales/graveyard/graveyard_streamed.fsb",
    "locales/nem/nem_truck_streamed.fsb",
    "locales/nem_training/nem_training_streamed.fsb",
    "locales/powerplant/powerplant_streamed.fsb",
    "menu/frontendmenu.fsb",
    "music/music.fsb",
    "particles/debug_particles.fsb",
    "surface/debug_surface.fsb",
];

/// Reads the header block only: music.fsb is 195 MB.
fn open_fsb(rel: &str) -> Option<(Fsb, PathBuf)> {
    let path = audio(rel)?;
    let mut f = File::open(&path).unwrap();
    let mut head = vec![0u8; 0x30];
    f.read_exact(&mut head).unwrap();
    let mut buf = vec![0u8; Fsb::headers_len(&head).unwrap()];
    f.seek(SeekFrom::Start(0)).unwrap();
    f.read_exact(&mut buf).unwrap();
    Some((Fsb::parse(&buf).unwrap(), path))
}

fn read_range(path: &Path, r: std::ops::Range<u64>) -> Vec<u8> {
    let mut f = File::open(path).unwrap();
    f.seek(SeekFrom::Start(r.start)).unwrap();
    let mut v = vec![0u8; (r.end - r.start) as usize];
    f.read_exact(&mut v).unwrap();
    v
}

#[test]
fn fsb_banks_parse() {
    if audio(BANKS[0]).is_none() {
        return;
    }
    let (mut total, mut looping, mut synced) = (0, 0, 0);
    for rel in BANKS {
        let (fsb, path) = open_fsb(rel).unwrap();
        assert_eq!(fsb.file_len(), std::fs::metadata(&path).unwrap().len(), "{rel}");
        assert_eq!(fsb.header.version, 0x40000);
        total += fsb.samples.len();
        for (i, s) in fsb.samples.iter().enumerate() {
            assert!(s.loop_end < s.length_samples.max(1));
            assert_eq!(s.is_looping(), !s.sync_points.is_empty(), "{rel} #{i}");
            looping += s.is_looping() as usize;
            synced += s.sync_points.len();
            assert_eq!(s.channels, if s.mode & sample_mode::STEREO != 0 { 2 } else { 1 });
            let r = fsb.sample_range(i).unwrap();
            assert!(r.end <= fsb.file_len());
            let head = read_range(&path, r.start..r.start + 4);
            assert_eq!(fsb.codec(i, &head), Codec::MpegLayer2, "{rel} #{i}");
        }
    }
    assert_eq!((total, looping), (422, 130));
    assert!(synced >= 130);
}

/// (bank, index, frames, rms, peak) measured with ffmpeg on the same payload (specs/checks/check_audio_gfx_formats.py).
const REFS: [(usize, usize, usize, f64, f64); 8] = [
    (1, 7, 21888, 7477.233, 26158.0),
    (1, 11, 24192, 3626.246, 24895.0),
    (1, 29, 114048, 9592.304, 32585.0),
    (1, 14, 127872, 10832.845, 32768.0),
    (13, 10, 11520, 6801.573, 32767.0),
    (0, 21, 16128, 9532.44, 32768.0),
    (2, 42, 240768, 5384.872, 32768.0),
    (12, 32, 387072, 8333.84, 32768.0),
];

#[test]
fn mpeg_decode_matches_ffmpeg() {
    if audio(BANKS[0]).is_none() {
        return;
    }
    let mut hashes = Vec::new();
    for (b, i, frames, rms, peak) in REFS {
        let (fsb, path) = open_fsb(BANKS[b]).unwrap();
        let data = read_range(&path, fsb.sample_range(i).unwrap());
        let d = decode_mpeg(&data).unwrap_or_else(|e| panic!("bank {b} sample {i}: {e}"));
        let s = &fsb.samples[i];
        assert_eq!((d.frames(), d.channels as u16, d.sample_rate), (frames, s.channels, s.default_freq), "{b}/{i}");
        let q: Vec<f64> = d.samples.iter().map(|v| (v * 32768.0).round().clamp(-32768.0, 32767.0) as f64).collect();
        let r = (q.iter().map(|v| v * v).sum::<f64>() / q.len() as f64).sqrt();
        let p = q.iter().fold(0.0f64, |m, v| m.max(v.abs()));
        assert!((r / rms - 1.0).abs() < 0.002, "rms {r} vs ffmpeg {rms} ({b}/{i})");
        assert!((p - peak).abs() <= 16.0, "peak {p} vs ffmpeg {peak} ({b}/{i})");
        hashes.push(pcm_hash(&d.samples));
    }
    assert_eq!(hashes, GOLDEN, "decoder output changed");
}

const GOLDEN: [u64; 8] = [
    7250258949721086119,
    11093076436120003678,
    15363666025033052858,
    16697192120747198870,
    9537459448925189052,
    11637826233825638191,
    340007542810841323,
    11614064207398308527,
];

const FEVS: [(&str, usize, usize, usize, usize); 7] = [
    // file, events, sound definitions, waves, unknown records
    ("collision/debug_collision.fev", 14, 11, 31, 4),
    ("genericpowerplays/debug_genericpowerplays.fev", 18, 17, 31, 3),
    ("global/global_streamed.fev", 73, 68, 79, 2),
    ("menu/frontendmenu.fev", 28, 20, 32, 2),
    ("music/music.fev", 109, 92, 156, 3),
    ("particles/debug_particles.fev", 9, 11, 47, 7),
    ("surface/debug_surface.fev", 4, 13, 27, 4),
];

#[test]
fn fev_projects_parse_and_link_to_banks() {
    if audio(BANKS[0]).is_none() {
        return;
    }
    let banks: Vec<(Fsb, PathBuf)> = BANKS.iter().map(|b| open_fsb(b).unwrap()).collect();
    let (mut waves, mut name_ok, mut oob) = (0, 0, 0);
    let mut kinds = [0usize; 2];
    for (rel, events, sds, nwaves, unk) in FEVS {
        let d = std::fs::read(audio(rel).unwrap()).unwrap();
        let fev = Fev::parse(&d).unwrap();
        assert_eq!(fev.version, 0x3d0000);
        assert_eq!((fev.event_count(), fev.sound_defs.len(), fev.unknown_records.len()), (events, sds, unk), "{rel}");
        assert_eq!(fev.sound_defs.iter().map(|s| s.waves.len()).sum::<usize>(), nwaves, "{rel}");
        assert!(matches!(fev.trailer.len(), 12 | 28) && &fev.trailer[8..12] == b"comp");
        assert!(fev.opaque_bytes < fev.total_bytes);
        let fsb = &banks.iter().find(|(f, _)| f.header.bank_link == fev.banks[0].link).expect("bank link").0;
        for g in &fev.groups {
            visit(g, &mut |e: &Event| {
                kinds[(e.kind == EVENT_KIND_SIMPLE) as usize] += 1;
                assert!(e.props.priority() <= 256, "{}", e.name);
                assert!(e.props.max_distance() >= e.props.min_distance());
                assert!(e.sound_def_refs().iter().all(|&r| (r as usize) < fev.sound_defs.len()));
                assert!(fev.category_names().contains(&e.category.as_str()));
            });
        }
        for sd in &fev.sound_defs {
            for w in &sd.waves {
                waves += 1;
                match fsb.samples.get(w.fsb_index as usize) {
                    None => oob += 1,
                    Some(s) => name_ok += w.file.rsplit('/').next().unwrap().eq_ignore_ascii_case(&s.name) as usize,
                }
            }
        }
    }
    assert_eq!((waves, name_ok, oob), (403, 379, 3));
    assert_eq!(kinds, [41, 214]);
}

fn visit(g: &EventGroup, f: &mut impl FnMut(&Event)) {
    g.events.iter().for_each(&mut *f);
    g.children.iter().for_each(|c| visit(c, f));
}

#[test]
fn fev_frontendmenu_details() {
    let Some(p) = audio("menu/frontendmenu.fev") else { return };
    let fev = Fev::parse(&std::fs::read(p).unwrap()).unwrap();
    assert_eq!(fev.project, "FrontEndMenu");
    assert_eq!(fev.category_names(), ["master", "music", "HUD"]);
    let paths = fev.event_paths();
    assert_eq!(paths[0], "_Template/Template");
    assert!(paths.contains(&"Menu/Rewind".to_string()));
    let find = |n: &str| fev.groups.iter().flat_map(|g| g.events.iter()).find(|e| e.name == n).unwrap();
    let rewind = find("Rewind");
    assert_eq!(fev.sound_defs[rewind.sound_def_refs()[0] as usize].name, "/MENU/rewind");
    assert_eq!((rewind.props.fade_in_ms(), rewind.props.fade_out_ms()), (800, 600));
    let toggle = find("Vehicle_toggle");
    assert_eq!(fev.sound_defs[toggle.sound_def_refs()[0] as usize].name, "/MENU/LR_toggle");
    assert_eq!(toggle.tail_strings(), ["param00"]);
    let m5 = find("Music_Level_5");
    let names: Vec<_> = m5.sound_def_refs().iter().map(|&r| fev.sound_defs[r as usize].name.as_str()).collect();
    assert_eq!(names, ["/Music/front end level 5", "/Music/front end level 5_intro"]);
}

#[test]
fn dynamic_mixer_xml() {
    let Some(x) = out("audio/xml/dynamicmixer.xml") else { return };
    let m = DynamicMixer::parse(&x).unwrap();
    assert_eq!((m.groups.len(), m.stacks.len(), m.default_presets.len(), m.presets.len()), (16, 9, 4, 67));
    assert!(m.groups.iter().all(|g| g.dsp_slots.len() == 7));
    let tags: std::collections::BTreeMap<&str, usize> =
        m.groups.iter().flat_map(|g| &g.dsp_slots).fold(Default::default(), |mut a, s| {
            *a.entry(s.as_str()).or_default() += 1;
            a
        });
    assert_eq!(tags["Empty"], 87);
    assert_eq!(tags["BlackRock_VolumeMeter"], 16);
    assert_eq!(tags["FMod_Lowpass"] + tags["Fmod_Lowpass"], 4);
    assert_eq!(m.stacks[0].name, "Frontend");
    assert_eq!(m.stacks[0].priority, Some(Priority::Value(10)));
    assert_eq!(m.stacks[0].transition, Some(Transition { time: 200.0, curve: 0.5 }));
    assert_eq!(m.preset_priorities, ["NOTUSED"]);
    assert!(m.presets.iter().all(|p| p.priority == Some(Priority::NotUsed) || matches!(p.priority, Some(Priority::Value(_)))));
    assert_eq!(m.presets.iter().filter(|p| p.reverb_preset.is_some()).count(), 2);
}

#[test]
fn engine_states_xml() {
    let Some(x) = out("_unnamed/6c69a975.txt") else { return };
    let e = EngineStates::parse(&x).unwrap();
    assert_eq!(e.states.len(), 1);
    let nd = &e.states[0];
    assert_eq!(nd.name, "NormalDriving");
    let subs: Vec<_> = nd.sub_states.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(subs, ["Skidding", "RevLimiter", "GearUpWobble", "GearChangeUp", "GearChangeDown"]);
    assert_eq!(nd.sub_states[0].is_and_state, Some(true));
    assert_eq!(nd.sub_states[2].is_and_state, Some(false));
    assert_eq!(nd.float_parameters.len(), 345);
}

/// Frames with scalefactor index 63 (forbidden by ISO, tolerated by FMOD and ffmpeg) occur in this bank: all samples must decode to their FSB length.
#[test]
fn collision_bank_decodes_fully() {
    let Some((fsb, path)) = open_fsb("collision/debug_collision.fsb") else { return };
    for (i, s) in fsb.samples.iter().enumerate() {
        let r = fsb.sample_range(i).unwrap();
        let d = decode_mpeg(&read_range(&path, r)).unwrap_or_else(|e| panic!("sample {i} {}: {e:?}", s.name));
        assert_eq!(d.frames(), s.length_samples as usize, "{}", s.name);
    }
}

/// `supercar_04.tonic`: structure parses to the last byte, and the decoder's running state meets the encoder's block headers.
#[test]
fn tonic_bank_supercar_04() {
    let p = Path::new(env!("CARGO_MANIFEST_DIR")).canonicalize().unwrap().join("../../out/resident/_unnamed/3eee37cc.bin");
    let Ok(d) = std::fs::read(p) else { return };
    let b = TonicBank::parse(&d).unwrap();
    assert_eq!((b.sample_rate, b.sweeps.len(), b.one_shots.len(), b.loops.len()), (44100, 2, 19, 2));
    assert_eq!((b.sweeps[0].kind, b.sweeps[0].grains.len(), b.sweeps[1].kind, b.sweeps[1].grains.len()), (0, 824, 1, 504));
    let first = b.sweeps[0].grains[0][0];
    assert_eq!((first.samples, &first.decode()[..3]), (3624, &[12340, 12351, 12381][..]));
    let mut blocks = 0;
    for s in &b.sweeps {
        for it in s.grains.iter().flatten().chain(&b.one_shots).chain(&b.loops) {
            let pcm = it.decode();
            assert_eq!(pcm.len(), it.samples as usize);
            for (k, blk) in it.data.chunks_exact(32).enumerate().skip(1) {
                let (head, last) = (i16::from_be_bytes([blk[2], blk[3]]), pcm[k * 56 - 1]);
                assert_eq!(head, last);
                blocks += 1;
            }
        }
    }
    assert!(blocks > 40_000, "{blocks}");
}
