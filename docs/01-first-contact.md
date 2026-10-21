# 01 — First contact: what a 2010 PC executable tells you before you read a line of it

**The brief.** Port Split/Second (2010, Black Rock) to Rust on Windows, with recent Xbox controllers, high resolutions and, eventually, a level editor. A DLL proxy would have been enough for controllers and resolution; the user chose to rebuild the engine instead. That choice sets the question of this note: with no source code, a protected executable and 6.9 GB of data, **where do you start, and what do you already know on the first afternoon?**

> Provenance: written by Claude under human direction. Tags: **[obs]** measured (a check is named), **[inf]** inferred, **[?]** unknown, **[ctx]** general historical knowledge, never measured here (**[ctx?]** when uncertain). Period facts are collected in [`review/digs.md`](review/digs.md); the full reading of the file is [chapter 1](review/01-overview.md).

## 1. The material and the rules of the game

| | |
|---|---|
| The executable | `SplitSecond.exe`, PE32 x86, 14,004,224 bytes, six sections (`.text`, `.rdata`, `.data`, `.tls`, `.rsrc`, `.secu`) **[obs]** |
| The data | 6.9 GB in the installation; **42** `.ark` archives of 4.30 GiB (9 of them at the top of `data/`), FMOD audio (`.fsb`, `.fev`), Bink videos, third-party DLLs **[obs]** (`check_chapter2.py`) |
| The tools (first contact) | `objdump -x`, `strings`, `xxd`: nothing exotic |
| The rule | read the file on disk; do not remove the protection, do not dump the running process ([05](05-securom-and-limits.md)) |

The constraints are part of the result. Everything below comes from a static reading of one file, so each finding says how far it can be trusted.

## 2. When, and with what, was it built

| Fact | Value | Mark |
|---|---|---|
| Link time | **2010-05-05 09:37:42 UTC** | **[obs]** |
| Linker | **Visual Studio 2005** (MSVC 8.0) | **[obs]** |
| A unit stamped with a build identifier | `Apr 30 2010`, `RELEASE` configuration | **[obs]** |
| C runtime | **statically linked**, no `msvcr*.dll` import | **[obs]** |
| Compression library | **zlib 1.2.3** | **[obs]** |
| Havok | all 193 data files are **5.5.0** ([16](16-havok-packfiles.md)) | **[obs]** |
| Main thread | **5 MB** of stack reserved, 1 MB of heap | **[obs]** |

All from `check_dating.py` and the PE header.

**[ctx?]** Visual Studio 2005 came out in November 2005; Visual Studio 2008 had been available for two years and Visual Studio 2010 was released a few weeks before this link. The game shipped on a toolchain already about five years old. **[inf]** That is what a long production looks like from the outside: the build chain was frozen early, the engine's libraries (zlib 1.2.3, Havok 5.5) with it, and the C runtime is baked into the file instead of being a system component. For a port, the consequence is practical: the binary is self-contained, nothing in it can be updated, and every behaviour we need to reproduce is in this one file.

## 3. A PC build of a console-generation game

Three measurements say what the PC version is.

- **One codebase, three platforms.** Voice-over data exists per platform (`VoiceOverPS3`, `VoiceOverXenon`, 259 occurrences) and the PC branch has its own `TEXT_WIN32_*` labels **[obs]**. **[inf]** The PC build is a branch of a console-first codebase, not a design of its own.
- **One shader generation.** The data archives carry **1,271** `.cxf` shader containers (1,280 by magic, [17](17-irds-r0108-formats.md)), Direct3D 9 programs, all Shader Model 3 (`vs_3_0`, `ps_3_0`), none of Shader Model 2 **[obs]** (`check_cxf_links.py`). **[ctx]** Shader Model 3 was the common target of the PlayStation 3, the Xbox 360 and Direct3D 9 graphics cards of the time. **[inf]** One shader level for every target: there is no Shader Model 2 fallback for older PC cards.
- **Third-party stack.** Strings and imports name Havok 5.5 (physics), Scaleform (Flash interface), FMOD (audio), Bink (video) and Quazal (online), plus Winsock and WinInet **[obs]**. How much of `.text` each of these libraries accounts for, and how much is the studio's own code, is measured in [chapter 14](review/14-middleware.md).

## 4. The first wrong turn: XInput

The import table lists `d3d9`, `DINPUT8` and `XINPUT1_3`. **First reading (corrected just below)**: the game already speaks XInput, so recent Xbox controllers would be the easy part of the port.

**Corrected.** XInput is a single imported function (`XInputSetState`, ordinal 3), used for vibration only; the gamepad itself is read through **DirectInput 8** **[obs]** (`check_input.py`, [`21`](21-decision-registry.md) C6). The lesson is about method: an import says a library is linked, not what it is used for. **[ctx?]** XInput was designed around the Xbox 360 pad, while DirectInput exposes its triggers on a single axis, so "supporting a modern controller" means reproducing the game's own thresholds and mapping, not adding a library.

## 5. The wrapper

The entry point is not in `.text`: it lies in `.secu`, a section added by the protection, which makes this a **SecuROM**-wrapped executable **[obs]**. Two companion DLLs (`paul.dll`, `rld.dll`) carry the online-activation messages **[obs]** ([05](05-securom-and-limits.md)).

Two measurements decide what is possible. The entropy of `.text` on disk is about 6.4 to 6.6 bits per byte, which is ordinary compiled x86, not encrypted code **[obs]**: the file can be analysed statically as it is. And the files' dates tell when the wrapper was applied: the link is on 5 May, the final executable is dated 19 May **[obs]**, so the two weeks in between most likely correspond to the protection being added **[inf]**. **[ctx?]** A retail PC release of that year commonly went through a publisher-side wrapper applied to the finished binary, which fits.

## 6. Where to start

The `.ark` container is unavoidable whatever the scenario: a port needs the game's data, a level editor needs to read and write it, an extraction needs to unpack it. All three begin with the format of those 42 archives ([02](02-ark-format.md), then [chapter 2](review/02-data-and-archives.md)). That is why the analysis starts there and not at the code.

## What this note settled

| Question | Answer | Mark |
|---|---|---|
| When and with what was it built? | linked 2010-05-05, Visual Studio 2005, static C runtime, `RELEASE` | **[obs]** |
| Is it a native PC design? | no: a console-generation codebase with a PC branch (Shader Model 3 only, per-platform data) | **[inf]** |
| Does the game already speak XInput? | no: DirectInput 8; XInput only for vibration | **[obs]** |
| Can the code be read without running it? | yes: `.text` is not encrypted | **[obs]** |
| Where does the analysis start? | the `.ark` container | decision |

**What is not known yet.** The exact moment the protection was applied (two weeks is an inference, not a measurement); what the online components did when the servers were alive ([chapter 11](review/11-network.md)); why the toolchain was not updated, which the file cannot tell.
