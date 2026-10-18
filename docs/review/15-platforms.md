# Chapter 15 — Platforms and console heritage: a PC build that still speaks for three machines

**The question.** The executable is a Windows program linked in May 2010, yet its strings, its data and its shape keep naming other machines: a
`XenonStereo` audio preset, `VoiceOverPS3` fields, an Xbox 360 session API, an `SPU heap` message. How much of the game was written for the
consoles first, which of those traces are live in the PC build and which are fossils, and what should a port do with them?

The analysis proceeds in this order: the answers (summary), what counts as a trace and how each one was measured (§1), the data side (§2),
the code side (§3), byte order (§4), shaders (§5), the memory and thread layout (§6), the online layer (§7), what the port does with all of
this (§8), then what is not known (§9). **[obs]** marks point to
[`specs/checks/check_chapters_0_15_16_17.py`](../../specs/checks/check_chapters_0_15_16_17.py) or to the check of the chapter that measured the
fact first; **[inf]** is an inference; **[?]** an unknown; **[ctx]** is general historical knowledge, never measured here. Code excerpts are
**disassembler output**, not original source.

## Summary: what the traces settled

| Question | Answer | Mark |
|---|---|---|
| Does the PC build carry console traces? | yes, in every layer examined: data files, UI movies, shader constants, tweak variables, memory, threads, network | [obs] |
| Which consoles? | two: the Xbox 360 ("Xenon") and the PlayStation 3 ("PS3", "NP", "SPU/PPU"); the only other machine named in the string list is the Wii, inside an FMOD Event property name (middleware, not game code) | [obs] names, [inf] reach |
| Is there console *code* in the file? | no: the executable is an x86 Windows PE, and all 1,271 shader files are Direct3D 9 Shader Model 3, not console bytecode | [obs] |
| Is the console *data* shared with the PC? | yes: the PC build reads a file named `playerlod_ps3.params`, the only variant that exists, and shader constants named `…Tex360` | [obs] |
| Are both console variants of a setting kept? | yes in the places traced: the voice-over record holds a PS3 and a Xenon field (equal in all 259 pairs), the shadow biases of both consoles are registered side by side | [obs] |
| Which variant does the PC pick? | not determined: the selection is not visible in the straight-line registration code | [?] |
| Is the byte order of the data a console legacy? | in the variant A `r0108` models, 64-bit values are stored high word first, which is the order a big-endian machine writes; the variant B prefix reads as little-endian words; the executable's own reads were not examined | [obs] layout, [inf] cause |
| Which console wrote the recorded audio command stream? | not determined; the file is big-endian | [obs] format, [?] source |

---

## 1. What counts as a trace, and how it was measured

A *trace* is a name, a layout or a number that has no reason to exist on a Windows PC and does have one on a console. The rule used here is
the one of the other chapters: every string is read **from the bytes at its address** (not from a listing), its reference sites are found by a
raw scan of `.text` for the 32-bit address (`imm32`), and the enclosing function comes from `analysis/functions.tsv`. A string with no
reference in code is reported as such and is **not** called dead: it may be reached through a pointer table (mistakes 89, 109, 119 in
`docs/mistakes.md`).

```mermaid
flowchart LR
    S["String or name<br/>in exe or data"] --> B["Bytes at its address<br/>match the listing"]
    B --> R["imm32 scan of .text<br/>reference sites"]
    R --> F["Enclosing function<br/>functions.tsv"]
    B --> T["Pointer in a data table<br/>if no code site"]
    F --> C["Check pins<br/>address + function set"]
    T --> C
```

The traces fall into eight layers. Everything in the table is pinned by the new check unless a different check is named.

| Layer | Trace | Where | Mark | Proof |
|---|---|---|---|---|
| Dialogue data | `VoiceOverPS3` and `VoiceOverXenon`, 259 pairs | 3 text files of `/RaceSetup`; read by `0x429170` | [obs] | new check |
| Audio mixer | presets `Default` (commented "Xenon Surround mix"), `XenonStereo`, `PS3Surround`, `PS3Stereo` | `dynamicmixer.xml` | [obs] | new check, `check_audio.py` |
| Audio recording | 37,184,384 bytes of big-endian command chunks | `data/audio/replay` | [obs] | `check_audio.py` |
| UI movies | `InitPS3`/`InitXenon`, `SetAsPS3Screen`/`SetAsXenonScreen`, `SetPS3` | `.gfx` files; called from the exe | [obs] | new check |
| Tweak variables | `ps3`/`xenon` shadow biases (16), `ps3_zfar_reload`, `ps3_sfail_reload`, `PlayerLOD_ps3.params` | exe, `.params` | [obs] | new check |
| Shaders | `deferred_lighting_*Tex360`, `MB_matMotion360`; SM3 only | exe and shader data | [obs] | new check, `check_cxf_links.py` |
| Memory and threads | `SPU heap using %dK`, `Size of largest block (PS3 SPU)`, thread layout on cores 1 to 4, `ppuNumber`/`spuNumber` | exe | [obs] | `check_memory.py`, new check |
| Online | `DO X SESSION …` strings, `cNPJoinRoom`, `cRVPS3Player`, `cRVXenonPlayer`, leaderboard ids `NPID`, `XLeaderboardID` | exe, `leaderboard_def.xml` | [obs] | `check_network.py`, new check |

---

## 2. The data side

### 2.1 Voice-over: one record, two console fields
**[obs]** Three text files of the `/RaceSetup` tree (84, 7 and 168 stage records) hold, per stage, two string fields named `VoiceOverPS3` and
`VoiceOverXenon`; no `VoiceOverPC` exists, anywhere in `out/`. In all **259** pairs the two values are identical, and only **7** are non-empty
(`Speech/VoiceOver/you_need`, `Global_Streamed/Speech/script_tutorial_lesson1`, …), the 252 others are empty strings.

```text
/RaceSetup/Logic/Lessons/Lesson_1/2_Attempt/FailEvent3/Advice/Stage2:
	Timeout = 4.0 (0.0, 300.0);
	VoiceOverPS3 = 'Global_Streamed/Speech/script_tutorial_lesson1';
	VoiceOverXenon = 'Global_Streamed/Speech/script_tutorial_lesson1';
```

**[obs]** The executable reads both. `0x429170` walks a table of records of `0x144` bytes and, for each, reads `VoiceOverXenon` (string at
`0xba6688`) into the record at `+0x10` and `VoiceOverPS3` (`0xba6678`) into `+0x58`, each through the same read-or-default sequence.
**[inf]** The authoring tool had one column per console, and the PC build kept the schema as is. Which of the two
fields the PC uses for playback is **[?]**: with the values always equal, the data cannot tell, and no use of the offsets `+0x10` and `+0x58` was
traced.

### 2.2 The mixer: four presets named after two machines
**[obs]** `Audio/XML/DynamicMixer.xml` (chapter 9, §5.1) ends its `DefaultPresets` with four blocks, each preceded by an XML comment:
`Default` is "Xenon Surround mix", then `XenonStereo` ("Xenon Stereo mix"), `PS3Surround` ("PS3 Surround mix") and `PS3Stereo` ("PS3 Stereo
Mix"). The comment on `Default` is the notable one: the preset every part of the game falls back to is the Xbox 360 surround mix, and the
PC build has no preset of its own.
**[?]** What selects among the four is not known (chapter 9, §10). **[inf]** Surround versus stereo is a speaker-layout choice that a console
makes from its system settings; a PC port would want it from the output device.

### 2.3 The recorded command stream
**[obs]** `data/audio/replay/audio_commands_recording.bin` is a stream of big-endian `tag(4) + u32` chunks (7,838 `time`, 121,823 `cmd `) whose
command ids all fit the 52-entry handler table, three of them landing on handlers that are one-byte `ret` in the PC build (chapter 9, §4,
`check_audio.py`). **[inf]** It is a capture taken on a big-endian machine; which one is **[?]**. No string in the executable names the file,
so the PC build most likely never reads it.

### 2.4 A params file that exists only under a console name
**[obs]** The executable loads `Resident(noassert)|Generic/Params/PlayerLOD_ps3.params` from a single site (`0x7b1577`, function `0x7b1540`), and
`out/` contains exactly one `PlayerLOD` file, `generic/params/playerlod_ps3.params`. The PC build therefore reads the console-named file; there is no
`playerlod.params` next to it. The file holds the level-of-detail distances for AI cars (`MaxAINearLODs` 2, `MaxAIMidLODs` 3, `AIFarToOff`
300.0, a drop-shadow fade range of 10.0) and a `dev` group of override switches.
**[inf]** The suffix names the target the values were tuned for, not a condition under which the file is chosen.

### 2.5 The leaderboard file keeps three back ends in step
**[obs]** `UI/Network/leaderboard_def.xml` has 61 `Leaderboard` entries, all `Platform="ALL"`. Fifty-nine carry both a PS3 id (`NPID`) and an Xbox
360 id (`XLeaderboardID`); the two `WEEKLY_*` boards carry only the Rendez-Vous name (`RVID`). The header comment explains each key: the `NPID` is
"the ID of the leaderboard as defined on the PS3 Devnet scoreboard setup page", the `XLeaderboardID` is defined "in the spa.h file for the project"
(the Xbox 360 title-property file), and the `RVID` is "the name of the leaderboard defined by the backend scripts". Chapter 11 (§6.3) places this file
in the online layer; here it is the clearest document that **one data file served three back ends**, and that the PC back end was the third to be
written **[inf]**.

---

## 3. The code side

### 3.1 The interface scripts call console-named functions
**[obs]** The Flash movies expose per-console entry points: `prompt_bar.gfx` has `InitPS3` and `InitXenon`; `createsave.gfx` has `SetAsPS3Screen` and
`SetAsXenonScreen`; `SetPS3` occurs in four movies. The executable references `main.InitXenon` (from `0x4d9b50`), `_root.theController_mc.SetAsXenonScreen`
(`0x482190`), `SetXBox` (`0x7feeb0`) and `SetPS3` (three functions: `0x8040f0`, `0x8042d0`, `0x804600`). It contains no `InitPS3` and no
`SetAsPS3Screen`.
**[inf]** The PC build drives the *Xbox 360* variant of the button-prompt bar, which fits the goal of recent Xbox controllers stated in
`docs/21` (C6); the `SetPS3` sites would then be reached by a different condition. Neither the condition nor the effect of `SetPS3` was
traced: **[?]**.

### 3.2 Both consoles' shadow tweaks are registered in one straight line
**[obs]** The shadow settings exist in two per-console families: 12 `/sun shadow/single player/{ps3,xenon}/{bias,slope}{0,1,2}` and
4 `SplitScreen/Shadow/{ps3,xenon}/{bias0,slope0}` names. All 16 are referenced only from two functions, `0x84d850` and `0x84eef0`; between
`0x84dfb6` and `0x84e089` the four `SplitScreen` names are registered by calls to the float-tweak registrar `0x487ae0` with no branch in between.
Both families therefore exist as live tweak variables in the PC build.
**[?]** Which family the shadow renderer reads when it sets up a view is not determined (the readers of the registered fields at `esi+0x154…0x160`
were not traced).

### 3.3 Two more `ps3_` names
**[obs]** Two further names carry the prefix `ps3_`: `ps3_zfar_reload` (`0xc6713c`, function `0xaf3030`) and `ps3_sfail_reload` (`0xc6714c`, function
`0xaf30d0`). Their role is **[?]**; **[ctx]** `sfail` is the stencil-test-failed operation of the 3D graphics APIs of the time.

---

### 3.4 A Wii string that is not the game's
**[obs]** The string list also holds `WII Controller Speaker` (`0xc2b50c`). It sits among FMOD Event property names (`Event Property Type`,
`Ignore Geometry`, `3D Position Randomization`) and has no code reference: it belongs to the FMOD Event library (chapter 9), which **[ctx]** supports the Wii, and
says nothing about a Wii version of the game.

---

## 4. Byte order

```mermaid
flowchart LR
    A["Authoring tools<br/>console targets"] --> W["Write for the console<br/>big-endian machine"]
    W --> C["Per-word conversion<br/>to little-endian u32"]
    C --> P["PC data files"]
    P --> R["tools/formats/r0108.py<br/>reads u32 LE, u64 as hi, lo"]
    classDef inf fill:#f4f0e8,stroke:#a08040
    class W,C inf
```

**[obs]** The parser of the `r0108` models, variant A, reads 32-bit words as little-endian; the draw table stores each 64-bit value as **two
words, the high word first** (`wsw64` in `tools/formats/r0108.py`, validated by `check_r0108_format.py` on 11,385 files). **[obs]** That parser contains no
big-endian read (no `'>'` format, no `"big"`, no `byteswap`, no reversed slice). Variant B (961 files) is parsed since `docs/17` §5.5, as little-endian words, and no word there is read big-endian; the earlier note of a word that
"appears to be big-endian" is not confirmed. Two earlier documents (`docs/21` B2, `digs.md` E11) summarise this as "big-endian fields in an otherwise little-endian
format". The measured fact is narrower: a **word order**, not a byte order. **[inf]** A 64-bit integer written on a big-endian machine puts its high
word first; a conversion tool that swaps every 32-bit word but leaves 64-bit values alone would produce exactly this layout. That is the
console-legacy hypothesis. It does not by itself explain the unit of 4 bytes of the draw offsets (`docs/17`), which stays **[?]**.

The audio recording of §2.3 is the other big-endian artefact, and the only one that is big-endian in the byte sense **[obs]**. Both are data
files that were authored or captured elsewhere and then shipped. How the executable reads them was not traced: the `r0108` loader is not located in the
code (backlog T6), and the online code (Quazal) is expected to use network byte order **[?]**.

---

## 5. Shaders: Shader Model 3 and names from the 360 build

**[obs]** All **1,271** `.cxf` files (925 in `resident`) contain the Direct3D 9 version tokens `vs_3_0` and `ps_3_0` and none of `vs_2_0` or `ps_2_0`
(`check_cxf_links.py`). No console bytecode is present. **[ctx]** Shader Model 3 was the common target of the PlayStation 3 and Xbox 360 GPUs and of
Direct3D 9 PC cards of the time, which is why one content pipeline could feed all three. **[inf]** The format separates the schema (`RDHS`), the
values (`IRDS`) and the bytecode (`CXF`), and only the bytecode is platform-specific, so the console builds would have shared the first two.

**[obs]** Five names with the suffix `360` are alive in the PC data and not only in the executable: `deferred_lighting_DepthTex360`,
`deferred_lighting_Target0Tex360`, `…Target1Tex360`, `…Target2Tex360` and `MB_matMotion360`. In the executable they sit in 32-byte slots
(`0xc31b5c…0xc31bbc`) reached through a pointer table, not through code references; in the data they occur 18 times in `default.global_regs`, 175 times
in `global_shader_combos.fxc`, 14 times in `global_shader_combos.shaders` and 2,256 times in `global_light_shader_combos.fxc`. They are therefore
**constant names the PC shaders still declare**, not leftovers in a string pool. **[?]** What distinguishes a "360" texture from the plain
deferred-lighting one (the 360 resolves render targets through its embedded memory) was not examined.

> **Dig: shader model 3, one language for three machines.** The `.cxf` count is 1,271 and the smallest model any of them uses is 3.0 (`check_cxf_links.py`).
> **[ctx]** In 2010 the PlayStation 3, the Xbox 360 and a Direct3D 9 PC card shared this shader generation. Proof: `check_chapters_0_15_16_17.py`.

---

## 6. Memory and threads: a layout drawn for the consoles

Chapter 12 (§1.3, §2.2, §6) found the evidence that matters here, and none of it needed a new measurement.

- **[obs]** The vehicle loader keeps `Vehicle '%s' loaded.  SPU heap using %dK out of total of %dK` (`0xc60c00`, only reference in `0xac61a0`) and the
  allocator statistics keep `Size of largest block (PS3 SPU): ` (`0xbfcc1c`, only reference in `0x698230`).
- **[obs]** The Havok setup registers `HavokThreads/number` (3), `ppuNumber` (1) and `spuNumber` (2) and never reads them (chapter 5, §12; chapter 12, §6).
- **[inf]** The thread numbering is a console layout: workers on cores 1 to 3, service threads on core 4, physics threads numbered up to 5, the game
  thread free (chapter 12, §2.2). **[?]** The effect on a two-core PC is not known.
- **[inf]** The structure "a dedicated `Init::Main` thread with the original thread waiting" and the frame limit of 30 per second coded in the loop
  (chapter 3) are the shape of a console game ported to PC.

> **Dig: a PlayStation 3 string in the PC build.** `Vehicle '%s' loaded.  SPU heap using %dK out of total of %dK` is a log line from the console
> loader. **[ctx]** The PlayStation 3 pairs one general-purpose core (PPU) with satellite processors (SPUs). Proof: `check_memory.py`, last section.

---

## 7. The online layer: the consoles' session APIs, re-implemented

**[obs]** Chapter 11 (§5) measured ten `DO X SESSION …` operation strings (`0xa31a30`–`0xa31f80`) that name the Xbox 360 session calls, a
`cNPJoinRoom::Cancel()` log string (`0xc4f3f8`, function `0xa32250`) from a PlayStation Network variant, and an `ATV Net Manager` profiler table with
one label per platform. **[obs]** The two labels `ATV Net Manager: Update PS3` and `…Update Xbox Live` are only pointers in a table (`0xc2b9b4`,
`0xc2b96c`, no code reference), which is what a profiler-scope table looks like; their presence says nothing about whether the update they name runs.
**[obs]** Eight Quazal classes name a console: `cRVPS3Player`, `cRVPS3PlayerResults`, `cRVXenonPlayer`, `cRVXenonPlayerResults` and their four
`_DDL_` twins. **[inf]** The online code was written for the consoles first, with the console platform kit as the model, and the PC path
(`ATVGameSession` over Quazal) was fitted behind the same interface (chapter 11, §5.1).

---

## 8. For the port: what to do with all of this

1. **Keep both console fields of a record** when reading the data (voice-over, leaderboard ids, shadow biases): the schema has two columns and the
   port must not assume one of them is a spare.
2. **Treat the console presets as options, off by default**: `XenonStereo`, `PS3Surround`, `PS3Stereo` stay available; the default stays the
   original `Default` preset, which is the Xbox 360 surround mix (project rule: reproduce the original first, modern options disabled by default).
3. **Read `playerlod_ps3.params` under its own name.** A port that looks for `playerlod.params` finds nothing.
4. **Do not implement the console session APIs or the SPU heap.** They have no PC meaning; the port keeps the shape of the interface, not the console calls.
5. **Read 64-bit values high word first** in `r0108` variant A, and the other words as little-endian, as the parser does; variant B (prefix and body) is read the same way.
6. **Shader constants named `…Tex360` are real inputs**; the WGSL rewrite must declare them (chapter 4, §2; `docs/18` §7.3).

---

## 9. What is not known yet
- **[?]** Which of the two voice-over fields, which shadow family, which mixer preset and which prompt-bar variant the PC build selects at run time;
  every selection point is registered in straight-line code and the readers were not traced.
- **[?]** The effect of the `SetPS3` calls (`0x8040f0`, `0x8042d0`, `0x804600`) and of `SetXBox` (`0x7feeb0`).
- **[?]** The role of `ps3_zfar_reload` and `ps3_sfail_reload` (`0xaf3030`, `0xaf30d0`).
- **[?]** Which console produced the audio command recording, and whether any code path loads it.
- **[?]** Whether the 64-bit word order of `r0108` is the whole of the byte-order story. Mistake 49 and `docs/17` §10 record the fix as "size big-endian", but
  the parser in the repository reads every word little-endian and contains no big-endian read: the two disagree and the supervisor has to reconcile them. Variant B is now parsed (`docs/17` §5.5) with the same little-endian reading.
- **[?]** Whether console builds shipped different `.ark` contents; the only console evidence is what remained in the PC files.
- **[?]** The stale figure of 931 shaders in `docs/09`, `docs/11`, `docs/15` and `docs/18` against the 1,271 measured here: the older count came from an
  earlier extraction whose scope was not recorded (925 shaders are in `resident` alone).

## 9b. What the port did on each platform (phase 2)

The chapter so far read the traces of three consoles in a PC build. The port itself now runs on three hosts, and each has measurements. Sources: [`docs/32`](../32-display-and-adapter.md), [`docs/38`](../38-reference-captures.md), [`docs/45`](../45-web-build.md), [`docs/47`](../47-frontend-settings.md).
None of the console presets of §2.2 is a default; all the figures below are for the PC target, and every one was measured on one machine each (a Windows laptop with an Intel Iris Xe, an NVIDIA RTX 3070 Ti and a 240 Hz panel, or software rendering under WSL), so none is a claim about other hardware **[?]**.

| Host | What runs | Measured | Mark |
|---|---|---|---|
| Original, Windows | the unmodified game, observed from outside (screenshots, scancodes, file listings; nothing injected, nothing written to the install) | window 3.56 s after start; client area 2560 x 1600 on a screen reporting 2048 x 1280 at 125 % scaling (the game creates its window at the physical size); distinct frames reach the screen at **29.7 to 30.0 per second** in the menu and on the grid, and 29.91 per second while driving (2,500 grabs, median gap 33.3 ms, p90 45.7 ms) | [obs] (run) |
| `ss-native`, Windows (DX12) | winit loop, `DisplayLoop`, `gilrs` pads, `cpal`/WASAPI sound | mean rate equals the target at 30, 60, 120, 144, 165, 240 Hz and uncapped (30.00, 60.00, 120.01, 144.02, 165.00, 240.02, 479.95 fps over 600 frames), simulation 59.5 to 60.1 ticks per second at every setting | [obs] |
| `ss-native`, WSL | llvmpipe, offscreen and window | pictures and replay files; the display reported 59.99 Hz under WSLg | [obs] |
| `ss-web`, Chrome 155 | a module worker over `OffscreenCanvas`, WebGPU through wgpu, the folder picked in the page | 116.8 fps on an Intel Iris Xe at the default canvas after the sector rule (11.5 before), loads in 23.6 s; Firefox and Safari not tried | [obs] / [?] |

What follows from the data:

- **The original's presentation rate is 30 per second, observed [obs].** That agrees with chapter 3 §8.1 (a 1/30 s slice, two 1/60 s ticks) and with the port's default `original` setting (30 fps target, two ticks per frame). It is a rate seen from outside; it does not say what the simulation does, and the
  `Present` interval option byte is not read by this measurement **[?]**. Display rates above 30 are options, off by default (decision C9): any rate the monitor exposes is accepted, capped by what the adapter and display offer.
- **Ticks stay at 60 per second whatever the display** [obs]: the replay file of a scripted drive is byte-identical at 30, 60, 144, 240 Hz and uncapped (`docs/39`); with a 240 Hz panel the frame intervals spread from 1.7 to 6.8 ms (the panel quantises at 4.17 ms), which is the panel and not a pacing error; an earlier 6 % overshoot at 144 Hz was a measurement artefact (the start-up time had been estimated).
- **Adapter choice is a policy, not a guess about the original** [inf]: the original lists no adapters (Direct3D 9); the port ranks by device type, then API, then index, prefers the discrete GPU on a hybrid laptop, and treats `llvmpipe`, `softpipe`, `swiftshader` and the Microsoft Basic Render Driver as CPU. In the browser the three WebGPU power preferences all return the Intel GPU on that laptop, so the web build cannot select the NVIDIA one **[obs]**.
- **The browser is a first-class target, with limits [obs].** The same `Visual` code runs natively and in the worker; BC textures go to the GPU when the device offers `TEXTURE_COMPRESSION_BC`, otherwise a CPU decoder uploads RGBA (mean difference 0.011 of 255 on 618 of 618 textures before the sector rule, 0.014 on 602 after it); the WebGL2 fallback does not work (the 'depth copy' pass loads from a depth texture, which GLSL does not allow);
  the archives (1.75 GB for downtown) are never read whole, hence the lazy reads of chapter 12 §9b. Input comes from the keyboard, the Gamepad API through `gilrs` and a touch overlay whose options (mode, scale, opacity, left-handed layout, haptics) are stored in `localStorage`; `left_handed` was driven in Chrome, `scale`, `opacity` and the vibration were not.
- **Where the console legacy of §2 to §7 shows up in the port.** The default mixer preset stays the original's; the shader constants named `…Tex360` are declared; `r0108` is read high word first. No PS3 or Xbox 360 code path was ported, as §8 item 4 said.

## 10. Checks that lock this chapter's numbers
[`specs/checks/check_chapters_0_15_16_17.py`](../../specs/checks/check_chapters_0_15_16_17.py) (platform section): sixteen console strings (bytes, address, reference
functions), the four `Tex360` slots and `MB_matMotion360`, two profiler labels, the eight Quazal console classes, the 16 shadow names and the
straight-line registration in `0x84dfb6`–`0x84e089`, the 259 voice-over pairs and their reader `0x429170`, the leaderboard ids, the single
`PlayerLOD` file, the `360` names in the shader data, the 1,271 and 925 shader counts, the mixer comments, the UI movie function names and the absence
of `InitPS3` in the executable. Reused without re-measuring: `check_audio.py` (presets, recording), `check_network.py` (session strings),
`check_memory.py` (SPU strings, thread layout), `check_cxf_links.py` (Shader Model 3), `check_r0108_format.py` (word order). The interpretation of why
(§4, §6, §7) and everything marked **[inf]** or **[?]** have no check.

## 11. Mistakes made on the way
See `docs/mistakes.md` (entries for the supervisor to log): "big-endian fields" carried from `docs/21` and `digs.md` while the variant A parser reads little-endian
words with a word-swapped `u64`; the stale 931 shader count repeated in four documents; first check draft with two `Tex360` addresses swapped.
