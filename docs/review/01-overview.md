# Chapter 1 — Overview: one executable, five middlewares, three machines' worth of traces

**The question.** Before any subsystem is opened, what is the object under study? What is in the 14 MB file, how much of it is the studio's own
code, which parts were bought, what platform was it written for, and how do the layers fit, so that each later chapter can be placed on one
map?

The chapter answers in this order: the summary, the file itself (§1), the code and where it came from (§2), the platforms it speaks for (§3), the
layers of the engine (§4), a map of the review (§5), then what is not known (§6). **[obs]** marks point to
[`specs/checks/check_middleware_usage.py`](../../specs/checks/check_middleware_usage.py) (anatomy, middleware shares) or to the check named next
to the claim; **[inf]** is an inference; **[?]** an unknown; **[ctx]** is general historical knowledge, never measured here. Code excerpts in the
other chapters are **disassembler output**, not original source.

## Summary: what the file is

| Question | Answer | Mark |
|---|---|---|
| What is it? | one Windows executable, PE32 x86, 14,004,224 bytes, linked on **2010-05-05** with the Visual Studio 2005 linker (8.0) | [obs] |
| How much of it is code? | `.text` is 7,970,705 bytes (57 % of the file); 45,679 functions were exported; 2,930 C++ classes with run-time type information and 4,552 virtual tables | [obs] |
| What is the rest? | `.rdata` 1.4 MB, `.data` 0.7 MB in memory (0.46 MB on disk), and **4.1 MB of resources that are 99 % icons** (110 images in 11 groups) | [obs] |
| Is it protected? | yes: the entry point `0x118f150` is in a SecuROM section of 19,088 bytes; the code section is readable as shipped | [obs] |
| Who wrote the code? | about **37 %** of `.text` is third-party (Havok, Scaleform, Quazal with zlib, the C runtime); the rest is the studio's code plus the STL and small libraries that cannot be separated | [obs] bytes, [inf] zone limits |
| How many middlewares? | **five static or bundled** (Havok, Scaleform, Quazal, zlib, the C runtime) and **three DLL families** (FMOD Ex and Event, Bink, the Windows APIs) | [obs] |
| Which machine was it written for? | the PC build keeps traces of two consoles (Xbox 360, PlayStation 3) in data and strings; no console code is in the file | [obs] |
| How is the engine organised? | a layered in-house engine: foundations, engine, game, interface, with the middlewares under each | [inf] |
| What was learned about the middlewares? | none is linked wholesale and unused; Havok carries the most dead code (11.9 % of its bytes referenced by nothing) | [obs] |

---

## 1. The file

```mermaid
pie showData title SplitSecond.exe by section (raw bytes)
    ".text (code)" : 7970816
    ".rdata (constants, vtables, strings)" : 1417216
    ".data" : 458752
    ".rsrc (icons)" : 4124672
    ".secu (SecuROM)" : 20480
    ".tls and headers" : 12288
```

**[obs]** Six sections (`.text`, `.rdata`, `.data`, `.tls`, `.rsrc`, `.secu`), a 0x1000-byte header, nothing else; the raw sizes add up to the
file. `.rsrc` is 4.1 MB, of which 4,089,008 bytes are 110 icon images (11 groups), 11 small
custom resources of 25,674 bytes in all, one version block and one manifest. All the game's content (meshes, textures, sounds, movies, Flash
files) lives in 42 `.ark` archives of 4.3 GiB next to the executable (chapter 2), not in the executable.

**[obs]** The link time is 2010-05-05 09:37:42 UTC and the linker is Visual Studio 2005's (8.0); a build-information unit was compiled on
30 April 2010, in the release configuration (`check_dating.py`). **[ctx?]** The game was therefore built with a toolchain already five years old
when it shipped.

The entry point is not the game's. `0x118f150` lies in `.secu`, a section of 0x4a90 bytes that wraps the file in SecuROM; the original entry
chain (the C runtime's start-up, then `WinMain`) is entered from there **[inf]**. The analysis never removed the protection and never ran the
game (foreword, §2.2), and the `.text` section reads as ordinary compiled code (entropy 6.57 bits per byte).

## 2. The code: studio, middleware, runtime

`.text` holds 45,662 listed functions (17 more, in `.secu`, belong to the protection stub). The review measured what part of it each library
accounts for. The limits of the zones are exact for Havok and inferred for the others; the bytes below the "listed" line are function tails,
tables and padding that the export does not list (chapter 14, §1).

| Zone | Functions | Bytes | Share of `.text` | Source of the name | Mark |
|---|---|---|---|---|---|
| Havok 5.5 (physics, a trace of animation) | 4,434 | 1,355,901 | 17.0 % | `hk*` class names, vtable stores | [obs] |
| Scaleform GFx 2.x (Flash 8 runtime) | 4,569 | 1,047,937 | 13.1 % | `GFx*`, `GAS*` classes | [obs] bytes, [inf] limits |
| Quazal NetZ + Rendez-Vous + zlib 1.2.3 | 3,894 | 476,415 | 6.0 % | `Quazal::` classes, zlib copyright strings | [obs] bytes, [inf] limits |
| C runtime (static) | 574 | 93,634 | 1.2 % | 363 Ghidra function-ID names | [obs] |
| Studio network layer on Quazal | 2,397 | 313,772 | 3.9 % | `Net`, `ATVNet`, `SSNet` | [inf] |
| Compiler-generated unwind funclets | 12,445 | 139,979 | 1.8 % | `Unwind@...` | [obs] |
| Import thunks (`jmp [iat]`) | 125 | 750 | — | bytes | [obs] |
| Studio code, STL, small libraries | 17,224 | 3,749,530 | 47.0 % | the rest | — |
| Outside any listed function | — | 792,787 (net) | 9.9 % | padding and unexported code | [obs] |

The dynamic side is 330 imported functions from 17 DLLs. Three are middleware: `fmodex.dll` and `fmod_event.dll` (version 4.28.09, linked
2010-04-01; 92 imports out of 1,114 exports) and `binkw32.dll` (16 of 71). The others are the operating system's: `kernel32` (124), `user32`
(41), `ws2_32` (36) and a handful of single imports among which are `d3d9` (`Direct3DCreate9`), `d3dx9_42` (7 functions), `dinput8`
(`DirectInput8Create`) and `xinput1_3` (`XInputSetState`, vibration only) **[obs]**.

```mermaid
flowchart TB
    subgraph STATIC["Linked into the file  [obs]"]
        HAV["Havok 5.5<br/>physics"]
        SCA["Scaleform GFx<br/>Flash UI"]
        QUA["Quazal + zlib<br/>online"]
        CRT["C runtime"]
    end
    subgraph DLL["Loaded as DLLs  [obs]"]
        FMOD["FMOD Ex + Event<br/>audio"]
        BINK["Bink<br/>video"]
        D3D["Direct3D 9, D3DX<br/>DirectInput, XInput"]
    end
    subgraph STUDIO["The studio's code  [inf]"]
        ENG["engine: render, audio, physics layer,<br/>cameras, loader"]
        GAME["game: modes, AI, timelines, scoring"]
        UI["interface and tools"]
    end
    HAV --> ENG
    SCA --> UI
    QUA --> GAME
    FMOD --> ENG
    BINK --> UI
    D3D --> ENG
    CRT --> ENG
```

The headline of chapter 14 is that the studio uses the middlewares as *services* (collision detection, the Flash VM, sockets, the audio output) and
writes its own *policy* (how a car drives, how the interface is drawn, how memory is handed out, how sound is positioned). Of the
third-party code, only Havok has a large dead share; the game's own code is nearly free of unreferenced functions (0.4 % of its bytes).

## 3. Platforms

**[obs]** The build is Windows-only and Direct3D 9: all 1,271 shader files are Shader Model 3 for Direct3D 9; the single import `Direct3DCreate9`
opens the graphics device; the pad is read through DirectInput and rumbled through XInput. **[obs]** The data and strings keep traces of two
consoles: an Xbox 360 audio preset, a PlayStation 3 voice-over field, an SPU heap message, `…Tex360` shader constants, a file named `playerlod_ps3.params`
that the PC build reads, and a big-endian recorded-command file (chapter 15). There is no PowerPC code in the file. **[inf]** The game was a
multi-platform project whose PC build was derived from the console code base; the traces are the seams.

| Platform trace | Where | Chapter |
|---|---|---|
| Xbox 360 ("Xenon") | audio preset, voice-over record, shader constants, session API names | 9, 11, 15 |
| PlayStation 3 ("PS3", "NP", SPU/PPU) | voice-over field, a `.params` file, a heap message | 12, 15 |
| Windows PC | Direct3D 9, DirectInput 8, XInput 1.3, Winsock | 4, 11 |

## 4. The layers of the engine

The in-house code is organised in sharply delimited C++ namespaces, readable in the run-time type information (2,930 classes). Grouping them
by role gives the layers below; the grouping is an interpretation of the names **[inf]**, the class counts are in `docs/15`.

```mermaid
flowchart TB
    subgraph L1["Foundations"]
        MEM["Core, SysUtils, Slag<br/>allocators, clock, ref counting"]
        JOB["JobStream<br/>asynchronous job chains"]
        SER["Oats<br/>serialisation"]
        TWK["TweakVar<br/>live tuning variables"]
        LOAD["Ark*, CachedLoader<br/>archives"]
    end
    subgraph L2["Engine"]
        REN["Crayon, Crayon2<br/>Direct3D 9, materials, particles"]
        PHY["Physics, HavokExtensions<br/>layer over Havok"]
        AUD["Audio, LLAudio2, DynamicMixer<br/>layer over FMOD"]
        CAM["Tripod, Cameras"]
        ENVI["EnvironmentSS<br/>sectors and streaming"]
    end
    subgraph L3["Game"]
        MODE["SSMegabowles, GameLogicNew<br/>modes, player logic"]
        AI["SSAI, AIBase, DrivingAI"]
        NEM["SplitSecondNemesis, SplitSecondTimeline<br/>powerplays"]
        NET["Net, ATVNet<br/>lobbies, competitions"]
    end
    subgraph L4["Interface"]
        UI["Hud, InGameUI, Frontend, CommonUI, AppGfx<br/>layer over Scaleform"]
    end
    L1 --> L2 --> L3 --> L4
```

A frame, in one sentence **[obs]**: the main loop runs the game at 30 Hz and advances the physics in fixed steps of 1/60 s, with substeps ordered
by the loop of chapter 3; audio runs on its own thread fed by a command queue (chapter 9); loading and streaming run on job chains (chapter 12); the
interface is a set of Flash movies drawn by the studio's renderer (chapter 10).

## 5. A map of the review

| No. | Chapter | The question it answers | Material |
|---|---|---|---|
| 0 | [Foreword](00-foreword.md) | how the review was made, how far it can be trusted | method, limits, tags |
| 1 | this overview | what is in the file, who wrote it, how it is layered | anatomy, zones |
| 2 | [Data and archives](02-data-and-archives.md) | how 42 containers without file names are read, and how many names can be recovered | `.ark`, LZSS, path hash |
| 3 | [Startup and main loop](03-main-loop.md) | what runs, in what order, at what rate | entry, states, 1/60 s step |
| 4 | [Rendering](04-rendering.md) | what is gained at 21:9, how HDR becomes colour | FOV, SM3, tone mapper |
| 5 | [Physics](05-physics.md) | what the studio's layer around Havok does | world, filter, callbacks, TOI |
| 6 | [Driving and collisions](06-driving-and-collisions.md) | who drives the car, which part is data | `.params`, 32 x 32 table |
| 7 | [Powerplays, Nemesis and rewind](07-powerplays-and-rewind.md) | how a takedown is replayed and time rewound | timelines, ring of 360 frames |
| 8 | [Artificial intelligence](08-ai.md) | what drives the opponents and how they are tuned | `SSAI`, rubber banding |
| 9 | [Audio](09-audio.md) | how sound reaches FMOD | audio thread, mixer, DSPs |
| 10 | [Interface](10-interface.md) | how Flash movies drive a 3D front end | Scaleform, typed commands |
| 11 | [Network](11-network.md) | what Quazal does for the game | sessions, environments, lobbies |
| 12 | [Memory, tasks, streams](12-memory-and-streaming.md) | where memory and threads come from | Slag heap, `JobStream`, streaming |
| 13 | [Internal tools](13-internal-tools.md) | what is left of the developers' tools | tweak variables, debug menus |
| 14 | [The middlewares](14-middleware.md) | what is linked, used, replaced, dead | reachability, imports |
| 15 | [Platforms and console legacy](15-platforms.md) | which traces of consoles are live | per-platform data |
| 16 | [What the port learned](16-what-the-port-learned.md) | what a Rust port taught | `forbid(unsafe_code)`, wasm |
| 17 | [Annexes](17-annexes.md) | glossary, addresses, checks, mistakes | indexes |

Suggested path for a first reading: this chapter, then 3 (the thread that ties the others), 5 and 7 (the simulation), 4 (what is drawn), 9 to 12
(the services around the loop), then 14 for the middleware picture and 17 for reference.

## Port update (2026-10-18): the layers as crates

Section 4 groups the studio's namespaces into four layers. The port has since rebuilt most of them as Rust crates under `ss/` (29 workspace directories **[obs]**, a directory listing), each one documented in the logbook. The correspondence below is the author's mapping **[inf]**; the crates themselves and their checks are **[obs]** in the document named in the last column.

| Layer of section 4 | Studio code (RTTI namespaces) | Rust crates | Logbook |
|---|---|---|---|
| Foundations | `Ark*`, `CachedLoader`, `TweakVar`, `.params` | `ssark`, `ss-assets` | docs/02, 23 |
| Engine, rendering | `Crayon`, `Crayon2` | `ss-render`, `ss-shader`, `ss-materials`, `ss-scene`, `ss-particles` | docs/24, 29, 33, 35, 37, 40, 48 |
| Engine, physics | `Physics`, `HavokExtensions` | `ss-physics`, `ss-vehicle`, `ss-driving` | docs/25, 36 |
| Engine, audio | `Audio`, `LLAudio2`, `DynamicMixer` | `ss-audio-formats`, `ss-audio` | docs/28, 42 |
| Engine, cameras and levels | `Tripod`, `Cameras`, `EnvironmentSS` | `ss-camera`, `ss-level` | docs/27, 27b, 27c, 34 |
| Game | `SSAI`, `SplitSecondNemesis`, `SplitSecondTimeline`, game states, rewind | `ss-ai`, `ss-powerplay`, `ss-game`, `ss-rewind`, `ss-career` | docs/26, 30, 44, 46, 49 |
| Interface | `Hud`, `Frontend`, `AppGfx` over Scaleform | `ss-gfx-formats`, `ss-gfx-vm`, `ss-hud`, `ss-frontend`, `ss-settings` | docs/28, 31, 43, 47 |
| Platform (new) | Direct3D 9, DirectInput, Win32 | `ss-native`, `ss-web`, `ss-display`, `ss-pad`, `ss-sandbox` (integration) | docs/18, 32, 39, 45 |

Two layers have no crate: the **network** stack (Quazal; chapter 11) is not ported, and the studio's **memory and job** layer (chapter 12) is replaced by the host's allocator and, in the browser, by a Web Worker (docs/45).

What the port added to the picture of this chapter:

- **The third-party share is reproduced by replacement, not by linking.** Havok's used subset (chapter 5) is replaced by `ss-physics`, FMOD playback by `ss-audio` over the decoded banks, Scaleform by an ActionScript 1/2 virtual machine (`ss-gfx-vm`, 49 opcodes) and a CPU renderer for the HUD (docs/31, 43). The Rust crates keep `#![forbid(unsafe_code)]` at each root **[obs]** (`check_no_unsafe.py`).
- **Resident data is larger than the first inventory suggested.** The HUD textures sit in a doubled bank whose pixels live in a separate `.streamtex` entry of `resident.ark` (docs/43); the 30 cars' engine sounds are 60 `.tonic` / `.tonic2` banks in `resident.ark`, not FMOD events (docs/42 section 6; chapter 9 is updated by another pass).
- **One first reading is corrected.** The overview's "frame in one sentence" holds; the port runs the 1/60 s simulation under a display loop whose rate is configurable (30 by default, decision C9; docs/26, 32).

## 6. What is not known yet

- **[?]** What the protection does at run time to code or data; the shipped file cannot tell (foreword, §2.2).
- **[?]** The limits of the Scaleform, Quazal and zlib zones to the function: they are inferred from the first and last class-specific function.
- **[?]** The STL and any small library hidden in the studio's 3.7 MB of code: no string or run-time type information delimits them.
- **[?]** Which code is the studio's engine inherited from earlier titles and which is new for this game: the file has no history.
- **[?]** The resource section's 11 custom resources (25,674 bytes): not decoded.
- **[?]** Whether other installation layouts (other regions, patch levels) match the one analysed.

## Checks that lock this chapter

[`specs/checks/check_middleware_usage.py`](../../specs/checks/check_middleware_usage.py): sections, file size, link time and linker version, the
composition of `.rsrc`, the 17 DLLs and the middleware imports, the zone sizes, the 2,930 classes and 4,552 vtables, the shares of `.text`.
[`check_chapters_0_15_16_17.py`](../../specs/checks/check_chapters_0_15_16_17.py): the entry point inside `.secu`, the entropy of `.text`, the
existence of the chapters and checks the text names. `check_dating.py`: the link date and the build-information unit. The frame sentence of §4 relies on `check_main_loop.py`, `check_audio.py` and
`check_memory.py`. The claims about the
platforms rely on chapter 15 and `check_chapters_0_15_16_17.py`; the layer grouping of §4 and the sentence on how the PC build was derived are
**[inf]** and have no check.

See `docs/mistakes.md`: no mistake specific to this chapter; the zone figures inherit the corrections listed in chapter 14.
