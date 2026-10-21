# 21 — Technical decisions register: how a port decides what the original cannot be asked

**The question.** The project goal is a **faithful and above all documented reimplementation**, and the original authors are not available: there is no source, no design document, and the servers are gone. Whenever an agent building the port hits a fork (a storage model, a field-of-view convention, a gamepad table), **who decides, on what evidence, and how is the answer recorded so that it can be audited later?** This register is the answer: each technical question receives its **evidence**, its certainty level, a **decision**, and what remains to be verified. The decision rule is fixed in advance: reproduce the original behavior first; modern extensions are options disabled by default.

> Provenance: written by Claude under human direction; entries answer questions raised by the implementing agents (A, B, C). Tags: **[obs]** measured (ideally by a check in `specs/checks/`), **[inf]** inferred, **[?]** unknown, **[ctx]** general historical knowledge, never measured here (**[ctx?]** when uncertain). Who decided is named in each status: the user, or the implementer (to confirm). The method behind the evidence is [20](20-specs-and-checks.md); the architecture it refers to is [15](15-original-game-architecture.md).

## The register at a glance

| # | Question | Status | One-line answer |
|---|---|---|---|
| C1 | Synchronous `Storage` via Worker? | **decided** | no: async only, plus a streaming cache with non-blocking polling |
| C2 | Test `ss-web` in a browser; `wasm-bindgen`? | **done** | installed **in the project** (`ss/.tools/bin/wasm-bindgen` 0.2.129, not global); tested in headless Chromium, then in Windows Chrome with a hardware WebGPU adapter (`docs/18` section 8.5b, `docs/45`) |
| C3 | Color chain to reproduce | **decided, values to finish** | HDR → "filmic" tone mapper → chosen output conversion; settings read from the data |
| C4 | Constant vertical or horizontal FOV? | **decided** | constant width (computed for 16:9); the given FoV = vertical angle at 16:9 [obs] |
| C5 | `ss-render` → `ssark` link? | **decided** | no: an `ss-assets` crate sits in between |
| C6 | Gamepad thresholds and mapping | **important result** | the game reads gamepads through **DirectInput 8**; XInput is used **only for vibration** |
| C7 | Which pads the port accepts | **decided (user, 2026-10-17)** | accept as many pads as possible: every pad that connects is bound with the Xbox 360 table (a deliberate departure from the original, where an unknown product had an empty table) |
| C8 | Virtual controller on touch devices | **decided (user, 2026-10-17)** | the wasm build offers an on-screen pad (stick, triggers, buttons) that feeds the unchanged Xbox 360 table; auto-shown on coarse pointers without a gamepad; an addition, not a change of the original behaviour |
| C9 | Display rates above 30 fps | **decided (user, 2026-10-17), refined** | the display rate is configurable and need not be a multiple of 30 (144 Hz is common): any value, capped by what the graphics card and the monitor expose; default 30 as in the original; simulation stays fixed at 1/60 s; rendering interpolates between the last two simulation states with an arbitrary alpha |
| C10 | Graphics adapter selection on hybrid laptops | **decided (user, 2026-10-17)** | enumerate every adapter; prefer the discrete GPU (high-performance preference) over the integrated one (Intel + NVIDIA laptops); user override; present through the adapter that drives the surface |
| C11 | Where the port's settings live | **decided (agent, P17), to confirm** | a text file `split-second-port.ini` in the user's config folder (web: `localStorage`), format versioned and documented (`docs/47` section 7.2), never the original `config_ss.cfg` or `.sav` profiles; pure logic behind a `Storage` trait |
| C12 | Settings screen implementation | **decided (agent, P17), to confirm** | a native row model drawn with the original font on the front-end canvas, not the original option movies and not an immediate-mode GUI: the original movies cannot express adapters, arbitrary rates, unknown pads or touch options and their typed commands are unread; the model is headless-testable and identical on native and wasm |
| B1 | What do the `0x…` keys hash? | **resolved for the pass keys [obs]** | CRC-32 of the lower-case pass name (18 of 19 from exe literals); IRDS and material keys are **not hashes**: read raw from the file (`docs/33` § 4.1) |
| B2 | ×4 offsets and word-swapped `u64` | **inferred (strong)** | console heritage: data designed for big-endian machines (word order of the `u64` only [obs]) |
| B3 | `r0108` variant B | **resolved [obs]** | the variant A body behind a prefix describing three extra vertex streams (position + normal, bone indices, weights); the reader is not located |
| B4 | `.bin` without `r0108` | **resolved [obs]** | streamed DDS textures (5,409 in the `.stream` archives), full-size images of the odd SXET entries |
| B5 | Role of the empty `SRDS` | **resolved [obs]** | the bytecode is in the `.cxf` files: 1,280 / 1,280, which store all 5,330 block names |
| B6 | Half-float meshes outside the box | **resolved [obs]** (1,247 of 1,255) | float16 rounding at large coordinates; 8 meshes of one model remain open |

---

## Shader Model 3 points at consoles, but the shipped bytecode is pure D3D9

A user remark opened this entry: "`vs_3_*` and `ps_3_*` are reminiscent of the PlayStation".

**Answer: yes by era, but this data is pure D3D9.**
- **[obs]** All **1,271** `.cxf` files contain D3D9 version tokens `vs_3_0` and `ps_3_0`, and no other
  (`check_cxf_links.py`). No console bytecode (PS3, Xbox 360) is present.
- **[ctx]** Shader Model 3 is the common denominator of the PS3 / Xbox 360 / PC DX9 generation: this is why the content pipeline
  could be shared **[inf]**. The engine separates **the schema** (`RDHS`, platform-independent) and **the values** (`IRDS`) from the
  **bytecode** (`CXF`, platform-specific): **[inf]** the console versions would have had the same schema with another
  bytecode in the same container.
- Other traces of a **multiplatform** game **[obs]**: `VoiceOverPS3` and `VoiceOverXenon` fields (259 occurrences, in
  the dialogue data), a `playerlod_ps3.params` file (a file the exe loads: the path `Resident(noassert)|Generic/Params/PlayerLOD_ps3.params` is used at code site `0x7b1577`, function `0x7b1540`; it is the only `PlayerLOD` file; corrected from "name of a setting", `docs/review/15-platforms.md` §2.4), and in the exe `TEXT_WIN32_*` labels
  (keys, gamepad, keyboard) that mark the PC branch.
- **[obs]** (agent B) The `r0108` models store each `u64` as two little-endian words, high word first
  (`tools/formats/r0108.py`, `check_r0108_format.py`); the parser has no big-endian read. **[inf]** The content conversion tools
  produce data designed for big-endian machines (PowerPC: Xbox 360, PS3 **[ctx]**).
  Corrected: this note said "big-endian fields (buffer sizes)"; the measured fact is a word order, not a byte order (`docs/review/15-platforms.md` §4, mistake 142).

```mermaid
flowchart LR
    AUTH["Authoring tools<br/>[?]"] --> SCH["RDHS shader schema<br/>platform-independent [obs]"]
    AUTH --> VAL["IRDS material values<br/>per-platform fields: VoiceOverPS3, VoiceOverXenon [obs]"]
    SCH --> PCB["PC CXF bytecode<br/>D3D9 vs_3_0 / ps_3_0, 1271 files [obs]"]
    SCH -.->|"[inf] same schema"| CON["Console bytecode<br/>absent from this data"]
    VAL --> LOAD["Loader: u64 = two LE words, high first [obs]"]
    PCB --> LOAD
```

---

## Rust skeleton: how the port is built (agent C, T8)

### C1 — Synchronous `Storage` via Worker? **Decision: no**
- **Evidence [obs]**: the original game loads through **asynchronous jobs** (`JobStream`: `cJobStreamer`, `cJobChain`, `cJobDataRead`...,
  17 RTTI classes: 10 base and 7 generic implementations, corrected from 11, `check_memory.py`) and through asynchronous audio loaders (`cAsyncAudioLoader`); levels are split into streamed
  sectors (`EnvironmentSS`, `docs/15`). An asynchronous model is therefore **faithful** to the original architecture.
- **Decision**: `Storage` stays **asynchronous**; the engine manages a **streaming cache**: requests are issued in advance,
  results are collected by **non-blocking** polling (`try_take`), never waiting in the render loop.
  No Worker and no `SharedArrayBuffer` (hence no COOP/COEP headers), which respects the "no threads" rule of `docs/11`.
- **Certainty**: design decision; the architecture evidence is **[obs]**.

### C2 — Browser test and `wasm-bindgen` **Decision: local installation, headless test**
- **Fact [obs]**: `wasm-bindgen-cli 0.2.129` is installed **in the project** (`ss/.tools/bin/`, ignored by git), not globally,
  hence compliant with the "no global installation" safeguard.
- **Plan**: bundle `ss_web.wasm`, serve a static page locally, load it in the Chromium 150 already present
  (used by `mermaid-check.sh`) in headless mode and **capture the screen**: this is the only way to verify that a triangle
  is displayed. WebGPU may be missing in headless mode; the WebGL2 fallback is to be tested.
- **Done since**: the test ran (task T8b, `docs/18` section 8.5b; visible Chrome in `docs/45`).

### C3 — Color chain **Decision: reproduce the engine's chain, in HDR**
- **[obs]** The engine has a `SSToneMapper` / `SSFilmicToneMapper` tone mapper with **average luminance** (blurred in 4 passes),
  automatic exposure and a "filmic" curve (`Toe`, `Shoulder`). Its settings are data, **different per post-processing
  zone**: for example `White Luminance` 0.887 / `Exposure Key` 0.379 / `Exposure Speed` 0.05 for
  `Area Of Effect`, and 2.398 / 0.551 / 0.074 for `Crash`; common: average luminance min 0.2 and max 5, `Toe` 1.5,
  `Shoulder` 0.3.
- **[obs]** After the tone mapper, the output conversion is chosen among `PWL to sRGB`, `sRGB to sRGB`, `sRGB to TV`,
  `Linear to sRGB`, with an optional hardware gamma ramp (`Lighting/Gamma/Hardware Ramp`,
  `game_setup/enable_gamma_correction`, `force_gamma_as_16`); a `DeferredNoGamma` shader variant exists.
- **[obs]** The `SRGBTEXTURE` sampler state **never** appears in the 51,334 decoded samplers (`docs/17`): sRGB reading
  of textures is not described by the materials.
- **[ctx?]** HDR rendering with an automatic-exposure tone mapper was a mainstream feature of PlayStation 3 and Xbox 360 era engines, so a filmic curve here is not unusual for the period; the values above are the measured part.
- **[?]** The output conversion used **by default**, and the exact formula of the tone mapper (in the bytecode).
- **Decision**: rendering in **16-bit floats**, average luminance, tone mapper with the original parameters, output conversion
  **written in the shader** (no dependency on a surface sRGB format), gamma ramp emulated as a disabled option.
  The formulas will be taken from the `CXF` bytecode (disassembly): rendering task (T14).

### C4 — Constant vertical or horizontal FOV? **Decided: constant width, FoV = vertical angle at 16:9** (chapter 4 of the review)
- **[obs]** The cameras have FoV values in **degrees**, from 5 to 90 (`FoVStart` 45 / 60, `FoVEnd` 5 to 60…), driven by
  behaviors (`FoVOnSpeedBehavior`, `AutoAdjustPositionForFoVBehavior`, `Cameras/Data/<name>/DefaultFoV`). The exe
  imports **no** D3DX projection function: the engine builds its own matrix.
- **[inf]** FoV values of 45 to 60° make sense as a **vertical** angle (≈ 76 to 91° horizontal at 16:9); as a horizontal angle
  they would be very narrow. D3D convention: vertical.
- **[obs]** In the view[0] path (`0x4513e0` → `0x50aaf0`) the view width is `2·tan(fov/2)·16/9` **whatever the ratio**; the height follows (`/ aspect`). The data FoV is therefore the vertical angle of a 16:9 screen and the horizontal extent stays fixed (4:3: more height, 21:9: less height). Details, scope and unknowns: `docs/review/04-rendering.md` §1 (`check_render_chain.py`).
- **[ctx?]** Keeping the horizontal extent fixed and varying the height is the opposite of the "Hor+" widescreen convention that PC games adopted as 16:9 and 16:10 monitors spread.
- **Decision**: reproduce this formula as the reference behavior; "Hor+" (width × `aspect/(16/9)`) = **option disabled by default**. Unknown: the choice between `FieldOfView4To3` and `FieldOfView16To9` at run time.
- **Wrong start to remember**: `pixelAspectRatio` (exe string) is a field of the Flash library (Scaleform), not of the
  3D camera (error no. 59).

### C5 — `ss-render` → `ssark` link? **Decision: no, via `ss-assets`**
- The renderer must not know the archive format. The format readers (`ssark`, `hkx`, `IRDS`/`RDHS`/`r0108` parsers)
  live in an assets crate that produces **GPU-ready structures**; `ss-render` consumes these structures.
  The corresponding sentence of `docs/11` is corrected.
- This serves fidelity: the data is decoded exactly like the original, and the rendering engine stays replaceable.

### C6 — Gamepad thresholds and mapping **Result: DirectInput, not XInput**
- **[obs]** The exe imports `DirectInput8Create` and, from `XInput1_3.dll`, **a single** function: ordinal 3, which is
  `XInputSetState` (name verified in the Windows `xinput1_3.dll`). It therefore **never reads** the state through XInput: gamepads
  go through **DirectInput 8** (error message `Unable to set Joystick data format`, labels `TEXT_WIN32_JOYPAD`).
  XInput is used only for **vibration**.
- **[obs]** The standard XInput dead zones (7,849, 8,689 and the trigger threshold 30) **do not appear** as constants
  in the code: the game has its own thresholds, or has none at this level.
- **[obs]** The steering response is **data-driven**: `LatSensitivity`, `MinLongSensitivity` /
  `MaxLongSensitivity`, `TimeSteeringToSensitivity` curves, `SkidAngleToSteeringTorqueCurve`, `InputRates` group (docs/19). So is
  vibration: `generic/params/rumble.params` (thresholds, base and proportional amounts, durations per collision
  type).
- **[ctx?]** DirectInput was the generic game-controller API on Windows, whereas XInput was designed around the Xbox 360 pad; a 2010 PC title that wanted wheels and arbitrary pads would plausibly read through DirectInput and use XInput only where it adds something, here vibration.
- **Consequence for the stated goal (recent Xbox gamepads)**: an Xbox gamepad seen through DirectInput exposes its two
  triggers on **a single combined axis**; faithfully reproducing the original behavior requires **emulating the DirectInput
  layer** on top of XInput (same axes, same ranges, merged triggers), and not wiring XInput directly into the game
  logic. Vibration already matches XInput (two motors, large and small).
- **Decision**: `Input` layer that exposes the original DirectInput model, fed by `gilrs` / XInput; modern
  options (separate triggers) are disabled by default.

```mermaid
flowchart LR
    subgraph ORIG["Original game [obs]"]
        DI["DirectInput 8<br/>joystick format"] --> LOGIC["Driving logic<br/>sensitivity curves (data)"]
        LOGIC --> RUM["Vibration<br/>XInputSetState, rumble.params"]
    end
    subgraph NEW["New layer [decision]"]
        PAD["Recent Xbox gamepad<br/>XInput / gilrs"] --> EMU["DirectInput model emulation<br/>axes, ranges, merged triggers"]
        EMU --> LOGIC2["Same driving logic"]
        LOGIC2 --> RUM2["XInput vibration"]
    end
```

- ~~The ranges and dead zones set on the DirectInput side~~ **Answered (task T9, `docs/18` section 8.1)**: ranges -32767..+32767, device dead zone 0, software dead zone 0, press threshold 0.5.

---

## Data formats: what the files say about the original (agent B, T6)

### B5 — Role of the always-empty `SRDS` **Resolved [obs]**
The bytecode is not in the `RDHS` files: it is in the **`.cxf`** files. The 1,271 `.cxf` files carry in their header the `0x…` identifier of an
`RDHS` block of **the same archive** (1,271 / 1,271, `check_cxf_links.py`), and all contain D3D9 SM3 bytecode. Refinement (`check_formats_open.py`): counting the files stored under other
extensions there are 1,280 `CXF` and 1,280 `RDHS` files; a `CXF` stores several block names (header word 3), and the names stored are exactly the 5,330 block names of the `RDHS` files, archive by archive.

### B2 — ×4 draw offsets and word-swapped `u64` **Inferred (strong): console heritage**
See "User remark" above: word-swapped `u64` (a word order, not a byte order; corrected from "big-endian fields", `docs/review/15-platforms.md` §4), per-platform field names. **[inf]** An offset expressed in units of 4 bytes (32-bit words) is consistent with this hypothesis. To
confirm it, the `r0108` loader would have to be read in the exe (not traced).

### B1, B3, B4, B6 — **Resolved [obs]** (`check_formats_open.py`, `docs/17` § 5.4 to 5.6 and § 6.6)
| Question | Answer | Still open |
|---|---|---|
| B1 — hash of the `0x…` keys | CRC-32 (init `0xffffffff`, no final xor) of the lower-case pass literal, function `0xa37720`; 18 of 19 pass keys named from exe strings; 61 of 2,074 shader name hashes too | `alpha_motion` is inferred; 2,013 shader names; IRDS and material keys are build-time identifiers (`docs/33`) |
| B3 — `r0108` variant B | prefix of 24-byte records and 36-byte groups; 3 extra streams (float16 position + normal, indices, weights) | the extra unit of 673 groups; the reader in the exe |
| B4 — 5,751 `.bin` without `r0108` | 5,409 streamed DDS (full-size texture of the odd SXET entry of a level, matched by order) + 342 in resident | the name prefix; 226 non-DDS payloads |
| B6 — meshes outside the box | float16 rounding at coordinates above 512 (1,247 of 1,255) | 8 meshes of `levels/graveyard/_unnamed/c14a787d.r0108` |

### C7 — Which pads the port accepts **Decided by the user: as many as possible**
The original binds pads by product: Xbox 360 pads get table 0 (45 bound rows), every unknown product gets table 1, which is empty (`docs/18` section 8.1) **[obs]**.
The port departs from this on purpose: every pad that connects receives the Xbox 360 table, so any controller known to the pad library plays at once **[obs]** in `EventInput` (`ss-engine/src/input.rs`).
Follow-ups: a generic learn mode by raw code for pads without a standard mapping and per-pad rebinding are implemented (`ss-settings`, `ss-pad`, `ss-native/src/pads.rs`, `docs/47` section 7.3) **[obs]** in tests, not with a physical device **[?]**; the original wheel device classes 2 to 13 are not modelled.

### C8 — Virtual controller on touch devices **Decided by the user**
The wasm build must be playable on phones and tablets, in addition to real gamepads (same policy as C7: accept as many input devices as possible).
The port adds an on-screen controller that emits `PadEvent`s as a virtual pad (`TOUCH_PAD_ID`) into the shared `EventInput`, so the Xbox 360 table and the 0.5 threshold apply unchanged and no software dead zone is added **[obs]** (`ss-engine/src/touch.rs`, `docs/18` section 8.7, `check_touch.py`).
It is shown only on a coarse primary pointer with no gamepad connected (or when forced); it is an addition outside the original, which had no touch input.
Not verified **[?]**: a real touch device, haptics, safe-area insets on a notched phone, ergonomics of the layout.

### C9 — Display rates above 30 fps **Decided by the user**
The original caps the display at 30 frames per second with a float accumulator and runs the simulation at a fixed 1/60 s, two ticks per 1/30 s slice (`docs/review/03-main-loop.md`) **[obs]**.
The port keeps the simulation step and makes the display rate a setting: 30 by default (original), or any rate the user asks for (60, 120, 144, 165, 240, uncapped...). The rate is not restricted to multiples of 30 or of 60: the interpolation alpha is a free fraction `accumulator / step`, so 144 Hz gives 2.4 renders per simulation tick on average. The requested rate is capped by what the graphics card and the monitor expose (monitor refresh rate and the presentation modes the surface supports: FIFO, mailbox, immediate); in a browser the cap is the measured `requestAnimationFrame` cadence. For a display rate above the simulation rate the renderer draws an interpolation between the last two simulation states, `alpha = accumulator / step`; camera and effect states are interpolated the same way **[inf]**.
Implemented in `ss-game` (`docs/26` section 3) **[obs]**: rewind history is read-only and playback start, loop wrap and camera cuts are teleports (no blend), half-speed playback samples over two ticks; the 0.2 s cap and the absence of catch-up stay; the cap is an advisory sleep independent of vsync. Still open **[?]**: which effects of the original are wall-clock driven (flagged by `Timebase::WallClock`, none enumerated).

### C10 — Graphics adapter selection on hybrid laptops **Decided by the user**
Laptops pair an integrated GPU (Intel) with a discrete one (NVIDIA, AMD). The port enumerates all adapters, ranks them (discrete before integrated before software; the original needs Direct3D 9 shader model 3 hardware, so every modern adapter qualifies), and by default asks for the high-performance one. The choice is a setting and an environment override, and the selected adapter must be compatible with the surface (on Optimus-style laptops the display is often wired to the integrated GPU; the driver copies the frames). The name, backend, type and driver of the chosen adapter are logged **[inf]**.
Points to settle when implementing **[?]**: behaviour of `wgpu` adapter enumeration under WSL (software `llvmpipe` only) versus Windows (DX12 and Vulkan both listed); whether DX12 or Vulkan is preferred; handling of a surface that rejects the discrete adapter; the web build cannot choose (the browser decides, `powerPreference` is a hint).

### C11 — Settings file **Decided by the implementer (P17); to confirm**
The port needs a place for the display rate, adapter, resolution, fullscreen, touch options and pad profiles. The original keeps a 65-byte binary `config_ss.cfg` read at start and per-profile saves `Documents/Disney Interactive Studios/Split Second/_<hex>.sav`; neither is touched. The port writes UTF-8 text `split-second-port.ini` in `$SS_CONFIG`, `$XDG_CONFIG_HOME`, `%APPDATA%` or `$HOME/.config` (`split-second-port/`), tolerant on read (unknown keys ignored, bad values default with a warning), versioned by `[meta] format`. Format and examples: `docs/47` section 7.2. Evidence: `ss-settings` tests (round trip, broken input, refusal of the save folder) **[obs]**.

### C12 — Settings screen implementation **Decided by the implementer (P17); to confirm**
See `docs/47` section 7.1. Cost of the alternative: reading the typed commands and the 12-action list of the original options screens and still having no place for adapters, arbitrary rates, unknown pads or touch.

## What this note settled

| Question | Answer | Mark |
|---|---|---|
| Is the shipped bytecode console code? | no: 1,271 / 1,271 `.cxf` files hold D3D9 `vs_3_0` / `ps_3_0` only | **[obs]** |
| How does the game read gamepads? | DirectInput 8; XInput only for vibration (`XInputSetState`, ordinal 3) | **[obs]** |
| What FOV convention does the original use? | constant width computed for 16:9; the data FoV is the vertical angle at 16:9 | **[obs]** |
| What do the `0x…` pass keys hash? | CRC-32 of the lower-case pass name (18 of 19 from exe literals) | **[obs]** |
| Where is the shader bytecode? | in the `.cxf` files (1,280 / 1,280), not in the `RDHS` files | **[obs]** |
| Why are `u64` values word-swapped in `r0108`? | console heritage, strong inference | **[inf]** |
| Which departures from the original were chosen? | C7 (every pad accepted), C8 (touch pad), C9 (display rate above 30 fps), C10 (adapter choice), C11 and C12 (settings file and screen) | decisions |

**What is not known yet.** The default output conversion and the exact tone-mapper formula (in the bytecode); the choice between `FieldOfView4To3` and `FieldOfView16To9` at run time; the `r0108` loader in the exe (variant B and the ×4 offsets); the extra unit of 673 groups, the name prefix and the 226 non-DDS payloads; 8 meshes of `levels/graveyard/_unnamed/c14a787d.r0108`; `alpha_motion` and 2,013 shader names; which original effects are wall-clock driven; behaviour of adapter enumeration under WSL versus Windows; and, for C7 to C12, real devices (a physical pad, a touch device, a hybrid laptop) not yet tried.
