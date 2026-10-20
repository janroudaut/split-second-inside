# Chapter 9 — Audio: a thread of its own, a command queue, and very little FMOD

**The question.** Chapter 3 left two holes: *where* is the audio updated in the loop, and *by which thread*? No static call edge leads from
`Update` or `Render` into `LLAudio2`, yet the game is full of sound. Behind that question sits a more useful one for the port:
**what does the game actually ask FMOD to do**, and what did the studio write on top of it?

The analysis proceeds in this order: a map of the audio code (§1), what FMOD really receives (§2), the audio thread and the
command queue that answer chapter 3's question (§3), a recorded command stream found in the data (§4), the dynamic mixer (§5), the
engine state machine (§6), banks and events (§7), then the "home-made, dead, to be reproduced" balance sheet (§8 and §9). **[obs]** marks
point to [`specs/checks/check_audio.py`](../../specs/checks/check_audio.py) (72 checks, about 5 s); **[inf]** is an inference; **[?]** an
unknown. Code excerpts are **disassembler output**, not original source.

## Summary: what the code settled

| Question | Answer | Mark |
|---|---|---|
| Who updates the audio? | a **dedicated thread** created by `cApu` (`0x7ecac0`), looping on `0x7ec9b0`; no call path from `Update` | [obs] |
| How does the game talk to it? | through a **double-buffered command queue** (2 × 0x19008 bytes), drained by a table of **52 handlers** | [obs] |
| When is the queue handed over? | **once per `Update`**, right after the fixed-step runner: `0x417940` → `0x4af6a0` → `0x784350` → `0x7ec270` | [obs] |
| How much of FMOD is used? | **92 imported functions out of 1,114 exported**; the `EventSystem` API goes through the virtual table | [obs] |
| Is the 3D sound FMOD's? | **no** [inf]: no `set3DAttributes`, `set3DListenerAttributes`, `Geometry` or `Reverb` import; positions, radii, cones and Doppler are recomputed by `Audio::Voice` | [obs] imports, [inf] reach |
| A home-made layer over FMOD? | yes: mixer (`DynamicMixer`), 18 studio-written DSPs that run *inside* FMOD's graph, the "Tonic" engine, file system, allocator | [obs] existence |
| Are all the banks there? | **in `data/audio/release/`, no**: 3 of the 15 projects loaded by the code exist under their name, 4 only as `debug_*`, 8 have no file. **In `resident.ark`, yes**: it holds **63 `FEV1` and 55 `FSB4`** files, among them the 8 projects missing on disk (§7.5) | [obs] |
| What is the engine sound? | **a granular replay of real engine recordings**, not synthesis and not an FMOD event: 60 files `Audio/Tonic/_OutputFiles/<car>.tonic` / `.tonic2` in `resident.ark` (30 cars, two sweeps of 14.9 and 23.4 s cut into 301 to 1,120 grains for `supercar_04`, IMA ADPCM), played by `cPlaybackEnginePlayer` from a normalised RPM and a load (§6) | [obs] data and loader, [inf] constants |

---

## 1. A map of the audio code

### 1.1 The classes
RTTI gives, per namespace **[obs]**: `LLAudio2` 35 classes, `Audio::*` 74, `DynamicMixer` 21, `AudioStateMachine` 11, `AudioAllocator` 3, and 4
audio classes in the timeline namespace (`cAudioEntry`, `cAudioTimelineManager`…), plus four touch points in other modules
(`cNemesisAudioComponent`, `cAudioRewindTimeManager`, the UI's `cAudioEventHandler`, `AudioFilesystemFactory`).
`Audio::*` holds 18 `cPluginAudioDSP<…>` templates (the home-made DSPs), voice pools, triggers, "swooshes" (fly-by sounds), the car
engine `Car::cEngine` and the synthesis engine `Tonic::Grain::Playback`.

### 1.2 Address zones
The strings `Audio/…`, `LLAudio2`, `FMOD`, `DynamicMixer`, `Tonic` are referenced by functions that cluster into zones **[inf]**
(grouping with a 0x6000 gap, not locked by a check):

| Zone | Probable role |
|---|---|
| `0x7ec980`–`0x7faca0` | `Audio::Interface`: `cApu`, command queue, `cAudioManager`, bank loading |
| `0x836490`–`0x83dd70` | game layer: music, triggers, particles, side-chains |
| `0x858700`–`0x85c170` | triggers and swooshes, car engine |
| `0x8621a0`–`0x86f010` | `LLAudio2`: **the only code that calls FMOD**, together with the DSPs |
| `0x89fef0`–`0x8a1690`, `0x8a9670`–`0x8ac000` | `Tonic`, `AudioStateMachine` |
| `0xa08080`–`0xa0ef00` | `DynamicMixer` |

The game-side hooks are in the facade `0x784160`–`0x7846b0` (§3.1) and in a few game functions (`0x4bb9b0`–`0x4bcf30`, the race's audio
logic; `0x58bd50`–`0x58e560`, the timelines' audio entries).

### 1.3 The layers
```mermaid
flowchart TB
    GAME["The game (main thread)<br/>facade 0x784160-0x7846b0<br/>audio logic 0x4bb9b0-0x4bcf30"] -->|"Push(command)"| LISTS["Two command lists<br/>cApu 0xd7d9dc, 2 x 0x19008 bytes"]
    LISTS -->|"Flush on every Update"| THREAD["Audio thread<br/>0x7ec9b0, loops until [0xd84268] = 0"]
    THREAD --> DISP["Table of 52 handlers 0xd8b500"]
    THREAD --> AM["cAudioManager::Update 0x7f28b0<br/>music, triggers, mixer, voices, states"]
    AM --> LL["LLAudio2::Update 0x8634c0<br/>event, group and reverb managers"]
    LL --> FM["FMOD Event 4.28.09<br/>EventSystem::update, via virtual table"]
    FM --> EX["FMOD Ex 4.28.09<br/>channels, groups, DSP graph"]
    AM --> DSPM["Home-made DSPs (18 plugins)<br/>registered through registerDSP"]
    DSPM --> EX
```

---

## 2. What the game actually asks FMOD

### 2.1 The imports: 92 functions out of 1,114
**[obs]** The game ships with `fmodex.dll` and `fmod_event.dll`, both version **4.28.09** (linked 2010-04-01; the executable 2010-05-05). It
imports **66** functions of `fmodex.dll` (693 exported) and **26** of `fmod_event.dll` (421 exported), by name:

| FMOD class | Imported / exported | Imported functions |
|---|---|---|
| `System` | 21 / 97 | `createChannelGroup`, `createDSP`, `createDSPByType`, `createSound`, `getCPUUsage`, `getChannelsPlaying`, `getDSPHead`, `getNumDrivers`, `getSoftwareFormat`, `getVersion`, `playDSP`, `registerDSP`, `set3DNumListeners`, `setAdvancedSettings`, `setDSPBufferSize`, `setFileSystem`, `setOutput`, `setReverbProperties`, `setSoftwareChannels`, `setSpeakerMode`, `setStreamBufferSize` |
| `Channel` | 12 / 67 | `setPaused`, `stop`, `setFrequency`, `setPosition`, `setPriority`, `setChannelGroup`, `setSpeakerLevels`, `getInputChannelMix`, `isVirtual`, `getCurrentSound`, `get/setReverbProperties` |
| `ChannelGroup` | 12 / 34 | `addDSP`, `addGroup`, `getChannel`, `getDSPHead`, `getGroup`, `getNum{Channels,Groups}`, `get/setPitch`, `get/setVolume`, `release` |
| `DSP` | 16 / 29 | `setActive`, `setBypass`, `getBypass`, `reset`, `release`, `remove`, `disconnectAll`, `get/setParameter`, `getParameterInfo`, `getNumParameters`, `getInput`, `getOutput`, `getNumInputs`, `getInfo`, `getUserData` |
| `DSPConnection`, `Sound` | 2 / 9; 2 / 45 | `setLevels`, `setMix`; `getFormat`, `release` |
| `Event` | 20 / 35 | `start`, `stop`, `setPaused`, `setVolume`, `setPitch`, `set3DOcclusion`, `get3DOcclusion`, `getState`, `getChannelGroup`, `getCategory`, `getParentGroup`, `getInfo`, `getProperty`, `get/setPropertyByIndex`, `getParameterByIndex`, `getNumParameters`, `get/setReverbProperties`, `setCallback` |
| `EventParameter` | 4 / 12 | `getInfo`, `getRange`, `getValue`, `setValue` |
| C functions | 3 | `FMOD_EventSystem_Create`, `FMOD_Memory_Initialize`, `FMOD_Debug_SetLevel` |

**[obs]** Each of the 92 imports has a single thunk (`jmp [iat]`, between `0xb18792` and `0xb189b4`) and at least one `rel32` call site. Among the
**absences**: `Event::set3DAttributes`, `Channel::set3DAttributes`, `System::set3DListenerAttributes`, `System::update`,
`Channel::getPosition`, and **every** function of the `Geometry` (21 exports), `Reverb` (10, 3D reverb) and `SoundGroup` (18) classes. There is no
recording API either (`getRecord…`): network voice goes through `Quazal`/`cVoiceChatDOHandler`, not FMOD **[inf]**.

> **A trap met along the way (logged as an error).** This list is **not** the FMOD API in use: `EventSystem`, `EventProject`,
> `EventGroup`, `EventCategory`, `EventReverb` and `MusicSystem` are **virtual interfaces**. Only `FMOD_EventSystem_Create` (the C entry
> point) is imported; everything else is called through the virtual table of the object it returns.

### 2.2 The EventSystem through its virtual table
`fmod_event.dll` does not publish the method order of `EventSystem`, but its implementation class `EventSystemI` has a virtual table whose
entries are named exports, so a slot's index can be read from the DLL. **[obs]** Slots: 0 `setRegisterPluginCallback`, 1 `init`, 3 `update`,
6 `getVersion`, 8 `getSystemObject`, 10 `load`, 39 `preloadFSB`, 40 `unloadFSB`.

On the executable side **[obs]**:
- `0x8674f0` (the `LLAudio2` system constructor) stores `this` in the global `0xd91c48`, calls `FMOD_EventSystem_Create(&this+4)`, then
  `[vtable+0x20]` (`getSystemObject`, output `this+8` = the FMOD Ex `System`), `[vtable+0x18]` (`getVersion`) and compares the version with
  `0x42809` (4.28.09) before calling `System::getVersion`;
- `0x8634c0` (**`LLAudio2::Update`**) loads `[[0xd91c48]+4]` and calls `[vtable+0xc]`: that is **`EventSystem::update`**.

The other virtual-table offsets used in `LLAudio2` (`+0x10`, `+0x1c`, `+0x24`, `+0x28`, `+0x2c`, `+0x30`…) are **not tied** to a receiver
(`EventSystem`, `EventProject`, `EventGroup`…): **[?]**. A plausible reading **[inf]**: `+0x28` = `load` (the `.fev` files, `0x868e70`),
`+0x9c`/`+0xa0` = `preloadFSB`/`unloadFSB` (next to `createSound_%d` and `%s.fsb`, `0x869490`).

### 2.3 A "dead code" that was not: `registerDSP`
`registerDSP` has **no caller** in `calls.tsv`. **That is wrong.** **[obs]** The only site is `0x867248`, inside the code at `0x867210` that
`setRegisterPluginCallback` receives: for each element of a list (`[0xd84388]`) it calls `System::registerDSP([[0xd91c48]+8],
element->vfunc+0x10())`. No function entry in `functions.tsv` covers that code (`0x867210`–`0x867248`); and FMOD itself makes the call, during
`EventSystem::init`. It is the same blind spot as for `0x8634c0` (called only by the `jmp` thunk at `0x861650`). The rule kept:
**no "unused" claim without a raw `rel32` scan, a scan for stored addresses, and a look at callback code**.

### 2.4 The home-made DSPs run inside FMOD
**[obs]** Outside `LLAudio2` (`0x860000`–`0x870000`), the only callers of FMOD are `DSP` methods (`createDSP`, `release`, `reset`,
`setActive`, `setBypass`, `getBypass`, `disconnectAll`, `getUserData`), located in `0x7ee14d`, `0x7f49e4`–`0x7f820d` and `0x8a58f2`–`0x8a5b84`.
`System::createDSP` has 19 sites: 17 in `0x7f49e4`–`0x7f54f3` (one per plugin), `0x8a58f2` (**VoiceDSP**) and `0x86a5d9` (`LLAudio2`). The 18
`cPluginAudioDSP<…>` templates are: `BiQuad` (all-pass, band-pass, band-stop, high-pass, low-pass), `BitCrusher`, `Flanger`, `FrequencyFilter`,
`FrequencyMeter`, `Gain`, `Monotizer`, `Phaser`, `Reverb`, `RingModulator`, `Saturator`, `TransientShaper`, `VoiceDSP`, `VolumeMeter`. So the game
writes **signal processing inside FMOD's mixer thread** (callback-based `FMOD_DSP_DESCRIPTION`s), not just control code.

Next to them, **15 `cFMod*` wrappers** (`Chorus`, `Compressor`, `Distortion`, `Echo`, `Flange`, `HighPass`, `ITEcho`, `ITLowPass`, `LowPass`,
`LowPassSimple`, `Normalise`, `Oscillator`, `ParamEQ`, `PitchShift`, `SFXReverb`) dress FMOD's built-in DSPs (`createDSPByType`).

### 2.5 What FMOD does not do here **[inf]**
With no `set3DAttributes` and no listener position, spatialisation is computed **by the game**: `Audio::Voice::cVoice3D` (64 voices) and
`cVoice2D` (32 voices) carry inner/outer radii, cone, Doppler, distance filter (high/low, in dB), "focus", and the same property names show up
in the FMOD events (`InnerRadius`, `OuterRadius`, `ConeAngle`, `DopplerShiftRange`, `ProjectionDistance`, `Force2dPanning`…, read through
`Event::getPropertyByIndex`). The likely mechanism: events are created as 2D, their properties read, then volume (`Event::setVolume`), pitch
(`setPitch`), occlusion (`set3DOcclusion`), per-speaker levels (`Channel::setSpeakerLevels`) and mixer filters are written by game code. The
voice pools are measured **[obs]**: `cVoicePoolHandle<cVoice2D, 0x20>` and `<cVoice3D, 0x40>`, and the `cApu` constructor initialises 0x20 + 0x40 voices.

---

## 3. The audio thread and the command queue

### 3.1 The game-side facade
**[obs]** The facade `0x784160`–`0x7846b0` has 20 entries: start-up (`0x784160`, `0x784180`, called by `0x410f60` during boot), shutdown
(`0x784220`) and thin wrappers. Each tests the byte `[0xd7d9d4]` (audio disabled: the `Audio/Audio Enabled` option **[inf]**) and then calls a `cApu`
method (global `0xd7d9dc`). Example, `0x784300` (57 callers; the other busy one is `0x7845e0`, 66 callers):

```text
0x784300  cmp byte [0xd7d9d4], 0      ; audio disabled?
0x78430c  mov ecx, [0xd7d9dc]         ; cApu
0x784316  call 0x7eb150               ; Push(buffer, size)
```

### 3.2 The command queue
`cApu` (an object of more than 0x44610 bytes, built by `0x7ecac0`) owns **two command lists** of 0x19008 bytes at `+0x300` and a current index at
`+0x32318` **[obs]**. `0x7eb150` (`Push`) takes a lock (`+0x32368`) and writes into list `1 − index`; the audio thread drains list `index`.

```text
list (0x19008 bytes)             record (0xc + n bytes)
+0x00000  ?                       +0   0xAABBCCDD        (head marker)
+0x00004  records ...             +4   n  (payload size)
...                               +8   0xDDCCBBAA        (tail marker)
+0x19000  end of capacity         +12  payload, n bytes (copied with memcpy)
+0x19004  bytes used                      leading u32 = command id
```

**[obs]** `cCommandList::Push` (`0x8358d0`) refuses the add if `used + n + 0xc > 0x19000`, writes the markers, copies the payload and increments
`+0x19004`; `cCommandList::Process` (`0x835960`) walks the records and calls slot 1 of the processor with (payload, size). The processor
(`cCommandProcessor`, table `0xc1d3e4`) is `0x834820`: **`handler = table[0xd8b500 + 4 × u32(payload)]`**, skipped when null.

**[obs]** `0x835630` fills this table: **52 entries**, 5 of which (ids **7, 28, 31, 32, 33**) point to the same one-byte body, a `ret`
(`0x7d8120`). 41 of the 47 other handlers are not entries of `functions.tsv`. Ids 0 and 1 call the object `[0xd8429c]` (`0x8a4420`, `0x8a4490`): the
state machine (§6).

### 3.3 The thread, its loop and its hand-over
```mermaid
sequenceDiagram
    participant U as Update 0x417940 (main thread)
    participant S as sub-step 0x4b4f90
    participant C as cApu: two lists
    participant T as audio thread 0x7ec9b0
    participant M as cAudioManager 0x7f28b0
    participant L as LLAudio2::Update 0x8634c0
    U->>S: fixed steps
    S->>C: Push(command) x N (facade 0x784300...)
    U->>C: 0x4af6a0: 0x4bcf30 then Flush 0x7ec270
    Note over C: wait until the current list is drained,<br/>index = 1 - index, new back list cleared
    C-->>T: signal event 0xd8426c
    T->>C: 0x7ec410: process the list (Process)
    T->>M: Update(dt)
    M->>L: 0x861650
    L->>L: EventSystem::update
    T->>T: wait 0x64 on 0xd8426c (0x8360f0)
```

**The thread.** **[obs]** The `cApu` constructor (`0x7ecac0`) sets the flag `[0xd84268]` to 1, builds a small functor `{0, this, 0x7ecab0}` and
passes it to `0x405f80`, which goes down into `0x405eb0`: `CreateThread`, `SetThreadPriority`, `SetThreadAffinityMask`, `ResumeThread`, in that
order. `0x7ecab0` is a thunk (`mov ecx,[esp+4]; jmp 0x7ec9b0`) whose address is stored only by that `mov edi, 0x7ecab0`. The
priority and affinity values were not read **[?]**. The string `Audio::Interface MULTITHREADED` is printed there with no visible test before it: no
single-threaded mode appears in this version **[inf]**.

**The loop.** **[obs]** `0x7ec9b0` repeats while `[0xd84268]` is set: `0x7ec410(this)`, then `0x8360f0(0xd8426c, 0x64)`. The latter descends through
`0x409a40` and `0x409900` to `WaitForSingleObject` (import `0xb9b11c`): **an event wait with timeout 0x64**. **[inf]** If that is milliseconds, the
thread wakes at least every 100 ms even without a hand-over; the unit is not confirmed. `0x7ec410` processes the current list with the
processor and ends with `cAudioManager::Update(dt)` (`0x7f28b0`) on `[0xd84294]`, `dt` coming from the thread's own clock (`0x405430`).

**The hand-over.** **[obs]** In `InGameRun.Update` (`0x417940`), the call to `0x4b4f90` (chapter 3's fixed-step runner) is followed
**immediately** by `0x4af6a0`, which calls `0x4bcf30` (the race's audio logic: six sub-updates and the timelines' audio object `[0xd7193c]`) and
then jumps to `0x784350`. That one, if audio is not disabled and `[apu+0x4460c]` is zero, jumps to **`cApu::Flush` (`0x7ec270`)**, which:
(1) waits for the current list to be drained (up to 0x1388 turns of `Sleep` through `0x5a4a40`); (2) flips the index (`+0x32318 ← 1 − index`);
(3) clears the new back list; (4) signals the event `0xd8426c`. `Sleep` really is import `0xb9b120`.

Static graph **[obs]** (`calls.tsv` plus raw `jmp`/`call rel32`): `Update` reaches `0x784350` and `0x7ec270`; the fixed-step runner `0x4b2670` reaches
the `Push` wrappers (e.g. `0x784300`) **without** reaching the `Flush`; **no** path leads from `Update` to `0x7ec9b0`, `0x7ec410`, `0x7f28b0`,
`0x861650` or `0x8634c0`. Nothing but the thunk jumps to `0x7ec9b0`.

> **Answer to chapter 3 (§8 and question 2 of its "What is not known yet").** The audio is not updated in the simulation loop: the game
> **posts commands during the sub-steps**, **hands them over once per `Update`**, and a **separate thread** runs `cAudioManager::Update`
> and then `LLAudio2::Update` (hence `EventSystem::update`). Chapter 3 is not edited here.

### 3.4 Inside the audio thread: the order of `cAudioManager::Update`
**[obs]** `0x7f28b0` (`cAudioManager::Update`, `ret 4`: the argument is `dt`) chains, subject to the enable flag (`this+0x5e8`): a slow branch every
101 passes (`0xd3e420`, reset to 0x64: `0x8359f0`, `0x83b810`, `0x7f1a50`); then, unless flag `this+0x4bc` is set: `0x7d8120` (empty), `0x83bd00`
(triggers), `0x8383d0` (dt) and `0x83e280` (music, dt); then `0x8374b0`, `0x83dc60` (strings `Music/%s/ResultScreen`, dt), `0xa07810` ("Patch
Bay", on `this+0x28`), `0x83b1e0`, `0x8a4e70` (state machine, dt), `0x840c60`/`0x8407c0` (object `0xd84358`), `0x7f1550`, `0x8404a0`, `0x7ed430`,
then **`0x861650` (LLAudio2)** and `0x8640f0`. The subsystem names are **[inf]**, from strings and neighbouring RTTI; the order is measured from the disassembly.

`LLAudio2::Update` (`0x8634c0`) calls, in this order **[obs]**: `0x8671c0` (network info), the clock `0x44d4f0`, `0x8662b0`, `0x867b00` (event
pre-update, dt), **`EventSystem::update`**, `0x868180` (groups, dt), `0x8665b0` (reverb, which calls `System::setReverbProperties`), `0x865550`
(live update), `0x867b50` (events, dt), then jumps to `0x7d8120`. The eight `LLAudio2::*_Update` strings (`0xc2ad50`–`0xc2ae38`), which name these
profiling zones, sit in a data table (`0xd42cbc`) with **no reference at all**: instrumentation that was compiled in but is inactive **[inf]**.

---

## 4. The recorded command stream

**[obs]** The folder `data/audio/replay/` contains `audio_commands_recording.bin` (37,184,384 bytes). It splits, **with no remainder**, into
big-endian chunks `tag(4) + u32`: `vers` = 3 and `type` = 0 (once), **7,838** `time` (increasing value, last 318,273, median step 34), **121,823**
`cmd ` (the value is the payload size; the payload starts with the command id).

```text
vers 00000003 | type 00000000 | time 00000009 | cmd 00000008 [0000001f 8809bba8] | time 0000000a | ...
```

**[obs]** It holds **28 distinct ids**, all < 52 (maximum 50), exactly the space of the handler table (§3.2): id 8 (58,528 times), 22 (28,841), 32
(3,507), 0, 1, 24, 25 (7,316 to 7,317 times each, i.e. once per "round"), and so on. Ids **31, 32 and 33 (9, 3,507 and 145 occurrences) land on
empty handlers**; 7 and 28 are never recorded.

**[inf]** Probable reading: it is a log of the command queue of a play session, taken on a **big-endian** platform (PowerPC consoles), where commands
31 to 33 did something and were **neutralised in the PC version** (a one-byte `ret`). This agrees with the mixer presets `XenonStereo`,
`PS3Surround`, `PS3Stereo` (§5) and with the console-heritage chapter. **[obs]** No string in the executable (ASCII or UTF-16) names this file,
nor `Audio/Submission`: the executable does not load it by name; that it is never read stays **[inf]** (a name built at run time is not ruled out).

---

## 5. The dynamic mixer

### 5.1 The data (`Audio/XML/DynamicMixer.xml`, 186,968 bytes)
**[obs]** 16 audio groups: `Master`, `Music`, `PlayerEngine`, `Powerplays`, `HUD`, `CPUEngine`, `Swooshes`, `Collisions`, `Ambience`, `Surfaces`,
`Particles`, `ReverbSubmix`, `Spot_Ambience`, `HyperReal`, `Speech`, `Camera`. Each has **7 DSP slots** (112 in all). Slot contents: 87 `Empty`, 16
`BlackRock_VolumeMeter` (always the 7th), 4 `FMod_Lowpass`, 3 `FMod_Highpass`, 1 `BlackRock_Flanger`, 1 `FMod_ParamEQ`. The file also has **9 stacks**
(`Frontend`, `Game`, `GamePaused`, `GameResults`, `GameCrashCam`, `GameResultsNemesis`, `GameCrashCamNemesis`, `GameRubberNeckCam`,
`GamePowerPlayTakeDownCam`), **67 presets** and 4 default presets: `Default`, **`XenonStereo`**, **`PS3Surround`**, **`PS3Stereo`**.
`PresetPriorities` contains only `NOTUSED`.

A stack declares a priority, a transition (`Time="200" Curve="0.5"`) and, per group, targets `Volume`, `Pitch`, `Wet`, `Dry`, `Cutoff_freq`,
`Resonance`… with fade-in and fade-out times and curves; a preset can also name a `ReverbPreset`.

### 5.2 The mechanism **[inf]**
The 21 `DynamicMixer` classes (`cDynamicMixerManager`, `cPresetStackI`, `cPresetInstanceI`, `cGroupPresetSlot`, `cDSPSlot`, `cParameterStack`…) and the strings
`Audio/DynamicMixer/AudioGroupModifiers/%s/{Volume,Pitch,ReverbWet,ReverbDry,…}` describe a stack of active presets per group, whose values are
interpolated (curve, fade-in and fade-out times) and then written to the matching FMOD **`ChannelGroup`** (`setVolume`, `setPitch`) and to the
slot DSPs (`DSP::setParameter`). **11 of the 16 group names** are FMOD event categories present in the `.fev` files on disk **[obs]**; the 5 absent
ones are `PlayerEngine`, `CPUEngine`, `Swooshes`, `ReverbSubmix`, `Spot_Ambience` (§7.3). The exact interpolation algorithm (what `Curve` means) is not decoded **[?]**.

### 5.3 The "Patch Bay"
**[obs]** `Audio/XML/PatchBay.xml`: 5 items (`TigerSkid`, `PowerPlayAttack`, `UnSet_2`, `Whoosh`, `Triggerzone`) combining up to three rows with a formula
(`R0*R1*R2`, `(R0+R1)*R2`, `R0`, `R0*R1`). **`PowerPlayAttack` and `UnSet_2` only have `UnSet` rows**: dead data. The named game parameters
(`Player Speed (0-200)`, `Player Skid (0-1)`, `Trigger Proximity (0-1)`) do not appear in `strings.tsv`; how they map to code is **[?]**.

### 5.4 Linked, but not used by the shipped data **[inf]**
The shipped XML instantiates only **5 DSP types**: `VolumeMeter`, `Flanger` (home-made), `Lowpass`, `Highpass`, `ParamEQ` (FMOD). That leaves **16 of the 18**
home-made plugins and **12 of the 15** FMOD wrappers unused by this file (other code, such as `VoiceDSP` created by the voices, may create them; the
non-use is the data's). The XML-tag → DSP-class mapping is **not** readable: the strings `FMod_Lowpass`, `BlackRock_VolumeMeter`… are absent from the
executable **[obs]**, and the file mixes `FMod_Lowpass` and `Fmod_Lowpass` (one occurrence of each lowercase variant). If the comparison is case-sensitive,
those two slots would do nothing in the original game **[?]**.

---

## 6. The audio state machine and the "Tonic" engine

**[obs]** `Engine_States.xml` defines **6 states** (`NormalDriving`, with sub-states `Skidding`, `RevLimiter`, `GearUpWobble`, `GearChangeUp`,
`GearChangeDown`) and RTTI holds **exactly 6** `c…Callback@AudioStateMachine` classes with the same names: each state has its C++ callback. The
parameters are hundreds of settings (`Settings…`, 344 in the common file): "aggression" bands (4 at most, with exhaust, engine, thumper and boost
volumes, low-pass/band-pass filters, saturation), rev ranges, gear durations.

The data is assembled by a *bundle* of three files: `Audio/Tonic/_StateEngine/<car>.xml` points to `_CarTypeSpecific/Engine_States.xml`,
`_CarTypeSpecific/<type>_States.xml` and `_CarSpecific/<car>_Specific.xml`. **[obs]** Among the 80 vehicle names in `directory.txt`, **30** have such a bundle
in `resident.ark`, each with its recording pair `Audio/Tonic/_OutputFiles/<car>.tonic` and `.tonic2` (60 files; `supercar_04, 07..11`, `supercar2_04, 09, 10`,
`hypercar_03, 04, 06, 07`, `hypercar2_07`, `muscle_03, 05, 08, 14, 22, 24, 25`, `muscle2_05, 24, 25`, `truck_03, 06, 08, 09`, `truck2_03, 08`).

> **Correction (task R7).** The first version of this section counted **9** bundles and called the source of the engine sound unknown. Both were wrong for the
> same reason: only the names resolved at that time were counted, and the 60 recordings sat in `resident.ark` as anonymous `bin` entries. Hashing the two format
> strings the exe builds (`Audio(noassert)|Audio/Tonic/_OutputFiles/%s.%s` and `…/_StateEngine/%s.xml`, function `0x83b540`) with the 30 car names finds all of them
> (mistake 562 of [`mistakes.md`](../mistakes.md); [`docs/42`](../42-audio.md) section 6; `check_tonic.py`). Which of the 80 vehicle names plays which bundle is still **[?]**.

**[obs]** "Tonic" (`Tonic::Grain::Playback::cPlaybackEnginePlayer`, strings `Tonic Engine [%d]`, `SettingsTonicGrainWindow`) is a studio-written
**granular replay of recorded engine runs**. The file (loader `0x8a4230`) is a header, two *sweeps* and 18 to 23 one-shots and two loops; a sweep is a list of
grains, each with two channels, and the payload is IMA ADPCM in 32-byte blocks (56 samples, 44.1 kHz for `.tonic`, 21 kHz and about half the size for `.tonic2`,
whose use for split screen is **[inf]**). For `supercar_04` the `Accel` sweep is 824 grains (3,624 down to 754 samples) and 23.403 s in all, the `OverRun` sweep 504
grains and 14.883 s. Concatenated, each is **one continuous recording of a real engine run**: the throttle-on run from idle to the limiter, and the lifted-throttle run from the
limiter back to idle (the median jump between consecutive grains is 340 against an RMS of 13,300). The parameters therefore do not generate sound; they choose
which slice plays.

The per-update mixer `0x8a1740` (debug print `rpm [%.2f] rpm rate-of-change [%.2f] load [%.2f] targetNumSamples [%u]`) works from a normalised `rpm` and a `load`
(both 0..1, both rate-limited): the `Accel` sweep is mixed at `load`, the `OverRun` sweep at `1 - load`, and the target grain length is
`1 / ((1/longest - 1/shortest) x (1 - rpm) + 1/shortest)` samples (linear in the reciprocal; corrected on 2026-10-18 after the update was run on the executable's bytes), so a higher RPM plays shorter grains of the recording. Each scheduled piece is a `GrainJob` with a fade-in, a fade-out and
an `isReversed` flag. The two channels then go through the per-aggression-band volumes, low-pass, band-pass and saturation of the settings. **[obs]** code, **[inf]** the constants.
The scheduler `0x8a2d70` (grain choice, window of five grains, cross-fades, two looping voices, 32-job cap) is decoded and its transcription equals the executable on 1,056 run steps: `docs/42` sections 6.4 and 6.7 to 6.9. The one-shot `kind` indexes ten trigger slots (0 to 9; the name table at `0xd47af8` has 8 names). Still **[?]**: who raises the triggers (the state machine), the kinds 8 and 9, and the filters after the sum (`docs/42` section 6.10).

The same archive holds the AI cars' side: `audio/release/vehicles/cpu/<car>.fev` (30 files) each define one event `Tonic/<car>` and one 7.4 to 10.1 s mono recording
(`tonic_source/Supercar_04_MR2_Flat4_v4.wav` and so on, named after the real car the studio recorded) **[obs]**. That AI cars play those events and the player's car the grain banks
is **[obs]** (task G23, `docs/42` section 9: the preload `0x7f30c0` picks one of 22 recordings per opponent at random and builds `Vehicles/CPU/%s` and `%s/Tonic/%s`; the event loops at its recorded pitch because nothing sets `rpm` or `load`, and its volume follows the opponent's speed).

---

## 7. Banks and events

### 7.1 On disk
**[obs]** `data/audio/release/` holds **7 `.fev` files** (`FEV1`, version word `0x3d0000`) and **15 `.fsb`** (`FSB4`, size = `0x30` + header + data, **422
samples** in total). Each `.fev` carries, in clear, the 8 bytes found at `+0x18` of its `.fsb` header: the `.fev` ↔ `.fsb` link. There are 8
**locale** banks (`airport`, `docks`, `downtown`, `end`, `graveyard`, `nem`, `nem_training`, `powerplant`, without `.fev`) and **game** banks:
`global_streamed` (21.7 MB, 79 samples), `music` (195 MB, 149 samples), `frontendmenu`, `debug_collision`, `debug_genericpowerplays`, `debug_particles`,
`debug_surface`.

The list `Audio/StreamedAudioFileList.txt` (in `resident.ark`, 46 NUL-separated paths) enumerates **23 files** under `Audio/Release/` and the same 23
under `Audio/Submission/` **[obs]**. On disk, 22 `Release` files exist (`Speech/Speech.fsb` is missing) and the `Submission` tree is **absent**. No
string in the executable contains `Audio/Submission`: the list is a leftover of the toolchain (two build configurations) **[inf]**.

### 7.2 In the code: fifteen projects
**[obs]** `0x7f5900` loads **15 FEV projects**: through `0x7f2f20`, `Global/ReverbAndGroups`, `Tonic/Tonic`, `Vehicles/Generic/Generic`, `Menu/Menu`,
`Swooshes/Swooshes`, `Scrapes/Scrapes`, `GenericPowerPlays/Generic_LFE`, `Collision/CollisionEffects`, `Collision/Collision`, `Surface/Surface`,
`Particles/particles`, `GenericPowerPlays/GenericPowerPlays`; through `0x7f2fa0`, `Menu/FrontEndMenu` (second argument `Level`); through `0x7f3030`,
`Music/Music` and `Global/Global_Streamed`. The loader builds `Audio/Release/<name>.fev`, **checks that the file exists** (`0x402300`) before calling
`0x861540`: a missing file is **silently ignored** (the `(noassert)` prefix of the string). The `DEBUG_` prefix is built nowhere in the executable.

**[obs]** Against the disk: **3** paths exist (`Global/Global_Streamed`, `Menu/FrontEndMenu`, `Music/Music`); **4** exist only as `debug_<name>.fev`
(`Collision`, `GenericPowerPlays`, `Particles`, `Surface`), whose internal project name starts with `DEBUG_`; **8** have no file at all
(`Global/ReverbAndGroups`, `Tonic/Tonic`, `Vehicles/Generic/Generic`, `Menu/Menu`, `Swooshes/Swooshes`, `Scrapes/Scrapes`, `Collision/CollisionEffects`,
`GenericPowerPlays/Generic_LFE`).

**[obs, task R7]** The question this paragraph used to leave open is answered by the data: the loader does not look on the disk alone. `resident.ark` holds
**63 `FEV1` and 55 `FSB4`** files under `audio/release/…` paths (§7.5), and the 8 projects without a file in `data/audio/release/` are among them (`Tonic/Tonic`,
`Vehicles/Generic/Generic`, `Global/ReverbAndGroups`, `Menu/Menu`, `Swooshes`, `Scrapes`, `Collision/CollisionEffects`, `GenericPowerPlays/Generic_LFE`). The "silently ignored" test
`0x402300` is therefore not a sign that the install is incomplete. That the file layer tries the resident archive for a path the disk lacks is **[inf]**: the order of the lookups
and the role of the `DEBUG_` project names of the four `debug_*.fev` files on disk are **not** read from the code. Nobody ran the game to hear it.

### 7.3 Categories and groups
The 11 mixer groups found again as FMOD categories are `Master`, `Music`, `Powerplays`, `HUD`, `Collisions`, `Ambience`, `Surfaces`, `Particles`,
`HyperReal`, `Speech`, `Camera` **[obs]**. The 5 missing ones match the projects with no file on disk (`Tonic` for the engine, `Swooshes`,
`Global/ReverbAndGroups` for reverb and groups) **[inf]**; those projects are in `resident.ark` (§7.5), which makes it likely that the categories are defined there **[inf]**: the
`FEV1` category tables of those files were not read.

### 7.4 Per-level data (`resident.ark`)
**[obs]** For 6 places (`airport`, `docks`, `downtown`, `graveyard`, `powerplant`, `nem_training`), `Audio/Locales/<l>/<l>_Audio.xml`, `…_Audio_Reverb.xml` and
`…_Audio_Swooshes.xml` describe **83 triggers** (`AudioTrigger`: box, `reverb_type`, `reverb_wet_mix`, `dynamic_mixer_preset`, radii, `patchbay_variable`…)
and **408 swooshes** (`AudioSwoosh`: FMOD event, inner and outer radii, `volume`). `end_sequence` and `nem` have no such files. Trigger reverb types:
`HALL` 36, `OVERHEAD` 33, `LARGE_TANK` 4, `UnderBridge` 3, empty 3, `LARGE_HALL` 2, `SMALL_TANK` 2. The swooshes use only **7 event names**:
`OVERHEAD_LIGHT` 154, `OVERHEAD_MEDIUM` 87, `OVERHEAD_SIGN` 75, `OVERHEAD_HEAVY` 65, `OVERHEAD_GANTRY` 25 and two others (one prefixed with an `x`,
which looks disabled **[inf]**). A single trigger uses the Patch Bay (`RaceEndMusic`).

`Audio/XML/Particles.xml`: 10 particle sounds (`dust`, `explosion`, `red_barrel`, `fire`, `debris`, `debris_xtreme`, `sparks`…`sparks4`), each tied to an FMOD
event path (`particles/particles/dust`, `nem_truck/Truck/BarrelTrail_Red`…).

### 7.5 The projects inside `resident.ark` (task R7) **[obs]**

The 4,377 entries that were anonymous at the time of the first draft hide the audio projects. Hashed as `audio/release/<dir>/<project>.fev` and `.fsb` (the layout of the disk, with the
directory the identifiers did not carry), **118 entries resolve** as 63 `FEV1` and 55 `FSB4` files (211 audio names with the 93 Tonic names of §6; `analysis/ark-names-r7.tsv`, `check_tonic.py`):

| Group | Content |
|---|---|
| the projects of `0x7f5900` | `Tonic/Tonic` (events `Tonic/Engine`, `Tonic/Dummy`, a `TestSound` of 17,280 frames), `Vehicles/Generic/Generic` (`TestSound`, `ReverseGearWhine`, 3 samples), `Global/ReverbAndGroups`, `Menu`, `Swooshes`, `Scrapes`, `Collision`, `CollisionEffects`, `Surface`, `Particles`, `Debug`, `GenericPowerPlays`, `Generic_LFE` |
| per level (32 files) | `locales/<level>/<level>`, `_streamed`, `debug_<level>`, `nem_helicopter`, `nem_truck`, `nem_training`, `end` |
| vehicles (60 files) | `vehicles/cpu/<car>.fev` and `.fsb`, see §6 |

All 55 banks decode with the Layer II decoder of `ss-audio-formats`: **1,166 samples, 132,844,032 frames (about 50 minutes at 44.1 kHz), all Layer II**; the 15 banks of the disk give 422
samples and 12,606 s, again all Layer II (`docs/42` section 1.1). Five `FEV1` files (`airport`, `downtown`, `Generic_LFE`, `Debug`, `CollisionEffects`) and one `FSB4` (`Swooshes`, 256 unexplained bytes
after the sync points) are not read by the current parsers **[?]**. So the picture of §7.1 ("22 files on disk") is the disk only; with the resident archive the code finds all 15 projects.

> **Dig: DLLs newer than the game lets on.** *[obs]* `fmodex.dll` and `fmod_event.dll` were linked on **2010-04-01** (version 4.28.09); the
> executable was linked on **2010-05-05**, five weeks later, and explicitly tests version `0x42809` at start-up. *[ctx?]* The `FEV1`/`FSB4` format is
> that of FMOD Designer 4.x; later FMOD versions replace it with other formats. Proof: `check_audio.py`; see also `digs.md`.

---

## 8. Home-made over the middleware, linked but unused

The import-level view of FMOD and Bink (92 of 1,114 and 16 of 71 exports, studio code only) is in [chapter 14](14-middleware.md) §6.

| Item | Nature | Evidence |
|---|---|---|
| Command queue + audio thread + 52-handler table | **home-made** (bypasses `System::update` and any direct call from the game thread) | [obs] |
| `DynamicMixer`: 16 groups, 7 slots, 9 stacks, 67 presets | **home-made**, drives FMOD's `ChannelGroup`s | [obs] data, [inf] mechanism |
| 18 `cPluginAudioDSP` DSPs registered by `registerDSP` | **home-made**, executed inside FMOD's graph | [obs] |
| 15 `cFMod*` wrappers | wrappers over FMOD DSPs; only 3 types named in the data | [obs] / [inf] |
| 2D (32) and 3D (64) voices, Doppler, distance filter, cone | **home-made**: FMOD has no `set3DAttributes` or `Geometry` here | [obs] imports, [inf] usage |
| `Tonic` (granular engines) and `AudioStateMachine` (6 states) | **home-made**; `playDSP`/`setFrequency`/`setPosition` | [obs] states, [inf] rest |
| FMOD file system (`setFileSystem`) and allocator (`FMOD_Memory_Initialize`) | **home-made**: `AudioFilesystemFactory`, `cAudioAllocator`/`cAudioHeap`; `cAsyncAudioLoader` loads in the background | [obs] imports, [inf] roles |
| Live-tweak tool (`cAudioInterfaceTweakServer`, `cLiveUpdateManager`) and mixer debug HUD | tooling; 350 `Audio/…` strings (tweak variables) | [inf] |
| `registerDSP` | **used** (hidden caller inside a callback) | [obs] |
| `LLAudio2::*_Update` profiling zones | unreferenced | [obs] |
| Patch Bay `PowerPlayAttack`, `UnSet_2`; `PresetPriorities` | dead data | [obs] |
| `audio_commands_recording.bin`, `Submission` list, `Speech.fsb` | files present or listed, with no named consumer | [obs] / [inf] |
| Command ids 7, 28, 31, 32, 33 | empty handlers in the PC build | [obs] |

---

## 9. For the port: what must be reproduced

1. **The command-queue contract** (fidelity first): records `AABBCCDD / n / DDCCBBAA / payload`, 52 ids (5 empty), hand-over **once per update frame**,
   right after the fixed steps; the audio thread does not run in the simulation loop. In Rust and wasm, a dedicated thread (or an `AudioWorklet`)
   can keep that separation; otherwise an equivalent scheduling is needed that never reads half-written state.
2. **The 3D voice maths lives in the game**: a replacement engine need not imitate FMOD in 3D, but must supply what the code reads: volume, pitch,
   occlusion, per-event reverb, per-speaker levels, event properties (radii, cone, Doppler).
3. **The 92 imported functions are the minimum surface** of a replacement FMOD, plus 15 to 20 `EventSystem`/`EventProject`/`EventGroup` methods called through the
   virtual table (§2.2), whose full list is still to be established; `Geometry`, 3D `Reverb`, `SoundGroup` and recording are not used.
4. **The data**: `DynamicMixer.xml` (groups, 7 DSPs, stacks, curves), `PatchBay.xml`, `Particles.xml`, `Audio/Locales/*` (triggers, swooshes), the
   30 `Tonic` bundles with their 60 grain files (§6). The `XenonStereo` / `PS3*` presets are to be kept as (disabled) options of the port.
5. **The banks**: decode `FEV1` and `FSB4` (FMOD Designer 4.x formats). The samples are now decoded end to end (all Layer II, §7.5 and `docs/42`); the event tails (curves, parameter ranges) are not.
   The 15 projects are not all on the disk (§7.2) but they are in `resident.ark`; a port that reads only `data/audio/release/` plays without the engine, the swooshes and the scrapes.
6. **Case of the mixer's DSP tags**: test both spellings before deciding whether matching is case-sensitive.

---

## 10. What is not known yet
- ~~**[?]** The fate of the 12 FEV projects not found under their name (§7.2)~~ — answered in §7.5: 8 of them are in `resident.ark`; the 4 `debug_*` files on disk and the lookup order stay **[?]**.
- **[?]** The receivers of the other virtual-table calls in `LLAudio2` (`+0x10`, `+0x1c`, `+0x24`, `+0x28`, `+0x2c`…): read the tables of `EventProjectI`,
  `EventGroupI`, `EventCategoryI`, `MusicSystemI` in the DLL and tie each site to one.
- **[?]** The unit of the audio thread's `0x64` timeout, any other signaller of the event `0xd8426c`, the thread's priority and affinity.
- **[?]** The role of each of the 52 command handlers other than 0 and 1; ids 8 and 22 (the most frequent); the meaning of `time` in the recording; the
  recording's source platform.
- ~~**[?]** The format of `FSB4` *samples* (header mode `0x40`, codecs)~~ — answered: Layer II, 422 of 422 samples on disk and 1,157 in the resident archive decode (`docs/42`). **[?]** remains for the `FEV1` event tails (curves, parameter ranges, envelopes) and for 6 files the parsers do not read (§7.5).
- **[?]** Mixer curve interpolation, the mapping of the XML DSP tags to classes, case sensitivity, the Patch Bay's game-parameter names.
- ~~**[?]** The 71 cars without a `Tonic` bundle~~ — the count was 50 vehicle names, not 71 (30 bundles exist, §6). ~~Which bundle each of the 80 vehicle names plays~~ — the `AudioFile` attribute of `vehicledatabase.xml` (84 cars, 27 bundles; `docs/42` section 6.8) — and the `Tonic` grain scheduler `0x8a2d70`, now decoded. **[?]** The filters after the sum and the triggers of the one-shots (`docs/42` section 6.10).
- **[?]** The slow branch of `cAudioManager::Update` (every 101 passes) and the second `LLAudio2::Update` call in `0x7f1a50`.
- **[?]** Network sound (`cVoiceChatDOHandler`): outside FMOD according to the imports, channel not studied.

## 10b. What the port did with it (phase 2)

The reimplementation turned part of this chapter into code, documented in [`docs/42`](../42-audio.md) (checks: `check_audio_crate.py`, `check_tonic.py`, `check_audio_integration.py`):

- **[obs]** The `ss-audio-formats` decoders read all 422 samples of the 15 banks (557,694,720 frames, 12,606 s); 290 samples equal ffmpeg within 1 LSB, for 132 ffmpeg returns another frame count (cause not established **[?]**).
  One fix was needed: frames with scalefactor index 63, forbidden by ISO 11172-3, occur in the data and are decoded by the formula's value.
- **[obs]** 255 events in 7 projects (`Music` 109, `Global_Streamed` 73, `FrontEndMenu` 28, four `DEBUG_*` projects 14 + 18 + 4 + 9). The only event parameters are `speed` / `Speed` and `param00`: **no event has an RPM, load or gear parameter**, which agrees with §6 (the engine is not an event).
- **[obs]** `ss-audio` (mixer, 3D positioning, event model, gear-table engine, backend trait) with a `cpal`/WASAPI backend run on the Windows host, a WebAudio output in the browser, and a `GrainEngine` that replays a `.tonic` bank
  (a rendered 12 s sweep rises from a strongest line of 51 Hz to 195 Hz and back to 90 Hz). **Nobody listened**: whether it sounds like the original is not known.
- **[inf]** In the first-lap slice the engine is still a synthesised stand-in (a 60 Hz harmonic loop), tagged `STAND-IN` at start; the loaders do not yet hand the player's `.tonic` file to the grain engine. In the browser every sound is a stand-in.
- The 3-2-1 countdown beeps are a port addition: the start-grid samples are continuous mixes (a claim that had run ahead of its evidence and was corrected in `docs/42` section 5.9).

## 11. Checks that lock this chapter's numbers
[`specs/checks/check_audio.py`](../../specs/checks/check_audio.py): DLL versions and dates; the 92 imports by class, the absences; thunks and `rel32` callers;
`registerDSP` and the callback `0x867210`; the 19 `createDSP`; the `EventSystemI` virtual table; constructor `0x8674f0` and `LLAudio2::Update`; the `cApu`
constructor, the thread thunk, `CreateThread`/`WaitForSingleObject`/`Sleep`; the command queue (`Push`, `Process`, dispatcher, 52 handlers, 5 empty); the call's
position in `Update`; static reachability; the RTTI census; home-made DSPs and wrappers; the file list, `.fev`/`.fsb`, the 15 projects, disk matching;
`DynamicMixer.xml`, `PatchBay.xml`, `Particles.xml`, `Tonic` states and bundles; per-level triggers and swooshes; the command recording. The address
zones (§1.2), the roles of `cAudioManager::Update`'s subsystems (§3.4) and everything marked **[inf]** or **[?]** have no check.
Its "9 bundles" assertion measured the names resolved when it was written and is superseded by [`check_tonic.py`](../../specs/checks/check_tonic.py) (about 1 min: the 60 grain files and 118 FMOD files by path hash, 211 names, the grain format walked to the last byte of all 60 files, the IMA block headers);
the decode of the banks, the 255 events and the port crates are locked by [`check_audio_crate.py`](../../specs/checks/check_audio_crate.py) (about 3.5 min) and [`check_audio_integration.py`](../../specs/checks/check_audio_integration.py).

Port side: the original's `DynamicMixer` presets are not ported and the sum of music, engine and effects clips in every race (`docs/42` section 11). The port adds an opt-in output limiter, off by default and not derived from the original (`docs/42` section 12, task U29): it removes the clipping and the engine's DC offset of the six measured scenarios at a mean reduction of 0.02 to 0.29 dB, and says nothing about what the original does.

## 12. Mistakes made on the way
See `docs/mistakes.md` (entries for the supervisor to log): "unused" concluded from an absence in `calls.tsv` (`registerDSP`, `0x8634c0`), imports taken for the
FMOD API actually used, `this` read from `ecx` when the constructor copies it into `edi`, FEV projects taken for file names without checking the disk, and (mistake 562) **the engine recordings declared absent from the install, and "9 bundles"**, concluded from the names resolved at the time while the entries were anonymous in `resident.ark`.
