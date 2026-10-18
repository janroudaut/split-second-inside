# Chapter 14 — The middlewares: linked, used, replaced, dead

**The question.** The executable carries a physics engine, a Flash runtime, a network stack, an audio engine, a video codec, a C runtime and
seventeen DLLs. How much of that was written by someone else, how much of it does the game run, where did the studio write its own version
of what the middleware offered, and what was linked and never touched?

The analysis proceeds in this order: the answers (summary), how a function is called *linked*, *reached* or *unreferenced* and why the figures
are ranges (§1), what is linked (§2), then the libraries one by one: Havok (§3), Scaleform (§4), Quazal and zlib (§5), FMOD and Bink (§6),
Direct3D, input and the system DLLs (§7), the C runtime and what cannot be separated (§8); then what the studio replaced (§9), what is dead
(§10), what a port should take from this (§11), and what is not known (§12). **[obs]** marks point to
[`specs/checks/check_middleware_usage.py`](../../specs/checks/check_middleware_usage.py) or to the per-library check named next to the
claim; **[inf]** is an inference; **[?]** an unknown; **[ctx]** is general historical knowledge, never measured here. Method and tables:
[`docs/22`](../22-middleware-usage.md).

## Summary: what the measurements settled

| Question | Answer | Mark |
|---|---|---|
| How much of `.text` is third-party? | Havok 1,355,901 bytes (17.0 %), Scaleform 1,047,937 (13.1 %), Quazal with zlib 476,415 (6.0 %), the C runtime 93,634 (1.2 %): about **37 %** of the section; the rest is studio code, the STL and smaller libraries that cannot be separated | [obs] bytes, [inf] zone limits |
| Is anything linked and never touched? | **No library is linked wholesale and unused.** Every one of them is reached, but unevenly | [obs] |
| Which library has the most dead code? | **Havok**: 11.9 % of its bytes are referenced by nothing, 25 % (tails graph) to 30 % (strict) are unreached by the most generous bound. Scaleform: 0.5 % unreferenced, 3 to 6 % unreached | [obs] bounds |
| Is the game's own code cleaner? | yes: 0.4 % of its bytes are unreferenced | [obs] |
| What is the clearest dead module? | Havok's **vehicle kit** (14 classes, 88 functions, 21,131 bytes): linked, entered by one type-info stub, never constructed; the studio wrote the driving model | [obs] |
| Which FMOD, Bink, D3DX, input functions does the game call? | 92 of 1,114 FMOD exports, 16 of 71 Bink exports, 7 D3DX functions (textures and shaders, no math), `Direct3DCreate9`, `DirectInput8Create`, `XInputSetState` (ordinal 3) | [obs] |
| Is zlib the game's? | **No**: zlib 1.2.3 sits inside Quazal and is entered only from Quazal's `ZLibCompression`; Scaleform was built without zlib and JPEG | [obs] |
| Was the earlier first pie of `docs/22` right? | **No**: it counted 283,778 bytes twice. Corrected here | [obs] |
| How certain are the percentages? | they are ranges between a strict graph and a graph that counts function tails, never one number | method |

---

## 1. Linked, reached, unreferenced: three words and a method

A function is **linked** when it is in the file. It is **reached** when a chain of references leads to it from the program's roots (the
start-up chain, the game-state vtables, the audio thread). It is **unreferenced** when no instruction and no data word names it at all.
Between *reached* and *unreferenced* lies a grey area: code that something names, but only code that is itself never reached. The analysis
cannot call that dead, only unreached.

Three bounds measure *reached*, from the safest to the most generous **[obs]**: **L** follows direct calls and tail jumps, **M** adds the
vtables stored by reached code and the function addresses used as immediates, **H** adds the tables of function addresses in the data
sections. Two graphs carry the same closure, because the function list exported from the disassembler is imperfect: the *strict* graph assigns a
reference to the function whose recorded size contains it; the *tails* graph also counts the gap after a function (up to 4 KiB). 795,940
bytes of `.text` lie outside any listed function, 403,189 of them neither padding nor listed code, so tails are real: the single call site of
FMOD's `registerDSP` found by chapter 9 (`0x867248`, a callback at `0x867210` that no function entry covers) falls in the gap after the 65-byte function
`0x8671c0`, so only the tails graph reaches it **[obs]**.

The strict graph reproduces Havok's bounds A and B of [`docs/12`](../12-havok.md) exactly (638 and 2,037 functions) and agrees with the rounded 38 % of the
whole executable that chapter 10 quotes (its closure counts 17,184 functions, this one 17,730: the same unexplained gap as 66 versus 70 %) **[obs]**.

```mermaid
flowchart LR
    G1["studio code<br/>0x401000-0x58ffff"] --> Q1["Quazal core + zlib<br/>0x590000-0x5f3fb0<br/>3,074 fn"]
    Q1 --> H1["Havok 5.5, block 1<br/>0x5f3fb0-0x755d54"]
    H1 --> C["C runtime<br/>0x755dfd-0x771300<br/>574 fn"]
    C --> G2["studio code<br/>0x772200-0x86ffff"]
    G2 --> N1["network layer 1<br/>0x870000-0x889000"]
    N1 --> G3["vehicle code"]
    G3 --> S["Scaleform GFx<br/>0x8e6ce0-0x9f2810<br/>4,569 fn"]
    S --> N2["TrackTivity, then<br/>network layer 2<br/>0x9fd000-0xa36000"]
    N2 --> R["Quazal RV clients<br/>0xaf0000-0xb0a8d0"]
    R --> H2["Havok, block 2<br/>0xb0a8d0-0xb18792"]
    H2 --> T["import thunks<br/>FMOD at 0xb18792-0xb189b4"]
    T --> U["SEH funclets<br/>0xb30000-0xb66xxx<br/>12,445 fn"]
```

Zone limits are measured for Havok and inferred for the others (first and last vtable functions of a family, named functions, messages);
Quazal and Scaleform limits could move by a few functions **[inf]**. Two earlier zones were wrong: the Scaleform zone of chapter 10
(`0x8e0000`-`0xa40000`) swallowed 2,057 functions of vehicle, TrackTivity and network code, and the four Quazal zones of chapter 11 overlap the
Havok blocks and the old Scaleform zone by 283,778 bytes **[obs]**.

## 2. What is linked

| Library | How | Size or surface | Mark |
|---|---|---|---|
| Havok 5.5 (Physics, a little Animation) | static | 4,434 functions, 1,355,901 bytes, 288 `hk*` classes with a vtable | [obs] |
| Scaleform GFx 2.x (Flash 8 runtime, ActionScript 1/2) | static | 4,569 functions, 1,047,937 bytes | [obs] bytes, [inf] limits |
| Quazal NetZ and Rendez-Vous | static | 3,851 functions, 454,861 bytes | [obs] bytes, [inf] limits |
| zlib 1.2.3 | static, inside Quazal | 43 functions, 21,554 bytes | [obs] version, [inf] limits |
| C runtime (MSVC 8.0, static) | static | 574 functions, 93,634 bytes | [obs] |
| FMOD Ex + Event 4.28.09 | DLL | 92 imports of 1,114 exports | [obs] |
| Bink | DLL (`binkw32.dll`) | 16 imports of 71 exports | [obs] |
| Direct3D 9, D3DX 9.42, DirectInput 8, XInput 1.3, WinMM, WinInet, ... | DLL | 222 further imports in 14 DLLs (`kernel32` 124, `user32` 41, `ws2_32` 36...) | [obs] |
| Protection stub | `.secu` section | 17 functions, 2,840 bytes, outside `.text` | [obs] |

The STL is not a zone: container templates are instantiated inside the code that uses them. Only 14 RTTI classes live in `std`
(exceptions) **[obs]**.

## 3. Havok: the largest library, the largest dead share

Chapters 5 and 6 and [`docs/12`](../12-havok.md) tell how the game uses Havok. The measurement adds the shares:

| Havok 5.5 | Functions | Bytes | Mark |
|---|---|---|---|
| Linked | 4,434 | 1,355,901 | [obs] |
| Reached, strict L / M / H | 638 / 2,037 / 3,117 (14 / 46 / 70 %) | 136,757 / 666,615 / 947,354 | [obs] |
| Reached, with tails L / M / H | 831 / 2,496 / 3,526 (19 / 56 / 80 %) | M 755,197, H 1,014,859 | [obs] |
| Unreached at H | 1,317 strict, 908 with tails | 408,547 strict (30 %), 341,042 with tails (25 %) | [obs] |
| Referenced by nothing | 451 | 161,262 (11.9 %) | [obs] |

```mermaid
pie showData title Havok bytes by strongest evidence (strict graph)
    "Reached by calls and vtables (M)" : 666615
    "Reached only through data tables (H)" : 280739
    "Unreached at H" : 408547
```

**[inf]** The reading is "between a half and three quarters of the library works for the game". Havok is the library where removing
unreferenced functions would have saved the most. **[?]** Why they are still in the file is not known: unused virtual methods of used classes
are kept by their vtable, but the 451 functions that no vtable or instruction names point to how Havok was built (object granularity, no
function-level removal), and the file cannot say which. The first version of the dead-share figure (bound C of
`docs/12`: 592,493 bytes never referenced **from the game**) answers a different question and is kept in `docs/22` for continuity.

Two details sharpen the picture:
- **The vehicle kit is the largest self-contained dead module.** 14 `hkpVehicle*` classes, 88 functions, 21,131 bytes, one entry from outside
  (the type-info stub of `hkpVehicleRaycastWheelCollide`), no instance, no packfile data naming them (`check_havok_usage.py`). The cars are
  moved by the studio's own wheel rays and "arcade model" (chapter 6, §1).
- **Licence strings survive.** "Havok Physics evaluation key has expired or is invalid" and the Animation twin are in the file. The Animation
  one is used by `0x6a5ff0`, which no bound reaches; the Physics one by `0x6e29b0`, reached at M and not at L **[obs]**. What the check does at run
  time is not visible **[?]**.

## 4. Scaleform: linked as a whole, used as a whole

Chapter 10 describes the runtime. Measured on the refined zone (4,569 functions, 1,047,937 bytes): reached 7 / 70 / 94 % (strict) or 7 / 70 /
95 % (tails) of the functions, 34 functions (5,648 bytes, 0.5 %) referenced by nothing, 3 to 6 % of the bytes unreached at H **[obs]**. A
movie runtime is mostly virtual calls, so every class that is built brings its vtable and the reach at M is high. **[inf]** Scaleform is the
middleware the game uses most completely; the dead share is a rounding error compared with Havok.

What was *left out* at build time is as telling as what was linked. Scaleform was compiled **without zlib and without JPEG**: five messages
say so (`zlib is not linked - can't load zipped image data`, `libjpeg not included`, `Jpeg system is not installed`), all referenced from the
zone **[obs]**.

## 5. Quazal and zlib

Quazal core (NetZ) holds 3,031 functions (353,775 bytes), the Rendez-Vous clients 820 (101,086 bytes). Reached at M: 72 % of both, at H
88 to 90 % (strict). 12 functions are referenced by nothing **[obs]**. The studio network layer on top of Quazal (`cATVNetManager`,
`Net`, `LiveWrapper`) is a separate zone of 2,397 functions, 313,772 bytes.

**zlib 1.2.3** (copyright strings `deflate 1.2.3` and `inflate 1.2.3`, "1995-2005") is inside the Quazal zone. Its 43 functions are entered
from eight points, all in `ZLibCompression`, and the start-up string "Network: set ZLib as compression engine" is referenced by a Quazal function
(`0x5c30d0`) **[obs]**. So the compression engine of the network path is the one Quazal bundled **[inf]**; the game's own archives use
LZSS (chapter 2). **[inf]** The zone limits (two holes between Quazal functions) could be a function or two off.

The 18 `Net::RV` matchmaking classes, the competition code and two of the three server environments are not reached in the shipped
configuration (chapter 11); they sit in the studio layer, not in the Quazal zones.

## 6. FMOD and Bink: the interface is the import table

| DLL | Imported | Exported | Share | Called from |
|---|---|---|---|---|
| `fmodex.dll` | 66 | 693 | 9.5 % | studio code only |
| `fmod_event.dll` | 26 | 421 | 6.2 % | studio code only |
| `binkw32.dll` | 16 | 71 | 22.5 % | studio code only |

**[obs]** All 92 FMOD imports are reached at M once function tails are counted; in the strict graph four were not (`registerDSP`, `getUserData`,
`getBypass`, `reset`). The `EventSystem` API is called through the virtual table of the object the DLL returns, which no import count shows
(chapter 9, §2). FMOD memory and file callbacks are the studio's (chapter 12); the 3D positional sound is *not* FMOD's: no `set3DAttributes`,
no `Geometry`, no `Reverb` is imported (chapter 9, §8).

Bink is used as a plain video player: open, frame buffers, sound track, `BinkDoFrame`, `BinkNextFrame`, `BinkClose` **[obs]**. Nothing in the
file replaces it.

## 7. Direct3D, input and the system DLLs

| Interface | What the executable imports | What follows | Mark |
|---|---|---|---|
| Direct3D 9 | `Direct3DCreate9` (one import) | everything else through COM vtables of the objects it returns; an import count cannot size it | [obs] |
| D3DX 9.42 | 7 functions: three texture creators (2D, cube, volume), `D3DXCompileShader`, `D3DXCompileShaderFromFileA`, `D3DXLoadSurfaceFromMemory`, `D3DXCreateTextureFromFileExA` | **no matrix, vector, mesh, font or sprite function**: the engine does its own mathematics | [obs] |
| DirectInput 8 | `DirectInput8Create` | the pad and the keyboard are read through DirectInput | [obs] |
| XInput 1.3 | ordinal 3, `XInputSetState` | **vibration only**; `XInputGetState` is never imported | [obs] |
| WinMM | `timeGetTime` | used by the Quazal code and by Scaleform | [obs] |
| WinInet | `InternetGetConnectedState` | the connection probe of chapter 11 | [obs] |
| `ws2_32` | 36 | Quazal's `BerkeleySocket` (32 imports) and Havok's `hkBsdSocket` (20, the visual debugger) | [obs] |
| `kernel32` | 124 | the C runtime (80), studio code (63), Scaleform (28), Havok (27), Quazal (23), network layer (24); the counts overlap | [obs] |

All 330 imports are called by some instruction; 238 are reached by direct calls, 316 by calls and vtables, 328 by calls, vtables and tables.
The two exceptions at H are `HeapCreate` and `HeapDestroy`, called from the C runtime's start-up code, which the roots do not enter (the entry
point `0x118f150` is inside the protection stub) **[obs]**. The system DLLs' own exports are not read here, so a "linked of available" share exists for
FMOD and Bink only.

## 8. The C runtime, the STL and what cannot be separated

The C runtime is linked statically (no `msvcr*` import): 574 functions, 93,634 bytes, of which 363 carry a Ghidra function-ID name. It owns
the heap entry points (`malloc` over `HeapAlloc`, chapter 12, §1), thread-start wrappers (`_beginthreadex`) and the exception machinery. Reached
at M: 69 % strict, 88 % with tails; its 11 unreferenced functions are 1,238 bytes **[obs]**.

"Game and the rest" holds 17,224 functions and 3,749,530 bytes: the studio's code, STL instantiations and small libraries that no string or
RTTI delimits. The strict graph reaches 45 % of it at M and the tails
graph 67 %, which is the reference level for every other row: **a library whose reach is near that of the studio's own code is behaving like
code the studio wrote.**

12,445 SEH funclets (`Unwind@...`, 139,979 bytes) are compiler-generated clean-up stubs entered through exception tables. They are counted
apart because reachability by calls does not apply to them **[obs]**.

---

## 9. Replaced: where the studio wrote its own version

A middleware is *replaced* when the game links it but implements the same job itself, either by deriving from its classes (the studio
overrides the behaviour) or by never calling the part of the interface that does it.

| Middleware | The part it offers | What the game does instead | Where | Mark |
|---|---|---|---|---|
| Havok | vehicle kit (suspension, engine, steering) | studio wheel rays, a 5,496-byte vehicle update and an arcade model | chapter 6 | [obs] |
| Havok | collision filter, TOI manager, packfile reader, thread memory, undo-gravity action, phantoms, two constraint data (cone-and-twist, universal joint), break-off listener, memory watchdog, animation control | 14 studio `c*` classes derived from `hkp*` / `hk*` / `hka*` classes | chapter 5; `check_havok_usage.py` | [obs] |
| Scaleform | Direct3D 9 renderer (`GRendererD3D*`) | `AppGfx::cRenderer`, 33 virtual slots, derived from `GRenderer` | chapter 10, §2 | [obs] |
| Scaleform | allocator | `AppGfx::cDLAllocatorMapped`, a `GAllocator` over `VirtualAlloc` | chapters 10 and 12 | [obs] |
| Scaleform | zlib and JPEG decoding | not built in | §4 | [obs] |
| FMOD | 3D positions, Doppler, cone, distance filter | `Audio::Voice`: 32 2D and 64 3D voices, recomputed by the studio | chapter 9, §8 | [obs] imports, [inf] usage |
| FMOD | file system, memory | `AudioFilesystemFactory`, `cAudioAllocator` / `cAudioHeap` hooked through `setFileSystem` and `FMOD_Memory_Initialize` | chapters 9 and 12 | [obs] |
| FMOD | mixing logic | `DynamicMixer` (16 groups, 67 presets), 18 DSPs registered into FMOD's graph, a command queue on a dedicated audio thread | chapter 9 | [obs] |
| Quazal | transport compression | zlib selected explicitly at start-up | §5 | [obs] |
| Quazal | environments | three servers, one reachable | chapter 11 | [obs] |
| C runtime | heap | `Slag::cDerivedHeapInterface` over one 64 MiB `malloc` block; `operator new` is a four-step protocol | chapter 12, §1 | [obs] |
| D3DX | mathematics | the engine's own matrices and projections (no D3DX math import) | §7 | [obs] |
| DirectInput / XInput | the pad | DirectInput reads, XInput only vibrates | `docs/21` | [obs] |

**[inf]** The pattern is consistent: the studio keeps the middleware where it is a *service* (collision detection, the Flash VM, sockets,
the sound mixer's output) and replaces it where it is *policy* (how a car drives, how the interface is drawn, how memory is given out, how
sound is positioned). A port inherits that split: the services can be replaced by anything with the same interface; the policy is the studio's
code and must be reproduced.

## 10. Dead: linked, never used, or used only in a configuration that does not ship

| What | Why it counts as dead | Evidence | Mark |
|---|---|---|---|
| Havok vehicle kit | 14 classes, 21,131 bytes, never constructed | `check_havok_usage.py` | [obs] |
| 451 Havok functions | referenced by nothing, 161,262 bytes | this chapter | [obs] |
| Havok Animation (mostly) | linked; no `hka*` vtable of its own, one studio class (`cHavokPoseUserDataControl`) derives from `hkaDefaultAnimationControl`, 14 packfiles carry skeleton data; its licence function `0x6a5ff0` is reached by no bound. **Phase 2 qualifies "mostly unused"**: the 19 powerplay packfiles (`.hkpps`) hold 2,742 animated systems and 2,721 `hkaSplineSkeletalAnimation` clips (2,534 with data) that the game plays (§13) | `check_havok_usage.py`, `check_powerplays.py`, this chapter | [obs] |
| 15 of 17 Havok visual-debugger viewers | switches default to zero; the debugger is a tool | `check_havok_usage.py` | [obs] |
| `Net::RV` (18 classes), competition, two of three environments | a flag is never set in the shipped configuration | chapter 11 | [obs] flag, [inf] reach |
| Scaleform zlib and JPEG | absent by construction, with the messages that say so | §4 | [obs] |
| 34 Scaleform functions | referenced by nothing | this chapter | [obs] |
| FMOD patch-bay entries `PowerPlayAttack`, `UnSet_2`, the `LLAudio2::*_Update` profiling zones | no consumer | chapter 9, §8 | [obs] |
| Empty command handlers 7, 28, 31, 32, 33 | present in the table, empty in the PC build | chapter 9 | [obs] |

The studio's **own** dead code is much smaller than the middlewares': 0.4 % of its bytes are referenced by nothing, against 11.9 % for Havok.
**[?]** The cause of the difference is not measured: the studio's code may have been built with function-level removal and Havok's without, or the
studio simply wrote less code it never called.

> **Dig: a 2005 compressor in a 2010 game.** The `deflate` and `inflate` copyright strings end in 2005, five years before the link date
> (2010-05-05). *[ctx?]* The game's network path compresses with a library that was already the stable version when the project started.
> Proof: `check_middleware_usage.py` (strings and entry points), `check_dating.py` (link date).

---

## 11. What a port should take from this

- **Havok**: reimplement the reached functions (strict M or tails M is the scope; the 12 % referenced by nothing can be ignored, and the vehicle kit
  entirely). Everything the studio derived (§9) is the code to reproduce.
- **FMOD, Bink, input, D3DX**: the import tables are the interface; 92 + 16 + 7 + 3 functions in all. The audio mixer and the 3D positioning
  are the studio's and belong to the port, not to a replacement audio engine.
- **Scaleform**: reimplement the roughly 70 % that M reaches, or replace the runtime by anything exposing the 324 typed commands of chapter 10.
  The renderer is already the studio's.
- **Quazal**: the game needs sockets, sessions and the DDL objects; the matchmaking and the leaderboard classes are optional.
- **C runtime**: nothing; the port uses its own language runtime.

## 12. What is not known yet

- **[?]** A function export with true extents: every chunk of every function, and the unexported functions inside the 403,189 bytes. It would
  merge the strict graph and the tails graph into one.
- **[?]** A tighter H bound: the 32-word window after a data address is arbitrary.
- **[?]** The STL and any other third-party code inside "game and the rest"; no string or RTTI delimits it.
- **[?]** The zlib zone limits, and whether other small libraries (a hash, a generator) sit in the Quazal zone.
- **[?]** The exports of the Windows DLLs, so "imported of available" is known for FMOD and Bink only.
- **[?]** What the Havok evaluation-key check does at run time.
- **[?]** Why chapter 10 reads 66 % at M for its zone where this closure reads 70 %: restricting this closure to one vtable per class name
  gives 42 %, so that is not the cause.

## 13. What the port replaced (phase 2)

The reimplementation replaced each library by the smallest thing that honours the contract this chapter measured. Sources: chapters 9 to 12, [`docs/25`](../25-physics-crate.md), [`docs/28`](../28-audio-and-gfx-format-crates.md), [`docs/31`](../31-gfx-vm-crate.md), [`docs/42`](../42-audio.md), [`docs/46`](../46-powerplays.md).

| Library | In the original | In the port | Mark |
|---|---|---|---|
| Havok 5.5 Physics | 4,434 functions linked, a reached subset | `ss-physics`, a rigid-body world that replaces the subset the game uses, tables replayed from the executable; `hkx` reads the packfiles | [obs] |
| Havok Animation | spline clips in the powerplay packfiles | `ss-powerplay::spline` decodes the `hkaSplineSkeletalAnimation` blobs itself; every block of the 2,534 clips with data is consumed to its last byte | [obs] |
| FMOD | 92 imports, a thread, a command queue | `ss-audio` (mixer, positioning, event model, backend trait) with `cpal`/WASAPI natively and WebAudio in the browser; the banks are decoded by `ss-audio-formats` | [obs] |
| Scaleform GFx | linked whole, 324 typed commands | `ss-gfx-vm` (ActionScript 1/2 interpreter, 49 opcodes) and `ss-hud` (CPU rasteriser); it keeps the original's function names | [obs] |
| Bink 1 | 16 imports, frame buffers registered by the engine | `ss_gfx_formats::bink`: container and video of revisions `h` and `i`, equal to FFmpeg's YUV 4:2:0 on the 94 files (62 whole, 32 over the first 60 frames); no audio track | [obs] |
| Quazal | 414 classes | not replaced: stubs of the front-end screens (chapter 11 §10b) | [obs] |
| DirectInput | 45 default binding rows | `ss-pad` (`gilrs`) and `ss-engine::input` with the original binding table; settings screen with a learn mode | [obs] |

Two lessons for the method. First, the **import table is the interface** held (92 FMOD functions, 16 Bink): the port's replacement surface was designed from it and nothing in the playing code has contradicted it. Second, a bound on "reached" code
says what the *executable* calls, not what the *data* needs: Havok Animation looked nearly dead until the powerplay data was read, and the engine sound had no visible source until the grain files were found. Both corrections came from the archives, not from the disassembly.
Whether the linked Havok Animation functions or the studio's own code samples the spline clips in the original is not traced **[?]**.

## Checks that lock this chapter

[`specs/checks/check_middleware_usage.py`](../../specs/checks/check_middleware_usage.py): closure sizes and nesting in both graphs, the zone
arithmetic, the evidence for each zone limit, the per-zone table, the pie, the import table, exports and importers, the Havok licence functions,
the double counting of the first pie, the false positive of the plain scan. Per-library checks it relies on: `check_havok_usage.py`,
`check_interface.py`, `check_network.py`, `check_audio.py`, `check_memory.py`, `check_dating.py`.

See `docs/mistakes.md` (entries for the supervisor to log): the first pie counted 283,778 bytes twice; the Scaleform zone of chapter 10 was
2,057 functions too wide; a plain byte scan listed an FMOD thunk address inside a Havok x87 sequence; "no caller" was concluded from function
sizes the export had cut (`registerDSP`, `ws2_32`, six `kernel32` imports).
