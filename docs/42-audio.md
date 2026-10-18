# 42 — Audio: what the game plays, and the `ss-audio` crate

Phase 2, task P8a. [Chapter 9](review/09-audio.md) answered *how the executable talks to FMOD* (92 of 1,114 functions, a command queue, a studio mixer);
[doc 28](28-audio-and-gfx-format-crates.md) decoded the file formats. This document adds three things: **what is in the banks and the event projects**
(measured end to end: every sample decoded), **how the engine sound is designed** (it is not an FMOD event), and the **playback core** `ss-audio` with an output
backend. Marks: **[obs]** measured by [`specs/checks/check_audio_crate.py`](../specs/checks/check_audio_crate.py) (about 3.5 min, decodes the 2 GB of audio); **[inf]**
inferred; **[?]** open. Nobody listened to anything: every statement about sound is a number measured on a rendered file.

## 1. What the game plays

### 1.1 The banks, fully decoded **[obs]**

`cargo run --release -p ss-audio --example dump_banks` decodes every sample of the 15 `.fsb` banks to `out/audio/<bank>/NNN_name.wav` (git-ignored) and writes
`out/audio/manifest.tsv`.

| Figure | Value |
|---|---|
| samples decoded | 422 of 422 (`mp2` Layer II is the only codec in the data) |
| frames | 557,694,720; **every decoded frame count equals the FSB sample length**, channels and rate equal the header |
| audio duration | 12,606 s (3 h 30 min) |
| WAV size (16-bit) | 2,166,147,208 bytes |
| formats | 304 stereo 44.1 kHz, 65 mono 44.1, 42 mono 48, 4 + 4 at 22.05, 1 + 1 at 32, 1 stereo 48 |
| largest banks | `music` 149 samples / 430 M frames (9,754 s, 2 h 43 min of the 3 h 30 min), `global_streamed` 79, `debug_particles` 47 |

The decoder needed one fix to reach 422: **frames may carry scalefactor index 63**, which ISO 11172-3 forbids and which `ss-audio-formats` rejected (samples 2, 6, 7, 9 and 16 of
`debug_collision` are among those that fail without the fix). ffmpeg reads it **[obs]** and FMOD evidently does too **[inf]** (the encoder produced it, the game plays it); the crate now uses the formula's value `2^(1 - 63/3)`. Against ffmpeg (raw payload through the `mp3`
demuxer) **290 samples** reach the same frame count and differ by at most **1 LSB** after rounding; for the other **132** ffmpeg returns a different frame count (fewer frames in the cases looked at, one sample returns nothing), cause not established, so those are checked by length only **[?]**.

No PCM, no IMA ADPCM, no Vorbis, no XMA sample exists in the shipped banks, so no new codec was written: `decode_pcm8/16` and `decode_ima_adpcm_xbox` stay as they are in `ss-audio-formats` (synthetic tests only).

### 1.2 The events: 255 in 7 projects **[obs]**

`cargo run --release -p ss-audio --example list_events` writes `out/audio/events.tsv` (project, group path, event, kind, category, parameter names, layer sound definitions
with their first wave file, volume, priority, maximum distance, maximum playbacks).

| Project | Events | What it holds |
|---|---|---|
| `Music` | 109 | the soundtrack, see below |
| `Global_Streamed` | 73 | speech (57 events: the tutorial lines and championship ending in 7 languages, plus `RadioSpeech`), ambience (5, `GENERAL_AMBIENCE_AFTERNOON` per level), camera (9: `StartGrid/*`, `CamReSpotCrash Loop`), landing-plane power play |
| `FrontEndMenu` | 28 | menu clicks and toggles (23 `HUD`), 5 music events |
| `DEBUG_Collision`, `DEBUG_GenericPowerPlays`, `DEBUG_Surface`, `DEBUG_particles` | 14, 18, 4, 9 | impacts (`Generic/CarHit/ObjectHit`, crash-cam variants, take-down), explosions, cranes and swooshes, tyre and landing surfaces, particles (`fire`, `smoke`, `debris`, `dust`, `explosion`, `sparks`) |

Music structure (**[obs]**, the Music project): `InGame_Track_01..12, 14, 15` (14 tracks) each define **`RaceSection01`, `RaceSection02`, `RaceSection03`,
`RaceSectionDash`, `ResultScreen`**; the first three are the intensity layers `SSnn/intensity_1..3` of one piece, `RaceSectionDash` is the shared "dash to finish" loop.
`Survival_Track` and `Airstrike_Track` have `RaceSection01..07` + `SuddenDeath` + `ResultScreen`; `Tutorial_Track`, `Elite_Track`, `PreRace`, `FrontEnd/Credits`, `FinishStingers`
(1st, 2nd, 3rd, lose, championship win and lose) and `Takedown` complete the 109. How the game moves between the sections is code (`Music/%s/ResultScreen` strings,
`0x83e280`), not an FMOD parameter **[inf]**.

### 1.3 Event parameters: almost none, and no RPM **[obs]**

The only parameter names in the seven projects are **`speed` / `Speed`** (particles `fire`, `smoke`, `debris`, `fire_hyperreal`, `dust`, `explosion`; surface `Tyre_Left`,
`Tyre_Right`) and `param00` (the menu events `Vehicle_toggle`, `Music_Level_5`). Their ranges and curves are in the undecoded event tails ([doc 28](28-audio-and-gfx-format-crates.md) §1.3).
**No FMOD event has an RPM, load or gear parameter.** Only two event names mention an engine: `StartGrid/EngineBlips` (the start-grid engine revving, one stereo mix) and
`TELESCOPIC_CRANE/ENGINE`, the crane power play, which plays `TruckEngine.wav`.

### 1.4 The engine sound is the Tonic engine, not an event

The car engine is driven by `AudioStateMachine` and the `Tonic` granular engine ([chapter 9](review/09-audio.md) §6), with its data in the resident archive:
`Audio/Tonic/_CartypeSpecific/Engine_States.xml` (345 shared settings), `<Type>_States.xml` (gear table, volumes per type) and `_CarSpecific/<car>_Specific.xml`, joined by
`_StateEngine/<car>.xml`. What the settings say **[obs]** (`Engine_States.xml`, `Supercar_States.xml`, `Supercar_04_Specific.xml` read):

| Setting family | Meaning (from the comments in the files) | Values seen |
|---|---|---|
| `SettingGearCount`, `SettingGear_n_RpmLowEntry/HighExit/LowExit`, `_SpeedLow/_SpeedHigh` | a *fake* gearbox for the sound: gear n covers `SpeedLow..SpeedHigh` mph (a 0 to 120 mph scale) and sweeps the RPM from the entry value up to the exit value | supercar: 4 gears, 0-40, 40-80, 80-110 mph...; RPM 1000-5950, entries 4100, 4300, 4700 |
| `SettingsRevLimiterActivateRpm`, `RpmLow/High`, `RevLimiterSpeed`, `MinRepeatTime` | rev limiter: the RPM bounces between 5850 and 5900 from 6000 | 6000, 5850-5900, repeat 0.05-0.1 s |
| `SettingsBlipRpmSpeed`, `LowSpeedBlips` | maximum RPM change per second when blipping the throttle; below 15 mph the RPM can blip | 6000 rpm/s, 15 mph |
| `SettingsLostGear*`, `SettingsSkid*` | RPM fall and rise when traction is lost, skid threshold 0.2 | 3000-3500, 5700-6000 |
| `SettingsAggression*`, `SettingPowerLoad*`, `SettingSteadyPowerLoad` | four "aggression" bands (0, 0.5, 0.8, 1.0) blending exhaust, engine, thumper and boost volumes, low-pass, band-pass and saturation; a throttle stab adds a decaying burst | `PowerLoadScale` 0.5, `SteadyPowerLoad` 0.6 |
| `SettingGearUp/Down*`, `GearUpWobble*` | timing and volume of the neutral sweep between gears, wobble after an upshift | up 0.3-0.5 s, down 0.1-0.5 s |
| `SettingWeight*`, `SettingSpeedPitchUp`, `Low/HighRpmPitchUp` | pitch and volume changes from downforce and speed; semitones | 0 in the common file |
| pops, one-shots | over-run pops, gear engage and exit one-shots with ducking | per car |

So the vehicle state the sound reads is: **speed (mph), throttle/power load, skid, downforce (weight), gear-change state** and the RPM derived from them **[inf]**. The original steps
through gears with randomised timers and picks the next gear by "closest speed" (`SpeedHint`); the port computes the RPM as a function of speed (§2.3).

What the banks do **not** contain **[obs]**: the grain recordings of the cars. `Tonic/Tonic` and `Vehicles/Generic/Generic` are two of the eight projects the code loads that do not exist
in this install ([chapter 9](review/09-audio.md) §7.2), and the three samples whose name says engine are `TruckEngine` (crane, 3.6 s, mono 32 kHz, `debug_genericpowerplays`), `jet engine idle loop`
(airport, 4.3 s) and `ferry engine loop` (docks, 6.0 s). Where the game sources the car loops is therefore **[?]**: the fidelity limit of this work (§4).

### 1.5 Where FMOD is called

Unchanged from [chapter 9](review/09-audio.md) §2 (**[obs]**, `check_audio.py`): 92 imports (66 `fmodex.dll`, 26 `fmod_event.dll`), 15 to 20 `EventSystem`/`EventProject`/`EventGroup` calls through the
virtual table, `LLAudio2` (`0x8621a0`-`0x86f010`) is the only caller outside the 18 home-made DSPs, 3D positioning done by `Audio::Voice::cVoice3D` (64 voices) and `cVoice2D` (32).
RTTI census: `LLAudio2` 35 classes, `Audio::*` 74, `DynamicMixer` 21, `AudioStateMachine` 11. The port replaces the FMOD layer; the minimum surface it must offer is listed in
chapter 9 §9.

## 2. The `ss-audio` crate

Pure Rust, no dependency, `#![forbid(unsafe_code)]`, no I/O (the example programs read files), builds for `wasm32-unknown-unknown` **[obs]**, 10 unit tests.

```mermaid
flowchart LR
    FSB["ss-audio-formats<br/>FSB4 + Layer II"] -->|"Clip (f32 PCM)"| MIX
    XML["Engine_States.xml<br/>*_States.xml"] -->|"settings by name"| GT["GearTable"]
    CAR["vehicle state<br/>speed mph, throttle"] --> EM["EngineModel<br/>RPM slew, load"]
    GT --> EM
    EM -->|"rpm, load"| EV["EventInstance<br/>parameters + curves"]
    EV -->|"gain, pitch"| MIX["Mixer<br/>voices, loop, pan"]
    SP["spatial<br/>radii, pan, Doppler"] -->|"gain, pan, pitch"| MIX
    MIX -->|"render(block)"| BE["AudioBackend trait"]
    BE --> CP["cpal (ss-native, feature audio, Windows)"]
    BE --> WA["WebAudio (ss-web) [?]"]
```

| Module | Content |
|---|---|
| `mixer` | `Clip` (shared PCM, optional `[start, end]` loop, `crossfade_looped` for a seamless whole-clip loop), `Mixer` (voices, pitch by linear-interpolated resampling to the device rate, loop wrap, constant-power pan, linear gain ramp across each block, one-shots freed at the end) |
| `spatial` | `spatialize(listener, emitter, doppler_scale)`: gain 1 inside the inner radius to 0 at the outer radius, pan from the listener's right vector, Doppler from the radial velocities. The radius law is **[inf]** (the original `cVoice3D` carries inner/outer radii; the curve was not decoded) |
| `event` | `EventDef` (ranged parameters, `Binding`s from a parameter to Volume or Pitch through a piecewise-linear `Curve`), `EventInstance::set/volume/pitch` (the product of the bound curves). Definitions are built in code: the FEV parameter tails are not decoded |
| `engine` | `GearTable::from_settings(name -> value)`, `EngineModel` (RPM follows the speed-derived target at `SettingsBlipRpmSpeed`, load follows the throttle), `engine_event` (rpm to pitch, rpm and load to volume), `EngineSound::update(mixer, speed_mph, throttle, dt)` |
| `backend` | `AudioBackend { sample_rate, start(render) }`: the device owner pulls interleaved stereo blocks |
| `wav` | 16-bit RIFF bytes, used by the offline renders |

### 2.1 Output backends

- **Native**: `ss-native/src/audio.rs` (`cpal` 0.18, WASAPI), behind the Cargo feature `audio` and `cfg(windows)`; `cpal` is a Windows-only optional dependency, so the Linux build is unchanged
  (cpal needs `alsa.pc` there, which is not installed). **[obs]** `cargo check --target x86_64-pc-windows-gnu -p ss-native --features audio` passes without any global installation. It is **not run**:
  no sound device is available to the work. `EngineAudio::open` loads `TruckEngine` and the gear table from the resident archive; `feed(speed_mph, throttle, dt)` is called once per update in the
  `--level` window from the car's `Report.speed_mph` and `Controls.throttle`.
- **Web**: not written. An `AudioWorklet` or `ScriptProcessorNode` through `web-sys` would implement the same trait; it cannot be tested here (no browser audio, no `wasm-bindgen` CLI) **[?]**.

### 2.2 The 3D and mixer model compared with the original **[inf]**

The original calls no `set3DAttributes`; the studio's voices compute radii, cone, Doppler and filters and write volume, pitch and speaker levels to FMOD. `spatialize` plays that role; the cone, the
distance low-pass, occlusion, per-event reverb and the `DynamicMixer` groups (16 groups, 67 presets) are not ported.

### 2.3 The RPM function

For a gear table with gears `g`, `target_rpm(v) = lerp(RpmLowEntry_g, RpmHighExit_g, (v - SpeedLow_g)/(SpeedHigh_g - SpeedLow_g))`, capped at the limiter RPM, where `g` is the first gear with
`v < SpeedHigh_g`. This is the port's reading of the table **[inf]**: the original randomises the time spent per gear and the entry RPM; here a shift is a jump of the target that the 6000 rpm/s slew
turns into a fall of about 0.2 to 0.4 s.

## 3. The engine sweep **[obs]**

`cargo run --release -p ss-audio --example engine_sweep` renders 10 s at 44.1 kHz stereo: speed 0 to 130 mph linearly, throttle 1, `Supercar_States.xml` gear table (4 gears, shifts at 40, 80, 110 mph),
`TruckEngine` as the only recording (made seamless by an equal-power cross-fade of 4000 frames, played at pitch `rpm / 1000` between 0.5 and 6.5). Files: `out/audio/engine_sweep.wav`, `engine_sweep.tsv`.

- **Length and level**: 441,000 frames (10.000 s); peak 0.663 of full scale; RMS 0.179.
- **Control track**: gear 1 up to 40 mph (RPM 1000 to 5950), gear 2 from 40 (4100 to 5900), gear 3 from 80 (4300 to 5900), gear 4 from 110; the RPM is within 1000..6000 everywhere; at the three shifts the sampled RPM goes
  5560 (2.83 s) then 4290 (3.40 s), 5616 (5.67 s) then 5351 (6.24 s, still falling) and 5625 (8.50 s) then 4957 (9.07 s); the control track is sampled every 0.567 s.
- **Spectrum** (8192-point Hann windows every second): the recording is a steady low-frequency line spectrum, strongest line **43 Hz** (with lines at 79, 99 and 119 Hz; autocorrelation fundamental 20 Hz,
  RMS stable within 0.28 to 0.31 over its 3.6 s). In the sweep the strongest line above 30 Hz sits at 43 Hz at idle and rises with the playback ratio: dividing it by the ratio gives 35 to 42 Hz in all nine windows,
  i.e. the pitch follows the RPM as designed. The energy below 200 Hz falls from 76 % (idle) to 45-50 % in most windows and below 1 % in two (t = 5.7 and 7.9 s, line at 221 Hz, 72-78 % of the energy in 200-1000 Hz); 1-4 kHz holds 7 to 15 % (9.6 % at idle). The sweep gets brighter but stays inside the recording's band, because resampling only scales it. The spectral centroid goes from 383 Hz (idle) to 1.2 to 1.8 kHz above 3,000 rpm.
- **Not claimed**: that it sounds like a Split/Second car. A crane engine pitched by up to 6.5 is a stand-in; the original blends several grain layers, exhaust and engine channels, saturation and band-pass
  filters per aggression band, none of which is in the port yet.

## 4. Open items

- **[?]** The source of the car engine grains (the `Tonic` and `Vehicles/Generic` projects are absent from the install). An engine layer set (idle, mid, high loops cross-faded by RPM) needs them.
- **[?]** FEV event tails (layers, parameter ranges, envelopes): `EventDef` is hand-built; `speed` curves of the particle and tyre events are the first candidates.
- **[?]** 132 samples where ffmpeg disagrees on the frame count; the crate's count equals the FSB length for all 422.
- **[?]** WebAudio backend; running the Windows backend on a device.
- **[inf]** radius law, Doppler scale, constant-power pan law, loop cross-fade length.
- Not ported: the `DynamicMixer` groups and presets, the 18 home-made DSPs, reverb zones, the 52-command queue (a plain function call replaces it), music section switching, speech language selection.
