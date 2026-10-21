# 42 — Audio: what the game plays, how the engine sound is built, and the `ss-audio` crate

**The question.** The car engine is the sound a racing game is judged by, and it is the one sound that is not in the sound banks. With the FMOD banks fully decoded, the engine was nowhere: no event carries an RPM, and the only engine recordings on disk are a crane, a jet and a ferry. **Where is the engine sound, how is it driven, and what does a pure-Rust playback core have to reproduce to play the same thing?** The constraints are the usual ones: no source, a protected binary, and the stronger rule of this note, that nobody listens. Every statement about sound is a number measured on a decoded or rendered file.

> Provenance: written by Claude under human direction (tasks P8a, R7, A4, W1, C2, P19, E3). Tags: **[obs]** measured by [`specs/checks/check_audio_crate.py`](../specs/checks/check_audio_crate.py) (about 3.5 min, decodes the 2 GB of audio) or by the check of its section; **[inf]** inferred; **[?]** open; **[ctx]** general historical knowledge never measured here (**[ctx?]** when uncertain). Nobody listened to anything: every statement about sound is a number measured on a rendered file.

**Period context.** **[obs]** The executable imports `fmodex.dll` (66 imports) and `fmod_event.dll` (26), and the banks hold one codec, MPEG Layer II (section 1.1). **[ctx]** FMOD Ex and its Event System were a widely used audio middleware in the games of that period. **[ctx?]** Granular engine synthesis, in which short recorded grains are scheduled and pitched by a state machine, was one way to avoid a one-shot recording per RPM; the `Tonic` engine of this game (section 1.4) is of that kind, and **[inf]** it explains why no FMOD event carries an RPM parameter.

**Scope.** Phase 2, task P8a. [Chapter 9](review/09-audio.md) answered *how the executable talks to FMOD* (92 of 1,114 functions, a command queue, a studio mixer);
[doc 28](28-audio-and-gfx-format-crates.md) decoded the file formats. This document adds three things: **what is in the banks and the event projects**
(measured end to end: every sample decoded), **how the engine sound is designed** (it is not an FMOD event), and the **playback core** `ss-audio` with an output
backend; section 6 (task R7) finds and decodes the engine recordings the first four sections could not locate; section 5 (task P19) wires all of it into the first-lap slice, the Windows window and the browser; section 7 (task A4) reads the 63 FMOD projects of `resident.ark` completely and the controller with which the game starts collision, landing and scrape sounds, and section 8 the Tonic trigger chain and the filters after the grains; task C2 (sections 8.3 to 8.10) transcribes the state engine that drives the player, the filters after the sum and the tyre function, and wires them and the world's sounds (swooshes, menu, contacts, tyres, AI cars) into the sandbox; task G23 (section 9) decodes how the opponents' engines are chosen, started and driven and the 3D law of the voice, and ports both behind an option (off by default).

## 1. What the game plays: 422 samples and 255 events, and no engine in them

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
**No FMOD event of these seven projects has an RPM, load or gear parameter** (the vehicle projects of `resident.ark` do, section 7.2). Only two event names mention an engine: `StartGrid/EngineBlips` (the start-grid engine revving, one stereo mix) and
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

## 2. The `ss-audio` crate: a pure mixer, a spatial law and an RPM model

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

- **Native**: `ss-native/src/audio.rs` (`cpal` 0.18, WASAPI), behind the Cargo feature `audio`; `cpal` is an optional dependency on every native target (WASAPI on Windows, ALSA on Linux and the Raspberry Pi, CoreAudio on macOS, untested). On Linux the build needs `alsa.pc` (or the link-time stub used for the cross builds); at run time the default ALSA device must exist (`libasound2-plugins` or `pipewire-alsa` where PulseAudio or PipeWire serves it), and a clear message says so when it does not. Built with `SS_FEATURES=audio tools/win-run.sh` and **run on the Windows host** in task P19 (section 5.4); the Linux builds were started but **not heard on real hardware**.
- **Web**: `ss-web/src/audio.rs`, a `ScriptProcessorNode` on the page fed from the worker (section 5.5), run in Windows Chrome 155.

### 2.2 The 3D and mixer model compared with the original **[inf]**

The original calls no `set3DAttributes`; the studio's voices compute radii, cone, Doppler and filters and write volume, pitch and speaker levels to FMOD. `spatialize` plays that role; the cone, the
distance low-pass, occlusion, per-event reverb and the `DynamicMixer` groups (16 groups, 67 presets) are not ported.

### 2.3 The RPM function

For a gear table with gears `g`, `target_rpm(v) = lerp(RpmLowEntry_g, RpmHighExit_g, (v - SpeedLow_g)/(SpeedHigh_g - SpeedLow_g))`, capped at the limiter RPM, where `g` is the first gear with
`v < SpeedHigh_g`. This is the port's reading of the table **[inf]**: the original randomises the time spent per gear and the entry RPM; here a shift is a jump of the target that the 6000 rpm/s slew
turns into a fall of about 0.2 to 0.4 s.

## 3. The engine sweep: the pitch follows the RPM, but a crane is not a Split/Second car **[obs]**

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
- **[obs]** FEV event tails (layers, parameters, envelopes) are decoded for all 63 projects (section 7.1); `EventDef` of the engine stays hand-built, the collision, scrape and landing events use the decoded `EventPlan` (section 7.5). Open: the tyre and particle events (`Speed` curves) are not wired.
- **[?]** 132 samples where ffmpeg disagrees on the frame count; the crate's count equals the FSB length for all 422.
- **[inf]** constant-power pan law, loop cross-fade length (the radius law, its response curve and the absence of Doppler for the CPU events are **[obs]** since section 9.5).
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
| engine | in the Windows window, the Tonic state engine (section 8.4) fed with the throttle, brake, steering, speed, wheel speeds and wheel spin; in the browser and in the tests without a state engine, RPM and load from the car's gear tables (`Feeder` runs `EngineModel` on the speed and the throttle), RPM 1000..6000 mapped to the grain player's 0..1 | the car's Tonic bank played by `GrainEngine` (section 6.8); **STAND-IN** harmonic loop (pitch `rpm / 900` clamped to 0.5..6.5) only without a bank |
| tyre skid | with the event bank: the `Surface/<surface>/Tyre_Left` and `Tyre_Right` events (section 8.7); without it, sideways speed `sqrt(speed^2 - forward^2)`: 3 mph slips, 23 mph fully slips; threshold 0.2 of `SettingsSkid` on the 0..1 value | the events; else **STAND-IN** bank `debug_surface` `DryTarmac_Skid1.wav` (looped by cross-fade) |
| surface | the material type under the front wheel of a side picks tarmac, gravel, sand or water (section 8.7) | the event of that surface; without the event bank, one surface only |
| wind | speed: silent under 30 mph, full at 130 | **STAND-IN** low-passed noise (level banks hold `wind loop.wav` for docks and airport only; the loader takes it when present, which was not exercised in a run) |
| collision | speed change of the car body in one tick above 3 m/s (large above 8 m/s) | bank `debug_collision` `small1..5` and `large1..5` |
| landing | wheels back down after more than 10 ticks in the air, fall speed above 3 m/s | bank `debug_surface` `ONE_SHOT_1..3` **[inf]** (the `LandImpact` event has no decoded layer; these are the only one-shots of that bank) |
| countdown, GO | the port's 3, 2, 1 and the start of the race | **port addition**: sine beeps 440 Hz (0.3 s) and 880 Hz (0.7 s) |
| ambience | the level's streamed bank: `<level> general ambience` (`downtown_streamed` sample 0, 100 s) else `global_streamed` | bank, looped, gain 0.35 |
| powerplay events | `Audio` node of a started kind-8 entry: `sound_name`, `inner_radius`, `outer_radius`, position | section 5.7 |
| music | section 5.6 | bank `music` |

### 5.3 The feed and the director

`ss_audio::feed::Feed` is plain data: `dt`, RPM, load, speed, slip, wheels down, listener (position, right vector), countdown, racing/finished flags, lap, laps, lap progress, place, impacts, powerplay cues, and since task C2 the driver inputs (gas, brake, steering, reverse, camera), the slowest and fastest wheel speed, the two tyre sides, the event cues (swooshes) and the AI cars' crash state. `Feed::pack` / `unpack` turn it into a flat `f32` list (the cue name is an FNV-1a id split in two 16-bit halves, because a NaN payload does not survive a `Float32Array`); the round trip is a unit test and is also asserted on every tick of the race test. `ss_sandbox::audio::Feeder::feed(&Session, throttle, cues)` builds it once per **simulation tick**, so impacts and the countdown edge are seen at 60 Hz whatever the display rate; the engine bundle comes from `_StateEngine/<AudioFile>.xml`, where `AudioFile` is the attribute of the car's row in `vehicles/vehicledatabase.xml` (`Musclecar_12` has `AudioFile="Truck_06"`: section 6.8), else `Engine_States.xml` + `<Type>_States.xml` as a fallback. An earlier version guessed the bundle from the car name (`musclecar_12` took `muscle`, found no file and used the two shared files); with the real name the bundle lists three files (`engine_states`, `truck_states`, `truck_06_specific`) and the RPM still peaks at 5949 **[obs]**. `GameAudio::update(&Feed)` moves the loop voices, fires the one-shots on edges (a new countdown number, the go, each impact, each cue) and updates the music; it counts what it played (`Stats::played`) for the run report. The mixer clamps its output to -1..1.

The simulation is unchanged by any of this: the feed only reads the session, and the replay TSVs of `--replay` do not pass through it.

### 5.4 Windows output (cpal) **[obs]**

`ss-native` with `--features audio` (`SS_FEATURES=audio tools/win-run.sh`, which builds `x86_64-pc-windows-gnu` and runs through WSL interop) opens the default output device, loads the banks (about 1.2 to 3.8 s for 5 SFX sets, the ambience and 9 music clips) and starts the stream. `--audio-test <seconds>` plays a scripted feed (countdown, a drive up the gears, a skid, an impact, a landing) at 60 Hz in real time with no window and no level; without it the audio opens with `--level` / `--menu` races. Counters written by the audio callback and printed at exit (the native run of task L25, with a capture of the output, is section 11):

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

### 5.5b Browser parity (task E3) **[obs]**

Code: `ss-web/src/audio.rs`, `tools/web-test/{audio.js,cdp.mjs,e3-audio.mjs,e3-menu.mjs,audio_analyze.py}`, rows `audio`, `audio_event`, `menu_audio`, `probe_f0_hz` of `specs/data/web-e3-measurements.tsv`, check `check_web_e3.py`. The page now owns the same director as the Windows window:

```mermaid
flowchart LR
  subgraph W["worker (resident.ark through BlobArk)"]
    T["Tx: Feeder per tick"] -->|"Float32Array feeds"| C
    EV["event projects: 8 fev + fsb, 7.0 MB"] -->|"events"| C
    EN["engine: .tonic bytes, tuning, 525 settings"] -->|"engine"| C
    M["menu: take_sounds"] -->|"play"| C
  end
  C(("BroadcastChannel ss-audio")) --> P
  P["page: GameAudio<br/>GrainEngine + state Engine + EventBank"] --> S["ScriptProcessorNode (2048)"]
  S --> CAP["capture: left channel + rpm marks"]
  P -.->|"hello when the context starts"| C
```

- **Setup by request.** The old scheme re-sent the bank every 300 ticks. The page now posts `hello` when its context starts; the worker answers each request (and once at start) with the cached `events` and `engine` messages, so a page that opens late or early gets the data once. The `events` message carries the eight projects of `EVENT_PROJECTS` read from the archive (`audio/release/<project>.fev` and `.fsb`, 7.0 MB in all); `engine` carries the car's `.tonic` bytes, the tuning floats and the bundle settings as `name<TAB>value` lines, from which the page rebuilds the `Slot` of the state engine (`Slot::parse`). `GameAudio::use_grain_engine`, `use_state_engine` and `use_event_bank` are then called as in `ss-native`. The page does not touch the install folder: the bank bytes come from the files the user picked, through `Blob.slice`, in the worker.
- **Menu sounds.** The worker's menu drains `Menu::take_sounds` into `play` messages; the page starts the `Menu/...` event on its bank. A page loop of the stand-in ambience no longer runs in the menu (`stop_loops` at creation, `start_loops` with the first race feed).
- **Capture.** `audio_capture(true)` makes the callback keep the left channel (up to 90 s) and, per callback, `[first sample, player rpm, feed rpm, speed, gas]`; `ssAudio.upload(name)` posts both as raw f32 to the local server (`tools/web-test/serve.py`, 127.0.0.1) and `audio_analyze.py` reads them. `audio_probe(rpm, load, s)` renders the Tonic bank alone, as the `tonic_check` example does. Nothing was played: Chrome ran with `--headless=new --mute-audio`; the `AudioContext` still runs (state `Running`) and calls the callback, which is what the counters count.

Results, `supercar_01` (bank `supercar_04`) on downtown, 25 s of throttle with a lift-off, three AI cars, click-started sound, headless Chrome 155 on the Iris Xe:

| Fact | Browser run |
|---|---|
| engine | `tonic` (grain engine) with the state engine built from 525 settings and the event bank of 8 projects, 0 recordings missing |
| callbacks | 659 in the run, 1,720 feeds (one per tick), mix 0.89 ms mean / 3.2 ms max against a 42.7 ms block, 0 deadline misses |
| events started (page event log) | `Collision/Generic/Generic` 7, `Surface/Landing/LandImpact` 2, `Scrapes/Looping/Sparks` ticks 260, `Surface/Tarmac/Tyre_Left` and `Tyre_Right` ticks 1,720 each; plus 3 countdown beeps and 1 GO |
| menu (title, season, episode walk) | `Menu/Menu/Menu_right` 3, `Menu_down` 1, `PromptConfirm` 2, `Locked` 3 |
| engine note, steady render of the bank in wasm, 3 s after a 1 s start, same analysis as section 6.9 | rpm 0: 50.3 Hz, 0.2: 89.3, 0.4: 30.9, 0.6: 80.6, 0.8: 206.1, 1.0: 58.8; the native table has 48.7, 86.8, 30.8, 159.8 (4x line), 196.0, 58.4 |

The wasm render equals the native one where the same autocorrelation line is picked (within 3 % at rpm 0, 0.2, 0.4 and 1.0; at 0.6 the half of the 4x line, 80.6 against 159.8 / 2; at 0.8 a different recording was drawn, 206.1 against 196.0, the scheduler being random). Over the race the spectral centroid of each 8,192-sample window follows the speed (correlation 0.56 with the speed marks in the run above, 0.59 with the rpm unit of the state engine in an earlier run on `musclecar_12`), lower than the 0.75 to 0.83 of the offline renders (section 8.9) because the car hits the barriers and the rpm unit is filtered; the fundamental of a window is not a stable estimate while the shift one-shots play (correlation -0.24 to 0.42 across three runs), which is why the steady probe is the frequency evidence. **[?]** Nobody listened; the output was captured, not heard.

### 5.6 Music

The 109 music events (section 1.2) are loaded by name through `Catalog::locate`: `InGame_Track_NN/RaceSection01..03`, `RaceSectionDash`, `ResultScreen`, `FinishStingers/1st_place`, `2nd_place`, `3rd_place`, `loose`; each event names its sound definition, whose first wave gives the bank sample (`music` bank, index checked against the wave file name; track 1 resolves to `intensity_1_a`, `intensity_2_a`, `intensity_3_a`, `racetofinish_1`, `SS01_ResultScreen`). The track is `--music-track N` (1 by default): **[?]** the original picks it from a `Audio/Music/Picker/Race Track Name` variable whose per-level values are not decoded.

The game's selection code (`0x83d1e0`, strings `Music/%s/RaceSection0%d`, tweaks `Audio/Music/Quick Fade Time`, `Slow Fade Time`, `Picker/Race Section`, `Race Music Start Delay`) is not read; the rule in `ss_audio::music` is therefore **[inf]**: silence before the go; section 1 on the first lap, 2 from the second, 3 on the last; the dash loop for the last 15 % of the last lap; at the finish the stinger of the place (1st, 2nd, 3rd, otherwise the lose theme) once, then the result loop. A change of section fades the old one out over 3 s and the new one in over 1 s (placeholders for the two tweaked times; the dash and the stingers start at full gain). Unit tests: the rule table and a crossfade-stinger-result sequence on a toy mixer. In the Windows runs only section 1 started (the scripted feeds do not change lap).

### 5.7 Collisions and powerplay events

**Collisions.** The original starts the impact sound from the chassis collision callback's filter and response (`0x8c67f0`, `0x8c6e10`; the filter queues a spark record with `0x8da530` / `0x8da980` / `0x8da8b0` and the per-frame effects manager `0x8dbcf0` merges and plays them, [`docs/review/06b`](review/06b-vehicle-update.md) section 13.11; `0x575140` is a matrix inverse, not an emitter). The slice does not route the contacts to the callback (`Car::enable_contacts` is off in the sandbox; it replaces the world's listener with `ChassisListener`, whose filter and response write the friction, restitution and rejection of contact points, so turning it on would change the car's physics by construction **[inf]**: no replay with contacts enabled was compared with the current one), so there is no event record to read: the feed derives an impact from the speed change of the car body in one tick (3 m/s, pan from the direction in the car's frame) **[inf]**. The path that makes the sound is not the spark path (section 7.4: the event records of the callback ranked per class, the controller `0x840160`), and with the event bank loaded that estimate drives it (section 7.5); without the bank the large (above 8 m/s) and small stand-in thumps play. In the 30 s test drive 7 impacts were heard (3 large, 4 small) when the car met the first barrier and walls. When the contacts are wired, the event's `collision_type` and `impulse` replace that estimate at the one place that builds `Impact`.

**Powerplay audio.** A timeline entry of kind 8 carries an `Audio` node: `sound_name` (`GenericPowerPlays/EXPLOSIONS/FIRE_EXPL`), `inner_radius`, `outer_radius`, flags such as `is_looping_sound`, and a transform. `Layer::tick` collects the entries that start into `Layer::audio`; `GameAudio` spatialises each against the camera with `spatialize` and plays the recording named by `Catalog::locate`. Over all levels and subtracks **[obs]**: 2,251 audio entries, 439 distinct names; 18 are events of a shipped project with a decoded sound definition (`GenericPowerPlays/CARS/CAR_ROLL` is `CAR_ROLL_1.wav`; since section 7.1 the layers of `BIG_EXPL` decode too), 37 are events of a shipped project that have no decoded layer and are matched to a sample of the project's bank by name **[inf]**, and **384 name events of projects that are not in the install** (`locale/BRIDGE/...`, `docks/...`, `nem_truck/...`, like `Tonic`). Those play the **STAND-IN** noise burst (peak 0.7), counted as `powerplay_cue_stand_in`. Running the downtown definitions for 20 s each produced 45 cues; the director played five of them with finite gains.

### 5.8 Not verified, remaining

- **Not verified**: how any of it sounds. Levels between the sounds (the gains 0.55 engine, 0.5 wind, 0.6 skid, 0.35 ambience, the master 0.8) are mine and untuned; the real clips are played at their stored level. No comparison with the original's sound was possible (the original may be run, but this work captured no audio from it).
- **Remaining**: collision events from the chassis callback's filter and response (`0x8c67f0`, `0x8c6e10`) and the effects manager `0x8dbcf0` that consumes the spark records (`Car::take_sparks` collects them; the feed estimates impacts instead, section 7.5); playing the start-grid mixes at the race start; the `DynamicMixer` groups, ducking and DSPs; reverb zones; wind and ambience sources for levels whose banks lack them; music: the original's track picker and section rule, the nemesis-mode sections (`RaceSection04..07`, `SuddenDeath`); speech; the engines of the AI cars (section 8.8); the state engine, the tyre events and the swooshes in the browser (the page receives only the engine bank); the menu sounds outside the Windows window; an `AudioWorklet` in the browser; bank access in the browser (a file input for the `.fsb` files); audio while rewinding or paused. What task C2 closed is in sections 8.3 to 8.10.

### 5.9 Mistakes of this task

1. **My wasm build overwrote another agent's staged `pkg/`** (same scratch folder). Fix: my pages live in `scratchpad/P19/audio-web`.
2. **A server started from a subshell instead of `run_in_background`** (the guardrail, already mistake 6 of P14). Fix: stopped by its pid, restarted properly, stopped at the end.
3. **The blast stand-in clipped** (peak 3.7 in the powerplay test): the noise burst was not normalised. Fix: normalised to 0.7, and the mixer clamps its output; this broke the mixer's ramp test (values above 1), now scaled.
4. **`check_audio_crate.py` asserted "no dependencies" and "10 tests"**, both made false by this task. Fix: the claims now name the one dependency (`ss-audio-formats`) and a minimum of tests.
5. **The second of three browser runs left the context suspended after the click** (0 callbacks); the first and the third passed. Cause not found (section 5.5). Not hidden: the check pins the measurements of the passing runs only.
6. **A Windows rerun failed to compile** (`exit 101`) because another agent's unfinished `session.rs` was in the working tree; repeated once it built. Not caused by this task.
7. **Chrome started with `nohup ... &` instead of `run_in_background`** (the same guardrail as mistake 2); it was closed through the DevTools `Browser.close` call at the end, and the port was checked afterwards.
8. **A claim ran ahead of its evidence**: the first version said "no bank sample is a countdown beep or voice" on the strength of a file-name search; the start-grid files were then measured (continuous mixes) and the 3-2-1 turned out to be a port addition (section 5.1).

## 6. The engine recordings are 60 `.tonic` files in `resident.ark` (task R7)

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
- The two grain channels are the exhaust (channel 0) and the engine (channel 1) **[inf]**, each with its own volume; everything is summed into one buffer and then goes through low-pass, band-pass and saturation filters and a spread over six speakers (the `Audio/Tonic/MultiChannel/Speaker Gain` tweak variables). The filters and the spread are read in section 8.2 and not ported.

### 6.5 What the port does

- `ss-audio-formats::TonicBank::parse` and `TonicItem::decode` (module `tonic`; 2 unit tests, 1 real-data test over `supercar_04.tonic` including the block-header check above).
- `ss-audio::grain` transcribes the update and the scheduler: `Lcg` (the generator of `0xd47ae4`), `Tuning` (the fields of the engine state the port needs), `Sweep::schedule` (`0x8a2d70`), `GrainEngine::update` (`0x8a1740`), `GrainEngine::next_block` (one update and its block at the bank rate), `GrainEngine::render`
  (chains blocks and resamples them to the device rate), `GrainEngine::trigger` (one-shot choice by kind, section 6.7). 12 unit tests, two of them compare 1,056 steps with the executable (section 6.9).
- `GameAudio::use_grain_engine(engine, label)` replaces the stand-in engine loop (RPM 1000..6000 mapped onto 0..1) and relabels the engine in the run report; the three loaders call it (section 6.8).
- Examples: `tonic_engine` (a 12 s run and the two sweeps as WAV), `tonic_check` (the 11 steady renders and the run block by block, for `check_grain.py`).
- Nothing was played on a speaker. The offline renders are analysed numerically in section 6.9; whether the engine sounds like the original is **not known**.

### 6.6 The FMOD projects inside `resident.ark` **[obs]**

The 4,377 entries that were anonymous at the time hold more than the engine banks: `resident.ark` contains **63 `FEV1` and 55 `FSB4` files** (the 118 `audio/release` rows of `ark-names-r7.tsv`), the projects the code loads at start
through `Audio(noassert)|Audio/%s/%s.fev` and `%s.fsb`, i.e. exactly the ones the disk lacks: `Tonic/Tonic` (events `Tonic/Engine`, parameter `param00`, and `Tonic/Dummy`, one 17,280-frame `TestSound`), `Vehicles/Generic/Generic`
(`TestSound`, `ReverseGearWhine`, 3 samples), `Global/ReverbAndGroups`, `Menu`, `Swooshes`, `Scrapes`, `Collision`, `CollisionEffects`, `Surface`, `Particles`, `Debug`, `GenericPowerPlays`, `Generic_LFE`, and the 32 per-level
files (`locales/<level>/<level>`, `_streamed`, `debug_<level>`, `nem_helicopter`, `nem_truck`, `nem_training`, `end`). Of the 55 banks, 54 decode with the existing Layer II decoder: **1,157 samples, 132,360,192 frames
(about 50 min at 44.1 kHz), all Layer II, none left over**. The five FEV files the first parsers refused (`airport`, `downtown`, `Generic_LFE`, `Debug`, `CollisionEffects`: silent and oscillator waves, reverb presets) and the FSB with a labelled sync point (`Swooshes`) are read since task A4 (section 7.1); all 63 FEV projects parse to the last byte.

The 30 vehicle projects `audio/release/vehicles/cpu/<car>.fev` each have one event `Tonic/<car>` (the format `%s/Tonic/%s` of the exe) with parameters `rpm` (-300..7500) and `load` (0..1) and one 7.4 to 10.1 s mono 44.1 kHz recording
`tonic_source/<Car>_<Model>.wav` (`Supercar_04_MR2_Flat4_v4`, `Supercar_09_Ferrari`, `Hypercar_04_AudiR8_v4`, `Muscle_05_65_Mustang_v2`, `Truck_08_Maserati_v4`, ...). They are whole engine recordings,
not grain banks; the file names give the real car each studio recording came from. That AI cars play these events and player cars the grain banks is **[obs]** (section 9: the executable builds `Vehicles/CPU/%s` and `%s/Tonic/%s` for the opponents and starts that event), but `rpm` and `load` are never set.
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

- The pairing of the settings with the state fields (exhaust and engine, the three type gains, the grain window) was read from the order of `0x8560e0` and the defaults, not from the code that copies them **[inf]**; the state engine of section 8.4 uses the same pairing.
- The loops: which of the two is exhaust and which engine, and what they are exactly (the idle layer plays them at their own rate and never changes their pitch).
- Whether it sounds like the original. The original may be run, but no sound was captured from it and none was played here.

Closed by task C2 (section 8): the inputs the audio state machine owns (rpm 0..1, the rate limits, load, pitch), the post-sum filters and the speaker gains, and who starts the one-shots and when.

### 6.11 Mistakes of this task (W1)

1. **The target grain length was written as linear in the rpm** (section 6.4 of the previous version and the first `GrainEngine`). The state holds the reciprocals (`+0x27c`, `+0x284`) and `0x8a1740` interpolates those, which is a different curve (at rpm 0.1 the target is 2,626 samples, not 3,337). Found by reading the constants; the numeric analysis then shows the block lengths on the reciprocal law.
2. **A constant typed from memory in the vector generator**: `1/61` as `0x3c8660ea` instead of `0x3c864b8a`. The Rust smoothing and the interpreter disagreed on the nearest grain in sequence 2; the generator now reads the constant from the executable.
3. **A stack float read as an address in the interpreter hook of `0x8b2b00`**: every ramp of the first vectors had a zero target and a zero length, which looked like a Rust bug until the hook was read again.
4. **The bundle of a car was guessed from its name** (`musclecar_12` -> `muscle`, no such file, the two shared files used). The vehicle database names it (`Truck_06`); the gear table now comes from three files and a pinned check (`check_audio_integration.py`) was updated with the three paths.
5. **First thresholds of `check_grain.py` were mine and wrong in two places**: the block length is the raw length of the chosen grain, not the smoothed one (3.2 % off at one setting, not 3 %), and the recording's own fundamental is 4.0 to 4.2 times the grain rate, not 4.00 +-0.1 (a window of eight grains of unequal length). The claims were rewritten with the reason, not loosened to pass.
6. **The examples clipped** (peak 2.45) because two channels at gain 1 were summed; the examples set the master to 0.4 and the loaders use the car's settings.
7. **A parallel session's unfinished `ss-ai` change broke the build of `ss-sandbox`** in the shared working tree; the loaders were built and tested in a throwaway worktree of `HEAD` with only the W1 files copied in, then brought back.

## 7. The 63 FMOD projects of `resident.ark` hold the events the game triggers (task A4)

Marks: **[obs]** measured by [`specs/checks/check_audio_events.py`](../specs/checks/check_audio_events.py) (about 2 min: an independent Python reader of the 63 projects, the executable on disk, offline renders); **[inf]** inferred; **[?]** open. Nothing was played on a speaker.

### 7.1 The FEV1 grammar, read to the last byte **[obs]**

The reader of section 1.2 located the category of an event by searching for its name and left the layers, envelopes and parameters undecoded; five of the 63 projects of `resident.ark` (`airport`, `downtown`, `Generic_LFE`, `Debug`, `CollisionEffects`) did not parse. `ss-audio-formats::Fev` now follows a grammar with no search (packet diagram in the module): after the project header, banks and the category tree come the groups of events,
then 64-byte records, the sound definitions, the reverb presets and the chunks to the end of the file. Two independent readers (Rust `Fev::parse`, and the one in the check) consume all 63 files exactly and agree on name, events, sound definitions, bank waves, reverbs and records of each.

| Level | Content |
|---|---|
| event | kind 8 (complex, 213) or `0x10` (simple, 702); name; GUID; 34 property words (volume, pitch in octaves, priority, maximum playbacks, 3D distances, fades in ms; the last is the number of layers); simple events then hold one 58-byte sound instance, complex ones layers and parameters; a word 1; the category |
| layer | `2`, priority, the controlling parameter (`0xffff` none), sound count, envelope count; sound instances; envelopes |
| sound instance | sound-definition index (u16) and 56 bytes: `start` and `length` along the parameter's normalised range (0 and 1 for 892 and 876 of 999), a loop word (0 for the looping events, 1 one-shot, 2 four times), a fine tune (0.7756 in the 30 vehicle events), volume, two cross-fade lengths (-1 none), two words equal to 2 |
| envelope | DSP id (-1 starts a DSP), DSP name (empty for the layer itself), DSP parameter, `target`, point count, points `(x, y, shape)`, controlling parameter, flags. `target` 12 is the layer volume (146 envelopes), 20 the pitch (49), 4 a DSP parameter (234: `FMOD ParamEQ` 32, `FMOD Highpass`, `FMOD Distortion`, `FMOD Lowpass Simple`, the `BlackRock` units), 132 six times **[inf]**; `x` is the position along the controlling parameter's range, 0..1; `shape` is 1 in 847 of 918 points, 2 in 65, 4 and 8 in 6 |
| parameter | name, velocity, min, max, flags, a seek speed, a count, 0 |
| property | name, 1, value: the 3D and cone defaults (`InnerRadius`, `OuterRadius`, `VolumeFalloffResponse`, ...), 0 entries in 145 complex events, 31 in 63, 2 in 4, 35 in 1 |
| sound definition | name, play mode, waves of type 0 (bank sample: file, bank, index in the FSB, length in ms; 1,252), 1 (oscillator: waveform, frequency: a 440 Hz sine in `Debug`, 70 Hz in `Generic_LFE`) or 2 (silent: airport 2, downtown 3, `CollisionEffects` 1) |
| trailer | 11 reverb presets (name and 33 words: room -1000, room HF -100, decay 1.49 s for `HANGER` in the I3DL2 order **[inf]**; `ReverbAndGroups` holds 7), then one `comp` chunk (size, tag, a `sett` chunk of two floats) |

`Swooshes.fsb` was the one bank the reader of section 1.1 refused: its sample 8 (`TunnelEnter_loop_combined_22k`) has a sync block with a 256-byte label (`Loop Start`, position 0), which `FsbSample::sync_labels` now holds; the other 54 banks of the install and of `resident.ark` are as before.
The 64-byte records after the groups (1 to 7 per file, first word 2, 3, 5 or 6 in the files examined) stay unexplained **[?]**, and so do the two header words after the version.

### 7.2 What the 63 projects hold **[obs]**

915 events: 30 vehicle projects of one event each, 13 shared projects (199 events) and 20 level projects (686 events: the level, its `_Streamed` and `DEBUG_` variants, `nem_*`, `end`).

| Project | Events | What the game triggers from it |
|---|---|---|
| `Collision` | 17 | `Generic/{Generic, ObjectHit, CarHit}` and `GenericCrashCam/{Generic, ObjectHit, CarHit}` (parameter `size` 0..1), `CPUCars/TakeDownCPUCar`, 10 `Breakables/*` (simple) |
| `CollisionEffects` | 9 | `CamRubberNeck`, `CamReSpotCrash`, `CamPowerPlayTakedown` start / loop / stop, `LOADING_SCREEN/LOADING_SCREEN_GLASS` |
| `Scrapes` | 1 | `Looping/Sparks` (parameter `Scrape` 0..1, 500 ms fades, volume 0.708) |
| `Surface` | 25 | per surface (Gravel, Water, Tarmac, Sand) `Tyre_Left/Right` (parameters `Skid`, `WheelSpin`, `Speed` 0..150, `Lockup`, `Peel`) and `Exit_*` (`speed`); `Landing/LandImpact` (`size`); `TRIGGER_SURFACES/*` (`velocity`); `CPU/Skid` |
| `Swooshes` | 7 | `TunnelEnterLoop` (`proximity`, `velocity`), `TunnelEnter`, `OVERHEAD_{GANTRY, LIGHT, MEDIUM, HEAVY, SIGN}` (`velocity`) |
| `Menu` | 69 | clicks, prompts, unlocks, `HUD/*` powerbar and scorebar steps, `Elimination/*`, `Loading_loop/*` |
| `GenericPowerPlays`, `Generic_LFE` | 42, 13 | the power-play one-shots, and the LFE (bass) layers of the player's crash and landing |
| `particles`, `Debug`, `Generic`, `Tonic`, `ReverbAndGroups` | 8, 3, 2, 2, 1 | particle sounds (`speed`), test tones, `TestSound` and `ReverseGearWhine`, `Tonic/Engine` (parameter `param00`, category `PlayerEngine`) and `Tonic/Dummy`, the 7 reverb presets |

**The earlier statement that no event takes an RPM holds for the seven projects on the disk only.** The 30 vehicle projects of `audio/release/vehicles/cpu` each hold `Tonic/<car>` (category `CPUEngine`) with parameters **`rpm` -300..7500 and `load` 0..1**, one layer, one recording, no envelope: the format string `%s/Tonic/%s` of the executable (section 6.6) plays them for the AI cars. The envelope-driven events are in `Surface` (the tyre events: several envelopes on each of 3 layers, over speed, slip and peel), `Collision/Generic/*` (volume over `size`) and `Scrapes`.

The strings of the executable name 38 `Menu/<group>/<event>` events, 37 of which exist (`Menu/Menu/hud_line_pass_lap_03` does not), and the names it uses in the other resident projects all resolve except `CollisionEffects/CamReSpotCrash/Loop` (the event is in `Global_Streamed`), `Swooshes/Swooshes/IncomingSwoosh` and `GenericPowerPlays/LFE/PLAYER_CRASH` (in `Generic_LFE`).

### 7.3 Evaluating an event **[obs]** (structure) **[inf]** (shapes, pitch scale)

A layer is driven by one parameter. Its sound instances lie along that parameter's normalised range, each over `[start, start + length]` with a linear fade of its cross-fade length at either end: in `Collision/Generic/Generic` layer 0 holds two instances over 0..0.512 and 0.511..1 (the small and medium recordings, volumes 0.652 and 1.0) and layer 1 one instance (the large recording) under a volume curve `(0, 0), (0.708, 0), (1, 1)`: the three recordings are chosen and cross-faded by `size`. Volume envelopes multiply, each evaluated at the normalised value of **its own** controlling parameter;
the event's volume and the instance's volume multiply as well. A sound definition with several waves plays one, picked by weight. `ss_audio::fevplay::EventPlan` implements this (point shapes other than 1 are read as linear, the pitch envelope as `(y - 0.5) * 4` octaves, DSP envelopes are ignored **[?]**); two unit tests pin the `size` selection and the weighted pick.

### 7.4 The car's audio controller **[obs]**

The game does not start these sounds from the physics code. Each tick the vehicle's contact events (the records built by the chassis callback `0x8c7570`) are ranked per class by `0x8c0670`, the message builder `0x4bc300` posts the strongest record of each class to the audio thread (message `UpdateCar`, `0x15c` bytes), and the controller `0x840160` of each car turns it into FMOD events.

```mermaid
flowchart LR
  CB["chassis callback 0x8c7570<br/>event record per contact"] --> RK["0x8c0670: class by contact type,<br/>3 strongest records per class (0xdc bytes each)"]
  RK --> MB["message builder 0x4bc300<br/>best record x class scale"]
  MB --> CT["controller 0x840160"]
  CT --> CO["0x840040 collisions<br/>env / object / car"]
  CT --> LA["0x83f2d0 landing"]
  CT --> SC["0x83f600 scrape"]
  CO --> EV["FMOD events with parameter size"]
  LA --> EV
  SC --> EV2["loop Scrapes/Looping/Sparks<br/>parameter Scrape"]
```

- **Classes** (table `0x8c0a08` indexed by the chassis contact type of [doc 19](19-vehicle-collisions.md) section 3): type 2 is *environment* (class 0), types 1 and 9 *car* (class 1), types 3 to 8 and 10 *object* (class 2), anything else class 3 (not reported). The scenery types 5 and 10 of doc 19 therefore sound as objects.
- **Record** (`0x8bbbb0`): `+0x70` is the contact speed along the normal (a difference of the two bodies' point velocities, in m/s **[inf]**), `+0x78` that speed times `0xc35268` = 0.018645 (1 / 53.6), `+0x74` the length of the tangential part of the same difference and `+0x7c` that length times 0.018645. The builder reads `+0x78` of the best record of each class and multiplies it by the tweak variable `Scale Env / Car / Object Collision` (**3.0 / 3.5 / 0.4**); the scrape value is the largest `+0x7c` of the environment class. A closing speed `v` therefore gives the section strength `v x 0.018645 x scale`.
- **Collision** (`0x840040`, one call per class, event names in the pairs at `0xd41a28..0xd41a3c` for the normal camera and the crash camera): a timer per class grows by the tick; when it exceeds the class's minimum interval (**0.5 s environment, 0.2 s object, 0.13 s car**) and the strength exceeds `Collision Threshold` (**0.1**), the event is started with parameter `size` = strength and the timer reset. The threshold therefore corresponds to a closing speed of 1.79 m/s against scenery, 1.53 m/s against a car and 13.4 m/s against an object, and `size` reaches 1 at 17.9, 15.3 and 134 m/s. An environment event also needs a flag that is set at construction and at the end of every scrape update and cleared when an environment event starts, so that at most one starts per tick. The car call also keeps a decaying sum, `aggression = (aggression + strength) x 0.95` each tick (`this+0x1b4`), which is passed back as the call's last argument, where `0x83fc90` does not use it.
- **Start** (`0x83fc90`): attributes volume 1.0, the position (the contact point moved by 5 x ((point - car position) . d) d, with `d` the vector at message `+0xf0`, the car's direction or velocity **[?]**), that vector, three boolean attributes, attributes 8 and 9 = **20 and 50** (collisions) or 5 and 50 (the LFE landing event) **[inf: the inner and outer radius of the game's own 3D law]**, then the parameter `size`.
- **Landing** (`0x83f2d0`): the "no wheel on the ground" flag arms it; on the first tick with a wheel down, `size = air time / 2 + fall height / 10` (`Landing Impact Scale Time` 2 s, `Height` 10 m, the height measured from the highest point of the jump); above 0.1 it starts `Surface/Landing/LandImpact`, above 0.75 `Generic_LFE/LFE/PLAYER_LAND` as well.
- **Scrape** (`0x83f600`): `acc += scrape value`; `x = clamp((acc - 0.31) x 1.0, 0, 1)`; `acc x= 0.75` each tick. Above 0.1 (and not in the crash camera) it starts `Scrapes/Looping/Sparks` and sets `Scrape = x` each tick; the loop stops once `x < 0.05` (always in the crash camera) and 0.5 s passed since the last update. For a constant tangential speed `s` the sum settles at `0.0746 s`, so the scrape starts at 5.5 m/s and saturates at 17.6 m/s.

**Link with the spark constants of R3** ([`docs/review/06b`](review/06b-vehicle-update.md) section 13.11): the 2000 kg gate, the 1 cm merge, the 0.001 speed and the 50 degree cone act on the **spark particles** (records queued by the filter `0x8c67f0`, consumed by the effects manager `0x8dbcf0`). The sounds above do not read those records: they read the event records of the callback `0x8c7570` through `0x8c0670`, with their own constants. A light object can be heard without sparks, and sparks without a sound below the 1.79 m/s threshold **[inf]**.
The controller also branches on the car kind: the AI cars take `0x83f030` (`GenericPowerPlays/AI_CAR/{ROLL, CRASH, ROLL_TAKEDOWN, CRASH_TAKEDOWN}`), decoded in section 8.8. `0x85bda0`, which an earlier version of this section took for the tyre handler, is the update of the player's engine object (it creates `Tonic/Tonic/Engine`, section 8.1, and calls `0x8576e0`); the tyre objects are `0x85bab0` (two of them, left and right), `0x861040` (constructor and start) and `0x860e90` (parameters), fed by the wheel function `0x8ceba0`: `Surface/<surface>/Tyre_*` with `Peel`, `Skid`, `WheelSpin`, `Speed` and `Lockup`, scaled by the four `Audio/Car/Surface/*` tweaks (all 1.0), section 8.7. `Generic/TestSound/ReverseGearWhine` (`speed`) is not ported.

### 7.5 What the port does

- `ss_audio::carfx` transcribes the controller of section 7.4: `Tweaks` holds the 13 defaults read from the executable, `CarAudio::update(&CarFrame, dt)` returns `CarEvent`s (`OneShot`, `ScrapeStart/Set/Stop`); 4 unit tests (thresholds and intervals, the crash camera and the car and object classes, the scrape accumulator and its stop, the landing sum). `ss_audio::events::EventBank` holds FEV and FSB bytes (the sandbox reads the eight projects `EVENT_PROJECTS` from `resident.ark`) and decodes the recordings on first use.
- `GameAudio::use_event_bank` switches the impacts from the stand-in thumps to these events: `Impact` now carries the contact class (`Hit` environment, `CarHit`, `ObjectHit`, `Landing`) and the tangential speed, `Feed` the car's position. The sandbox feeder still has no contacts (section 5.7), so it supplies the **[inf]** estimate: the car's speed change in one tick as the closing speed, and as tangential speed the part of the previous velocity perpendicular to that change; everything after that is the original's. Task C2 adds the car-car class from the opponents (section 8.8); nothing in the slice produces `ObjectHit` (the slice has no object contacts).
- `NativeAudio::open` takes the event bank (`ss_sandbox::audio::event_bank`); the browser build keeps the stand-ins (the page receives only the engine bank).
- The recordings are the shipped ones: `NewSmall_*`, `NewMedium_*`, `large*` for the environment, `small*` / `large*` / `NewSmall_*` for cars, `generic_small 7` for objects, `LANDING_*` and the 16 kHz bass hit for landings, `Scrape_Loop_Bounced` (48 kHz, looped end to start by the event) for scrapes. The stand-ins of section 5.1 play when no bank is loaded.

### 7.6 Swooshes and menu sounds **[obs]** names, **[inf]** use

- The level files `audio/locales/<level>/<level>_audio_swooshes.xml` (9 in `resident.ark`) hold 407 `AudioSwoosh` boxes (`fmod_event_name`, `inner_radius`, `outer_radius`, `volume`, `trigger_fmod_event`, `transform`); 404 name one of the five `Swooshes/Swooshes/OVERHEAD_*` events (152 light, 104 medium, 66 heavy, 58 sign, 24 gantry), the others an empty name, a misspelt `xSwooshes/...` and `SwooshHigh`, which the bank lacks. The tweaks of `0x8590b0` give the box its law: velocity range 24 to 45.7 (`Audio/Swoosh/Swoosh Box/Velocity Range`), volume at the range ends, projection angle multiplier 1.5 **[inf]**: the event's `velocity` parameter (0..1) is then the car's speed through that range. The car-to-car swoosh (`APPROACHING`, `FINISHING`, `DEPARTING`, projected relative speed 3 to 8, event `Swooshes/Swooshes/IncomingSwoosh`) names an event the bank does not hold. The nemesis vehicles have their own swoosh voices (inner / outer radius 8 / 18 battle car, 30 / 60 helicopter, 20 / 40 truck, 2 / 10 for debris; Doppler range 4; relative speed 2 to 50, helicopter 2 to 14; pitch modifier -12 semitones for the helicopter and -6 for the truck, the battle car's is set elsewhere).
- The menu and HUD sounds are plain one-shots by event name (`Menu/Menu/Menu_left`, `PromptSelect`, `PromptConfirm`, `Locked`, `Menu/HUD/POWERBAR_STEP_1..3`, `SCOREBAR_STEP_*`, `MULTIPLIER_ADD/LOST`, `FinalLap`, `Menu/Elimination/warning_beep1..3`, `Menu/Loading_loop/*`); the `FrontEndMenu` project of the disk (28 events) serves the front-end screens. Task C2 wires them (section 8.8).

### 7.7 Verification **[obs]**

`ss-sandbox/tests/audio_events.rs` renders the director offline (`out/audio-events/*.wav`, 44.1 kHz, no output device); `check_audio_events.py` then recomputes each render from the source recordings (dumped as raw floats), the logged gains and the mixer's law (constant-power pan, linear resampling, master 0.8, clamp):

| Render | Result |
|---|---|
| environment sweep, closing speeds 1.5, 2.5, 4, 6, 9, 13, 18, 30 m/s, one hit every 1.5 s | the 1.5 m/s hit is silent (below the threshold), the seven others start `Generic` with `size` 0.14, 0.22, 0.34, 0.50, 0.73, 1.0, 1.7; peaks 0.41, 0.51, 0.54, 0.57, 0.94, 1.0, 1.0; small recordings up to 0.5, a `NewMedium` at 0.73, the `large` layer joining above 0.71; difference from the recomputed mix below 1e-4 |
| car sweep (1, 3, 8, 20 m/s) and object sweep (5, 14, 25, 40 m/s) | 3 events each (1 m/s is under 1.53, 5 m/s under 13.4), two layers for cars; recomputed mix equal to 1e-4 |
| landings (0.4 s / 1 m, 1.0 s / 5 m, 1.6 s / 12 m) | sizes 0.3, 1.0, 2.0; the LFE event (16 kHz mono, resampled) twice; 0.20 of the energy below 120 Hz in the second after the plain landing, 0.79 and 0.87 after the two with the bass layer |
| scrape (14 m/s for 2 s, then free air) | starts at the 32nd tick, `Scrape` settles at 0.734 (predicted 0.7345), the loop equals the recomputed one (48 kHz stereo looped, gain ramped per block), silent after the 500 ms fade-out, no step larger than the recording's own |

The decoded recordings exceed full scale before the mixer (peaks 0.96 to 1.58 over the sources used), so the largest hits clip at the clamp (0.09 % of the samples of the environment sweep): that is the data, summed by three layers; no limiter of the original was found **[?]**.

## 8. The Tonic trigger chain and the DSP after the grains (task A4)

### 8.1 The ten trigger sequences **[obs]** (names, order), **[inf]** (kind assignment)

The state engine (`0x8560e0`, the parser of `Engine_States.xml` into its settings object) parses ten named trigger structs of `0x28` bytes from `+0x4b0` with `0x853dc0` (Front, Rear and LFE sends, ducker gain and release, random volume low and high, engine mix send): **`Pop`, `UpGearExit`, `UpGearEngage`, `DownGearExit`, `DownGearEngage`, `Backfire`, `EnterBoost`, `Boost`, `ExitBoost`, `Thumper`**. The player's ten trigger slots (section 6.7) are in the same order with the kinds 5, 0, 1, 2, 3, 4, 6, 7, 8, 9; the 60 banks (30 cars at 44.1 and 21 kHz) hold one-shots of these kinds:

| Slot | Sequence | Kind | In the 60 banks |
|---|---|---|---|
| 0 | `Pop` | 5 | every bank, always 9 recordings of 142..593 ms |
| 1, 2 | `UpGearExit`, `UpGearEngage` | 0, 1 | every bank, 3 recordings each, 380..1397 ms |
| 3, 4 | `DownGearExit`, `DownGearEngage` | 2, 3 | every bank, 1 to 3 recordings, 327..1127 ms |
| 5 | `Backfire` | 4 | none |
| 6, 7, 8 | `EnterBoost`, `Boost`, `ExitBoost` | 6, 7, 8 | 4, 34 and 4 banks, one recording each (593, 54 and 800 ms) |
| 9 | `Thumper` | 9 | every bank, one recording of 57..60 ms |

The player polls slots 0 to 5 and 9 each update (`0x8a0ef0`); the three boost slots are not polled there. The nine-recording kind is the one a random pick makes sense for, which is why `Pop` is slot 0; the assignment of the other kinds rests on the order alone. The table `0xd47af8` of section 6.4 (`UpGearExit` ... `Pop` from index 2 to 7) is thus the order of a debug print, not the kind numbers **[inf]**.
The state engine's own states are `/NormalDriving` and its children `GearUpWobble`, `GearChangeDown`, `GearChangeUp`, `Skidding`, `RevLimiter` (registered by `0x857500`); `Setting*` values are looked up by name (over a hundred names: gear change timing, wobble scales, pop chance and volume by rpm, rev limiter, skid, lost-gear rpm moves, per-camera scalers) with the bundle's XML as the source; the state handlers sit in `0x85d610..0x85f5b0`, one function per sub-state, and are transcribed in section 8.4 **[obs]**.
Which event the player's engine is: `Tonic/Tonic/Engine`, created by `0x85c170` (category `PlayerEngine`, one parameter `param00` 0..1), with the grain player attached through `0x89f4a0`; the AI cars create `Vehicles/CPU/<name>` and the event `<name>/Tonic/<name>` with `rpm` and `load` (section 7.2).

### 8.2 After the grain sum **[obs]** (structure and constants), **[inf]** (filter forms)

The block summed by the player goes through, in `0x8a1400` (every update): a low-pass biquad (`0x8b22d0`: cutoff, Q; mix `0x8b0760`; a clamp to 0..1 `0x8b2280`), a band-pass biquad (`0x8b2500`, same two setters) and a saturator (`0xb21d10`, `0x7793b0`, `0xb21d60`: three parameters clamped to 0..1). The cutoff is `min(largest grain length / block length x base, rate / 2 - 30)` (the block length is the pitch of section 6.4, so the filters follow the engine speed); bases, Q and mixes come from the bundle (`SettingsLowPassFreq_n`, `...Q_n`, `...Wet_n`, `SettingsBandPass*_n`, `SettingsSaturationMix_n`, `...Amount_n` per aggression band, `n` up to `SettingsAggressionBandCount`).
The biquads are the RBJ cookbook forms (`w0 = 2 pi f / rate` with `2 pi` at `0xba0c10`, `alpha = sin w0 / (2 Q)`, `-2.0` at `0xbb8300`).
`0x8a1300` then converts six speaker gains from decibels (`0xa08100`) into the render object: **front left / right -4 dB, centre 0, LFE 0, rear left / right -60 dB**, and **-7, -7, 0, 0, -5, -5** for the bumper camera; `Audio/Tonic/Master Volume` is **0.5** (`SettingMasterVolume` and `SettingMasterVolumePostDSP` of the bundle apply on top). No limiter was found in this chain; the clamp of the final 16-bit conversion is FMOD's **[?]**.
Ported in task C2 (`ss_audio::tonic_dsp`, section 8.5): the three units, the cutoff rule, the speaker gains and the master, with the camera-dependent scalers applied by the block builder of section 8.5.

### 8.3 Inputs of the engine **[obs]**

The player block takes the normalised `rpm`, `load` and a pitch in semitones from the state engine. `ss-vehicle` has no gearbox: the gears, the rpm and the shifts of the engine sound are produced by the audio state machine of section 8.4 from the car's speed, throttle and wheels. `SettingsUseTonicInput` exists in the settings; its use was not traced. The rpm range of the AI event (-300..7500) is the only other rpm scale found in the data.

The state engine reads one input structure per frame (`ss_audio::state::update::Input`, the fields `0x85bda0` copies from the message `0x4bc300` builds for the car, offsets in the structure):

| Offset | Field | Source in the sandbox |
|---|---|---|
| `+0x00` | camera 0 chase, 1 bumper, 2 bonnet | `Chase::kind` |
| `+0x04`, `+0x08`, `+0x0c` | gas, brake, steering | the driver's controls; the input state of the vehicle |
| `+0x10` | speed in mph | `Report::speed_mph` |
| `+0x14`, `+0x18` | slowest wheel surface speed, capped at 200, and fastest, floored at 0 | `(spin + extra spin) x 2.2374146` per wheel (`0xbb7cc4`, from `0x8ceba0`), then the loop of `0x4bc300` **[obs]** (`min` and `max` over the four wheels) |
| `+0x1c` | 130 | constructor |
| `+0x20` | largest wheel-spin level | `ss_audio::tyre` (section 8.7) **[inf]**: the field is taken to be the larger of the sides' `WheelSpin` |
| `+0x24` | grip blend `(1 - slip) x sum + slip x 0.5` | **[inf]**: `sum` is the sides' grip halved; the vehicle fields behind the ratio are not traced **[?]**, the port takes ratio 1 and `sum` 0.5 |
| `+0x28`, `+0x2c` | boost, coast | 0 and 0 (no boost in the slice; the holder output `0x8d0940` is not wired) |
| `+0x30` | reverse | forward speed below -1 mph |
| `+0x38`, `+0x39`, `+0x3a`, `+0x3c` | silent flag, kind, no rear speakers, forced aggression | not racing and no countdown; 0; false; 0.5 |

The mapping of `+0x14` and `+0x18` to the wheel speeds is **[inf]**: the message fields were identified from the builder's code, the Input offsets from the copy in `0x85bda0`. With these two the rpm follows the speed with the gear sawtooth; with the constants 200 and 0 that an earlier reading of the message gave (the initial values of the loop) the rpm stayed at the bottom of the gear's range up to about 50 mph and the engine shifted down once a second under full throttle (item 1 of section 8.11).

### 8.4 The state machine **[obs]**

The framework (`AudioStateMachine`: `0x8a89b0`, `0x8a89e0`, `0x8a8a10` for the three passes; `0x8ab4c0` enter, `0x8ab6b0` process) runs a tree of six states, `NormalDriving` and its five children. Each frame: the pre-update of the active states, then every child not yet active is offered the entry (`Enter?`), then the transitions and updates, then the post-update. Entering evicts the active states of the same or greater depth unless they are AND states (`Skidding`, `RevLimiter`) and is refused when an active state of the same depth has a higher priority (`GearUpWobble` has 1, the others 0); a state that leaves for good and is not an AND state ends the pass for the states after it. The callbacks sit in six vtables (`0xc29e78` `NormalDriving`, `0xc29ed8` `Skidding`, `0xc29ea8` `RevLimiter`, `0xc29f68` `GearUpWobble`, `0xc29f08` `GearChangeUp`, `0xc29f38` `GearChangeDown`): 21 slots point to 20 functions in `0x85d610..0x85f610` (`0x85f110` is shared by the two shifts), the rest to shared no-op stubs.

- `NormalDriving` (`0x85d910` pre-update, `0x85e850` update, `0x85e4a0` post-update, with `0x85d9e0` for a silent car and `0x85e1d0` for a driving one): the pre-update clears the ten trigger structures; the update takes the rpm to the target of the current gear (`0x85d540`: the rpm interpolated over the gear's speed range between its jittered low-entry and high-exit marks), sets the rpm and load rates (0.05 when rising, 0.01 below 1,500 rpm and 0.025 above when falling), the load (power load plus steady load, with their decays), blips the engine with the throttle when the grip blend is under 5 % (`0x85db70`), runs the thumper and boost sequences (`0x85dc40`) and rolls the pop; the post-update derives the mixes of the aggression band (`0x85de70`), draws the volume of every armed trigger once per frame and ducks the engine by the strongest of them.
- `GearChangeUp` / `GearChangeDown` (`0x85ee70`, `0x85ef00`, `0x85f010`, `0x85f150` / `0x85f1c0`, `0x85f290`, `0x85f330`, `0x85f460`, shared exit test `0x85f110`): a shift up is entered once the minimum time since the last shift has passed and the car is over 1.2 times the gear's top speed, or the fake speed is over it without the shifted flag; a shift down when the throttle is under 0.9 and the next lower gear's top speed, corrected by the fake speed's recent rise, is over the fake speed, or the rpm is under the gear's low-exit mark, or the fake speed is under half the first gear's top. The entry fires `UpGearExit` or `DownGearExit` (level = throttle for the up shift, 0.5 or 1 for the down shift), picks the next gear (`0x85d610`, which also draws the three jittered rpm marks of the gear from the generator) and draws the shift length; during the shift the rpm moves linearly from its value at the entry to the gear's low-entry mark, the load and volume are the shift settings and the pop, thumper and boost triggers are cleared; the exit, when the shift time exceeds its length, fires `UpGearEngage` or `DownGearEngage`, adds the throttle-scaled steady load after an up shift and requests `GearUpWobble`.
- `GearUpWobble` (`0x85f500`, `0x85f5b0`, `0x85f610`): a short pitch wobble read from one of six 17-point curves in turn.
- `RevLimiter` (`0x85e970`, `0x85e9c0`, `0x85ea20`): above the activation rpm the engine hits the limiter at a random rpm, falls back at the fall rate and hits it again.
- `Skidding` (`0x85ed80`, `0x85edd0`, `0x85ee30`): the wheels run faster than the ground (the fake speed over the speed by 5) until the speed is within 3 of it; while it lasts the rpm rate is 0.1 and the load rate 0.3.

The settings are the block of the player's slot (`0xd8cd50 + 0x7c8 x slot`, 498 words) built by the parser `0x8560e0` from the car's bundle (`ss_audio::state::slot::Slot::parse`); the constructor defaults are 300 words (`0x853f30`). Four generators with the multiplier 31,415,821 mod 2^30 (`0xd427dc` gears, `0xd427e4` pops, `0xd427ec` limiter, `0xd42120` trigger volumes) are seeded like the player's. `ss_audio::state` reproduces all of it; the vectors (`tools/audio/golden_state.py`, 2,560 rows: three parsed bundles, 1,070 callback cases, 800 machine frames on a tree laid out by hand in the interpreter, 400 whole-frame updates) are regenerated from the executable by `check_c2_engine.py` and equal the committed file; `cargo test` replays them bit for bit.

### 8.5 The frame, the block and the filters **[obs]**

`0x8576e0(this = owner, input, player, rpm out)` is the cEngine update (slot 4 of the vtable `0xc2a5c0` points to `0x85bc60`, which calls it). It takes the player's filtered rpm (`0x89f870`), feeds the intake (`0x856fd0`, or the reset `0x855470` when the car is silent: a ring of ten speed, wheel-speed and steering deltas, three smoothed values, the grip and slide accumulators and the fake-speed offset), runs the machine, and builds the 0x260-byte block of the player (`0x89f860`): rpm, rate, load, load rate, gas, pitch and rate, ten trigger structures (armed byte, strength = level x settings x the camera's one-shot scale, six speaker gains, send to the engine bus), the exhaust, engine and master volumes (capped at 2), the gain tables, the window, the aggression, and the low-pass, band-pass and saturator settings; two scalings by camera records (`0x853c80`: the camera's record at `0xd8 + 0x34 x camera`, then the slot's at `0x760`), the bumper flag and `master_post = SettingMasterVolumePostDSP x 0.5` (doubled when the car is flagged). `Engine::update` in `ss_audio::state::update` is the same code.

The player (`GrainEngine::drive`, `PlayerParams`) takes the block each frame: the targets and rates of the rpm and load filters, the volumes, the pitch and the window; the DSP settings; the polled triggers (slots 0..=5 and 9, section 8.1) start one one-shot each when armed with a strength above 0, the front gains reaching the front pair directly and the send going through the filters. After the grain sum, per block (`ss_audio::tonic_dsp`):

1. the low-pass biquad (type 1, `0x8b10e0`), then the band-pass biquad (type 3, `0x8b1860`; setters `0x8b22d0`, `0x8b2500`, sine and cosine on the x87 stack at double precision then rounded), each with the cutoff `min(largest grain length / block length x base, rate / 2 - 30)`;
2. the saturator (`0x8afc50`): `y = |x| / (|x| + k) x (k + 1)` with `k = (1 - amount) x 0.999 + 0.001`, the sign kept, capped at 1;
3. each unit mixes `out = dry x x + gain x wet` over sub-blocks of 64 frames inside chunks of 256 (`0x8a0590`), the gains ramped linearly from their previous to their current value (`0x8ad520`);
4. the speaker gains `10^(dB/20)` (`0xa08100`, clamped to +-60 dB) with the slew of `0x8a8290` (0.05 per call), front pair only in the port; the master `master_post` multiplies the bus and the voices' direct path.

The vectors (`tools/audio/golden_dsp.py`, 352 rows) cover the setters, the process blocks, the parameter update, the dB conversion and the slew; the Rust code equals them bit for bit. The stereo fold-down of the six speakers and the way the player merges the one-shot voices with the filtered bus are **[inf]**.

### 8.6 Who starts the one-shots **[obs]**

From the callbacks: `UpGearExit` fires when `GearChangeUp` is entered and `UpGearEngage` when it leaves; `DownGearExit` and `DownGearEngage` the same for `GearChangeDown`; `Pop` is drawn each frame the throttle is under 0.2 and the rpm over the cut-off, with a chance and a volume interpolated over the rpm range; `Thumper` is armed on every frame where its 4-step sequence (`ThumperSequence_n`, 1.0, 0.95, 0.97, 0.96 for `supercar_04`) and the load allow it above 2,500 rpm (scaled up to 4,000); `EnterBoost`, `Boost` and `ExitBoost` follow the boost input; no callback writes `Backfire`. In the scripted drive of section 8.9 the kinds fired are 0, 1, 2, 3, 5 and 9, each on the frame of its transition.

### 8.7 The tyre sound **[obs]** (function), **[inf]** (inputs)

`0x8ceba0(wheel, record, vector, a3, a4, a5, dt, quiet, speed)` turns one wheel into the record fields the tyre sound reads. With the friction circle not saturated, the skid level `S` slews towards `min(1, (max(|slip speed| - 1, 0) / 3 + |lateral speed| / 2 + |a5| / 20) x k)` at `dt` per second, where `k = clamp(a4 / a3, 0.7, 1)`; saturated, it is set to `(|slip speed| / 20 + |lateral speed| / 80 + |a5| / 80) x k`. The wheel-spin level is `clamp01(|(radius x extra spin + 2 x max(slip speed, 0)) / 40|)`, raised to the slip ratio when the slip speed is positive; the lockup flag is 1 when the wheel turns at under 0.2 while the ground moves under it at over 0.2; the surface speed is `(spin + extra spin) x radius x 2.2374146` mph. `ss_audio::tyre` transcribes it; 600 interpreter cases (`tools/audio/golden_tyre.py`) equal the Rust code bit for bit.

`0x4bc300` then takes, for the left side (wheels 0 and 2) and the right (1 and 3), `Peel` = the larger skid of the unsaturated wheels (1 as soon as one is saturated), `Skid` = the larger skid of the saturated ones, `WheelSpin` and `Lockup` the larger of the two, and the sum of the two sides' ratios as the grip. `0x85bab0` keeps one event per side: the surface id found in the table `0xd11ac8` (material 4 water, 8 and 11 sand, 10 and 12 gravel, else tarmac; ids 4, 3, 2, 1) names `Surface/<Water|Sand|Gravel|Tarmac>/Tyre_Left|Right` (table `0xd42a64`); the event runs while the car is on a surface, a new surface stops it and starts the other, and `0x860e90` sets its parameters `Peel`, `Skid`, `WheelSpin`, `Speed`, `Lockup` every frame. In the port (`GameAudio::update_tyres`) the looped voices of the event follow the parameters like the scrape loop.

Inferred: the key of the surface table is the wheel's material type (4, 8, 10, 11 and 12 fit the water, sand and gravel materials); `a3` and `a4` are two vehicle fields read as floats whose bits are integers (the material and the surface of the wheel), so the real ratio depends on denormal handling and is not known: the port uses ratio 1; `a5` is a speed term the port sets to 0; `Speed` is the car's speed in mph.

### 8.8 The world's sounds in the sandbox **[inf]** where marked

- **Swooshes.** The 9 level files hold 407 `AudioSwoosh` boxes: 152 `OVERHEAD_LIGHT`, 104 `MEDIUM`, 66 `HEAVY`, 58 `SIGN`, 24 `GANTRY` (404), one empty name, one `SwooshHigh`, one misspelt `xSwooshes/...` **[obs]**. `ss_audio::world` parses them and starts the event when the car comes within the inner radius of the box and re-arms beyond the outer radius **[inf]** (the box is the unit cube centred on its origin, mapped by the transform's three axes); the `velocity` parameter is the car's speed in m/s mapped from 24 to 45.7 (`Audio/Swoosh/Swoosh Box/Velocity Range`), the box's `volume` and radii give the gain and the 3D law. At velocity 0 the event's volume envelope plays nothing (measured).
- **Menu and HUD.** 52 `Menu/<group>/<event>` strings are in the executable; 37 resolve in the resident `Menu` project and all 37 start a recording **[obs]**. The 37 are the 38 complete names of section 7.2 less `hud_line_pass_lap_03`, which the project lacks. The other 14 strings are not events of that project: the prefixes `Menu_` and `Music_Level_`, `Music_Level_5` and `Vehicle_toggle` (events of the `FrontEndMenu` project, section 1.3), and ten names such as `Menu_select`, `Rewind`, `Volume_slider`, `TrackSelect`. `ss_frontend::menu::Menu` records the sound of each key (`Menu_up|down|left|right` when the cursor moves, `PromptConfirm` and `PromptBack` when the stage changes, `Locked` for an accept that changes nothing) **[inf]**; `ss-native` drains them into a director that holds the event bank only. The original plays them from its menu scripts, whose mapping was not decoded.
- **Car-car contact.** The slice has no contact between the player and the opponents (the bodies pass through each other), so `Feeder` raises one class-1 contact when an opponent's centre comes within 3 m of the player's and re-arms beyond 6 m **[inf]**; the closing speed is the relative velocity along the line between the centres, the tangential speed across it. `carfx` then applies the original's rules: the strength is `closing x 0.018645 x 3.5` (measured: 15.8 m/s gives `size` 1.03, two layers `large4` and `NewSmall_03`). There is no `ObjectHit`: the slice has no object contacts.
- **AI cars.** `0x83f030` is the roll and crash controller of an AI car, not its engine: when the car's flag is set it starts `GenericPowerPlays/AI_CAR/CRASH` (or `CRASH_TAKEDOWN`) once and the loop `AI_CAR/ROLL` (or `ROLL_TAKEDOWN`), whose parameter `rollspeed` is half the sum of the absolute velocity components **[obs]**. The sandbox calls a car rolling when its up axis is tilted past 53 degrees **[inf]** (the slice has no take-downs). The engines of the AI cars are `<car>/Tonic/<car>` events (section 7.2) with `rpm` and `load`; their event has no envelope on `rpm` and nothing sets either parameter, so the recording just loops (section 9); the port plays them behind an option.

### 8.9 Verification **[obs]**

`check_c2_engine.py` regenerates the three golden files from the executable (DSP 352 rows, state 2,560, tyre 600), runs the Rust tests, the wasm32 build and the offline renders (nothing is played): `ss-sandbox/tests/audio_state.rs` drives two cars (`supercar_04`, `musclecar_12`) through a 31 s script (standstill, full throttle to 135 mph, lift off, full throttle again, braking, half throttle) with the state engine, the grains and the DSP, and `audio_world.rs` the world's sounds. Measured on the renders:

| Render | Result |
|---|---|
| level | rms 0.16 and 0.19, peak 1.0 with 0.02 % and 0.05 % of the samples at full scale (the thumper and shift one-shots) |
| rpm against speed | at full throttle the rpm unit follows the speed (correlation 0.63 and 0.59 over 14 s) and falls by a median 0.17 and 0.20 after each of the 5 up-shifts; it falls when the throttle is released (0.86 to 0.73 and 0.83 to 0.68 in 3 s) |
| spectrum | the spectral centroid of each half second follows the rpm (correlation 0.75 and 0.83) |
| continuity | the mean sample step at the 735-sample joins over the step inside the blocks is 0.975 and 0.970 |
| trigger timing | `UpGearExit` fires on every entry of `GearChangeUp` (5 of 5 frames), `UpGearEngage` on every exit, `DownGearExit` and `DownGearEngage` on the entries and exits of `GearChangeDown`, and every frame with an armed trigger starts voices (1,634 and 1,601 frames, 0 differing); with the loops muted the shots-only render rises at the gear events (median level ratio 3.2 and 1.45) |
| swooshes | one start per approach, `velocity` 0.28 and 0.97 at 30 and 45 m/s, the louder recording for the faster pass (gain 0.075 and 0.29), the render rises by a factor of thousands at each start |
| menu | 37 events, every 0.27 s segment audible |
| tyres | on a 24 s slalom the render follows the skid (correlation 0.55) and the wheel spin (0.71); both sides play `Surface/Tarmac/Tyre_*` |
| contact and rolling opponent | one `CarHit` of size 1.03; one `AI_CAR/CRASH` and 180 ticks of `AI_CAR/ROLL` |

### 8.10 What stays open **[?]**

- The 60 Hz inputs the sandbox cannot give: the vehicle fields behind `a3` and `a4` of the tyre function (section 8.7) and therefore the true value of the grip blend `+0x24`; the holder output `+0x2c`; the boost input. The rpm trace depends on `+0x14` and `+0x18` (section 8.3).
- The state engine, the grain engine and the event bank run in the browser page since task E3 (section 5.5b); what the browser still lacks is the install's `.fsb` banks (level ambience, music), which are not in `resident.ark`.
- The `Speed` parameter of the tyre events, the surface key of the table `0xd11ac8`, the swoosh box law, the menu mapping, the car-car contact and the rolling test are **[inf]** as marked above.
- How the player merges one-shot voices with the stereo bus and how it folds six speakers to two **[inf]**; the port plays the front pair.
- The engines of the AI cars: section 9 (what is left open there is in section 9.8).

### 8.11 Mistakes of this task (C2)

1. **The wheel speeds read as constants.** The two floats the message builder starts at 200 and 0 are the minimum and maximum of the wheel surface speeds, written by the loop that follows; read as constants they left the fake speed at zero and the engine at the bottom of the gear range below 50 mph. Found by rendering and looking at the rpm trace, fixed by reading the loop.
2. **The emulator's NaN.** The interpreter returns the positive quiet NaN where the CPU returns the negative one, so a division of two zeros made a golden row that no real run could produce; the vectors avoid zero divisors.
3. **`Pick::Random` drew from `n` instead of `n - 1`.** The call site `0x8a0361` passes the count minus one to `0x418bb0`, whose result is exclusive of its argument (500 calls on the interpreter with 8 returned 0 to 7), so the original never picks the last recording of a kind with several. Found by reading the call site, then measured.
7. **Pending blocks overwrote each other.** `GameAudio::update` replaced the block the audio callback had not taken yet; with several simulation ticks between two callbacks the one-shots armed for one frame (the gear events) were lost. The one-shots of a replaced block are now kept (`replace_pending`, unit test). Found by reading the live path, not by the offline render, which drives the player one block per frame.
4. **A state left for good ended only its own turn** (the machine kept visiting the states after it in the same frame); the 800-frame replay disagreed until the pass ended there as `0x8ab6b0` does.
5. **The golden file first held every memory word touched** (1.7 MB); the interpreter now records only what the Rust code reads and writes.
6. **A first check of the trigger onsets compared levels of overlapping shots** (the thumper fires every frame) and failed on a correct render; the claim is now the frame of each transition and the number of voices started.

## 9. The engines of the AI cars and the voice law (task G23)

Marks: **[obs]** read in the executable on disk or measured by [`specs/checks/check_g23_ai_audio.py`](../specs/checks/check_g23_ai_audio.py) (about 40 s: instruction-level reads, three interpreter-generated vector files, offline renders); **[inf]** inferred; **[?]** open. Nothing was played on a speaker: every statement about sound is a number on a rendered file. The port is behind an option that is off by default, as nobody listened (section 9.7).

### 9.1 The chain, from the race set-up to the event **[obs]**

```mermaid
flowchart LR
  PRE["0x7f30c0 race preload<br/>pick a recording per AI car"] --> NAME["0x8359a0: 'NAME/Tonic/NAME'<br/>in slot k (8 x 0x78 bytes)"]
  PRE --> PROJ["0x7f2fa0: project Vehicles/CPU/NAME"]
  NAME --> START["0x7f1a50: StartCar for each vehicle<br/>0x83eeb0 -> 0x85c170 creates the event"]
  MSG["0x4bc300: UpdateCar every tick<br/>for every active vehicle"] --> CTL["0x840160 controller<br/>message +4 = 0: AI branch"]
  CTL --> ENG["0x85bda0 AI branch:<br/>volume, position, velocity"]
  CTL --> CR["0x83f030 roll / crash"]
  START --> ENG
```

- The audio system holds **8 car objects** of `0x3f8` bytes (`+0x180`, constructor `0x835aa0`) and **8 event-name slots** of `0x78` bytes (`+0x2140`). The preload `0x7f30c0` (message `0x2b`, handler `0x835340`) walks the vehicle table of the race (up to 8 entries of `0x70` bytes: name, human flag at `+0x6c`, active flag at `+0x6d`); a human car goes to the Tonic loader `0x83b540` (section 6.8), every other car gets a recording, the project `Vehicles/CPU/<name>` (`0x7f2fa0`, which returns false when the file is absent) and the event name `<name>/Tonic/<name>` stored in its slot (`0x8359a0`).
- `0x7f1a50` then starts a car object for **every** vehicle below the table's count; a car that is not a listener's own gets the AI branch: `0x83eeb0` calls the engine-object constructor `0x85c170`, whose AI branch creates the event by the slot's name (`0x8a4cd0`), sets attribute 2, attribute 0 to 1.0 and attribute `0x1e` to 0, and does not start it.
- Every tick the message builder `0x4bc300` posts an `UpdateCar` message (`0x15c` bytes) for every active vehicle. The byte at `+4` is 1 for a car that belongs to a listener (a local human) and 0 otherwise. The manager function `0x835da0` hands it to the controller `0x840160` of the car's object.
- The **two managers must not be confused**. The nemesis vehicles (battle car, truck, helicopter) have their own manager (`0xd84390`, start `0x838f10`, update `0x83b1e0` / `0x83a2d0`, 32 slots of `0x27c` bytes, the `Audio/Nemesis/Vehicle - *` tweaks): its battle car takes its recording round-robin from seven `Muscle_xx` names. That is not the engine of a race opponent and is not ported here.

### 9.2 Which recording a car plays **[obs]**

The executable's table `0xd3e428` holds 22 names (four `Hypercar`, seven `Muscle`, six `Supercar`, five `Truck`; `ss_audio::ai_engine::AI_NAMES`). For each non-human entry `0x7f30c0` moves a running index by `((s >> 15) x 22) >> 15` with `s' = (s x 31415821 + 1) mod 2^30` (`0x576500`, state `0xd3db98`, initial value `123456789` in the file; section 6.7 gives the same recurrence for the grains, on another state variable, `0xd47ae4`), then on by one, with wrap at 22, while the name is already taken by an earlier AI car or equals (byte for byte, `0x530880`) the `AudioFile` of either of the two first human cars. The index is **not** reset between cars. A race therefore gives each opponent a distinct recording that is **not** tied to its model: the opponent's `AudioFile` in the vehicle database is not read for it (section 6.8 is the human car's side).

- The picks of the port equal the executable's: `tools/audio/golden_ai_pick.py` runs the executable's own `0x7f30c0` in the interpreter (callees that touch FMOD hooked) on 342 vehicle tables (20 seeds, one or two human cars, 1 to 8 opponents) and `ai_engine::pick_names` returns the same events for every row. With the initial seed and the human car `Supercar_04` the seven opponents get `Muscle_05, Muscle_25, Muscle_24, Supercar_10, Hypercar_03, Hypercar_04, Muscle_03`.
- No other instruction references the state `0xd3db98` (a dword scan of the code finds only the two reads of `0x7f30c0`), so the picks are deterministic **[obs]**: the first race after the launch starts from `123456789`, the state carries over from race to race and each opponent consumes one draw. The port's default seed reproduces that first race; `SS_AI_ENGINES=<seed>` starts later in the sequence.
- **`Truck_07` is in the table but `resident.ark` has no `vehicles/cpu/truck_07` project** (the 30 CPU projects are the 21 other names of the table plus `hypercar2_07`, `muscle2_05/24/25`, `supercar2_04/09/10`, `truck2_03/08`, which the table never names). A car that picks it gets no project **[obs]**; that it then has no event and stays silent is **[inf]** (`0x7f2fa0` returns false, and the constructor stops when `0x8a4cd0` returns null, but the lookup of an event in an unloaded project was not read); one pick in 22.
- The `AudioFile` attributes of the vehicle database that name a table entry spell it exactly as the table does (19 names), which is what makes the byte comparison skip the human car's own recording.
- No limiter is needed: with 8 car objects and unique picks every event has at most one instance, while the events' own limit is 7 playbacks (priority 128, category `CPUEngine`, volume 1).

### 9.3 What the event holds and what drives it **[obs]**

Each of the 21 events `<name>/Tonic/<name>` is a complex event with parameters `rpm` (-300 .. 7500) and `load` (0 .. 1) and **one layer, controlled by `rpm`, holding one sound instance over the whole range 0 .. 1** (loop mode 0 = looping; a mono 44.1 kHz recording of 7.42 to 10.14 s, `tonic_source/<Car>_<Model>.wav`), with no envelope. The AI branch of `0x85bda0` sets, each update, only attribute 0 (volume), attribute `0x18` (position, message `+0xe0`) and attribute `0x19` (velocity, message `+0xf0`), and starts the event the first time (`vtable+4`, guarded by the byte at `+9`). No named parameter is ever set for it (the setter `0x8a7170` has no caller in that branch, the executable has no string `rpm` or `load`), so **neither parameter drives anything: an AI car plays its recording looped at its recorded pitch, only louder, quieter and positioned** (the "pitch law" left open in section 8.8 does not exist). The event's `fine tune` word (0.7756 in all 30) has no known meaning and is not applied **[?]**. The velocity has no effect either: the event's `DopplerShiftRange` is 0 and the Doppler block of the voice routine is entered only above 0.01 (`0x8ba6a4`, constant `0xbc07ac`), so there is **no Doppler** on an AI engine.

### 9.4 The volume **[obs]**

The controller's AI branch (`0x840160`) reads two fields of the message, both written by the audio record builder `0x8c29d0` from the vehicle: the speed `+0x40` (`veh+0x17fc` x 2.2374146, mph) and the flag `+0x38` (`veh+0x67c != 0x1d`: the car is out of its normal driving state; the byte clears at the first update with the state back at `0x1d` and `veh+0x1928 >= veh+0x1924`). The value sent to the event is

```
target = flag ? 0 : clamp(mph x 0.04, 0, 1)            (0xc1d840)
v     += (target - v) x dt x 4                          (0xc2382c), v = 1.0 when the car starts (0x83f00f)
volume = muted ? 0 : v                                  (the mute byte at +0xa of the engine object)
```

A car at standstill therefore starts at full volume and fades as `exp(-4 t)` (1.8 % after one second), a car above 25 mph is at full volume and a wrecked car fades out. `tools/audio/golden_ai_volume.py` runs the executable's controller on 40 streams of 180 messages (five frame times, speeds from 0 to 130 mph, wrecked flags) and `AiVoice::update` equals the recorded volumes **bit for bit** on all 7,200 frames. Rendered through the director (a car 6 m ahead, 3 s at a constant speed, level against the 100 mph case): 0 mph 0.00002, 6.25 mph 0.25001, 12.5 mph 0.50001, 18.75 mph 0.75000, 25 mph and above 1.00000, wrecked at 60 mph 0.00002; a car that starts at full volume and stands still goes from an rms of 0.238 in its first 50 ms to 0.00033 in the last half second.

### 9.5 The 3D law of the voice **[obs]**

The routine `cVoice3D::Calculate` (`0x8ba3b0`; its properties are registered by `0x8b9a80`, with description strings in the executable) computes, per listener, the volume and the six speaker gains of a voice from the event's properties. The FEV property names are the voice's own, so the event's `InnerRadius`, `OuterRadius`, `VolumeFalloffResponse`, `VolumeAtInnerRadius`, `VolumeAtOuterRadius`, `OmniAtInnerRadius`, `OmniAtOuterRadius` and `DopplerShiftRange` configure it (the attributes 8 and 9 that the collision controller sets to 20 and 50, section 7.4, are `InnerRadius` and `OuterRadius`: the **[inf]** there is now **[obs]**). The 21 AI events carry radii **5 and 50 m**, response 1, volume 1 at the inner radius and 0 at the outer one, omni 0.5 at the inner radius and 0 at the outer one.

- **Distance factor.** `1` up to the inner radius, `0` from the outer one, between them `curve(1 - t)` with `t = (d - inner) / (outer - inner)` and `curve` the response, `0xae2630`: 0 linear (`x`), 1 exponential (`x x x`), 2 inverse exponential (`2x - x x`; the description string reads "0=Linear, 1=Exponential 2=Inverse Exponential"), any other value `x`. The voice volume is `(atInner - atOuter) x factor + atOuter` times the event volume. For the AI engines this is `(1 - t)^2`: 0.79 at 10 m, 0.25 at 27.5 m, 0.012 at 45 m, 0 from 50 m.
- **Focus.** Unless the voice ignores it (`IgnoreFocus`, 0 for these events), the listener configuration (`0x8a60e0` copies the `Audio/Voice/Focus/*` tweaks) multiplies the volume by `g_out + (g_in - g_out) x focus`, with `g_in` = 0 dB, `g_out` = -3 dB (0.708) and `focus = max(cone, sphere)`: the cone is 1 within 50 degrees of the listener's forward axis and 0 beyond 70 degrees, the sphere is 1 within 10 m and 0 beyond 30 m (both linear between). A voice behind the listener and beyond 30 m is thus 3 dB down, and a voice within 10 m, or inside the cone, is not attenuated. The listener's forward vector is the camera's third row (`SetListener`, `0x4bb9b0` -> `0x8a4420` copy the camera's right, up, forward). Measured in the render: 1.0000 ahead, 0.8540 at 20 m beside or behind, 0.7080 at 40 m beside, 1.0000 within 4 m behind.
- **Omni and pan.** The omni mix `(omniInner - omniOuter) x factor + omniOuter` spreads the source over the speakers; the routine ends with five speaker gains (front left, front right, centre, rear left, rear right; the LFE slot is 0), each `sqrt((1 - omni) x w_k / sum(w) + omni / 5)` (capped at 1) from non-negative weights `w_k` of the source's direction in the listener's horizontal plane. For a source dead ahead the three front gains are equal when omni is 0 (0.58 each at 60 m) and the rears zero. With the camera's right row as the first row of the listener, a source on the camera's **right** gets the larger weight on **slot 0** (which `Channel::setSpeakerLevels` would take for front left): the speaker levels reach `Channel::setSpeakerLevels` in `0x86fd40`, called for the speakers 0, 1, 2, 4, 5 (front left, front right, centre, rear left, rear right) **[obs]**, but the copy from `out+0x18` to the array it reads (`event+0x27c`) was not traced, so either the game mirrors left and right or the first row is the left axis; the sign cannot be told from the code **[?]**, and the fold of six speakers to the two the port plays is **[inf]** (section 8.10). The port keeps its existing pan, `dot(direction, right)`, scaled by `1 - omni`.
- **Not ported [?]:** the distance filters (the routine writes `gain - 1` of a low and a high band to `out+0x0c / +0x10`: gains 0.90 and 0.83 at 20 m, 0.708 and 0.50, i.e. -3 and -6 dB, from the outer radius, the `Distance Filter/Outer LF / HF` tweaks), the reverb mix, the cone of `IsConeUsed`, the head blend and projection, the Doppler block and the multi-listener sum.
- **Vectors.** `tools/audio/golden_voice3d.py` runs `0xae2630` (40 rows) and the whole routine `0x8ba3b0` (480 rows: four voice settings, 15 distances from 0 to 400 m, 8 azimuths, the listener configuration filled by `0x8a60e0`, `acos` and `pow` hooked) in the interpreter; `ss_audio::voice3d` (distance factor, volume interpolation, focus) matches the routine's volume to **1.2e-7** on all 480 rows and the curves bit for bit. The factor of the previous port (`EventPlan::min_distance` / `max_distance`, words 8 and 9 of the event block: 10 / 1000 for the CPU events, 1 / 10000 for the collision and AI_CAR events) is not the voice's law; the AI engines, and with the option the AI crash and roll events, use the properties. The player's collision, scrape, landing and tyre events still use the old linear law: their properties are 20 / 50 (collisions, scrape), 5 / 50 (tyres, landing), response 1, so the original falls off as `(1 - t)^2`, not linearly **[obs]**; changing them is a one-line switch (`own_law`) not taken here.

### 9.6 Contacts of the AI cars **[obs]**

In the controller the AI branch (message `+4` = 0) jumps from `0x840287` to `0x8403f8` and calls only `0x83f030`; the collisions (`0x840040`: environment, car, object), the landing (`0x83f2d0`), the scrape (`0x83f600`) and the tyre objects (`0x85bab0`) are called only for a listener's own car. So **an AI car makes no `ObjectHit`, `CarHit` or environment-hit sound of its own, no landing, no scrape and no tyre sound**; what is heard when the player hits an opponent is the player's own car-car or object contact. `0x83f030` is edge-triggered on the wrecked flag of section 9.4: once, `GenericPowerPlays/AI_CAR/CRASH` and the loop `AI_CAR/ROLL` (parameter `rollspeed` = half the sum of the absolute components of the vector at message `+0x140`), or the `_TAKEDOWN` pair when the manager's byte at `+0x14` is set, positioned by messages `+0xe0` / `+0xf0`. The events `Collision/CPUCars/TakeDownCPUCar` and `Surface/CPU/Skid` of the projects have **no string in the executable** and are never started. The sandbox's opponent contact (a `CarHit` for the player when an opponent's centre comes within 3 m, section 8.8) is the player's sound, and stays; its trigger and the rolling test (tilt past 53 degrees, standing for the wrecked flag) remain **[inf]** because the slice has no vehicle-state enumeration for opponents. The radii of the roll and crash events are 15 and 80 m (50 and 150 m for the take-downs), response 0.

### 9.7 What the port does

- `ss_audio::ai_engine`: the table, `pick_names` (the executable's picks), `event_path`, `AiVoice` (the volume of section 9.4). `ss_audio::voice3d`: `VoiceLaw` (read from the event's properties by `EventBank::voice_law`), `response_curve`, `FocusLaw`, `db_to_gain`.
- `GameAudio::use_ai_engines(names)` switches the AI audio on: for the k-th entry of `Feed::ai_cars` the looped event `<name>/Tonic/<name>` runs at the volume of its `AiVoice` times the voice law (`drive_loop` with `own_law`), `mute_ai_engines` is the `0x85bda0` mute, and the AI crash and roll events take their own law too. Without the call nothing changes: no AI engine, the previous radii for the roll and crash events. `Feed` carries what it needs: `AiFx::speed_mph` and `Feed::listener_forward` (zero switches the focus off).
- `ss_sandbox::audio::add_ai_engines(bank, archives, human_car, count, rng)` picks the names against the human car's `AudioFile` (as the database spells it, `audio_file_cased`) and adds the CPU projects present in `resident.ark` to the event bank (a missing one is a note and a silent car, `Truck_07`). The native window reads the environment variable **`SS_AI_ENGINES=<seed>`** (any value that is not a number takes the initial seed); the browser build is not wired (the page does not receive the CPU banks).
- Tests: `ss-audio` unit tests (picks, volume, curves, focus) and the three replays of section 9.4 / 9.5; `ss-sandbox/tests/audio_ai.rs` (7 tests on the real archive). Measured, rendered offline: the loop level against distance equals the law to 1e-6 (0 .. 60 m, 100 mph); a 60 mph pass-by at 8 m from the listener, from 90 m before to 70 m after, is silent until the car is within 50 m, peaks at 3.4 s (closest approach 3.4 s), follows the law with a correlation of 0.989 per 0.1 s window and has 2.2 times the rms in the right channel; seven opponents 15 to 19 m ahead start seven distinct events and render an rms of 0.53 with 7 % of the samples at the clamp.
- **Level against the rest of the mix [?].** The AI events play at the event's volume 1.0 and the director's master of 0.8; the `DynamicMixer` groups (`CPUEngine`, `PlayerEngine`, ...), ducking and the player's bus levels are not ported, so how loud an opponent is compared with the player's grains, and whether a pack of opponents saturates, is not calibrated. Every opponent also starts at volume 1 (section 9.4) and needs about a second at standstill to fade out, so audio that starts on the grid begins with a burst of up to seven engines near the camera, as the original's controller does.

### 9.8 What stays open **[?]**

- Whether it sounds like the original: nobody listened. The option stays off until someone does.
- The pan orientation and the six-to-two fold (section 9.5), the distance filters and the reverb mix of the voice, the `fine tune` word, the mixer groups and levels (section 9.7).
- The origin of the wrecked flag for opponents in the slice (state `0x1d` of the vehicle is not modelled for them), and so the exact moment of the crash event and of the fade-out.
- The opponent whose recording is `Truck_07` is silent in the port because the archive lacks it; that the original then plays nothing is inferred from `0x7f2fa0` returning false and the constructor's null test after `0x8a4cd0`, and was not run.

### 9.9 Mistakes of this task (G23)

1. **The first reading took the nemesis manager for the race opponents' manager.** The slot initialiser `0x838f10` formats `%s/Tonic/%s` from seven `Muscle_xx` names; the slot table, the radii tweaks `Audio/Nemesis/Vehicle - *` and the 32 slots of `0x27c` bytes show it is the battle car, truck and helicopter manager. The race opponents go through `0x7f30c0` and the manager at `0xd84298`.
2. **The golden harness read the hooked callees' arguments one word too far** (the interpreter pops the return address before it calls a hook, so the first argument is at `[esp]`): the first picks printed empty names. Found when the recorded names were empty; the harness reads from `[esp]`.
3. **A load of a stack register was taken for an 80-bit memory load.** In the interpreter's `fld` handler `fld st(1)` has an operand of size 10 like `fld tbyte [m]`; restricting the handler to memory operands fixed a zero volume at the close and far ends of the distance sweep. Found because the 0 and 60 m rows halted.
4. **All 22 names of the table were assumed to have a project.** The first render test panicked on `truck_07.fev`; the archive lacks that project (section 9.2) and the test now asserts the absence.
5. **The first speed test compared renders taken over different stretches of the loop.** The recording's own level varies along its length, so 12.5 mph read 0.50 of 60 mph only by coincidence of the windows; the distance, speed and focus tests now render each case from a fresh director over the same stretch.
6. **The first check of the engine object's creation asserted three immediate pushes** where the third value is pushed through a register that holds 0; it failed on a correct reading and now asserts the call sequence.

## 10. Bink movie sound: 146 tracks decoded, played from the audio clock (task I24)

**[obs]** The 94 `.bik` files hold 62 files without audio, 7 with 2 tracks, 21 with 5, 1 with 6 and 3 with 7: 146 tracks, all DCT-coded (`0x7000` stereo or `0x5000` mono), 138 at 44,100 Hz and **8 at 48,000 Hz** (the four tutorial shots `tutorials/gametutorial/shot_1..4.bik`; docs/47 said all were 44.1 kHz). Every track decodes whole without a non-finite sample, 1.21 hours of audio in all, RMS 0.008 to 0.245, peak 1.426 at most (above 1.0 on some tracks: the 16-bit WAV writer clips them). The duration of each track is the video duration within 1.24 frames: the last decoded block adds up to 40 ms of padding. The track layout follows the file: `bootup/intro.bik` has ids 4, 0 (stereo), 1, 2 (mono), 3 (stereo); the season clips (`CU_Episode*`, `NT_Episode*`, `EndSequence`) carry ids 6 to 10 as stereo pairs of near-equal level, plus ids 2, 3 on the long ones; `disbr`, the demo and the tutorials carry ids 0 and 4. The file `bootup/intro.bik` and the season ids 6 to 10 suggest one track per language **[inf]**; nothing in the exe was read for the selection (`BinkSetSoundTrack`), so the port plays the track the caller names and defaults to the first **[?]**.

**[obs]** The DCT-III of the decoder is now a zero-padded 2N-point FFT (radix 2): it equals the direct sum to 1e-9 on a test block and FFmpeg's `binkaudio_dct` to 7e-7 at most on `intro.bik` tracks 0 and 2 and `CU_Episode1` track 4 (300 frames each); a whole 69 s stereo movie decodes in 2.4 s in a release build (the O(N^2) sum took 3 s for 6 s).

**[obs]** `ss_audio::movie::MovieSound` (wasm32-clean, no I/O) holds a movie's bytes and one track, decodes a packet when the output runs short, mixes it additively as stereo (mono duplicated) at the output rate by linear resampling, and counts the source samples played: `position()` is the audio clock and `frame()` is the video frame that belongs to it (`floor(position x fps)`, the last frame held at the end). Rendering `bootup/intro.bik` at 48,000 Hz in 512-frame blocks gives 69.056 s for a 69.033 s video, ends on frame 2070 of 2071, RMS 0.171; `CU_Episode6` at 44,100 Hz gives 30.523 s for 30.497 s and ends on frame 913 of 914. `ss-audio/examples/movie_render` writes that render to a WAV; nothing was played.

**[obs]** There is no video player in the port: the main-menu cards and the 3D backdrop read single Bink frames offscreen (`frontend3d::bink_frame`) and the live `--menu` path draws none, so `MovieSound` is not mixed into `ss-native` or `ss-web` yet; the hook is a `render(out, rate, gain)` call in the audio callback plus `frame()` in the draw. **[?]** The movie volume and its route through the exe's mixer were not read.

**[obs]** The viewer (docs/50) lists the tracks of a Bink entry (`/api/video` `tracks`: rate, stereo, id), serves one as a WAV (`/api/binkwav?track=`, decoded by `movie_render`, cached under `out/viewer/binkwav/`) and plays it with WebAudio, which also clocks the video while it plays. Headless Chromium 150 on `intro.bik`: the start call carried a 69.056 s stereo 44,100 Hz buffer, the frame counter read 99 after 3.0 s of play; no console error but the missing `favicon.ico`. No sound was heard.

Locked by `specs/checks/check_i24_bink_audio.py`.

## 11. The native run: real audio on the default device, measured from the callback and from a capture (task L25)

Until this task the native paths had been exercised only by the 12 s scripted feed and one window run with the stand-in engine (section 5.4). **[obs]** Six scenarios were run in the Windows window (`ss-native` cross-built `x86_64-pc-windows-gnu --features audio`, RTX 3070 Ti laptop, default output 48 kHz stereo, WASAPI shared mode, 480-frame callbacks of 10 ms), with the user's sound muted. Nobody listened; every statement below is a counter of the audio callback or a number measured on the capture. What the callback hands to the device is written by `SS_AUDIO_CAPTURE=<file.wav>` (float WAV, plus `.events.tsv`: the impacts, menu sounds, countdown edges and a sample of the engine inputs every 6 ticks, and `.mix.tsv`: the mix time of every callback) and analysed by `tools/audio/l25_analyze.py`; `tools/audio/l25_collect.py` writes `analysis/l25-native-audio.tsv`. This is the stream as mixed, not a WASAPI loopback of the device: the driver and the endpoint are not in the capture. `SS_AUDIO_OFF=music,engine,events,loops` mutes parts of the director for bisecting; `--menu-keys` and `--script` now also drive the window (a menu key every 45 ticks; the controls of the car from the race's first tick).

| Scenario | Command (all with `SS_FEATURES=audio`) | Seconds | Callbacks | Frames / (elapsed x rate) | Mix per callback mean / p99 / max | Misses, late callbacks, stream errors | Longest gap | Latency (stamps) mean / max |
|---|---|---:|---:|---:|---|---|---:|---|
| `atest` | `--audio-test 12 --level downtown` | 12.1 | 1,205 | 0.996 | 38 us / 0.19 / 0.78 ms | 0, 0, 0 | 12.6 ms | 31.5 / 31.8 ms |
| `menu` | `--menu --menu-keys enter,down,down,up,enter,down,esc,esc,down,enter,esc` | 37.0 | 3,692 | 0.999 | 11 us / 0.06 / 0.20 ms | 0, 0, 0 | 16.1 ms | 31.6 / 31.9 ms |
| `race` | `--level downtown --ai 3 --intro` (Tonic player engine, AI cars, music) | 64.8 | 6,473 | 0.999 | 171 us / 1.44 / 3.30 ms | 0, 0, 0 | 14.2 ms | 31.4 / 31.8 ms |
| `ai` | the same with `SS_AI_ENGINES=1` (Hypercar_03, Muscle_22, Truck_08) | 62.4 | 6,237 | 0.999 | 163 us / 1.28 / 4.03 ms | 0, 0, 0 | 14.9 ms | 31.5 / 31.8 ms |
| `coll` | `--level downtown --hud --script "0:0,1,0;8:0,1,0;10:0.5,1,0;12:-0.8,1,0;14:0,1,0;15:1,1,0;18:-1,1,0;21:0,0,1"` | 53.0 | 5,295 | 0.999 | 159 us / 1.35 / 3.18 ms | 0, 0, 0 | 15.6 ms | 31.4 / 31.8 ms |
| `eng` | the player engine alone: `SS_AUDIO_OFF=music,events,loops`, script `0:0,1,0;9:0,1,0;16:0,0.25,0;20:0,1,0;28:0,0,0.6;32:0,1,0` | 51.9 | 5,186 | 0.999 | 70 us / 0.81 / 3.56 ms | 0, 0, 0 | 16.0 ms | 31.5 / 31.8 ms |

- **No panic, no stream error, no deadline miss, clean exit** (exit code 0 and the capture written at `Drop`) in all six; the callback is never later than 16.1 ms after the previous one (the block is 10 ms; the gap includes the scheduler's wake-up jitter). The block is 480 frames, except the first, which is 1,056. The mix is under 4.1 ms at worst, i.e. at most 41 % of the 10 ms it produces, and 171 us on average (1.7 %): the grain engine and the state engine run well inside the budget with three AI engines and the music. The Windows frame rate of these runs is 29 fps (a 30 Hz plan on the hybrid laptop) and the simulation 60.0 ticks/s, so the director is fed in bursts of two ticks per frame; no gap in the callbacks follows from it. The menu scenario's 3D layers stall the window thread for 3 s at a time (`intervals 30..3,034 ms`) without any gap in the callbacks. One earlier `eng` run had one callback later than twice its block (gap 25 ms, latency mean 23 ms); it did not recur in the six final runs, and its cause (scheduler or display) is not known **[?]**.
- **Latency.** cpal's stream timestamps predict the sound leaves the device **31.4 to 31.6 ms** after the callback (maximum 31.9 ms), which adds to the 10 ms block the director works in; the position of a sound against the picture is therefore about 40 ms late on this machine. The player engine follows the throttle through the state machine's own smoothing on top of that. No audio-to-video lag was measured against a displayed frame **[?]**.
- **Menu sounds.** The 11 keys play 9 sounds (3 `PromptConfirm`, 3 `PromptBack`, 2 `Menu_down`, 1 `Menu_up`; two `down` presses made none, the menu layer did not emit a sound for them). Each sound is a step of **+7.5 to +13.3 dB** over the half second before it (peak 0.20 to 0.84); the confirm sounds are the loudest (peak 0.82 to 0.84) and the plain `Menu_down`/`Menu_up` the quietest (0.20 to 0.24). No sample reaches full scale (pre-clamp peak 0.843).
- **Events.** In `coll` the 13 scripted wall impacts (closing speed 3.1 to 39.3 m/s) each start the recorded collision events; the rms of the 0.5 s after the impact is 0.9 dB above the half second before it at 8.6 m/s, 2.5 to 5.5 dB at 13 to 31 m/s and 6.9 dB at 39.3 m/s (a second impact inside the tail of the first reads lower). The scripted `atest` feed gives a large impact (+6.1 dB) and a landing (+1.1 dB, peak 0.53). In `race` the AI-driven player hits a wall once at 28.4 m/s (+3.7 dB, +5.0 dB with the AI engines). Per-event energy is not separated further in the races because the engine and the music run underneath.
- **The engine against the rpm** (`eng`, 12 windows of 1 s where the filtered rpm unit of the grain source, `player_rpm`, moves by less than 0.03): section 6.9 predicts a line at 49 Hz at idle rising linearly to 234 Hz at the limiter. The strongest line within 8 % of that prediction stands at a median **7.3 times** the median spectral level of 30 to 400 Hz (3.5 to 5.0 in the races, where the music and the effects fill the band) and lies a median **5.4 %** from the predicted frequency (idle: 49 to 53 Hz against 49.4; `player_rpm` 0.82 to 0.99: 205 to 246 Hz against 201 to 233). The strongest line of 100 to 400 Hz alone is not the engine's (it follows the car's low band and music), so the check is made around the prediction. The windows are few because the state machine moves the rpm unit almost continuously **[inf]**.
- **Level.** The rms of the active parts is -25.8 dB (menu), -19.4 (`atest`), -16.2 (`eng`), -14.3 (`race`), -13.5 (`ai`) and -13.2 dBFS (`coll`). **Clipping is present in every race**: the mixer's final clamp cut 1,666 samples in `race` (0.05 % of the 6.2 M), 4,663 with the AI engines, 6,749 in `coll` and 693 with only the engine and the stand-in impacts; the pre-clamp peak is 1.71, 1.80, 1.92 and 1.36. The sources add up: the music alone peaks at 1.57 before the clamp (309 samples cut in 31 s; the music event and its category have volume 1, the category tree of `music.fev` is all at 1.0), the player engine alone at 1.08 at full throttle (offline) and each AI engine starts at full volume and fades for a second (section 9.4: the burst of 1.4 s at the start is that law, not a fault). The original attenuates in its `DynamicMixer` groups and presets, which are not ported (**[?]** their values); the port has the single master gain of 0.8. The consequence is hard-clipped peaks in loud moments. No remedy is applied: a limiter would change the sound against the original, and the option of the AI engines is off by default.
- **DC offset.** The race captures have a mean of -0.016 to -0.035 (the menu: -0.0003). It comes from the engine (`eng`: -0.023); it costs headroom and nothing else. Whether the original's chain removes it is not known **[?]**.

**Faults found and fixed.**

1. **A burst at the start of every race with the Tonic engine.** The stream starts before the first state frame; the grain source then rendered with the undriven parameters (rpm 0, load 0) and the default player settings, and the first 0.1 to 0.2 s of the capture reached full scale (rms -6.8 dB; with the engine muted the same 0.2 s read -54 dB). `GrainEngine::render_driven` is now silent until the first `drive`. Locked by `ss-sandbox/tests/audio_engine_start.rs`, which renders twelve blocks before the first update: the peak of the first 0.5 s was 1.000 and is 0.277.
2. **The engine ignored the pilot's throttle in an AI race.** `--ai n` drives the player with the same pilot as the AI cars, but the audio feed took the keyboard's throttle, so the engine stayed at `load` 0 while the car reached 90 mph; the same held in the launch and when the controls are blocked. `Sim::last_drive` records the controls the car was driven with; `ss-native` and `ss-web` feed that throttle. Locked by `the_applied_controls_are_the_pilots_not_the_keyboards` (`ss-sandbox/tests/ai.rs`); the `race` log now shows `load` 0.46 to 1.00 at 44 to 90 mph.
3. **The mixer allocated in the callback** (`vec![0.0; frames]` for the mono sources at every block); the buffer is now kept. The mixer also counts the samples its final clamp cuts and the pre-clamp peak (`Mixer::take_clip_stats`), which the first capture lacked: the clamp had hidden the clipping (peak 1.000, nothing "beyond full scale").

Locked by `specs/checks/check_l25_native_audio.py` (the measurements file, the sources and the tests; a window is not needed to pass).

**Limits.** The capture is the mix, not the device output; the level and clipping rest on the port's own gains; the engine line check covers 12 windows of one car (`Truck_06` bank); the music track is 1 and only section 1 plays; no landing from the physics was provoked in the window (the landing is the scripted `atest` one); WASAPI shared mode only; one machine.

## 12. An opt-in output limiter (task U29)

L25 left every race clipping and a DC offset of -0.016 to -0.035 (section 11). The original's `DynamicMixer` is not ported and no limiter is decoded in it **[?]**, so the port's default output stays the single master gain of 0.8 followed by the hard clamp, as before. On the user's decision a limiter was added as an option that is **off unless asked**: `SS_AUDIO_LIMITER=1` (or `nodc` for the limiter without the high-pass), `--audio-limiter`, `[audio] limiter = true` in the port's settings file, and in the web build `audio_limiter(true)` or the page parameter `?audio-limiter=1` of `tools/web-test`. There is no control in the settings screen.

**Design** (`ss-audio/src/limiter.rs`, `#![forbid(unsafe_code)]`, no allocation in `process`, builds for wasm32). The stage sits in `Mixer::render` after the master gain and before the final clamp. **[obs]** (properties tested):

- Stereo-linked look-ahead gain limiter. Per frame the gain needed to hold the larger channel at the ceiling 0.9 (-0.92 dBFS) is computed, min-filtered over the look-ahead window (2 ms, 96 frames at 48 kHz), then averaged over the same window: a linear attack ramp that is complete when the peak leaves. The release is a one-pole of 120 ms, kept as a deficit (`1 - gain`) because near 1 a release step is below the resolution of an `f32` gain. The release snaps to exactly 1 when the deficit is under 1e-5 (-0.0001 dB), about 1.3 s after a 6 dB reduction.
- Latency: 95 frames (1.98 ms at 48 kHz), the delay line the look-ahead needs; the original has no such stage, so it is an addition to the 31 ms of the device (section 11).
- Under the ceiling and at gain 1 the output is the input delayed by the latency, bit for bit (test). No output sample exceeds the ceiling (test, 1.9 amplitude sines, steps and square waves); the gain is continuous (largest step between frames under 0.01 in the test, the attack ramp being 0.0056 per frame for a 6.5 dB reduction). The result does not depend on the block size (test).
- Optional DC high-pass in front: one pole and one zero at 5 Hz, on with the limiter unless `nodc`. A 0.03 offset falls under 0.001 within a second (test). Having a filter, it is not an identity for low frequencies: with it on, the comparison with the default is not bit for bit even under the ceiling; the menu run shows it (below).
- Statistics: `Mixer::take_clip_stats` still counts the mix as it enters the limiter (pre-limiter peak, samples over full scale); `take_limiter_stats` gives frames, reduced frames, maximum and summed reduction in dB, printed by `ss-native` as `audio: limiter ...`.

**Default path identical.** **[obs]** With the option off `Mixer::limiter` is `None`; the final loop was split in two (master, peak and count, then clamp) and performs the same operations on the same values; the limiter is built only by `GameAudio::enable_limiter`. The audio goldens and the checks that read them (`check_audio_crate`, `check_audio_integration`, `check_g23_ai_audio`, `check_c2_engine`, `check_l25_native_audio`) pass unchanged; the default settings text has no `[audio]` section. The window runs with the option off reproduce the L25 clipping (`analysis/u29-audio-limiter.tsv`, rows `off`).

**Measures.** **[obs]** The six scenarios of section 11 were run again in the Windows window, once without and once with `SS_AUDIO_LIMITER=1` (`tools/audio/u29_collect.py`; the two runs of one scenario are separate runs of the same script, not the same samples: the races are driven by the AI and the frame pacing, so the pre-limiter peaks differ by a few percent between them). Reduction is of the limiter's gain; the pre-limiter columns are the counters of the mixer.

| Scenario | Peak before the limiter | Samples over 1 before it | Capture peak off / on | Samples at full scale off / on | rms dB active, off / on | DC off / on | Reduced frames | Reduction max / mean (all frames) |
|---|---:|---:|---|---|---|---|---:|---|
| `atest` | 1.121 | 19 | 1.000 / 0.900 | 49 / 0 | -19.4 / -19.4 | 0.0000 / 0.0000 | 16.9 % | 1.98 / 0.020 dB |
| `menu` | 0.843 | 0 | 0.843 / 0.900 | 0 / 0 | -28.5 / -27.7 | -0.0003 / -0.0000 | 6.0 % | 0.52 / 0.004 dB |
| `race` | 1.764 | 1,719 | 1.000 / 0.900 | 1,870 / 0 | -14.4 / -14.6 | -0.0230 / -0.0000 | 58.5 % | 5.98 / 0.116 dB |
| `ai` | 1.740 | 3,998 | 1.000 / 0.900 | 5,563 / 0 | -13.5 / -14.0 | -0.0350 / -0.0000 | 66.0 % | 5.50 / 0.227 dB |
| `coll` | 1.913 | 6,633 | 1.000 / 0.900 | 6,390 / 0 | -13.2 / -13.7 | -0.0154 / -0.0000 | 70.4 % | 6.44 / 0.290 dB |
| `eng` | 1.356 | 752 | 1.000 / 0.900 | 744 / 0 | -16.2 / -16.5 | -0.0225 / -0.0001 | 35.8 % | 3.62 / 0.108 dB |

- With the limiter no capture sample reaches full scale in any scenario, and the capture peak is the 0.9 ceiling; without it the four races and the scripted feed clip as in L25. The "reduced frames" share is large because the release holds a slight reduction between peaks (the mean reduction over all frames is 0.02 to 0.29 dB); the rms of the races falls by 0.2 to 0.5 dB. The peak reduction (up to 6.4 dB in `coll`) is the loud moments, not the average.
- `menu`: the mix never exceeds 0.843, yet 6 % of the frames are reduced (maximum 0.52 dB). **[inf]** This is the DC high-pass, whose response to the sound steps overshoots the input peak (0.843) past 0.9. Without the high-pass (`nodc`) the stage is the identity there (test on a 0.85 sine).
- DC offset: -0.016 to -0.035 become -0.0000 to -0.0001.
- No deadline miss and no stream error with the limiter in all six runs; the mix per callback rises from 8 - 135 us to 76 - 178 us on average (the 96-frame window is scanned twice per frame, about 10 M multiply-adds per second); the maximum of a run, 0.8 to 3.5 ms, is within the noise of the scheduler already seen in section 11 (one `off` run of `ai` shows 12.7 ms and one deadline miss, which the limiter runs do not have; not caused by the option).
- Distortion on steady sines (`analysis/u29-limiter-thd.tsv`, `cargo run --release -p ss-audio --example limiter_probe`): amplitudes 0.5 and 0.85 pass unchanged (THD 0.000 %). At 1.2, 1.5 and 1.9 the output peak is 0.9 and the THD of the harmonics 2 to 12 is under 0.04 % at 220 Hz, 0.000 % at 1 kHz and 0.001 % at 4 kHz, against 7.4, 15.3 and 22.0 % for the hard clamp. At 60 Hz, whose half period (400 frames) is longer than the look-ahead (96), the gain follows the waveform inside the cycle: 0.6, 1.1 and 1.6 % against 7.4 to 22 %.
- Pumping: the gain envelope is continuous (test) and its release is 120 ms; nobody listened (nothing could be heard by an agent), so audible pumping is not judged **[?]**. THD on the race mix is not defined (no stationary tone); the measures on the mix are the clipped-sample counts, the peak, the rms and the reduction above.

**Limits.** The limiter is a safety ceiling, not a replacement of the original's category volumes and `DynamicMixer`, which would lower the sources before the sum **[?]**. The ceiling, window and release are the port's choices (**[inf]** none comes from the original). The comparison off/on rests on two separate runs of each scenario; the pre-limiter signal itself is not captured, only its counters. One machine, WASAPI shared mode; the web path is built (wasm32) and its parameter wired, not run in a browser. The settings file has an entry but the settings screen does not offer it. Locked by `specs/checks/check_u29_audio_limiter.py`.

## What this note settled

| Question | Answer | Mark |
|---|---|---|
| Does the Bink audio of all 94 videos decode? | yes: 146 tracks, equal to FFmpeg, duration = video within 1.24 frames; 8 tracks are 48 kHz; the track the exe picks is not known (section 10) | **[obs]** |
| Are the FMOD banks fully decoded? | yes: 422 of 422 samples, 557,694,720 frames, Layer II only; frame counts equal the FSB lengths | **[obs]** |
| How many events and projects? | 255 events in 7 on-disk projects; 63 projects in `resident.ark` | **[obs]** |
| Does any on-disk event carry an RPM? | no: only `speed` / `Speed` and `param00`; the vehicle projects of `resident.ark` do (section 7.2) | **[obs]** |
| Where is the engine sound? | the Tonic granular engine: 60 `.tonic` / `.tonic2` files in `resident.ark`, 30 car bundles | **[obs]** |
| Was the scalefactor-63 problem real? | frames may carry scalefactor index 63, forbidden by ISO 11172-3; the encoder produced it and the game plays it | **[obs]** / **[inf]** |
| Does the sweep prove the engine sounds right? | no: the pitch follows the RPM as designed; the crane recording is a stand-in | **[obs]** |
| How do the opponents' engines sound? | a recording picked at random per opponent from a table of 22 (not its model), looped at its recorded pitch (nothing sets `rpm` or `load`), volume `min(mph x 0.04, 1)` smoothed, silent when wrecked, 3D with radii 5 / 50 m and a squared fall-off; opponents make no contact sounds of their own | **[obs]** |
| Does the port play in a browser? | yes: state engine, grain engine and event bank run in the page since E3; the install's `.fsb` banks are missing there | **[obs]** |
| Does the native audio path run for real? | yes: six window runs on the default device, no panic, no deadline miss, mix 0.01 to 0.17 ms on average and 4.1 ms at most per 10 ms block, latency 31.5 ms; it found a startup burst of the Tonic engine and the ignored pilot throttle (fixed); the sum clips in loud moments (the `DynamicMixer` is not ported) (section 11) | **[obs]** |
| Does the port have a limiter? | no by default (the original's is not decoded); an opt-in look-ahead limiter at 0.9 with a DC high-pass removes all clipping and the DC offset of the six scenarios at 0.02 to 0.29 dB mean reduction and 2 ms latency (section 12) | **[obs]** |

**What is not known yet.** Whether it sounds like the original (no sound was captured from the original or played here); the 60 Hz vehicle inputs behind the tyre function and the true grip blend; the exact radius law, Doppler scale, pan law and loop cross-fade; how the original folds six speakers to two; 132 samples where ffmpeg disagrees on the frame count (the crate's count equals the FSB length for all 422); and the `DynamicMixer` groups, reverb zones and the 18 home-made DSPs, which are not ported.
