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

- **[obs]** The source of the car engine grains is found and decoded (section 6); the `Tonic` and `Vehicles/Generic` FMOD projects are indeed absent. The slice still plays the synthesised stand-in (section 5.1) until the loaders hand a `.tonic` file to `GameAudio::use_grain_engine` (section 6.5).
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
3. A stand-in is never described as the original sound. The engine, wind and the powerplay blast (below) are stand-ins, and the countdown beeps a port addition, in every build; in the browser everything is a stand-in (the banks are not among the four archives the page receives).

**Why the engine is synthesised and not the crane recording** the earlier `EngineAudio` pitched: `TruckEngine` is a 3.6 s mono 32 kHz recording of another machine, pitched up to 6.5 times; a 60 Hz harmonic stack (24 partials, 1 s, an integer number of periods, so it loops without a seam) follows the RPM over the same range with no resampling of a foreign recording, works in the browser without the bank, and is honest about being synthetic. The gear table, RPM slew and load are the original's data (`Engine_States.xml` + the type file); the grain layers are the missing part, found afterwards (section 6).

### 5.2 What plays, by source

| Sound | Driven by | Plays |
|---|---|---|
| engine | RPM and load from the car's gear tables (`Feeder` runs `EngineModel` on the speed and the throttle), through `engine_event` | **STAND-IN** harmonic loop, pitch `rpm / 900` clamped to 0.5..6.5, volume from RPM and load |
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

`ss_audio::feed::Feed` is plain data: `dt`, RPM, load, speed, slip, wheels down, listener (position, right vector), countdown, racing/finished flags, lap, laps, lap progress, place, impacts, powerplay cues. `Feed::pack` / `unpack` turn it into a flat `f32` list (the cue name is an FNV-1a id split in two 16-bit halves, because a NaN payload does not survive a `Float32Array`); the round trip is a unit test and is also asserted on every tick of the race test. `ss_sandbox::audio::Feeder::feed(&Session, throttle, cues)` builds it once per **simulation tick**, so impacts and the countdown edge are seen at 60 Hz whatever the display rate; the engine bundle comes from `_StateEngine/<car>.xml` when it exists, else `Engine_States.xml` + `<Type>_States.xml` (`musclecar_12` takes `muscle`; its bundle file is not in the archive, so the two shared files are used **[obs]**). `GameAudio::update(&Feed)` moves the loop voices, fires the one-shots on edges (a new countdown number, the go, each impact, each cue) and updates the music; it counts what it played (`Stats::played`) for the run report. The mixer clamps its output to -1..1.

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
- **Remaining**: the loaders that feed `GameAudio::use_grain_engine` (section 6.5); collision events from the chassis callback's filter and response (`0x8c67f0`, `0x8c6e10`) and the effects manager `0x8dbcf0` that consumes the spark records (`Car::take_sparks` collects them; the feed estimates impacts instead); playing the start-grid mixes at the race start; the car-to-bank choice and the original's grain scheduler (section 6.4); surface discrimination and the `Speed` curves of the tyre events; the `DynamicMixer` groups, ducking and DSPs; reverb zones; wind and ambience sources for levels whose banks lack them; music: the original's track picker and section rule, the nemesis-mode sections (`RaceSection04..07`, `SuddenDeath`); speech; the front-end sounds (the `FrontEndMenu` events are not wired to the menu); sounds of the AI cars and of the other cars' engines; an `AudioWorklet` in the browser; bank access in the browser (a file input for the `.fsb` files); audio while rewinding or paused.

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
(`engine`, `supercar`, `hypercar`, `muscle`, `truck`). The 93 names (211 with section 6.6) are in `analysis/ark-names-r7.tsv` (grade A, each hashes to its entry); they are **not merged** into `ark-names.tsv`, whose total (22,288 of 26,665) several
documents and checks pin.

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
at `0xd47af8` (`Accel, OverRun, UpGearExit, UpGearEngage, DownGearExit, DownGearEngage, Backfire, Pop`, the sweep types and one-shot types printed by the debug dump) but 9 is outside it, so what `kind` indexes is **[?]**. `.tonic2` is the same structure at 21,000 Hz and about half the size (the file read buffer is `0x5dc000` bytes for `.tonic`, `0x2ee000` for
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

### 6.4 How the original plays them **[obs]** from the code, constants **[inf]**

`FUN_008a1740` (the per-update mixer of `cPlaybackEnginePlayer`, with the debug print `rpm [%.2f] rpm rate-of-change [%.2f] load [%.2f] targetNumSamples [%u]`):

- `rpm` is a normalised value in 0..1, slewed with a rate limit (`FUN_008a1590`); `load` is a second 0..1 value, also slewed.
- For each sweep, the mix is the load for `Accel` (type 0) and `1 - load` for `OverRun` (type 1); a sweep whose mix is 0 plays nothing.
- The target grain length is `(longest - shortest) * (1 - rpm) + shortest` samples (the loader smooths the grain lengths over a window of 30 grains each side, `FUN_008a3d20`), and `targetNumSamples` is the
  length of the audio to schedule; each scheduled piece is a `GrainJob` with `fadeStart`, `fadeEnd` and an `isReversed` flag (reversed playback of a grain is one of the ways consecutive pieces are joined).
- The two channels then go through per-aggression-band volumes, low-pass, band-pass and saturation (`Engine_States.xml`, §1.4) before the output.

Not decoded **[?]**: the grain-selection and fade rules in `FUN_008a2d70` (806 lines), when a reversed grain is used, the scheduling of the one-shots and loops, the filters.

### 6.5 What the port does

- `ss-audio-formats::TonicBank::parse` and `TonicItem::decode` (module `tonic`; 2 unit tests, 1 real-data test over `supercar_04.tonic` including the block-header check above).
- `ss-audio::grain::GrainEngine` plays a bank: for each sweep it picks the grain whose smoothed length is nearest the target length of the RPM (the successor of the current grain when it is nearly as good, so a steady
  climb plays the recording as recorded; otherwise a jump with a 64-sample cross-fade), mixes the two channels to mono, and weights `Accel` by the load and `OverRun` by its complement. The reversed grains, the
  one-shots, the loops and the filters are not played. Two unit tests.
- `Mixer::add_source` and `GameAudio::use_grain_engine` replace the stand-in engine loop by the grains (the feed's RPM mapped from 1000 to 6000 onto 0..1). **The loaders do not call it yet**: choosing the bank of the player's car and
  reading its entry out of `resident.ark` in the native and browser builds is the remaining step, so the slice still reports the engine as a stand-in.
- Rendered run (`cargo run --release -p ss-audio --example tonic_engine -- out/resident/_unnamed/3eee37cc.bin out/tonic`): 12 s, RPM 0 to 1 at full load in 8 s, then 1 to 0.3 off load. The strongest line per second
  is 51, 68, 74, 82, 96, 113, 146, 195 Hz while climbing and 189, 140, 114, 90 Hz after, peak 0.965, RMS 0.30 **[obs]**. Whether it sounds like the original was not heard.

### 6.6 The FMOD projects inside `resident.ark` **[obs]**

The 4,377 anonymous entries hold more than the engine banks: `resident.ark` contains **63 `FEV1` and 55 `FSB4` files** (the 118 `audio/release` rows of `ark-names-r7.tsv`), the projects the code loads at start
through `Audio(noassert)|Audio/%s/%s.fev` and `%s.fsb`, i.e. exactly the ones the disk lacks: `Tonic/Tonic` (events `Tonic/Engine`, `Tonic/Dummy`, one 17,280-frame `TestSound`), `Vehicles/Generic/Generic`
(`TestSound`, `ReverseGearWhine`, 3 samples), `Global/ReverbAndGroups`, `Menu`, `Swooshes`, `Scrapes`, `Collision`, `CollisionEffects`, `Surface`, `Particles`, `Debug`, `GenericPowerPlays`, `Generic_LFE`, and the 32 per-level
files (`locales/<level>/<level>`, `_streamed`, `debug_<level>`, `nem_helicopter`, `nem_truck`, `nem_training`, `end`). Of the 55 banks, 54 decode with the existing Layer II decoder: **1,157 samples, 132,360,192 frames
(about 50 min at 44.1 kHz), all Layer II, none left over**. Five FEV files (`airport`, `downtown`, `Generic_LFE`, `Debug`, `CollisionEffects`) and one FSB (`Swooshes`, "256 unexplained bytes after the sync points") are not read by the
current parsers (variants of the header, not studied) **[?]**.

The 30 vehicle projects `audio/release/vehicles/cpu/<car>.fev` each have one event `Tonic/<car>` (the format `%s/Tonic/%s` of the exe) and one 7.4 to 10.1 s mono 44.1 kHz recording
`tonic_source/<Car>_<Model>.wav` (`Supercar_04_MR2_Flat4_v4`, `Supercar_09_Ferrari`, `Hypercar_04_AudiR8_v4`, `Muscle_05_65_Mustang_v2`, `Truck_08_Maserati_v4`, ...). They are whole engine recordings,
not grain banks; the file names give the real car each studio recording came from. That AI cars play these events and player cars the grain banks is **[inf]** (chapter 9 §6 reads `Vehicles/CPU/%s` and `%s/Tonic/%s` for the AI cars).
The 7.4 to 10.1 s of these recordings and the 23.4 s + 14.9 s of the sweeps are different takes: the grain banks do not reproduce them **[obs]** (lengths).

So a faithful port has, for each of the 30 cars, both the recorded run the player hears (grains) and a looped recording for the AI cars; the "no car recording" limit stated up to section 5 is lifted. What stays open:
the choice of bank per vehicle (the 80 vehicle names of `directory.txt` outnumber the 30 bundles) **[?]**, the grain scheduler of `FUN_008a2d70` (section 6.4) and the filters.
