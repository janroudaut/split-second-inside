//! Engine sound of the player's car on the default output device (WASAPI through `cpal`), feature `audio`, Windows only.
//! Recording: `TruckEngine` of the generic power-play bank (the only engine recording in the banks, docs/42); gear table:
//! `Engine_States.xml` + `Supercar_States.xml` from the resident archive.
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use ss_assets::ark::ArkSource;
use ss_audio::backend::{AudioBackend, RenderFn};
use ss_audio::engine::{EngineModel, EngineSound, EngineVoiceMap, GearTable};
use ss_audio::mixer::{Clip, Mixer, VoiceParams};
use ss_audio_formats::{decode_mpeg, EngineStates, Fsb};
use ss_sandbox::archives::entry;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;
use std::sync::{Arc, Mutex};

pub struct CpalBackend {
    rate: u32,
    channels: usize,
    device: cpal::Device,
    stream: Option<cpal::Stream>,
}

impl CpalBackend {
    pub fn new() -> Result<Self, String> {
        let device = cpal::default_host().default_output_device().ok_or("no output device")?;
        let cfg = device.default_output_config().map_err(|e| e.to_string())?;
        if cfg.sample_format() != cpal::SampleFormat::F32 {
            return Err(format!("output format {} is not f32", cfg.sample_format()));
        }
        Ok(CpalBackend { rate: cfg.sample_rate(), channels: cfg.channels() as usize, device, stream: None })
    }
}

impl AudioBackend for CpalBackend {
    fn sample_rate(&self) -> u32 {
        self.rate
    }

    fn start(&mut self, mut render: RenderFn) -> Result<(), String> {
        let config = cpal::StreamConfig { channels: self.channels as u16, sample_rate: self.rate, buffer_size: cpal::BufferSize::Default };
        let ch = self.channels;
        let mut stereo = Vec::new();
        let stream = self
            .device
            .build_output_stream(
                config,
                move |out: &mut [f32], _| {
                    stereo.resize(out.len() / ch * 2, 0.0);
                    render(&mut stereo);
                    for (o, s) in out.chunks_mut(ch).zip(stereo.chunks(2)) {
                        o.fill(0.0);
                        o[0] = s[0];
                        if ch > 1 {
                            o[1] = s[1];
                        }
                    }
                },
                |e| eprintln!("audio: {e}"),
                None,
            )
            .map_err(|e| e.to_string())?;
        stream.play().map_err(|e| e.to_string())?;
        self.stream = Some(stream);
        Ok(())
    }
}

pub struct EngineAudio {
    mixer: Arc<Mutex<Mixer>>,
    sound: EngineSound,
    _backend: CpalBackend,
}

impl EngineAudio {
    pub fn open(game: &Path, resident: &dyn ArkSource) -> Result<Self, String> {
        let bank = game.join("data/audio/release/genericpowerplays/debug_genericpowerplays.fsb");
        let err = |e: std::io::Error| format!("{}: {e}", bank.display());
        let mut f = std::fs::File::open(&bank).map_err(err)?;
        let mut head = vec![0u8; 0x30];
        f.read_exact(&mut head).map_err(err)?;
        let mut buf = vec![0u8; Fsb::headers_len(&head).ok_or("bad FSB")?];
        f.seek(SeekFrom::Start(0)).map_err(err)?;
        f.read_exact(&mut buf).map_err(err)?;
        let fsb = Fsb::parse(&buf).map_err(|e| format!("{e:?}"))?;
        let i = fsb.samples.iter().position(|s| s.name == "TruckEngine.wav").ok_or("TruckEngine.wav not in the bank")?;
        let r = fsb.sample_range(i).ok_or("sample range")?;
        let mut payload = vec![0u8; (r.end - r.start) as usize];
        f.seek(SeekFrom::Start(r.start)).map_err(err)?;
        f.read_exact(&mut payload).map_err(err)?;
        let d = decode_mpeg(&payload).map_err(|e| format!("{e:?}"))?;
        let clip = Clip { data: d.samples.into(), channels: d.channels, rate: d.sample_rate, loop_frames: None }.crossfade_looped(4000);

        let mut settings: Vec<(String, f32)> = Vec::new();
        for p in ["audio/tonic/_cartypespecific/engine_states.xml", "audio/tonic/_cartypespecific/supercar_states.xml"] {
            let x = entry(resident, p).ok_or_else(|| format!("{p} not in the resident archive"))?;
            let text: String = x.iter().map(|&c| c as char).collect();
            let es = EngineStates::parse(&text).map_err(|e| format!("{p}: {e:?}"))?;
            settings.extend(es.states.iter().flat_map(|s| s.float_parameters.iter().map(|p| (p.name.clone(), p.value))));
        }
        let table = GearTable::from_settings(|n| settings.iter().rev().find(|(k, _)| k == n).map(|x| x.1)).ok_or("no gear table")?;

        let mut backend = CpalBackend::new()?;
        let mixer = Arc::new(Mutex::new(Mixer::new(backend.sample_rate())));
        let map = EngineVoiceMap { ref_rpm: 1000.0, idle_rpm: table.idle_rpm, max_rpm: 6500.0, min_pitch: 0.5, max_pitch: 6.5, off_load_gain: 0.6, full_load_gain: 1.0 };
        let voice = mixer.lock().map_err(|e| e.to_string())?.play(clip, VoiceParams::default(), true);
        let sound = EngineSound::new(EngineModel::new(table), &map, voice);
        let m = mixer.clone();
        backend.start(Box::new(move |out| match m.lock() {
            Ok(mut m) => m.render(out),
            Err(_) => out.fill(0.0),
        }))?;
        Ok(EngineAudio { mixer, sound, _backend: backend })
    }

    /// Once per game tick (`dt` = 1/60 s).
    pub fn feed(&mut self, speed_mph: f32, throttle: f32, dt: f32) {
        if let Ok(mut m) = self.mixer.lock() {
            self.sound.update(&mut m, speed_mph, throttle, dt);
        }
    }
}
