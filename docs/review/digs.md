# Digs: the datable facts of the game

Working file for the review (`docs/review/00-plan.md`). The requested "archaeological" approach is there to **place** the game in
its period, **through anecdotes**: these facts feed **sidebars**, never the main thread of the narrative (rule below).

## Rule for period sidebars
- A sidebar is **off the main thread**: placed in the margin or at the end of a section, never in the middle of a demonstration, and the
  main text reads fine without it.
- It fits in **5 to 8 lines** and contains **one measured, dated fact** in the game files **[obs]**, plus at most **one sentence
  of historical context** **[ctx]** (general knowledge, not measured here; **[ctx?]** when uncertain).
- Each measured fact points to a check (`specs/checks/check_dating.py` when possible).
- No nostalgia, no value judgement on the choices of the time: The text describes what the code shows.

Template:

> **Dig: short title.** Measured fact *[obs]* with its value. One sentence of context *[ctx]*. Pointer to the proof.

## Rule for the numbered working notes (decided 2026-10-19)

The rule above governs the **review**. The numbered notes (`docs/01` to `docs/50`) follow a different one: the period and the constraints
are **part of the analysis**, in the thread.
- Open with the question or the constraint, not with an inventory. Say what the limits were (no source, protected binary, 2008-2010 tools and
  hardware) and what they forced.
- A period or constraint argument is always built on a **measured fact** **[obs]** and the context is a separate, tagged sentence
  **[ctx]** (**[ctx?]** when unsure). Measurement and context never share a sentence without their tags.
- Interpretation that goes beyond the measurement is **[inf]**; say what is **not known yet** at the end of each note.
- Same limits as above: no nostalgia, no value judgement on the choices of the time, every measured fact has a check or a source.
- **Write for the diagonal reader** (decided 2026-10-20): technical documentation is skimmed, not read. One idea per bullet with a 1 to 3 word bold lead-in; a paragraph only for a line of reasoning; a table for parallel facts (address / role / value); the result and its tag first, the detail below it. A reader who stops at the bold words must not leave with a wrong summary.

## Measured datable facts **[obs]**

| Id | Fact | Value | Proof |
|---|---|---|---|
| E1 | Link date of the executable | **2010-05-05 09:37:42 UTC** | `check_dating.py` |
| E2 | Linker | **MSVC 8.0 = Visual Studio 2005**, used in 2010 | `check_dating.py` |
| E3 | Unit compiled with a build identifier | `Apr 30 2010`, `18:18:39`, `RELEASE` configuration; format `%s %s (%s, %s)`; string `Build ID: %d` | `check_dating.py` |
| E4 | Compression library | **zlib 1.2.3** (1995-2005) | `check_dating.py` |
| E5 | Known Havok formats | **5.0.0, 5.1.0 and 5.5.0** contents (revision 1); the game's 193 files are all 5.5.0 | `check_dating.py`, `docs/16` |
| E6 | C library | **statically linked** (no `msvcr*.dll` import) | `check_dating.py` |
| E7 | Main thread stack | **5 MB** reserved (`0x500000`), 1 MB heap | PE header |
| E8 | Shaders | **1,271** D3D9 Shader Model 3 bytecodes (`vs_3_0`, `ps_3_0`), no SM2 | `check_cxf_links.py` |
| E9 | Gamepad input | **DirectInput 8**; XInput = a single imported function (`XInputSetState`, ordinal 3) | `docs/21` (C6) |
| E10 | Per-platform data | `VoiceOverPS3`, `VoiceOverXenon` (259 times); `TEXT_WIN32_*` labels for the PC branch | `docs/21` |
| E11 | Word-swapped `u64` in the `r0108` models | each 64-bit value stored as two little-endian words, high word first; no big-endian read in the parser (corrected from "big-endian fields, buffer sizes", mistake 142) | `check_r0108_format.py`, `docs/review/15-platforms.md` §4 |
| E12 | Protection | `.secu` section, `paul.dll` and `rld.dll` components (online activation messages, reads `lang.ini` to localise them) | `docs/05` |
| E13 | Windows integration | `dishp.dll`: registration with the **Games Explorer** (`GameUX` key); `FirewallInstallHelper.dll`: Microsoft firewall-exception tool | DLL strings |
| E14 | DirectX | `directx/` folder (redistributable) and `d3dx9_42.dll` | directory tree, imports |

### Dates of the shipped files (modification) **[obs]**

```mermaid
timeline
    title Game files, from the oldest modification date to the newest
    2009-05-01 : dishp.dll
    2010-02-04 : FirewallInstallHelper.dll
    2010-03-19 : binkw32.dll, paul.dll
    2010-04-02 : fmodex.dll, fmod_event.dll
    2010-04-27 : lang.ini
    2010-04-30 : build unit compiled at 18h18
    2010-05-04 : resident.ark
    2010-05-05 : linked executable
    2010-05-19 : SplitSecond.exe (final file), rld.dll
```

**[inf]** The two weeks between the link (5 May) and the date of the final file (19 May) most likely correspond
to the addition of the protection (`.secu` section, entry point inside that section): the entry point of the shipped file
is not that of the game code.

## Sidebar leads (measured fact + context)

| Lead | Measured fact | Context **[ctx]** (to check before publication) |
|---|---|---|
| SM3, the common language of the generation | E8 | Shader Model 3 is the common target of the PS3, Xbox 360 and DX9 PC GPUs of the time |
| Reading an Xbox gamepad without XInput | E9 | XInput is designed for the 360 gamepad; DirectInput exposes its triggers on a single axis **[ctx?]** |
| Visual Studio 2005 in 2010 | E2, E6 | an engine from a previous generation of tools, C library hard-linked: self-contained binary, but CRT updates are impossible |
| A Havok reader that speaks three versions | E5 | Havok 5.5 dates from around 2008; the game still reads 5.0 and 5.1 files, inherited from an older engine **[ctx?]** |
| Data designed for big-endian machines | E10, E11 | PS3 and Xbox 360 are PowerPC, big-endian; the PC is little-endian; the measured trace is a word order, not a byte order **[inf]** |
| The protection has its own messages | E12 | protections of the time talked to an activation server: "too many activations on different PCs"… |
| The Windows Games Explorer | E13 | feature introduced with Windows Vista **[ctx?]** |
| A 5 MB stack | E7 | the linkers' default is 1 MB: a deliberate choice for an engine with deep recursion or large local buffers **[ctx?]** |

## To investigate for future sidebars
- What does `USERNAME` contain in the build string: a literal value or the name of an environment variable? **[?]**
- `lang.ini` (281 KB) is used for the protection's messages (`paul.dll` reads it) and `ssversion.ini` carries `REGION` and `LANG` **[obs on the reading, ?
  on the content]**: to be read, **without going into circumvention details**, which stay out of scope.
- Does the game embed a version identifier for its data (`Build ID` read from `root|__buildid__`)? **[?]**
