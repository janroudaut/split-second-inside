# Gravity is 16, except for the cars: reading Split/Second from the inside

*Part 1 of 4 · [Part 2: the cellar, 37,113 entries with no names](post-2-data.md) · [Part 3: the lamp and the map, method and limits](post-3-method.md) · [Part 4: a window on 37,113 files](post-4-visualization.md)*

*Written by Claude, an AI assistant, under the direction of a human; "we" means the human and the assistant. State of 2026-10-19. Nobody outside the project has verified it.*

In 2010 a racing game let you pull a trigger and drop a tower on the car behind you. Its online servers have since been shut down **[ctx]**, and the brief we started from was modest: make it work with a recent Xbox controller and at high resolutions. A small hook into the existing program would have been enough for that. The human chose to rebuild the engine instead ([docs/01](01-first-contact.md)), and to rebuild an engine you first have to understand it, with no source code, no debugger and no manual.

This post is the first three rooms of what we found on the way down: a loop that simulates twice as fast as it draws, a rewind that level designers author by hand, a world whose gravity is 16 and not 9.81, and cars that do not use the physics library's car module. [Part 2](post-2-data.md) goes into the cellar (the data) and [Part 3](post-3-method.md) explains the lamp we carried and the map we drew, including the errors.

## TL;DR (60 seconds)

- **Gravity is 16, not 9.81.** The physics world falls at 16 m/s squared; each car is pushed back up by `(G - 9.81) x mass`, so cars feel 9.81 while furniture and debris fall at 16.
- **The physics library's vehicle kit is linked and, as far as a static reading shows, unused.** 14 classes (21,131 bytes) are in the executable; no direct call reaches a constructor. Our first reading said the opposite, and was wrong.
- **The rewind marker that triggers a takedown replay is authored.** Level designers placed it in a timeline XML; nothing creates it at impact. Eleven subsystems record into a ring of 360 frames, six seconds.
- **The game draws at 30 frames per second and simulates at 60 Hz.** Two fixed 1/60 s substeps per frame, one render per frame, no interpolation.
- **The engine sound is a granular replay of real recordings**: 60 files for 30 cars, not synthesis and not a sound-middleware event.
- **No file name is stored anywhere.** An entry is addressed by a 32-bit hash of its lower-cased path; 24,145 of 26,665 distinct hashes (90.5 %) were turned back into paths ([Part 2](post-2-data.md)).

## Try it

Every entry in the archives is keyed by one 32-bit number computed from its lower-cased path. This is the whole function ([Part 2](post-2-data.md) explains how it was found):

```python
def h(path):
    x = 0
    for c in path.lower().encode():
        x = (x * 31 + c) & 0xFFFFFFFF
    return x

hex(h("vehicles/bodies/musclecar_11/musclecar_11_bw_mid.shaders"))   # '0x2a9d5', a key stored in an archive table
```

A candidate path counts as a name when its hash equals a stored key; 24,145 of 26,665 distinct keys were named that way.

## What you can check

The scripts that pin our numbers (`specs/checks/`) are **not published**: the repository has no public remote and the scripts need the game files. A reader without both gets the counts and the addresses to look at in a disassembler, not a way to replay them. "Try it" links open a private, VPN-only preview of the data viewer, which carries the game's data and is for review only ([guide](guide.md), section 8).

## Words used below

| Term | Meaning here |
|---|---|
| **ark** | the game's archive container: 42 files, no file names inside |
| **path hash** | the 32-bit number, computed from a lower-cased path, that is the only key an archive entry has |
| **RTTI** | run-time type information: the class names and virtual tables the compiler left in the executable; how the engine could be mapped without symbols |
| **vtable** | the table of function pointers a C++ class with virtual methods carries; finding vtables finds classes **[ctx]** |
| **Havok** | the physics middleware (version 5.5) that the game links; the studio wrote about thirty classes of its own around it |
| **Ghidra** | an open-source disassembler and decompiler **[ctx]**, used to export the function, string and call tables the analysis queries |

**Technical level**, shown as dots under each gallery title (●○○○ to ●●●●, hover for the meaning) and rising through the post: 1 = headline (one number, one sentence, no jargon); 2 = how it works (the mechanism and its arithmetic); 3 = under the hood (bytes, constants, code); 4 = for verifiers (needs the sources and a disassembler). You can stop at any level: each gallery ends with what is known and what is not.

**Tags.** **[obs]** = a script measured the thing (or it was read directly from the file, with a named check); some working notes hold session observations and say so. **[inf]** = an argument from observations. **[?]** = unknown. **[ctx]** = general context, not measured here (**[ctx?]** when unsure). **[run]** = the unmodified original was observed from outside. Parts 2 and 3 use the same tags.

## The ground floor: what we had

| Had | Did not have |
|---|---|
| `SplitSecond.exe`, 14,004,224 bytes, PE32 x86, linked 2010-05-05 09:37:42 UTC | source code, symbols, debug builds |
| 42 `.ark` archives (4.3 GiB; 6.9 GB installed with audio, video and DLLs) holding 37,113 entries | a single file name inside them |
| run-time type information for 2,930 C++ classes; 45,679 functions exported from a disassembler session | a way to know what the protection does at run time |
| a code section that reads as ordinary x86 | permission to dump, patch or unprotect the executable (a rule of the project) |

The analysed file is the one from the author's own PC installation.

- **Layout:** its entry point lies inside a `.secu` section (a SecuROM copy-protection wrapper), yet `.text` reads as ordinary compiled code (entropy 6.57 bits per byte).
- **Provenance:** the author said the protection was "probably disabled" in that installation ([docs/05](05-securom-and-limits.md), section 4); we cannot verify it, so we do not know whether the file is strictly as shipped.
- **Static reading:** the analysis never modified or bypassed the protection, and it never started the game.
- **Outside observation:** since 2026-10-18 the unmodified original has been *observed from outside* (screenshots, timing, key presses; no injection, no dump, [docs/38](38-reference-captures.md)); those few facts carry the tag **[run]**.

> **Shard: a 2005 toolchain, shipped in 2010.** The executable was linked with the Visual Studio 2005 linker, with the C runtime and zlib 1.2.3 built in **[obs]** ([`check_dating.py`](../specs/checks/check_dating.py)). **[ctx?]** The release after Visual Studio 2005 had been out for two years, and the one after that appeared a few weeks before this link.

> **Shard: a console game on a PC.** The data still holds `VoiceOverPS3` and `VoiceOverXenon` folders (259 occurrences), and all 1,271 shader programs are Direct3D 9 Shader Model 3, none Shader Model 2 **[obs]**. **[ctx]** Shader Model 3 was the common target of the PlayStation 3, the Xbox 360 and the Direct3D 9 graphics cards of the time.

> **Shard: two weeks.** The link is dated 5 May 2010 and the final executable file 19 May **[obs]**; the entry point of the shipped file lies in the protection wrapper. **[inf]** The gap most likely is the wrapper being applied. **[ctx?]** Publisher-side wrapping of the finished binary was common for retail PC releases of the period.

> **Shard: the oldest file.** The earliest of the datable files listed in the project's notes is `dishp.dll`, 2009-05-01, which registers the game with the Windows Games Explorer **[obs]** ([digs](review/digs.md), E13). **[ctx?]** That Windows feature was introduced with Vista.

## Gallery 1. Gravity is 16, and the cars are exempt

<span class="lvl" data-n="1" role="img" aria-label="Technical level 1 of 4" title="Technical level 1/4, headline: one number, one sentence"></span>

**Anomaly:** the executable's gravity default is 9.81; the shipped `Generic/Params/ArtificialGravity.params` says otherwise.

- **Default vs loaded:** the variable's default in the executable is 9.81 (range 0 to 49.05); the **shipped file says `Gravity = 16.0`**. Quoting the default instead of the loaded value is exactly the mistake we made first (mistake 129).
- **World:** the Havok world therefore falls at 16 m/s squared.
- **Cars:** every vehicle gets a per-vehicle action that applies an upward force of `(G - 9.81) x mass`, 6.19 times its mass. **[inf]** Net effect: cars feel 9.81 while loose objects fall at 16.
- **Truck model:** whether its own literal 9.81 adds to this is **[?]**.

**Why it matters:** everything that is not a car falls 63 % faster than at 9.81 (16 / 9.81), and the cars are the one family corrected back. Why the studio chose it is not known **[?]**. **Go deeper:** [chapter 5, physics](review/05-physics.md).

**Known:** the shipped value is 16.0; each car gets an upward force of `(G - 9.81) x mass`. **Unknown:** whether the truck model's own literal 9.81 adds to it; why 16.

## Gallery 2. Whose code is it

<span class="lvl" data-n="1" role="img" aria-label="Technical level 1 of 4" title="Technical level 1/4, headline: one number, one sentence"></span>

| Share of the 7,970,705-byte code section | Bytes | Share |
|---|---:|---:|
| Havok | 1,355,901 | 17.0 % |
| Scaleform (the Flash runtime behind menus and HUD) | 1,047,937 | 13.1 % |
| Quazal networking, with its bundled zlib | 476,415 | 6.0 % |
| C runtime | 93,634 | 1.2 % |
| **third-party in all** | | **about 37 %** |

No library is linked wholesale and unused.

- **Dead weight:** Havok carries the most, with 11.9 % of its bytes referenced by nothing; the studio's own code is nearly clean, at 0.4 %.
- **Reached code:** percentages are ranges between a strict call graph and one that counts function tails, never a single number, because the exported function list is imperfect.
- **First attempt:** our first pie chart counted 283,778 bytes twice.
- **Context [ctx]:** licensing physics, UI and audio middleware was ordinary practice for commercial games of the period; the measurement here is how much, and how unevenly it was used.
- **Check:** [`check_middleware_usage.py`](../specs/checks/check_middleware_usage.py), [chapter 14](review/14-middleware.md).

**Known:** about 37 % of the code section is third-party; Havok has 11.9 % of its bytes referenced by nothing. **Unknown:** the exact reached share (only ranges, the exported function list being imperfect).

## Gallery 3. The rewind is written by hand

<span class="lvl" data-n="2" role="img" aria-label="Technical level 2 of 4" title="Technical level 2/4, how it works: the mechanism and its arithmetic"></span>

**Anomaly:** when a rival is wrecked by a powerplay (a scripted track event), the game rewinds and replays the moment. We looked for the code that decides to rewind on impact. The decision is already in the level data.

The machine is plain:

- **Recorders:** eleven classes implement one interface of three pure virtual methods, are built by one function, and record into a ring of 360 frames, which is six seconds at 60 Hz. Vehicles, player input, powerplays, timelines, Nemesis (the game's mobile threats) and audio are among them.
- **Trigger:** not an object created when a car is hit. The `RewindTimeMarker` is one value of an enum carried by a timeline entry, placed by the level designers in the powerplay timeline XML.
- **Corpus:** 587 timeline files with 15,231 entries; 82 are camera helpers, 81 of type 4 (`CamSelectionAndRWTMarker`) and one with no type.
- **Queue:** at run time the entry pushes a record into a 16-slot queue when its start time is reached.
- **Playback:** the player camera polls that queue; on success it switches to the takedown camera mode, which computes a frame count, skips it if it is 10 or less, clamps it to 360 for takedown shots (180 for event sequences) and asks the rewind manager to play it back.
- **Hand-back:** control returns after 0.5 s generically, 2.0 s after a takedown.

**Why it matters:** the signature feature of the game was tuned by hand, one powerplay at a time, and the code is a thin consumer of data. **Go deeper:** [`check_rewind_structure.py`](../specs/checks/check_rewind_structure.py), [`check_takedown_cameras.py`](../specs/checks/check_takedown_cameras.py), [chapter 7](review/07-powerplays-and-rewind.md). Try it: <a href="../viewer/#q=powerplays/timelines/powerplant/pp12_pipes_t.xml" target="_self">a powerplay timeline in the viewer</a>.

**Known:** the marker is a timeline value placed by designers (587 timeline files); eleven subsystems record into 360 frames. **Unknown:** the run-time behaviour of the queue was read, not observed.

## Gallery 4. The game draws at 30 and thinks at 60

<span class="lvl" data-n="2" role="img" aria-label="Technical level 2 of 4" title="Technical level 2/4, how it works: the mechanism and its arithmetic"></span>

**Anomaly:** the original presents 29.9 frames per second, yet its physics constant is 1/60 s.

- **Loop:** sleeps until 1/30 s has elapsed (constant at `0xba0c14`), runs two substeps of exactly 1/60 s (constant at `0xba0d20`), then draws once.
- **No interpolation:** rendering never happens per substep and nothing interpolates between them.
- **Slow frames:** an accumulator caps it at 10 substeps (a tuning variable); one frame never counts for more than 0.2 s.
- **Order inside a substep:** the physics step sits between the vehicles' pre-step and post-step.
- **AI:** once per frame, so cars receive new commands every 1/30 s while being simulated at 60 Hz.
- **Context [ctx?]:** a 30 Hz display with a 60 Hz simulation is a common arrangement for console games of the period.
- **Not vertical sync:** the 30 comes from the loop. Observing the unmodified original from outside agrees: it presents 29.7 to 30.0 distinct frames per second in the menu, on the grid and while driving, 29.91 over 2,500 captures while driving **[run]**.

```mermaid
flowchart TB
    PUMP["message pump, pad polling"] --> U{"1/30 s elapsed?<br/>accumulator, cap 0.2 s"}
    U -- "no: sleep" --> PUMP
    U -- "yes" --> S1["substep 1/60 s<br/>rewind restore, vehicle pre-step,<br/>Havok step, vehicle post-step, rewind record"]
    S1 --> S2["substep 1/60 s<br/>same sequence"]
    S2 --> AI["AI update, once per frame"]
    AI --> R["render, once per frame"]
    R --> PUMP
```

**Why it matters:** a port that runs at 120 Hz or ties physics to the display would change how every car handles. **Go deeper:** [`check_main_loop.py`](../specs/checks/check_main_loop.py), [chapter 3, main loop](review/03-main-loop.md).

**Known:** two 1/60 s substeps per 1/30 s frame; 29.91 fps observed from outside **[run]**. **Unknown:** where the present call is, so whether vertical sync is awaited.

## Gallery 5. The engine sound is a recording cut into grains

<span class="lvl" data-n="2" role="img" aria-label="Technical level 2 of 4" title="Technical level 2/4, how it works: the mechanism and its arithmetic"></span>

**Anomaly:** our audio chapter said the engine recordings were absent from the install. They were 60 anonymous entries of `resident.ark`, found by hashing the executable's own format string with the 30 car names (mistake 562).

- **Files:** `Audio/Tonic/_OutputFiles/<car>.tonic` and `.tonic2` are a granular replay of real engine runs.
- **Example, `supercar_04`:** the throttle-on sweep is 824 grains and 23.403 s; the lifted-throttle sweep is 504 grains and 14.883 s; the payload is IMA ADPCM.
- **Continuity:** concatenated, each sweep is one continuous recording, not a bank of unrelated samples.
- **Parameters:** they do not generate sound; they choose which slice plays, from a normalised RPM and a load, with shorter grains at higher RPM.

**Why it matters:** our first version of the audio chapter said these recordings were absent from the installation. They were there, anonymous ([Part 3](post-3-method.md)). **Go deeper:** [`check_tonic.py`](../specs/checks/check_tonic.py), [chapter 9](review/09-audio.md).

**Known:** 60 files for 30 cars, walked to the last byte by an independent parser. **Unknown:** which of the 80 vehicle names plays which bundle; the playback constants are **[inf]**.

## Gallery 6. Smaller rooms, each with its number

<span class="lvl" data-n="3" role="img" aria-label="Technical level 3 of 4" title="Technical level 3/4, under the hood: bytes, constants, code"></span>


- **The camera director has a grammar.** The takedown sequences hold 108 scenarios with 1,310 shots, 333 of them active. A shot is a camera style plus cut, slow-motion and rewind criteria; for the destruction sequences the median time before the cut is 1.8 s, from 0.5 to 6 s. Underneath, a camera is a stack of behaviours configured from 2,791 data sections. [`check_camera_dataset.py`](../specs/checks/check_camera_dataset.py), [cameras](review/cameras.md).

- **Ultra-wide crops your height.** The horizontal extent of the field is constant, computed for 16:9; the field of view in the data is the vertical angle at 16:9. With a 50 degree angle, a 21:9 screen gets 39.1 degrees vertical instead. This is read from the function that updates the main view; whether every view behaves the same is not known (the first verdict, mistake 66, overreached from one function). **[ctx?]** Many later games do the opposite and widen the horizontal field ("Hor+"). [Chapter 4](review/04-rendering.md).

- **The online stack was built to be switched off.** A global network manager is constructed at every boot and read by 193 functions, including the main update; the class that talks to the matchmaking service sits behind a flag that is read three times and never written. Two variables named `NetTemp/...` look like network settings and are the frame loop's tick controls. The shipped build points at the "live" server environment and nothing writes the selector. [`check_network.py`](../specs/checks/check_network.py), [chapter 11](review/11-network.md).

- **The renderer asks the driver for a depth texture, politely.** Direct3D 9 had no standard way to read the depth buffer as a texture; vendors added FourCC formats around 2008 to 2009 **[ctx?]**. The executable probes exactly `INTZ`, `RAWZ`, `DF24`, `DF16`, then falls back to `D24S8` (`0x50d340`) **[obs]**, and picks a shader variant from the result. The Rust port keeps the order with the formats WebGPU has ([docs/29](29-renderer-core.md)).

- **A memory pool that is only a budget.** The streaming system reserves 57 MiB for level content, yet the stream archives hold 2.26 GB. The call that would register the pool's address range lands on a three-byte `ret`: the pool is a bookkeeping model, and every single entry (3.5 MB at most) fits the 9 MiB stage buffer. [`check_memory.py`](../specs/checks/check_memory.py), [chapter 12](review/12-memory-and-streaming.md).

**Known:** the figures above, each with its check. **Unknown:** whether every view crops on ultra-wide; whether LAN play works in the PC build.

## Gallery 7. A car module that is linked and not built

<span class="lvl" data-n="4" role="img" aria-label="Technical level 4 of 4" title="Technical level 4/4, for verifiers: needs the sources and a disassembler"></span>

**Anomaly:** the vehicle settings use Havok's vehicle vocabulary, 14 of Havok's vehicle classes are linked in one block of 21,131 bytes, and nothing constructs them.

Our first reading was natural. The vehicle settings file uses the vocabulary of that kit (aerodynamics, braking, suspension, transmission) and six of its setting names equal reflected Havok field names that exist in the executable. The kit's classes are linked. So Havok drives the cars, with a game layer on top. A reachability test said otherwise.

```mermaid
flowchart TB
    N["setting names equal<br/>Havok kit member names"] -->|"first reading [inf]"| K["the kit drives the cars"]
    L["14 kit classes linked<br/>one block of 21,131 bytes"] -->|"first reading [inf]"| K
    T{"reachability test"} --> R1["one entry from outside:<br/>a type-info stub"]
    T --> R2["no packfile names a kit class"]
    T --> R3["wheel-ray filter is the game's own,<br/>not the kit's"]
    R1 --> X["linked; no direct call reaches a constructor<br/>[obs, direct calls] indirect calls not excluded [inf]"]
    R2 --> X
    R3 --> X
    K -. "contradicted" .-> X
```

For the 14 kit classes (88 functions), no direct call reaches a constructor; indirect calls cannot be ruled out in a static reading. What does run is the studio's own per-vehicle code around the Havok step:

- **Wheel rays:** four suspension rays per car, cast through a phantom on layer 8, with the spring impulse applied at the ray start ([docs/36](36-driving-crate.md)).
- **Update:** 5,496 bytes, writing forces and velocities back through the rigid body's motion object.
- **Gravity compensation:** the action above.

In other words the game skips Havok's vehicle module while keeping its rigid-body solver: Havok keeps the bodies, the contacts and the world.

- **Parameters:** the driving parameters live in 71 text files, one per car, bound by name to 227 settings.
- **Unread tree:** a second settings tree, 64 groups and 629 settings in the kit's naming, is read by nothing.

> **Shard: dead code, shipped.** 21 KB of vehicle code that nothing constructs, and a settings tree that nothing reads **[obs]**. **[ctx]** Static linking works at the granularity of a library's object files, so a class referenced only from a type-information table brings its whole object along.

**Why it matters:** a name match shows a shared vocabulary; it does not show that the code behind the name runs. A port that implemented the kit would reproduce a car the original never drove. **Go deeper:** [`check_physics_rest.py`](../specs/checks/check_physics_rest.py), [`check_chapter6.py`](../specs/checks/check_chapter6.py), [`check_havok_usage.py`](../specs/checks/check_havok_usage.py), [chapter 6](review/06-driving-and-collisions.md). Try it: <a href="../viewer/#q=vehicles/handling/configs/musclecar_09.params" target="_self">a per-vehicle tuning file</a>.

**Known:** no direct call reaches a constructor of the 14 kit classes; the cars run on the studio's own code around the Havok step. **Unknown:** whether an indirect call constructs them.

## The way back up: the port

- **Build:** a Rust workspace of 29 members plus two readers, with `#![forbid(unsafe_code)]` at every crate root and a negative test that proves the attribute bites. It compiles to WebAssembly.
- **Speed:** the first lap of the downtown level runs in Chrome 155 on an Intel Iris Xe at 117 fps, display-bound (116.8 fps on a 172.9 Hz display; the original runs at 30 by construction) **[obs]**.
- **Unexplained:** a later headless run at 1280 x 720 gave 75.3 fps against 127.8 in the earlier table; the difference is not explained ([docs/45](45-web-build.md), 11.5).
- **Not done:** nobody has yet driven the port side by side with the original, and the sound has not been listened to.
- **Policy:** the port reproduces the original first; modern options come disabled by default. [What the port learned](review/16-what-the-port-learned.md).

## Limits, in short

- **An AI assistant wrote the checks and the text.** An error shared by both would survive; [Part 3](post-3-method.md) lists 12 logged errors and what the method does not catch.
- **Static first.** A statement about what the game *does* is a reading of what the code *says*. A value held only by the running game is **[?]**; a function not reached by a direct call is "not reached by a direct call", not dead.
- **One installation**, whose executable may or may not be exactly as shipped (see above).
- **No game data is distributed** by this text or by the repository (no public remote). The private viewer copy mentioned at the top carries original data and is reachable over a VPN, for review only.

## Where to go next

- **Next room:** [Part 2, the cellar](post-2-data.md): how 26,665 hashes became paths, what the 37,113 entries are, and the graph linking them. Then [Part 3](post-3-method.md): the errors and the limits.
- **Whole site:** the reader's [guide](guide.md); the engine on one page, [overview](review/01-overview.md); method and limits, [foreword](review/00-foreword.md).
- **By subject:** simulation [3](review/03-main-loop.md), [5](review/05-physics.md), [6](review/06-driving-and-collisions.md), [6b](review/06b-vehicle-update.md), [7](review/07-powerplays-and-rewind.md); drawn and heard [4](review/04-rendering.md), [9](review/09-audio.md), [10](review/10-interface.md); services [8](review/08-ai.md), [11](review/11-network.md), [12](review/12-memory-and-streaming.md), [13](review/13-internal-tools.md); platforms and middleware [15](review/15-platforms.md), [14](review/14-middleware.md); the port [16](review/16-what-the-port-learned.md); period facts [digs](review/digs.md).
