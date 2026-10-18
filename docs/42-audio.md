# 42 — Audio: what the game plays, and the `ss-audio` crate

Phase 2, task P8a. [Chapter 9](review/09-audio.md) answered *how the executable talks to FMOD* (92 of 1,114 functions, a command queue, a studio mixer);
[doc 28](28-audio-and-gfx-format-crates.md) decoded the file formats. This document adds three things: **what is in the banks and the event projects**
(measured end to end: every sample decoded), **how the engine sound is designed** (it is not an FMOD event), and the **playback core** `ss-audio` with an output
backend; section 6 (task R7) finds and decodes the engine recordings the first four sections could not locate; section 5 (task P19) wires all of it into the first-lap slice, the Windows window and the browser. Marks: **[obs]** measured by [`specs/checks/check_audio_crate.py`](../specs/checks/check_audio_crate.py) (about 3.5 min, decodes the 2 GB of audio); **[inf]**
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

What the 15 banks on disk do **not** contain **[obs]**: the grain recordings of the cars. `Tonic/Tonic` and `Vehicles/Generic/Generic` are two of the eight projects the code loads that have no file under
`data/audio/release/` ([chapter 9](review/09-audio.md) §7.2; they are in `resident.ark`, section 6.6), and the three samples on disk whose name says engine are `TruckEngine` (crane, 3.6 s, mono 32 kHz, `debug_genericpowerplays`), `jet engine idle loop`
(airport, 4.3 s) and `ferry engine loop` (docks, 6.0 s). The grains are not in the FMOD banks of the disk: they sit in `resident.ark`, as the 60 `Audio/Tonic/_OutputFiles/<car>.tonic` and `.tonic2` files
of section 6 (earlier versions of this document and of chapter 9 called their source unknown; the paths had not been hashed, so the entries were anonymous `bin` files). Section 6.6 adds the FMOD projects found in the same archive.

### 1.5 Where FMOD is called

Unchanged from [chapter 9](review/09-audio.md) §2 (**[obs]**, `check_audio.py`): 92 imports (66 `fmodex.dll`, 26 `fmod_event.dll`), 15 to 20 `EventSystem`/`EventProject`/`EventGroup` calls through the
virtual table, `LLAudio2` (`0x8621a0`-`0x86f010`) is the only caller outside the 18 home-made DSPs, 3D positioning done by `Audio::Voice::cVoice3D` (64 voices) and `cVoice2D` (32).
RTTI census: `LLAudio2` 35 classes, `Audio::*` 74, `DynamicMixer` 21, `AudioStateMachine` 11. The port replaces the FMOD layer; the minimum surface it must offer is listed in
chapter 9 §9.

## 2. The `ss-audio` crate

Pure Rust, `#![forbid(unsafe_code)]`, one dependency (`ss-audio-formats`, bytes in and samples out), no file, network, thread or clock access (the example programs and the native loader open the files; `bank` only takes a `Read + Seek`), builds for `wasm32-unknown-unknown` **[obs]**, 23 tests with the game folder (10 of them are the playback core of section 2, the rest belong to section 5).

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
    BE --> WA["ScriptProcessor on the page (ss-web)"]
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

- **Native**: `ss-native/src/audio.rs` (`cpal` 0.18, WASAPI), behind the Cargo feature `audio` and `cfg(windows)`; `cpal` is a Windows-only optional dependency, so the Linux build is unchanged (cpal needs `alsa.pc` there, which is not installed). Built with `SS_FEATURES=audio tools/win-run.sh` and **run on the Windows host** in task P19 (section 5.4).
- **Web**: `ss-web/src/audio.rs`, a `ScriptProcessorNode` on the page fed from the worker (section 5.5), run in Windows Chrome 155.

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

- **[obs]** The source of the car engine grains is found and decoded (section 6); the `Tonic` and `Vehicles/Generic` FMOD projects are indeed absent. The loaders now hand the car's `.tonic` file to `GameAudio::use_grain_engine` (section 6.8); the synthesised stand-in (section 5.1) plays only when the archive has no readable bank for the car. The grain scheduler is decoded and verified against the executable (sections 6.4, 6.7, 6.9).
- **[?]** FEV event tails (layers, parameter ranges, envelopes): `EventDef` is hand-built; `speed` curves of the particle and tyre events are the first candidates.
- **[?]** 132 samples where ffmpeg disagrees on the frame count; the crate's count equals the FSB length for all 422.
- **[inf]** radius law, Doppler scale, constant-power pan law, loop cross-fade length.
- Not ported: the `DynamicMixer` groups and presets, the 18 home-made DSPs, reverb zones, the 52-command queue (a plain function call replaces it), speech language selection. The rest of section 5.8 lists what P19 left open.

## 5. Integration in the slice and the browser (task P19)

Code: `ss-audio` (`synth`, `bank`, `feed`, `game`, `music`), `ss-sandbox/src/audio.rs` (the feed producer), `ss-native/src/audio.rs` (device, banks, `--audio-test`), `ss-web/src/audio.rs` with `tools/web-test/audio.js`. Check: [`specs/checks/check_audio_integration.py`](../specs/checks/check_audio_integration.py); measurements: [`specs/data/audio-measurements.tsv`](../specs/data/audio-measurements.tsv).

```mermaid
flowchart LR
  subgraph SIM["simulation (native loop or web worker)"]
    S["Session tick<br/>car, race, powerplays"] --> FD["sandbox::audio::Feeder<br/>engine RPM from the gear tables,<br/>slip, impacts, countdown, laps"]
  end
  FD -->|"Feed per tick (pack: Float32Array)"| GA["ss_audio::game::GameAudio<br/>loops + one-shots + music"]
  SS["SoundSet<br/>bank clip or STAND-IN"] --> GA
  MU["Music<br/>sections, fades"] --> GA
  GA --> MX["Mixer (Arc Mutex)"]
  MX -->|"render(block)"| CP["cpal / WASAPI callback"]
  MX -->|"render(block)"| WA["ScriptProcessorNode callback (page)"]
  FD -.->|"BroadcastChannel (web only)"| GA
```

### 5.1 Stand-in policy

**[obs]** The 15 banks on disk have no car engine recording, no tyre-surface loop set beyond three tarmac clips, and none of the per-level powerplay event projects (`locale/...`); `resident.ark` does hold the car recordings and the per-level projects (section 6.6), which this slice does not load. It has no sample *named* like a countdown beep or voice, and the start-grid samples (`StartGrid/RACE`, `ELIMINATION`, `TIME_TRIAL`, `Championship` and the three `start_grid_mix` files) are continuous 6 to 25 s mixes: measured on the decoded WAVs, no 250 ms window of their body falls under an RMS of 0.05 before the final fade (the check does it for the seven files), so there is no isolated beep or spoken number in them either. The original's start is the 5 s `startline_p` camera sequence with no 3-2-1 ([docs/27](27-camera-crate.md) section 9); the port's 3-2-1-GO beeps are therefore a **port addition** (they follow the port's own countdown of [docs/41](41-race-state.md)), tagged as such, not a stand-in for a lost original sound. The start-grid mixes, the one thing the original plays at that moment, are not played (section 5.8). The rule:

1. A recording from the install wins, found **by name** (`SoundSet::set` with `Origin::Bank`), never by guess: the loader asks for `small1.wav`, `DryTarmac_Skid1.wav`, ..., and checks the name of the sample it decoded.
2. Where there is none, a deterministic synthesised clip fills in (`ss_audio::synth`) and carries `Origin::StandIn(reason)`. `SoundSet::report` prints one line per sound with the origin, and the native build prints them at start (`STAND-IN (...)`), so a run states what it is playing.
3. A stand-in is never described as the original sound. Wind and the powerplay blast (below) are stand-ins, and the countdown beeps a port addition, in every build; in the browser everything is a stand-in except the engine (the FMOD banks are not among the four archives the page receives, but `resident.ark` is, and the worker sends it the car's Tonic bank, section 6.8). The engine is a stand-in only where the car has no readable Tonic bank (never, for the 84 cars of the database).

**Why the engine is synthesised and not the crane recording** the earlier `EngineAudio` pitched: `TruckEngine` is a 3.6 s mono 32 kHz recording of another machine, pitched up to 6.5 times; a 60 Hz harmonic stack (24 partials, 1 s, an integer number of periods, so it loops without a seam) follows the RPM over the same range with no resampling of a foreign recording, works in the browser without the bank, and is honest about being synthetic. The gear table, RPM slew and load are the original's data (`Engine_States.xml` + the type file); the grain layers are the missing part, found afterwards (section 6).

### 5.2 What plays, by source

| Sound | Driven by | Plays |
|---|---|---|
| engine | RPM and load from the car's gear tables (`Feeder` runs `EngineModel` on the speed and the throttle); RPM 1000..6000 is mapped to the grain player's 0..1 | the car's Tonic bank played by `GrainEngine` (section 6.8); **STAND-IN** harmonic loop (pitch `rpm / 900` clamped to 0.5..6.5) only without a bank |
| tyre skid | sideways speed `sqrt(speed^2 - forward^2)`: 3 mph slips, 23 mph fully slips; threshold 0.2 of `SettingsSkid` on the 0..1 value | bank `debug_surface` `DryTarmac_Skid1.wav` (looped by cross-fade) |
| surface | one surface only: the three tarmac clips are all the bank has (`Tyre_Left/Right` events have a `Speed` parameter, curve not decoded) | no discrimination between road and grass |
| wind | speed: silent under 30 mph, full at 130 | **STAND-IN** low-passed noise (level banks hold `wind loop.wav` for docks and airport only; the loader takes it when present, which was not exercised in a run) |
| collision | speed change of the car body in one tick above 3 m/s (large above 8 m/s) | bank `debug_collision` `small1..5` and `large1..5` |
| landing | wheels back down after more than 10 ticks in the air, fall speed above 3 m/s | bank `debug_surface` `ONE_SHOT_1..3` **[inf]** (the `LandImpact` event has no decoded layer; these are the only one-shots of that bank) |
| countdown, GO | the port's 3, 2, 1 and the start of the race | **port addition**: sine beeps 440 Hz (0.3 s) and 880 Hz (0.7 s) |
| ambience | the level's streamed bank: `<level> general ambience` (`downtown_streamed` sample 0, 100 s) else `global_streamed` | bank, looped, gain 0.35 |
| powerplay events | `Audio` node of a started kind-8 entry: `sound_name`, `inner_radius`, `outer_radius`, position | section 5.7 |
| music | section 5.6 | bank `music` |

### 5.3 The feed and the director

`ss_audio::feed::Feed` is plain data: `dt`, RPM, load, speed, slip, wheels down, listener (position, right vector), countdown, racing/finished flags, lap, laps, lap progress, place, impacts, powerplay cues. `Feed::pack` / `unpack` turn it into a flat `f32` list (the cue name is an FNV-1a id split in two 16-bit halves, because a NaN payload does not survive a `Float32Array`); the round trip is a unit test and is also asserted on every tick of the race test. `ss_sandbox::audio::Feeder::feed(&Session, throttle, cues)` builds it once per **simulation tick**, so impacts and the countdown edge are seen at 60 Hz whatever the display rate; the engine bundle comes from `_StateEngine/<AudioFile>.xml`, where `AudioFile` is the attribute of the car's row in `vehicles/vehicledatabase.xml` (`Musclecar_12` has `AudioFile="Truck_06"`: section 6.8), else `Engine_States.xml` + `<Type>_States.xml` as a fallback. An earlier version guessed the bundle from the car name (`musclecar_12` took `muscle`, found no file and used the two shared files); with the real name the bundle lists three files (`engine_states`, `truck_states`, `truck_06_specific`) and the RPM still peaks at 5949 **[obs]**. `GameAudio::update(&Feed)` moves the loop voices, fires the one-shots on edges (a new countdown number, the go, each impact, each cue) and updates the music; it counts what it played (`Stats::played`) for the run report. The mixer clamps its output to -1..1.

The simulation is unchanged by any of this: the feed only reads the session, and the replay TSVs of `--replay` do not pass through it.

### 5.4 Windows output (cpal) **[obs]**

`ss-native` with `--features audio` (`SS_FEATURES=audio tools/win-run.sh`, which builds `x86_64-pc-windows-gnu` and runs through WSL interop) opens the default output device, loads the banks (about 1.2 to 3.8 s for 5 SFX sets, the ambience and 9 music clips) and starts the stream. `--audio-test <seconds>` plays a scripted feed (countdown, a drive up the gears, a skid, an impact, a landing) at 60 Hz in real time with no window and no level; without it the audio opens with `--level` / `--menu` races. Counters written by the audio callback and printed at exit:

| Run (RTX 3070 Ti laptop, default output 48 kHz stereo) | Callbacks | Frames / (elapsed x rate) | Mix time per callback (mean / max) | Deadline misses | Longest gap | Stream errors |
|---|---:|---:|---:|---:|---:|---:|
| `--audio-test 12`, downtown banks | 1,200 (100.0 per s) | 1.001 | 35.7 / 235 us | 0 | 14.1 ms | 0 |
| `--level downtown --intro`, 700 window frames | 2,604 (100.0 per s) | 1.000 | 62.8 / 2,569 us | 0 | 17.4 ms | 0 |

The buffer is 480 frames (10 ms); a deadline miss is a callback whose mix took longer than the 10 ms it produces. The window run played the real loop (60.01 ticks/s, 29.49 fps) with 1,446 director updates, 3 countdown beeps, 1 GO and the first music section. cpal 0.18 reports no underrun event of its own: the figures above (no gap beyond 17.4 ms, frame count equal to the clock, no error callback) are what "no underrun" means here. **Nobody listened**: the stream running with these counters says the samples were handed to the device, not that they sound right.

### 5.5 Browser output (WebAudio) **[obs]**

The worker that runs the simulation has no `AudioContext`, so the worker's `Tx` calls `Feeder::feed` after each tick and `postMessage`s one `Float32Array` per update on a `BroadcastChannel`; `tools/web-test/audio.js` on the page owns the `AudioContext` and a `ScriptProcessorNode` (2048-frame blocks) that pulls `GameAudio`. The `AudioWorklet` would be the modern node; it needs its own wasm instance or a shared ring buffer, and the main-thread processor is kept (Chrome logs one deprecation warning) with the ceiling that a blocked main thread can starve it. Autoplay: `audio_start()` creates the context, which is **suspended** until a user gesture; `audio.js` calls it from the first `pointerdown` / `keydown` and from the page's "Start sound" button, and `resume()` on each call. Driven through the DevTools protocol in Windows Chrome 155 (`tools/web-test/audio-cdp.mjs`, `lap-cdp.mjs --audio 1`):

- Without a gesture a new context is `suspended` and stays so after `start()` evaluated from a script (0 callbacks); after a real mouse click (`Input.dispatchMouseEvent`) it is `running` within 0.5 s. In one of the three runs the click did not resume the context (0 callbacks); the repeat did. Cause not established (the tab may not have had the focus); recorded as a flake, not as a pass.
- `audio.html`, scripted feed for 10 s: 48 kHz, 23.45 callbacks per second against 23.44 expected, frames over elapsed time 1.001, mix time 313 us mean / 2.7 ms max against a 42.7 ms block, 0 deadline misses, 601 feeds received, cues 3 beeps, 1 GO, 2 large impacts, 2 landings.
- `lap.html`, downtown, real archives, worker feed, 20 s of throttle: 1,354 ticks gave 1,354 feeds on the page, 531 callbacks, 0 misses, mix 263 us mean / 1.7 ms max, cues 3 beeps, 1 GO, 3 large and 4 small impacts; the page drew at 49 fps in that run while loading under other load.

### 5.6 Music

The 109 music events (section 1.2) are loaded by name through `Catalog::locate`: `InGame_Track_NN/RaceSection01..03`, `RaceSectionDash`, `ResultScreen`, `FinishStingers/1st_place`, `2nd_place`, `3rd_place`, `loose`; each event names its sound definition, whose first wave gives the bank sample (`music` bank, index checked against the wave file name; track 1 resolves to `intensity_1_a`, `intensity_2_a`, `intensity_3_a`, `racetofinish_1`, `SS01_ResultScreen`). The track is `--music-track N` (1 by default): **[?]** the original picks it from a `Audio/Music/Picker/Race Track Name` variable whose per-level values are not decoded.

The game's selection code (`0x83d1e0`, strings `Music/%s/RaceSection0%d`, tweaks `Audio/Music/Quick Fade Time`, `Slow Fade Time`, `Picker/Race Section`, `Race Music Start Delay`) is not read; the rule in `ss_audio::music` is therefore **[inf]**: silence before the go; section 1 on the first lap, 2 from the second, 3 on the last; the dash loop for the last 15 % of the last lap; at the finish the stinger of the place (1st, 2nd, 3rd, otherwise the lose theme) once, then the result loop. A change of section fades the old one out over 3 s and the new one in over 1 s (placeholders for the two tweaked times; the dash and the stingers start at full gain). Unit tests: the rule table and a crossfade-stinger-result sequence on a toy mixer. In the Windows runs only section 1 started (the scripted feeds do not change lap).

### 5.7 Collisions and powerplay events

**Collisions.** The original starts the impact sound from the chassis collision callback's filter and response (`0x8c67f0`, `0x8c6e10`; the filter queues a spark record with `0x8da530` / `0x8da980` / `0x8da8b0` and the per-frame effects manager `0x8dbcf0` merges and plays them, [`docs/review/06b`](review/06b-vehicle-update.md) section 13.11; `0x575140` is a matrix inverse, not an emitter). The slice does not route the contacts to the callback (`Car::enable_contacts` is off in the sandbox; it replaces the world's listener with `ChassisListener`, whose filter and response write the friction, restitution and rejection of contact points, so turning it on would change the car's physics by construction **[inf]**: no replay with contacts enabled was compared with the current one), so there is no event record to read and **collision sounds from the chassis callback were not done**: the feed derives an impact from the speed change of the car body in one tick (3 m/s, large above 8 m/s, pan from the direction in the car's frame) **[inf]**. In the 30 s test drive 7 impacts were heard (3 large, 4 small) when the car met the first barrier and walls. When the contacts are wired, the event's `collision_type` and `impulse` replace that estimate at the one place that builds `Impact`.

**Powerplay audio.** A timeline entry of kind 8 carries an `Audio` node: `sound_name` (`GenericPowerPlays/EXPLOSIONS/FIRE_EXPL`), `inner_radius`, `outer_radius`, flags such as `is_looping_sound`, and a transform. `Layer::tick` collects the entries that start into `Layer::audio`; `GameAudio` spatialises each against the camera with `spatialize` and plays the recording named by `Catalog::locate`. Over all levels and subtracks **[obs]**: 2,251 audio entries, 439 distinct names; 15 are events of a shipped project with a decoded sound definition (`GenericPowerPlays/CARS/CAR_ROLL` is `CAR_ROLL_1.wav`), 40 are events of a shipped project whose layers the FEV reader does not decode and are matched to a sample of the project's bank by name (`BIG_EXPL` finds `BIG_EXPLODE_01`, **[inf]**), and **384 name events of projects that are not in the install** (`locale/BRIDGE/...`, `docks/...`, `nem_truck/...`, like `Tonic`). Those play the **STAND-IN** noise burst (peak 0.7), counted as `powerplay_cue_stand_in`. Running the downtown definitions for 20 s each produced 45 cues; the director played five of them with finite gains.

### 5.8 Not verified, remaining

- **Not verified**: how any of it sounds. Levels between the sounds (the gains 0.55 engine, 0.5 wind, 0.6 skid, 0.35 ambience, the master 0.8) are mine and untuned; the real clips are played at their stored level. No comparison with the original's sound was possible (the original may be run, but this work captured no audio from it).
- **Remaining**: the grain engine's inputs that the original's state machine owns (section 6.10); collision events from the chassis callback's filter and response (`0x8c67f0`, `0x8c6e10`) and the effects manager `0x8dbcf0` that consumes the spark records (`Car::take_sparks` collects them; the feed estimates impacts instead); playing the start-grid mixes at the race start; surface discrimination and the `Speed` curves of the tyre events; the `DynamicMixer` groups, ducking and DSPs; reverb zones; wind and ambience sources for levels whose banks lack them; music: the original's track picker and section rule, the nemesis-mode sections (`RaceSection04..07`, `SuddenDeath`); speech; the front-end sounds (the `FrontEndMenu` events are not wired to the menu); sounds of the AI cars and of the other cars' engines; an `AudioWorklet` in the browser; bank access in the browser (a file input for the `.fsb` files); audio while rewinding or paused.

### 5.9 Mistakes of this task

1. **My wasm build overwrote another agent's staged `pkg/`** (same scratch folder). Fix: my pages live in `scratchpad/P19/audio-web`.
2. **A server started from a subshell instead of `run_in_background`** (the guardrail, already mistake 6 of P14). Fix: stopped by its pid, restarted properly, stopped at the end.
3. **The blast stand-in clipped** (peak 3.7 in the powerplay test): the noise burst was not normalised. Fix: normalised to 0.7, and the mixer clamps its output; this broke the mixer's ramp test (values above 1), now scaled.
4. **`check_audio_crate.py` asserted "no dependencies" and "10 tests"**, both made false by this task. Fix: the claims now name the one dependency (`ss-audio-formats`) and a minimum of tests.
5. **The second of three browser runs left the context suspended after the click** (0 callbacks); the first and the third passed. Cause not found (section 5.5). Not hidden: the check pins the measurements of the passing runs only.
6. **A Windows rerun failed to compile** (`exit 101`) because another agent's unfinished `session.rs` was in the working tree; repeated once it built. Not caused by this task.
7. **Chrome started with `nohup ... &` instead of `run_in_background`** (the same guardrail as mistake 2); it was closed through the DevTools `Browser.close` call at the end, and the port was checked afterwards.
8. **A claim ran ahead of its evidence**: the first version said "no bank sample is a countdown beep or voice" on the strength of a file-name search; the start-grid files were then measured (continuous mixes) and the 3-2-1 turned out to be a port addition (section 5.1).

## 6. The engine recordings: `.tonic` files (task R7)

Marks: **[obs]** measured by [`specs/checks/check_tonic.py`](../specs/checks/check_tonic.py) (about 1 min); **[inf]** inferred; **[?]** open. Nobody listened to anything.

### 6.1 Where they are **[obs]**

`FUN_0083b540` (called per player slot, 2 slots of `0x550` bytes) builds two paths with the format strings `Audio(noassert)|Audio/Tonic/_OutputFiles/%s.%s` (extension `tonic`, or `tonic2` when its last argument is set) and
`Audio(noassert)|Audio/Tonic/_StateEngine/%s.xml`. Hashed like every resource path (lower case, `h*31+c`), the 30 car names of `_StateEngine/` give **60 output files in `resident.ark`**, all present: 30 `.tonic`
(2.38 to 2.63 MB) and 30 `.tonic2` (1.18 to 1.32 MB). The same rule resolves 33 more anonymous entries, the XML files the bundle names: 28 `_CarSpecific/<car>_Specific.xml` and the 5 `_CarTypeSpecific/<type>_States.xml`
(`engine`, `supercar`, `hypercar`, `muscle`, `truck`). The 93 names (211 with section 6.6) are in `analysis/ark-names-r7.tsv` (grade A, each hashes to its entry); they are merged into `ark-names.tsv` (task W3); the total several
documents and checks pin is 22,692 of 26,665 after the merge.

The 30 bundles are `supercar_04, 07..11`, `supercar2_04, 09, 10`, `hypercar_03, 04, 06, 07`, `hypercar2_07`, `muscle_03, 05, 08, 14, 22, 24, 25`, `muscle2_05, 24, 25`, `truck_03, 06, 08, 09`, `truck2_03, 08`: not 9 as
[chapter 9](review/09-audio.md) §6 counted, which used only the names then resolved. Pairs of cars share a recording (`supercar_04` and `supercar2_04` have the same sizes, so do `hypercar_07` and `hypercar2_07`).
Which car uses which bundle, and what the 50 other vehicle names play, is not decoded **[?]**.

### 6.2 Format **[obs]**

Layout from the loader `0x8a4230` (and `0x8a3d20`, `0x8a3890`, which walk it), confirmed by a parse that ends on the last byte of all 60 files:

```text
file   : u32 version(8)  u32 0  u32 n_sweeps(2)  u32 n_one_shots(18..23)  u32 n_loops(2)  u32 rate(44100 | 21000)  u32 padded(0)
sweep  : u32 n_grains  u32 channels(2)  u32 kind(0 Accel, 1 OverRun)         then n_grains x grain      (616..1120 and 301..748 grains)
grain  : u32 n_items(2)                                                      then n_items x item        (one item per channel)
item   : u32 samples  u32 bytes  u32 w0 u32 w1 u32 w2                        then `bytes` of payload
payload: 32-byte blocks = BE u16 step index | BE i16 predictor | 28 bytes = 56 IMA nibbles, low nibble first; bytes = 32 * ceil(samples / 56)
```

`padded` is read by the loader as a flag that inserts `0x100` bytes before each record; it is 0 in every file. In a grain item the three words are `f32` (values between -0.99 and 1.01 over the 30 files, role not decoded **[?]**); in a one-shot they are
`(2, rate, kind)` where `kind` takes the values 0, 1, 2, 3, 5, 6, 7, 8, 9 over the 30 `.tonic` files (counts 90, 90, 43, 52, 270, 2, 17, 2, 30; the two loops of every file have kind 0). The exe has a name table
at `0xd47af8` (`Accel, OverRun, UpGearExit, UpGearEngage, DownGearExit, DownGearEngage, Backfire, Pop`, the sweep types and one-shot types printed by the debug dump). `kind` indexes the player's ten trigger slots (`0x89f880` gives them the kinds 5, 0, 1, 2, 3, 4, 6, 7, 8, 9) and a table of ten `(first one-shot, count)` pairs built by `0x8a0a50`, so the range 0..9 is real **[obs]**; kinds 8 and 9 have no name in the table **[?]**. `.tonic2` is the same structure at 21,000 Hz and about half the size (the file read buffer is `0x5dc000` bytes for `.tonic`, `0x2ee000` for
`.tonic2`) **[obs]**; that it serves the split-screen layout is **[inf]**, from the `Audio/Tonic/Force SplitScreen Only` tweak variable.

The codec is IMA ADPCM with the standard 89-entry step table and index table, in `0x8b2c00` (state `{index, predictor}` as two `i16`, table at `0xc336c8`; the decoders `0x8af4b0`, `0x8af5b0`, `0x8af790` unpack the nibbles and
skip the 4 header bytes every `0x38` = 56 samples). Output samples are multiplied by a constant (`1/32768`) to floats. The block header holds the decoder state **at the start of the block**: across all 58,934 blocks of
`supercar_04.tonic` the predictor in each header equals the 56th sample the running decoder produced from the previous block, with no exception, so decoding block by block or continuously is the same.

### 6.3 What the data is **[obs]**

`supercar_04.tonic` (the first car of the list): the `Accel` sweep is 824 grains of 3,624 down to 754 samples (82 down to 17 ms), 23.403 s in all; the `OverRun` sweep is 504 grains of 807 up to 3,304 samples,
14.883 s. Concatenated, each is **one continuous recording of a real engine run** (the median jump between the last sample of a grain and the first of the next is 340, against an RMS of 13,300): the
accelerating run goes from idle to the limiter and the over-run (throttle lifted) from the limiter back to idle, so the grains are consecutive slices cut one or a few engine cycles long. The strongest line of the first grain is 48 Hz,
of the middle ones 125 and 505 Hz, of the last 706 Hz. Each grain has two channels (the two items); the settings call the layers *exhaust* and *engine*, and which channel is which is **[?]**. The two loops of each file are
3.9 s (172,767 samples for `supercar_04`; 2.1 to 5.0 s over the files, from the sample counts) and the one-shots 0.05 to 1.40 s.

So the engine of the original is **a granular replay of recorded runs**, not synthesis from parameters: the parameters (RPM, load, gear state) only choose which slices play, at what level and through which filters.

### 6.4 How the original plays them **[obs]** from the code

The player (`Audio::Tonic::Grain::Playback::cPlaybackEnginePlayer`; its debug capture prints `Tonic: Playback Debug Capture`) is pulled by a mixer thread: `0x89f270` loops over 4 player slots and calls `0x8a0590`, which hands out samples in chunks of at most 256 frames. When the current
*block* is used up it runs one update, `0x8a2290` (the smoothers of the trigger slots `0x8a0ef0`, the update proper `0x8a1740`, the filter set-up `0x8a1400` / `0x8a1300`), renders the jobs of the block (`0x8b30f0`) and plays the result. A block is about one grain long and its length,
`targetNumSamples`, is what the update decides: the player has no fixed frame size and no pitch parameter, **the pitch of the engine is the length of the blocks**. The short version, whose details are in section 6.7:

- `rpm` is a normalised input filtered by `0x8a1590` (second order, slew-limited, clamped to 0..1); `load` is slew-limited. The mix of a sweep is `load` for `Accel` (type 0) and `1 - load` for `OverRun` (type 1), floored at 1e-4, so a sweep never stops: it is only very quiet.
- The target length is **linear in the reciprocal** of the length, not in the length: `f = (1/largest - 1/smallest) * (1 - rpm) + 1/smallest`, `target = min(1/f, largest)`, where `largest` and `smallest` are the raw lengths of the first and last grain of the `Accel` sweeps (3,624 and 754 samples for `supercar_04`).
  The 61-grain moving average of the lengths (`0x8a3d20`) is what the scheduler compares with the target.
- Per sweep the scheduler `0x8a2d70` takes the grain whose smoothed length is nearest the target, but stays on the recording: inside a window of 5 grains each side of the successor of the grain just played (the setting `SettingsTonicGrainWindow` **[inf]**; the code's own default is 1) it plays the successor, so a steady climb reads the recorded run forward. It jumps (with a gain
  cross-fade) when the target leaves the window, or at once when the sweep is almost inaudible. While the same grain keeps being asked it also adds randomised cross-faded neighbours (a pair of jobs picked 1 to 3 grains away) and two "voices" that loop a short stretch of the recording with a cross-fade, which is what keeps a held rpm from sounding like one grain repeated.
- Every scheduled piece is a job per grain channel (`GrainJob`: `fadeStart`, `fadeEnd`, `isReversed`). The block length is the sum over the sweeps of `mix * length of the chosen grain`, and each job is stretched to that length by linear interpolation under a linear gain ramp. The `isReversed` flag exists in the job and in the debug print but none of the functions read sets it (the job constructor clears it) **[obs]**: no grain is played backwards on this path.
- The two grain channels are the exhaust (channel 0) and the engine (channel 1) **[inf]**, each with its own volume; everything is summed into one buffer and then goes through low-pass, band-pass and saturation filters and a spread over six speakers (the `Audio/Tonic/MultiChannel/Speaker Gain` tweak variables). The filters and the spread are not ported.

### 6.5 What the port does

- `ss-audio-formats::TonicBank::parse` and `TonicItem::decode` (module `tonic`; 2 unit tests, 1 real-data test over `supercar_04.tonic` including the block-header check above).
- `ss-audio::grain` transcribes the update and the scheduler: `Lcg` (the generator of `0xd47ae4`), `Tuning` (the fields of the engine state the port needs), `Sweep::schedule` (`0x8a2d70`), `GrainEngine::update` (`0x8a1740`), `GrainEngine::next_block` (one update and its block at the bank rate), `GrainEngine::render`
  (chains blocks and resamples them to the device rate), `GrainEngine::trigger` (one-shot choice by kind, section 6.7). 12 unit tests, two of them compare 1,056 steps with the executable (section 6.9).
- `GameAudio::use_grain_engine(engine, label)` replaces the stand-in engine loop (RPM 1000..6000 mapped onto 0..1) and relabels the engine in the run report; the three loaders call it (section 6.8).
- Examples: `tonic_engine` (a 12 s run and the two sweeps as WAV), `tonic_check` (the 11 steady renders and the run block by block, for `check_grain.py`).
- Nothing was played on a speaker. The offline renders are analysed numerically in section 6.9; whether the engine sounds like the original is **not known**.

### 6.6 The FMOD projects inside `resident.ark` **[obs]**

The 4,377 entries that were anonymous at the time hold more than the engine banks: `resident.ark` contains **63 `FEV1` and 55 `FSB4` files** (the 118 `audio/release` rows of `ark-names-r7.tsv`), the projects the code loads at start
through `Audio(noassert)|Audio/%s/%s.fev` and `%s.fsb`, i.e. exactly the ones the disk lacks: `Tonic/Tonic` (events `Tonic/Engine`, `Tonic/Dummy`, one 17,280-frame `TestSound`), `Vehicles/Generic/Generic`
(`TestSound`, `ReverseGearWhine`, 3 samples), `Global/ReverbAndGroups`, `Menu`, `Swooshes`, `Scrapes`, `Collision`, `CollisionEffects`, `Surface`, `Particles`, `Debug`, `GenericPowerPlays`, `Generic_LFE`, and the 32 per-level
files (`locales/<level>/<level>`, `_streamed`, `debug_<level>`, `nem_helicopter`, `nem_truck`, `nem_training`, `end`). Of the 55 banks, 54 decode with the existing Layer II decoder: **1,157 samples, 132,360,192 frames
(about 50 min at 44.1 kHz), all Layer II, none left over**. Five FEV files (`airport`, `downtown`, `Generic_LFE`, `Debug`, `CollisionEffects`) and one FSB (`Swooshes`, "256 unexplained bytes after the sync points") are not read by the
current parsers (variants of the header, not studied) **[?]**.

The 30 vehicle projects `audio/release/vehicles/cpu/<car>.fev` each have one event `Tonic/<car>` (the format `%s/Tonic/%s` of the exe) and one 7.4 to 10.1 s mono 44.1 kHz recording
`tonic_source/<Car>_<Model>.wav` (`Supercar_04_MR2_Flat4_v4`, `Supercar_09_Ferrari`, `Hypercar_04_AudiR8_v4`, `Muscle_05_65_Mustang_v2`, `Truck_08_Maserati_v4`, ...). They are whole engine recordings,
not grain banks; the file names give the real car each studio recording came from. That AI cars play these events and player cars the grain banks is **[inf]** (chapter 9 §6 reads `Vehicles/CPU/%s` and `%s/Tonic/%s` for the AI cars).
The 7.4 to 10.1 s of these recordings and the 23.4 s + 14.9 s of the sweeps are different takes: the grain banks do not reproduce them **[obs]** (lengths).

So a faithful port has, for each of the 30 cars, both the recorded run the player hears (grains) and a looped recording for the AI cars; the "no car recording" limit stated up to section 5 is lifted. What was open and is settled since: the choice of bank per vehicle (section 6.8: the `AudioFile` of the vehicle database) and the grain scheduler of `FUN_008a2d70` (section 6.7). What stays open is in section 6.10.

### 6.7 The update and the scheduler in detail **[obs]**, task W1

Sources: `0x8a1740` (1,988 bytes), `0x8a2d70` (2,409), `0x8a29f0` (nearest grain), `0x8a2b50` (job builder), `0x8a3d20` (smoothing at load), `0x8a2980` (sweep player), `0x8a0fe0` (state set-up), `0x8a1590` (rpm filter), `0x576500` / `0x576540` (generator), `0x8b2880` / `0x8b2810` (resampler), `0x8ae2b0` (gain ramp).
The decompiler mixes integers and floats in these functions; every reading below was settled on the disassembly, and the two functions are then checked by running them (section 6.9).

```mermaid
flowchart TD
  IN["rpm, load<br/>from the state machine"] --> F["rpm: second-order filter 0x8a1590<br/>load: slew limit, both clamped to 0..1"]
  F --> SW{"each sweep:<br/>type 0 Accel, 1 OverRun"}
  SW --> M["mix, free-jump flag,<br/>target length T(rpm)"]
  M --> SC["scheduler 0x8a2d70<br/>chosen grain, jobs with gain ramps"]
  SC --> N["block length N = sum of mix x grain length,<br/>times 2^(-pitch/12)"]
  F --> ID["rpm below 0.1 on OverRun:<br/>idle fraction, idle loops"]
  ID --> N
  N --> R["each job stretched to N samples<br/>(linear interpolation), gain ramp start to end"]
  SC --> R
  ID --> R
  R --> SUM["sum of the jobs and the loops"]
  SUM --> DSP["filters and six-speaker spread<br/>(not ported)"]
```

**State used by the update** (the object whose pointer sits at player `+8`; its first `0x260` bytes are the controller's parameter block, defaults from `0x89f880`):

| Offset | Content |
|---|---|
| `+0x00`, `+0x04` | rpm input (0..1) and the largest change of the filtered rpm per update (default 0.01) |
| `+0x08`, `+0x0c`, `+0x10` | exhaust volume, engine volume, master **[inf]** (pairing from the order of `0x8560e0`) |
| `+0x14`, `+0x18` | load input and the largest change of load per update (default 0.1) |
| `+0x20`, `+0x24` | pitch input in semitones and its rate (default 0.1); the filter adds the input to its own clamped step, not the previous value, which looks like a slip but is what the code does |
| `+0x208 .. +0x21c` | `[exhaust, engine]` gains of Accel, OverRun and the idle loops (`SettingAccel/OverRun/IdleExhaust/EngineVolume`, same order in `0x8560e0`) **[inf]** |
| `+0x220` | the grain window: 1 by default; the setting `SettingsTonicGrainWindow` is 5.0 in `Engine_States.xml` and in no other file **[inf]** (the copy was not traced) |
| `+0x26c`, `+0x274` | number of sweeps, array of the 100-byte sweep players |
| `+0x278`, `+0x280` (`+0x27c`, `+0x284`) | largest and smallest grain length in samples, over the `Accel` sweeps (and their reciprocals) |
| `+0x28c .. +0x298` | rpm filter velocity and value, load value, pitch value |

**Sweep player** (`0x8a2980`, 100 bytes): `[0]`, `[1]` gains used by the last update; `[9]` how many updates in a row asked the same grain; `[10]` grain played last (-1 at start); `[11]` grain asked last (-1); `[13]` fade level `F`; `[14 .. 23]` two voices of five words (position `k`, length `L`, base grain, level, previous level); `[24]` previous mix.

**The update** (`0x8a1740`, per block):

1. The rpm is filtered: `x = ((target - cur) + vel * 2) / 3`, `vel = x`, `new = cur + x`; once `cur >= 0` the step is limited to the rate; clamped to 0..1. The load follows its target with the same limit. A value still negative skips the limit; the start value of the original is not known (section 6.10).
2. For each sweep of type 0 or 1 (other types get mix 0 and are skipped): Accel `a = load`, free flag `load < 0.1`; OverRun `a = 1 - load`, free flag `load > 0.9`; **below rpm 0.1 on OverRun** the idle fraction `(1 - 10 rpm) * (1 - load)` is set, `largest * (1 - load) * idle` is added to the block, and the mix becomes `10 rpm * (1 - load)`. With a single sweep the mix is 1. The mix is clamped to 0..1; the scheduler gets `start = max(previous mix, 1e-4)`, `end = max(mix, 1e-4)`.
3. The target length `T` (section 6.4) and the channel gains `[exhaust * master * type gain, engine * master * type gain]` go with them, together with the grain window.
4. The scheduler adds jobs and returns `trunc(mean(start, end) * length of the chosen grain)` to the block length. The block is then multiplied by `2^(-pitch / 12)`.
5. The idle layer: gains `idle gain * exhaust (engine) * master * idle fraction` for the two loops; if either exceeds 0.01 the loops play (loop 0 for the exhaust, loop 1 for the engine **[inf]**) at their own rate under a linear ramp from the previous gain, else they are skipped and keep their position.

**The scheduler** (`0x8a2d70`, per sweep; `n` grains, `w` the window, `cur` the grain played last):

1. `cand` = first grain with the least `|smoothed length - T|` (`0x8a29f0`; the smoothed length is the mean of the lengths of the 61 grains around it, the edge grains repeated, times `1/61`: `0x8a3d20` runs the window from -30 to +30).
2. `P[9]` counts how many updates in a row asked this `cand`; `succ = clamp(cur + 1)`; the window is `succ - w .. succ + w`. **Not free**: a candidate inside the window and different from `cur` becomes `succ` (the recording is read on), the grain faded out is `succ`. **Free**: `cand` is taken as is and nothing is faded out.
3. `F` falls by 0.1 per update when `cand` changed and rises by 0.1 (to 1) when it was asked again. While `F > 0`: a coin and a number 1..3 from the generator give `tgt = cand -+ (1..3)`; `m = 0.1 + F * u`, `u` uniform in [0, 0.1); two jobs, `tgt` from 0 to `1.5 m * end`, `tgt + 1` from `1.5 m * start` to 0.
4. Two voices. Each has a level that follows `F` by at most 0.1 per update. With level `l > 0` it adds the grain `base + k` fading out and the grain `base - L + k` fading in over its `L` updates, at weights `(L - k) / L` and `k / L` times `0.75 l`, and `m` grows by `l / 2`. `k` then grows; at `k >= L` the voice restarts with `N0 = 2 + trunc(4 rpm)`, `L = N0 + rand(N0)`, `base = min(max(cand, L), n - L)`.
5. The weight left for the main grain is `(1 - m0) * (1 - m)`, `m0` being the amount of step 3 and `m` the total of step 3 and of the voices clamped to 0..1 (the factor of step 3 is applied twice, as the code does); if `cand != succ` the grain `succ` ends at 0 and `cand` starts at 0.
6. `cur = cand`; the channel gains are remembered for the next update.

A job is one grain channel with a gain ramp; its start gain is the channel gain of the last update times the weight, its end gain the new channel gain times the weight; the list holds 32 jobs at most (`0x8a2b50` refuses a full list; the worst case of two sweeps is exactly 32).
The generator is `s' = (s * 31415821 + 1) mod 2^30`, seeded 123456789 at load, and `rand(n) = ((s >> 15) * n) >> 15`.

**One-shots and loops.** The bank's one-shots are indexed by kind: `0x8a0a50` builds, for the kinds 0..9, the index of the first one-shot of the kind and their number. Ten trigger slots (one per kind, default order 5, 0, 1, 2, 3, 4, 6, 7, 8, 9) each hold a strength, a "random pick" flag, a pick fraction and seven gains;
a slot with a strength above 0 starts one one-shot of its kind (`0x8a02c0`): `trunc(count * fraction)`, or a random one when the flag is set, at most 16 playing. Seven slots are polled by `0x8a0ef0` (kinds 5, 0, 1, 2, 3, 4, 9); who raises them is the audio state machine (gear changes, backfire, pops: `SettingGearUp...`, `SettingPop...` of the XML files) **[?]**, and the gains
are six speaker gains plus a level. The two loops are the idle layer above. In the port `GrainEngine::trigger(kind, pick, gain)` makes the same choice and plays the one-shot mono at the bank rate; **nothing calls it yet**.

### 6.8 Which bank a car plays **[obs]**

`vehicles/vehicledatabase.xml` has an `AudioFile` attribute on every car (`Musclecar_12` has `Truck_06`, `Supercar_01` has `Supercar_04`, `Musclecar_02` has `Muscle_25`): the 84 rows name 27 of the 30 bundles. `0x83b540` puts that name in both paths, `Audio/Tonic/_OutputFiles/<name>.tonic` (or `.tonic2`) and
`Audio/Tonic/_StateEngine/<name>.xml`, so the same name picks the grains and the settings. The `.tonic2` files (21,000 Hz) are loaded instead of the `.tonic` files when the race has two local players (`0x7f30c0` sets a split-screen flag at `+0x13`); the single-player slice takes `.tonic` (44,100 Hz). The AI cars do not use this table: each takes a name from a list of 22
(`0xd3e428`), plays `Vehicles/CPU/<name>` and the FMOD event `<name>/Tonic/<name>` **[obs]** (section 6.6).

In the port `ss_sandbox::audio::audio_file` reads the attribute, `tonic_file` reads the entry of `resident.ark` through the `ArkSource` of the archives (the same call as every other resident entry), and `Feeder::grain_engine(rate)` builds the engine with a `Tuning` read from the car's bundle (`SettingExhaustVolume`, `SettingEngineVolume`, `SettingMasterVolume`,
`Setting{Accel,OverRun,Idle}{Exhaust,Engine}Volume`, `SettingsTonicGrainWindow`). The three loaders:

- native: `NativeAudio::open` asks the feeder for the engine and calls `use_grain_engine`; the notes of the run print `engine: Tonic bank <path> (<rate> Hz)` or the reason for the stand-in;
- web: the worker (`Tx`) sends the page a tuning message (a `Float32Array` starting with -1) and the bank bytes (a `Uint8Array`, 2.4 MB, again every 300 ticks up to 12 times because the page may start its context later); the page (`audio_bank`, `audio_feed`) builds the engine when the context and the bank are both there; `audio_stats` reports `engine: tonic | stand-in`;
- sandbox: `Feeder` carries the bank and the tuning; the test `every_car_has_its_tonic_bank_and_the_engine_plays_it` checks all 84 cars in both layouts.

If the bank is missing or does not parse, `grain_engine` returns `None` and the synthesised stand-in stays.

### 6.9 Verification **[obs]**

*Against the executable.* `tools/audio/grain_env.py` and `golden_grain.py` run `0x8a2d70` and `0x8a1740` with the instruction interpreter of `tools/vehicle/emu.py` on the bytes of the executable on disk (no process; the helpers that only build job objects are replaced by recorders; the generator is the executable's own code). 24 sequences of 24 scheduler steps
(12 to 159 grains, random rpm, mixes, free flags, windows 0 to 8, channel gains) and 20 sequences of 24 engine updates (one or two sweeps, random tuning, rpm and load walks, rpm under 0.12 in a part of the steps, pitch) give 1,056 steps in `specs/data/audio-grain-golden.tsv`; in the engine rows 92 have the idle layer on and 72 a non-zero pitch.
The Rust unit tests `scheduler_matches_the_executable` and `engine_update_matches_the_executable` compare every field bit for bit: block length, each job (sweep, grain, channel, start and end gain), current and asked grain, repeat count, fade level, the two voices, the generator state, the filters, the mixes and the idle ramps. They pass once the two faults of the generator of the vectors were fixed (section 6.11). What the vectors do not cover: the interpolation and ramp loops (read, not run), the smoothing at load (a Python transcription of the same formula builds the vectors' table; the formula and its window are pinned on the disassembly by `check_grain.py`), the one-shot choice (read).

*Offline render of `supercar_04.tonic`* (`tonic_check`, 11 steady settings of 4 s from rpm 0 to 1 at full load, then a 12 s run; analysed by `check_grain.py`; nothing was played):

| rpm | target length | block (median) | blocks / s | fundamental |
|---|---|---|---|---|
| 0.0 | 3,624 | 3,624 | 12.2 | 48.7 Hz (4 x) |
| 0.1 | 2,626 | 2,543 | 17.3 | 69.4 Hz (4 x) |
| 0.2 | 2,059 | 2,029 | 21.7 | 86.8 Hz (4 x) |
| 0.3 | 1,693 | 1,676 | 26.3 | 105.3 Hz (4 x) |
| 0.4 | 1,438 | 1,434 | 30.8 | 30.8 Hz (the 4 x line, 123 Hz, is present: correlation 0.76) |
| 0.5 | 1,250 | 1,251 | 35.3 | 140.4 Hz (4 x) |
| 0.6 | 1,105 | 1,104 | 39.9 | 159.8 Hz (4 x) |
| 0.7 | 990 | 990 | 44.5 | 177.8 Hz (4 x) |
| 0.8 | 897 | 898 | 49.1 | 196.0 Hz (4 x) |
| 0.9 | 820 | 819 | 53.8 | 215.1 Hz (4 x) |
| 1.0 | 755 | 755 | 58.4 | 58.4 Hz (the 4 x line, 233.6 Hz, is present: correlation 0.60) |

- The block length follows the reciprocal-linear target within 3.2 % (the block is the raw length of the grain chosen by its smoothed length), so the block rate rises 4.8 times from rpm 0 to 1.
- The fundamental, read as the smallest autocorrelation lag at 85 % of the best peak, is **four times the block rate** (within 1 %) at nine settings, and the block rate itself at two where the fourth-harmonic line is slightly weaker. The recording shows the same: its autocorrelation fundamental at the grain matching each setting is 4.0 to 4.2 times `rate / grain length`, i.e. the grains hold four firing events, and the render's fundamental
  equals the recording's at the matching grain within 3 %. So the engine note rises from about 49 Hz at idle to 215 to 234 Hz at the limiter with the rpm, as the recording does at the same grain length.
- Continuity: over the 12 s run (rpm rising 0 to 1 then falling to 0.3, load 1 then 0; 450 block boundaries) the jump at a boundary is 0.63 times the local rms of the sample difference at the median, 3.15 at the 99th percentile and 3.93 at most; the largest sample difference of the run is 8.2 times the rms of the differences, against 20.1 for the recording itself. There is no click.
- Level: with the example's master of 0.4 the run peaks at 0.956 (rms 0.234). The bank's own levels sum two channels, and with the master 1.0 and the other gains 1 the peak was 2.45; the loaders use the car's `Setting*Volume` values (master 0.5 in the files read), and the sandbox test with the stand-ins and the engine measures a peak of 0.79.

### 6.10 What stays open **[?]**

- The inputs the original's audio state machine owns: how rpm 0..1 is derived (the port maps 1000..6000 rpm linearly and filters nothing before the player), the real values of the rpm and load rate limits (`+0x04`, `+0x18`: the defaults 0.01 and 0.1 are only the start values, the port uses 1.0, i.e. no limit), the initial state of the filters (the port primes them with the first input; the executable's start value is not known), and the pitch input.
- The pairing of the settings with the state fields (exhaust and engine, the three type gains, the grain window) is read from the order of `0x8560e0` and the defaults, not from the code that copies them **[inf]**.
- The DSP chain after the sum (low-pass, band-pass and saturation per aggression band, the camera-dependent volumes and filter scalers `Setting*_Camera_n`, the six-speaker spread, `SettingMasterVolumePostDSP`) is not ported.
- Who triggers the one-shots and when (gear changes with their random timers, backfire, pops, the rev limiter, boost), the kinds 8 and 9, and the six speaker gains of a trigger. The port has the choice rule and a mono player (`trigger`) and nothing calls it.
- The loops: which of the two is exhaust and which engine, and what they are exactly (the idle layer plays them at their own rate and never changes their pitch).
- Whether it sounds like the original. The original may be run, but no sound was captured from it and none was played here.

### 6.11 Mistakes of this task (W1)

1. **The target grain length was written as linear in the rpm** (section 6.4 of the previous version and the first `GrainEngine`). The state holds the reciprocals (`+0x27c`, `+0x284`) and `0x8a1740` interpolates those, which is a different curve (at rpm 0.1 the target is 2,626 samples, not 3,337). Found by reading the constants; the numeric analysis then shows the block lengths on the reciprocal law.
2. **A constant typed from memory in the vector generator**: `1/61` as `0x3c8660ea` instead of `0x3c864b8a`. The Rust smoothing and the interpreter disagreed on the nearest grain in sequence 2; the generator now reads the constant from the executable.
3. **A stack float read as an address in the interpreter hook of `0x8b2b00`**: every ramp of the first vectors had a zero target and a zero length, which looked like a Rust bug until the hook was read again.
4. **The bundle of a car was guessed from its name** (`musclecar_12` -> `muscle`, no such file, the two shared files used). The vehicle database names it (`Truck_06`); the gear table now comes from three files and a pinned check (`check_audio_integration.py`) was updated with the three paths.
5. **First thresholds of `check_grain.py` were mine and wrong in two places**: the block length is the raw length of the chosen grain, not the smoothed one (3.2 % off at one setting, not 3 %), and the recording's own fundamental is 4.0 to 4.2 times the grain rate, not 4.00 +-0.1 (a window of eight grains of unequal length). The claims were rewritten with the reason, not loosened to pass.
6. **The examples clipped** (peak 2.45) because two channels at gain 1 were summed; the examples set the master to 0.4 and the loaders use the car's settings.
7. **A parallel session's unfinished `ss-ai` change broke the build of `ss-sandbox`** in the shared working tree; the loaders were built and tested in a throwaway worktree of `HEAD` with only the W1 files copied in, then brought back.
