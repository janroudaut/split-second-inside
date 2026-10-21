# 18 — Rust workspace skeleton: one codebase for native and wasm, and what the original's input code taught us on the way

**The question.** The port has to run on Windows and in a browser from the same source ([11](11-wasm-architecture.md)), with no I/O in the core crates, on a machine where the original's own code can only be read, not run. What is the smallest workspace that proves the split works (a window or a canvas, a GPU surface, a ranged file reader), and what does it have to get right **before** any engine code exists? Two answers came out of the skeleton: the platform seam is two things only (the `Surface` and the `Storage`), and the first assumption about gamepads was wrong. Task T8 (skeleton), task T9 (gamepads and resolutions, section 8) and the shader plan (section 7.3). Code in `ss/` (standalone workspace, no `Cargo.toml` at the project root).

> Provenance: written by Claude under human direction. Marks: **[obs]** observed/executed, **[inf]** deduced, **[?]** not verified, **[ctx]** general historical knowledge, never measured here (**[ctx?]** when uncertain). This note grew with the project: the skeleton, the input measurements of the original, and the later browser tests are kept in the order they happened, with updates pointing to [32](32-display-and-adapter.md), [45](45-web-build.md) and [docs/21](21-decision-registry.md).

**[ctx]** DirectInput 8 dates from DirectX 8 (2000); XInput came with the Xbox 360 generation, whose console launched in November 2005. **[obs]** The original links both, and reads the pad through DirectInput 8 (section 8.1). **[inf]** A 2010 PC port of a console game could rely on DirectInput for any pad the driver exposed as a joystick, and use XInput only for what DirectInput could not do (vibration); that is the shape found in the binary, and it is why "support recent Xbox controllers" means reproducing a DirectInput reading, not adding a library.

## 1. Result in one sentence
**[obs]** The workspace compiles natively and for `wasm32-unknown-unknown`; a WGSL triangle is displayed in a `winit` window under WSLg (software GPU `llvmpipe`, Vulkan). **[?]** Nothing was run in a browser: `ss-web` is verified at compile time only.

> **Update (docs/45):** `ss-web` has since run in Windows Chrome (WebGPU): the loop (docs/32), the touch overlay, and the first lap of downtown in a Web Worker over the real archives (section 8.5b below, `tools/web-test/lap.html`).

## 2. Structure: a pure core, two platform crates, thirty-odd crates behind them

**[obs]** The workspace members are those of `ss/Cargo.toml`; `specs/checks/check_workspace_crates.py` fails when a member has no row in the table below (it reads the member list, no count is hard-coded).

```mermaid
flowchart TD
  native["ss-native<br/>winit binary, file Storage"] --> engine
  native --> render
  web["ss-web<br/>wasm cdylib, canvas, Blob Storage"] --> engine
  web --> render
  engine["ss-engine<br/>Storage, Input traits, dead_zone"] --> ssark["ssark<br/>.ark formats, no I/O"]
  render["ss-render<br/>wgpu + triangle.wgsl"]
  classDef core fill:#e8f4ea,stroke:#3a7d44
  class engine,render,ssark core
```

**[obs]** At the skeleton stage `ss-render` did not depend on `ss-engine`; the renderer core now does (`ss/ss-render/Cargo.toml`, `docs/29`). The diagram above is the skeleton; the pure crates added by phase 2 are listed in the table and have no platform dependency.

| Crate | Content **[obs]** |
|---|---|
| `ss-engine` | `trait Storage` (`async read_range(name, range)`), `read_table` and `read_entry` (on top of `ssark::parse_table`/`stored_range`/`decode`); `input.rs`: `trait Input`, `Pad`, `DiState`, the original binding table, `EventInput`; `view.rs`: FOV and projection. No I/O. |
| `ss-pad` | `gilrs` adapter: `translate`, `pump`, `open` (section 8.4); `raw_event`, `std_events`, `info` and `pump_full` for the pad profiles of `ss-settings` (docs/47 section 7.3). |
| `ss-render` | `Renderer::new(&Instance, Surface, w, h)`, `resize` (reconfigures the surface and recreates the depth target, size clamped to the adapter limit), `size`, `render`. The triangle and the background are drawn by `triangle.wgsl` (hard-coded vertices, `vertex_index`). Does not create the surface: the caller supplies it (window on native, canvas on the web). |
| `ss-native` | `FileStorage` (`std::fs`, seek + read_exact), `winit` 0.30 loop (`ApplicationHandler`), argument = `.ark` archive whose table is listed. `SS_FRAMES=N` quits after N frames (test). |
| `ss-web` | `#![cfg(target_arch = "wasm32")]`; `start(canvas)`, `resize(w, h)`, the `start_loop` family and the touch overlay exported by `wasm-bindgen`; `BlobStorage` (`File.slice` + `arrayBuffer`). `lap.rs`: the first lap in a worker (`BlobArk` over `FileReaderSync`, `lap_start`, pad snapshots from the page), docs/45. |
| `ss-assets` | Asset crate: archive entry kinds, `r0108` models, `SXET` containers, streamed DDS textures, `.params` files and level manifests, from bytes. `docs/23`. |
| `ss-shader` | Direct3D 9 SM3 bytecode parser, typed IR, WGSL translator and test interpreter. `docs/24`. |
| `ss-physics` | Rigid-body world replacing the subset of Havok 5.5 the game uses. `docs/25`. |
| `ss-vehicle` | Driving model transcribed from the vehicle update `0x8c1450` (aero, brakes, catch-up, weight transfer, body roll, low speed, steering and nudge, drift, wheel rotation, Nemesis truck settings) the rigid-body boundary traits and `SimpleBody`, then (phase C) the collision response, the four-wheel tyre model, the drive routine, the engine, the Nemesis truck update and `VehicleSim`, the assembly of the 27 steps of the update with hooks for the unported pieces. `docs/review/06b-vehicle-update.md`. |
| `ss-game` | Main loop and game state machine, pure. `docs/26`. |
| `ss-rewind` | Time rewind rings and state machine, pure. `docs/26`. |
| `ss-camera` | Camera state, Tripod behaviours, blenders, modes and CameraDirector plan grammar, pure. `docs/27`. |
| `ss-audio-formats` | Decoders for the audio data (FSB4/FEV1 banks, mixer XML), bytes in, no playback. `docs/28`. |
| `ss-audio` | Playback core, no I/O and no dependency: mixer (voices, loops, resampling, pan), 3D positioning, event/parameter model with curves, gear-table engine sound, `.tonic` grain engine, bank loading, game feed and music director, `AudioBackend` trait; the `cpal` backend is in `ss-native` (feature `audio`, Windows), WebAudio in `ss-web`. `docs/42`. |
| `ss-gfx-formats` | Decoder for the Scaleform GFx movies (tags, ActionScript 1/2 bytecode), bytes in, no drawing. `docs/28`. |
| `ss-gfx-vm` | ActionScript 1/2 virtual machine for the GFx movies on top of `ss-gfx-formats`, no rendering. `docs/31`. |
| `ss-hud` | In-race HUD: executes the GFx movies with `ss-gfx-vm` and draws the display list on a CPU canvas (coverage accumulation, glyphs of `gfxfontlib`, gradients, masks, glow / shadow / blur filters, the blend layers of docs/35); `feed.rs` makes the calls the exe makes (position, laps, action, power levels). `docs/43`. |
| `ss-frontend` | Front-end of the original: `DICT` string tables (self-relative offsets, lookup2), texture banks as RGBA images by `.tga` stem, the 22-screen table, menu input record and Flash key codes, the title and main-menu movies and the prompt bar on the `ss-hud` canvas, the menu session (`Menu`: title, main menu, quick-play lists, settings page). Pure CPU, no I/O. `docs/47`. |
| `ss-powerplay` | Powerplays (`docs/46`): decoder of the Havok `hkaSplineSkeletalAnimation` blobs, the animated systems and keyframed bodies of an `.hkpps`, bone pose matrices, the timeline runner (fixed 1/60 s, entry windows, scripted events, pre and post models), trigger evaluation, keyframed bodies and areas of effect on the `ss-physics` world. Pure Rust, wasm32, no I/O. |
| `ss-settings` | Port settings: `split-second-port.ini` (display rate, adapter, resolution, touch, pad profiles), pad bindings by raw code with a learn mode, the settings screen as data, the `Storage` trait (memory, file; web `localStorage` in `ss-web`, `docs/45` section 10). Pure, wasm32 builds. `docs/47`. |
| `ss-career` | Career and profile: the original `_<hex>.sav` as a CRC-32-named tagged tree behind a position-keyed xor (import only, exact re-encode), the season data of `ui/logic/season.xml` and the quick-play catalogue, the credit, unlock and play-order rules read in the exe, the port's own text profile behind the `ss-settings` `Storage` trait. Pure, no I/O, wasm32 builds. `docs/49`. |
| `ss-modes` | Game modes beyond the plain race as pure logic: the `RaceSetup` files, rank keys, Elimination, Time Trial places, Survival (Air Strike convoy, scoring, results), the helicopter modes and the wreck/respot rules. Time is injected; nothing draws or reads files. `docs/51`. |
| `ss-display` | Display plan from a user setting and a capability report; adapter ranking with a hybrid-laptop policy. `docs/32`. |
| `ss-particles` | Particle classes and their simulation: the class container of the `.bin` entries (vehicle 896-byte and standard 736-byte records), the 161-field table of the exe's visitors, class decoding (envelopes, LFOs, modulations, draw block), emitters and particles on the fixed 1/60 s step with a xorshift stream per emitter. Pure Rust, no I/O, wasm32. `docs/48`. |
| `ss-ai` | AI as pure logic: manager update order, drivers, difficulty data, rubber banding, control chain, and (phase 2) the lane geometry, car locator, route planner and follower transcribed from the executable. `docs/30`, `docs/44`. |
| `ss-materials` | Material data from bytes: `IRDS` records, `RDHS` schemas, `CXF` shader libraries, the link from a model's material key to a vertex+pixel bytecode pair with bindings by name; the render states the exe sets per pass, the vertex-declaration maps and the matching of a declaration to a vertex shader (`render_state`). `docs/33`, `docs/35`. |
| `ss-level` | Level content and placement from bytes: sector info and stream-texture layout, start grids, triggers, powerplay definitions, placed models and timelines, moving assets, AI track, collision packfile references (through `hkx`). `docs/34`. |
| `ss-scene` | Scene renderer: level models, materials, shaders and the render-state tables put together in the original pass order: the frame program and viewport rectangles of the exe, the G-buffer and forward phases, pass state sets as typed values and their wgpu conversion, shader modules and render pipelines per (pass, shader pair, declaration), geometry upload, camera and engine constants, a two-phase render. wgpu only, no I/O. `docs/37`. |
| `ss-driving` | Glue that puts a car on the rigid-body world over a level's collision: collision meshes and props from `.hkColl` / `.hkRBs` to `ss-physics` shapes, the chassis body (origin versus centre of mass), the suspension and clearance ray jobs with the chassis reject listener, the `CarBody` adapter that lets `ss_vehicle::sim::VehicleSim` drive the body (no stand-in forces). `docs/36`. |
| `ss-sandbox` | First-lap vertical slice from archive bytes (no I/O, wasm32 builds): a level's collision world and a car on a start slot (`ss-driving`), the scripted drive and its per-tick state file through `ss_game::DisplayLoop`, the follow camera (`ss-camera` `SpringToLocation`), textures from the `SXET` containers and the stream archive, the stand-in resolve of the G-buffer and the car box, offscreen rendering to PNG, input mapping. Run by the `--level` mode of `ss-native` (window, `--png`, `--replay`). `docs/39`. |

## 3. Native and web flow: they diverge at the `Surface` and the `Storage` only

```mermaid
flowchart LR
  subgraph N["Native"]
    A1["argument: .ark path"] --> A2["FileStorage<br/>seek + read"]
    A2 --> A3["ss_engine::read_table"]
    A3 --> A4["ssark::parse_table"]
    W1["winit: window"] --> W2["instance.create_surface(Arc Window)"]
  end
  subgraph B["Web"]
    B1["input file / File System Access"] --> B2["BlobStorage<br/>Blob.slice + arrayBuffer"]
    B2 --> A3
    C1["HTML canvas"] --> C2["create_surface(SurfaceTarget::Canvas)"]
  end
  W2 --> R["ss_render::Renderer::new"]
  C2 --> R
```

**[inf]** The only point where native and web diverge is the creation of the `Surface` and of the `Storage`; everything else is shared.
**[obs]** `Storage` is `async` because `Blob.arrayBuffer()` is. On the native side, `pollster::block_on` is enough. **[?]** Sync alternative: `FileReaderSync` in a Web Worker, not tried.

## 4. Minimal render pipeline: WebGL2-class limits, the adapter's texture ceiling

```mermaid
flowchart LR
  I["Instance"] --> AD["request_adapter<br/>compatible_surface"]
  AD --> DV["request_device<br/>downlevel_webgl2 limits + adapter resolution"]
  AD --> CF["surface.get_default_config(w, h)<br/>format without sRGB suffix"]
  DV --> P["RenderPipeline<br/>triangle.wgsl: vs, fs"]
  CF --> CFG["surface.configure"]
  RS["resize(w, h)"] --> CFG
  CFG --> F["get_current_texture"]
  P --> PASS["render pass: clear + draw(0..3)"]
  F --> PASS --> PR["queue.present"]
```

**[obs]** `required_limits = downlevel_webgl2_defaults().using_resolution(adapter.limits())`: limits low enough for the WebGL2 fallback but with the adapter's texture ceiling, so a surface beyond 2048 px remains possible. **[?]** Not tested on real WebGL2.
**[inf]** `remove_srgb_suffix` is an arbitrary choice (linear write without implicit conversion); the gamma chain of the original game has not been studied (question Q3).

## 5. Versions retained

| Crate | Version (Cargo.lock) | Why |
|---|---|---|
| `wgpu` | 30.0.1 (`default-features = false`, `wgsl`, `webgpu`, `webgl`; on native + `vulkan`, `gles`, `dx12`, `metal`) | **[obs]** latest version on crates.io as of 2026-10-16 (`cargo search`). Backend selections are explicit so as not to pull in unneeded GL/Vulkan on the web. |
| `winit` | 0.30.13 | **[obs]** latest stable; 0.31 exists only as `beta.3`. **[inf]** To migrate when it is released; `ApplicationHandler` is already the 0.30 model. |
| `ssark` | path `../ssark` | imposed |
| `wasm-bindgen` / `web-sys` / `js-sys` / `wasm-bindgen-futures` | 0.2.129 / 0.3.106 / 0.3.106 / 0.4 | **[obs]** required by `wgpu` on wasm anyway. `web-sys` features limited to `Window, Document, HtmlCanvasElement, File, Blob, console`. |
| `pollster` | 1.0.1 | **[obs]** run the `wgpu` and `Storage` futures on native without a runtime. |
| `gilrs` | not added (T9) | **[obs]** gilrs 0.11.2 fetches and `cargo check --target wasm32-unknown-unknown` passes; the native Linux build fails here (`libudev-sys` build script: `libudev.pc` not found, system package `libudev-dev` absent). Installing it is forbidden, so the dependency stays out of the workspace; see section 8.4. |

Edition 2024, resolver 3. **[obs]** The `wgpu` 30 API diverged from the previously known one: `multiview_mask` in `RenderPipelineDescriptor`, `depth_slice`, `CurrentSurfaceTexture` (enum, not `Result`), `Queue::present`, `request_adapter` returns a `Result`.

## 6. Verifications run: compile everywhere, one window under WSLg

Environment: `CARGO_BUILD_JOBS=3`, `nice -n 10`, `CARGO_TARGET_DIR=ss/target`.

```text
$ cargo check --workspace
    Checking ss-native v0.1.0 ... Checking ss-web v0.1.0 ...
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 17.11s

$ cargo check --target wasm32-unknown-unknown -p ss-engine -p ss-render -p ss-web
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 47.17s

$ cargo build --target wasm32-unknown-unknown -p ss-web
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 42.58s
    -> target/wasm32-unknown-unknown/debug/ss_web.wasm : 87 260 787 octets (debug)

$ cargo test -p ss-engine
running 2 tests
test tests::table_et_entree_brute ... ok
test tests::zone_morte ... ok
test result: ok. 2 passed; 0 failed

$ grep -rnE "std::fs|std::thread|Instant::now|SystemTime" ss-engine/src ss-render/src
(aucune ligne, code de sortie 1)

$ SS_FRAMES=30 target/debug/ss-native ".../data/frontendpowerplays.ark"
frontendpowerplays.ark: 21 entrées
05fc2b18 flag=1 offset=56633 stocké=2813 taille=11653
...
GPU initialisé : AdapterInfo { name: "llvmpipe (LLVM 19.1.7, 256 bits)", ..., backend: Vulkan, ... }, surface 800x600
30 images rendues
```

- **[obs]** 21 entries = the count already known for `frontendpowerplays.ark` (`docs/11`). The game archive was only read.
- **[obs]** The native launch is **intermittent** on this machine, 3 behaviors seen (see "Errors"): success (Vulkan/llvmpipe under Wayland and `WGPU_BACKEND=gl`), Wayland `NoCompositor` at times, and a validation error with `WINIT_UNIX_BACKEND=x11`.
- **[obs]** No pixel rendering verified: success means "30 frames submitted/presented without error", not "the triangle is visible". **[?]** No screenshot.
- **[obs]** The produced `ss_web.wasm` is **not usable as is** in a browser: it needs the `wasm-bindgen` CLI. Corrected: the CLI is present in the project (`ss/.tools/bin/wasm-bindgen` 0.2.129, `docs/21` C2, mistake 144); the earlier note called it absent.
  `ss/.tools/bin/wasm-bindgen --target web --out-dir pkg target/wasm32-unknown-unknown/release/ss_web.wasm`, then a page that imports `pkg/ss_web.js` and calls `start(canvas)`. **[?]** Chain not tested.
- **Memory [?]**: the peak RSS of `rustc` was not measured (`/usr/bin/time -v` printed nothing). Available before: ~5.4 GB; no compilation was interrupted and none brought the machine down. `ss/target` weighs 2.7 GB on disk (native + wasm, debug).

## 7. Plan T9 (first draft, superseded by section 8): what the plan assumed before measuring

### 7.1 Xbox gamepads (`gilrs`)
**Superseded:** the original reads pads through DirectInput 8, not XInput, and uses vibration; thresholds and mapping are measured in section 8. The list below is the pre-measurement plan.

1. **[inf]** `Input` trait (already in place): `poll() -> InputState`. Native and web each provide a `gilrs` implementation; the engine sees only `Pad` (sticks `[-1,1]`, triggers `[0,1]`, button mask `button::*`).
2. Standard Xbox mapping: left/right sticks = `Axis::LeftStickX/Y`, `RightStickX/Y`; triggers = `LeftZ`/`RightZ` or buttons `LeftTrigger2`/`RightTrigger2` depending on the platform (**[?]** to verify: native XInput gives axes, the "standard" Gamepad API gives analog buttons); A/B/X/Y, LB/RB, Start/Back = buttons `South/East/West/North`, `LeftTrigger`/`RightTrigger`, `Start`/`Select`. Y convention: invert `Y` so that up is positive.
3. Dead zones: `dead_zone` (radial with rescaling, threshold `DEAD_ZONE = 0.15`) is already written and tested. **[?]** Original thresholds (XInput recommends 7849/32767 left, 8689/32767 right, 30/255 triggers) to compare with the game's behavior: the exe imports XInput 1.3 (`docs/15`), the `XInputGetState` call and its thresholds can be read in the binary.
4. Hot plug/unplug: `gilrs::Event::Connected/Disconnected` → `InputState.pads` changes size; the engine never assumes a fixed number.
5. Vibration: out of scope as long as the game does not use it **[?]** (to verify in the exe).
6. Test: replay synthetic event sequences in `ss-engine`; manual test with a real gamepad on native (Windows) and in a browser (the Gamepad API requires a first button press).

### 7.2 Arbitrary resolutions
**Partly done:** steps (a) depth target and (b) projection rule are implemented, see section 8.5; the rest stays open.

1. **[obs]** The surface is reconfigured on every `Resized` (`Renderer::resize`, 0 ignored). Dimensions are never hard-coded in the engine.
2. Steps: (a) all off-screen renders (depth, HDR scene, shadows, post-processing) are created by a factory taking `(width, height, scale factor)` and recreated in `resize`; (b) the projection takes the surface ratio (constant vertical FOV, or constant horizontal: choice to make, see Q4); (c) the interface (Scaleform in the original, `docs/15`) is scaled independently of the 3D; (d) limits: `Limits::max_texture_dimension_2d` of the adapter (fallback WebGL2: 2048 by default without `using_resolution`).
3. **Size-dependent effects [inf]** (classes `cSSBloomEffect`, `cPostProcessManager`, `cRenderTargetManager`; **[?]** no shader read): bloom and blurs usually operate on reduced targets (1/2, 1/4) and texel offsets of `1/width`; they will have to be expressed in target pixels, not in constants, otherwise the halo becomes thinner at high resolution. SSAO/depth of field, if present, also depend on the pixel. Shadows depend on the camera, not on the resolution.
4. To do in a second phase: MSAA (sample count verified per format), internal render scale, fullscreen/resizing via `winit`; on the web, CSS canvas vs physical pixels (`devicePixelRatio`).

### 7.3 Rewriting the 1,271 shaders
**[obs]** These are `vs_3_0`/`ps_3_0` (D3D9 bytecode); `docs/15` §7: "material, shader combination" organization (`cMaterialComboManager`). Steps, without rewriting them here:
1. **Inventory**: extract the 1,271 blobs (`ssark`; corrected from 931, `check_cxf_links.py`), deduplicate by hash, group them by family (technique/constants name if recovered) and by frequency of use in the levels.
2. **Disassemble**: local tool (a library reading the token stream, inverse of `D3DXAssembleShader`; write a small SM3 disassembler in Rust or reuse an existing tool **[?]** to choose; the SM3 format is publicly documented).
3. **Understand the inputs**: constant table (CTAB in the bytecode), `c#` registers, vertex semantics (`POSITION`, `TEXCOORD`...), samplers. This gives the signature to reproduce in WGSL.
4. **"Material" abstraction** in `ss-render`: a material = WGSL module + bind group layout (per frame, per material, per object) + render state (blending, depth, culling). A `MaterialCombo` selects the variant (`override` specialization constants or source permutations) instead of 1,271 hand-written pipelines **[inf]**.
5. **Translation**: per family, the most frequent first (lit opaque, sky, water, particles, post-processing), WGSL hand-written from the disassembly; automatic SM3→WGSL generator only if the families turn out to be numerous and regular **[?]**.
6. **SM3 vs WGSL particularities**: no implicit gradient `tex2D` in non-uniform control flow (WGSL requires uniformity for `textureSample`); `clip`/`texkill` → `discard`; `[0,1]` ranges of the D3D9 half-texel (0.5 px offset); D3D depth convention `[0,1]` identical to `wgpu`; screen Y inverted between D3D9 and wgpu clip-space; matrix register order (row-major vs column-major).
7. **Verification**: reference images from the original game (screenshots on Windows taken by the user) compared with an image metric; a test bench of one material at a time on a known object.
8. **Textures**: DXT → BC1/3 if `texture-compression-bc`, otherwise a CPU decoder (`docs/11`).

## 8. Input and resolution (T9): the original applies no dead zone and polls DirectInput

Check: `specs/checks/check_input.py` (50 assertions: exe bytes, then the Rust sources). Every address below is measured by it unless tagged.

### 8.1 What the original does: DirectInput 8, half axes, a 0.5 threshold, XInput for rumble only

```mermaid
flowchart LR
  DI["DirectInput 8 device<br/>DIJOYSTATE2, 0x110 bytes"] -->|"Poll + GetDeviceState<br/>0x40d920"| ST["per-device state<br/>stride 0x110"]
  ST --> HALF["half axis 0..1<br/>raw / 32767.5<br/>0x410af0"]
  ST --> HAT["POV window 45 deg<br/>0x40df40"]
  HALF --> DZ["dead zone d<br/>d = 0 at start-up<br/>0x410820"]
  DZ --> BND["binding row<br/>action, kind, token"]
  HAT --> BND
  BND --> TH["press when value > 0.5<br/>0x410770"]
  RUM["rumble floats x 10000"] -->|"XInput ordinal 3<br/>0x40fe4f"| PAD["Xbox motors"]
```

| Aspect | Measured | Tag |
|---|---|---|
| Reading API | `DirectInput8Create` (thunk `0x771de0`, one call at `0x410598` in the manager init `0x410550`); per device `Poll` (vtable slot `0x64`) then `GetDeviceState(0x110)` in `0x40d920`. | [obs] |
| XInput | a single import, ordinal 3 (IAT `0xb9b370`, thunk `0x771de6`), a single call at `0x40fe4f` with `(user index, pointer)`; the pointer is a 4-byte-per-user array filled by two WORD stores (`+0` and `+2`) from floats scaled by 10000.0 (`0xba2914`) and never read back. The shape is that of `XInputSetState` (rumble); it is never polled for state. The name behind ordinal 3 is not in the exe. | [obs] shape, [inf] identity |
| Vibration | therefore **used** (section 7.1 item 5 was wrong); a DirectInput force-feedback path also exists in the same function (`DIEFFECT` size `0x38`, magnitude `sqrt(l^2 + r^2)`). Its effect on game feel is not traced. | [obs] / [?] |
| Data format | `0xc0bf2c`: 0x18 / 0x10 / `DIDF_ABSAXIS` / 0x110 / 0xa4 objects = `c_dfDIJoystick2`. | [obs] |
| Device properties (`0x40ffc0`) | `AUTOCENTER` off, `AXISMODE` absolute, `RANGE` -32767..+32767 on the six axes and the two sliders, `DEADZONE` 0 on the six axes, cooperative level 5 (exclusive, foreground). For the Logitech products `c299` and `c29b` slider 1 is limited to -32767..0. | [obs] |
| Axis to value | each axis splits into two half axes (token `2k` positive, `2k+1` negative; k = lX lY lZ lRx lRy lRz slider0 slider1); `value = clamp(raw, 0, 32767.5) / 32767.5`. No curve. | [obs] |
| Dead zone | one software value `d` (`+0xcf54`) applied per half axis: `v < d` gives 0, otherwise `(v - d) / (1 - d)`. It is **0.0**: the constructor (`0x40f400`), the init structure built by `0x4033a0` and the only other call to the setter (`0x40f762`, `fldz`) all store 0, and the raw `E8` scan finds no other caller of the setter. The game therefore applies **no dead zone** at this layer. | [obs] |
| Digital threshold | an analog value counts as pressed above **0.5** (`0xba0ec4`, stored in the manager at `0x40ee79`, compared in `0x410770`). | [obs] |
| POV hat | angle in hundredths of a degree; `0xffff` = centred; value `x 1/36000`, `+1.0` below 4500 so that "up" wraps; pressed when `value x 360` lies in `[target - 45, target + 45]`, inclusive. Float arithmetic is single precision in the port. | [obs] / [inf] precision |
| Device classes | 15 product GUIDs at `0xba2700`; `0x40db50` returns class 0 for the Xbox 360 pads (`045e:028e` wired, `045e:02a1` wireless), 14 for `046d:c293`, 2 to 13 for wheels and other pads, **1 for any unknown product**. | [obs] |
| Default bindings | 15 tables of 57 rows (5 dwords: action, keyboard virtual key, token, kind, hat angle; stride `0x474` from `0xcfabf8`), copied by `0x40ebf3`. Kinds: 0 button (token = DirectInput button index), 1 half axis, 2 hat window, 3 unbound. Table 0 (Xbox 360) has 45 bound rows; **table 1 (unknown pad) has none**, so an unknown pad does nothing until the user binds it. The port departs from this by decision C7 (`docs/21`): every connected pad is bound with table 0. | [obs] |
| Xbox 360 gameplay rows | actions 41, 42, 43, 44 = half axes Z-, Z+, X-, X+ with keyboard defaults Up, Down, Left, Right; actions 55..58 = Ry-, Ry+, Rx-, Rx+ with numpad 8, 2, 4, 6; the D-pad is hat 0 with windows 360, 180, 270, 90 (actions 3..6 and 25..28). Both triggers are the **two halves of the same axis lZ**: pressing both cancels. | [obs] rows, [inf] names (throttle, brake, steer, look) |

**[inf]** Names. The action list shown by the control screen (`TEXT_WIN32_ACTION_*`, 12 names at `0xd0e2ec`) uses its own numbering; no code link between it and the row ids (1..69) was found, so the semantic names of the rows come only from the keyboard defaults. Trigger polarity (left trigger positive, right negative on lZ) is a DirectInput property of the Xbox 360 driver, not read in the exe.

### 8.2 Port design (`ss-engine/src/input.rs`)

```mermaid
flowchart LR
  EV["PadEvent<br/>connect, button, axis"] --> EI["EventInput<br/>folds events, hot plug"]
  EI -->|"Input::poll"| IS["InputState<br/>Vec of Pad"]
  IS -->|"Pad::to_di"| DS["DiState<br/>axes, buttons, POV"]
  DS --> B["XBOX360_PAD rows<br/>Binding::value"]
  B --> A["action_pressed<br/>threshold 0.5"]
  OPT["InputOptions<br/>radial_dead_zone: None"] -.->|"opt-in"| EI
```

| Piece | Behaviour |
|---|---|
| `Pad` | sticks [-1, 1] with **up positive**, triggers [0, 1] separate, button mask in DirectInput order (A B X Y LB RB Back Start LS RS) plus four D-pad bits. |
| `Pad::to_di` | reproduces what the DirectInput driver of an Xbox 360 pad reports: Y inverted (down positive), lZ = left - right trigger, POV from the D-pad. [inf] polarity. |
| `half_axis`, `hat_value`, `Binding::value`, `action_pressed` | the original arithmetic, constants `AXIS_FULL_SCALE`, `PRESS_THRESHOLD` and the 45 rows of table 0 (`XBOX360_PAD`, compared with the exe by the check). |
| `InputOptions` | `radial_dead_zone: None` is the original. `Some(DEAD_ZONE)` (0.15, the earlier radial rescaled zone) is opt-in and only touches the sticks. |
| `EventInput` | `Input` implementation fed by `PadEvent`s: `Connected` / `Disconnected` add or remove a pad (the number of pads is never fixed), unknown pads are ignored, triggers are clamped to [0, 1]. |

Not reproduced: the keyboard column of the rows, pad classes 2..14 (wheels), rumble output, rebinding and the profile serialization ("Controls" block, version float).

### 8.3 Tests

`cargo test -p ss-engine`: 18 tests, among them the half-axis split, no dead zone by default, the hat windows (including the wrap below 4500), the Xbox rows (steer, throttle, brake, look), the cancellation of both triggers, a half-pressed trigger at 0.4 and 0.6 against the 0.5 threshold, event folding with hot plug, and the opt-in dead zone. `cargo build` native and `cargo build --target wasm32-unknown-unknown -p ss-web` pass.

### 8.4 The `gilrs` adapter (`ss-pad`)

Resolved after `libudev-dev` was installed.

| Target | Result |
|---|---|
| native Linux | **[obs]** gilrs 0.11.2 / gilrs-core 0.6.8 build (`cargo build`, `cargo test`). |
| `wasm32-unknown-unknown` | **[obs]** builds; the `ss-pad` tests compile for wasm32 but are not run (no wasm test runner installed). |
| native Windows | **[?]** untested at this point (no Windows target installed); a Windows build ran later through `tools/win-run.sh` (section 8.4b, last rows). |

New crate `ss/ss-pad` (`#![forbid(unsafe_code)]`), the only one that depends on `gilrs`; `ss-engine` stays free of I/O. No feature gate is needed since the dependency builds on both targets.

| Piece | Behaviour |
|---|---|
| `open()` | `GilrsBuilder::with_default_filters(false)`. **[obs]** (gilrs source) the default filters add a 0.1 dead zone, a jitter filter and the D-pad axis to button conversion; they are off to keep the original's raw values. |
| `Ev` / `translate(pad, ev)` | pure function from a code-less copy of `gilrs::EventType` (the `Code` field cannot be built outside gilrs) to `PadEvent`s; `Ev: From<EventType>`. |
| Buttons | South, East, West, North = A B X Y; LeftTrigger / RightTrigger = LB RB; Select, Start, LeftThumb, RightThumb = Back, Start, LS, RS; DPad* = the four D-pad bits. Others (Mode, C, Z) are ignored. |
| Triggers | `ButtonChanged` of LeftTrigger2 / RightTrigger2 gives the analog `PadAxis` value; the digital press events of the triggers are ignored, so the 0.5 threshold of the original applies downstream, not gilrs's. |
| Sticks | `AxisChanged` passes through unmodified (gilrs: Y up positive, as `Pad` expects). |
| D-pad axes | `DPadX` / `DPadY` become two button events each, pressed when the value reaches the 0.5 threshold. **[inf]** needed on drivers that report the hat as an axis. |
| `pump(gilrs, input)` | drains `next_event` into an `EventInput`; the pad id is the gilrs `GamepadId` index. |

Tests: `cargo test -p ss-pad`, 6 tests (connect / disconnect, face buttons, analog triggers, unfiltered sticks, D-pad axes, fold into the original `DiState` with POV 9000).

**[?]** Not run against a real pad (none attached): the actual gilrs mapping of an Xbox 360 pad (Linux evdev, browser Gamepad API) is unverified, as is the wiring into the `ss-native` / `ss-web` loops, which is done in P6b (docs/32 section 7); the loops ran without a pad attached.

### 8.4b Test with a physical pad (browser path): the standard mapping arrives as expected

Setup: a wired Xbox 360 controller on the Windows host, Chrome 155 on Windows driven from WSL, the `padweb` probe of `tools/web-test/` (wasm build of `ss-pad` + `ss-engine`; `gilrs` reads the browser Gamepad API). The native Windows build was not possible at the time: the Windows Rust toolchain has no MSVC linker (no Visual Studio Build Tools), and installing one is outside the project rules.

| Observation | Tag |
|---|---|
| The browser reports `"Xbox 360 Controller (XInput STANDARD GAMEPAD)"`, gilrs mapping source `Driver` (standard layout). | [obs] |
| Both sticks produce `AxisChanged` over the full range [-1, 1] on `LeftStickX/Y` and `RightStickX/Y`; they reach `EventInput` unfiltered (no dead zone). | [obs] |
| Face buttons arrive as `South`, `East`, `West`, `North`; shoulders as `LeftTrigger` and `RightTrigger`; `Select`, `Start`, `LeftThumb`, `RightThumb`, and the four `DPad*` buttons are reported with press and release. | [obs] |
| The triggers arrive as `LeftTrigger2` and `RightTrigger2` with analogue `ButtonChanged` values up to 1.0 (plus press and release), the case `translate` was written for. | [obs] |
| The guide button arrives as `Mode`, which `ss-pad` does not map (the original table has no such row). | [obs] |
| Folded state after pressing the D-pad: `buttons` carries the D-pad bits (e.g. `6144`); sticks fold to `left`/`right` in [-1, 1]. | [obs] |
| Native Windows build (`tools/win-run.sh`, `--pad-debug`): one pad listed, right trigger 1.00 / 0.00 at rest, stick X +1.00 to the right; these drove the first lap correctly once the picture mirror was fixed (docs/39 section 6a). | [obs] |
| Values were read from the page, not compared with a recording of the raw device: the polarity of the Y axes and the exact trigger rest values were not checked against DirectInput. | [?] |

### 8.5 Arbitrary resolutions: a 16:9 reference width, Hor+ as an option

| Piece | Behaviour |
|---|---|
| `ss-render::Renderer::resize` | reconfigures the surface, recreates the depth target at the new size, ignores a zero size, clamps each dimension to `max_texture_dimension_2d` of the adapter (also at creation). `size()` gives the effective size. |
| `ss-engine::view::extents(fov, aspect, mode)` | `FovMode::Reference`: `t = 2 tan(fov / 2)`, `H = t x (16/9) / aspect`, `W = t x 16/9` (decision C4, `0x4513e0`). `FovMode::HorPlus` (option, off): `H = t`, `W = t x aspect`. |
| `view::projection(w, h, near, far)` | Direct3D left-handed matrix, depth 0..1 (`0x50aaf0`), row-major. |
| `view::aspect(width, height)` | never divides by zero. |

Test oracle: the vertical angles of chapter 4 for a data angle of 50 degrees (63.7, 50.0, 39.1 for 4:3, 16:9, 21:9) and the Hor+ invariance. **Correction to chapter 4:** the horizontal angle of the table is **79.3 degrees**, not 79.6 (`2 atan(tan 25 x 16/9)`); the check prints both. The vertical angles are right.

**[?]** `resize` is exercised only at start-up (the native run shows a 800x600 surface and 10 frames); no real window resize, no browser. The other targets of section 7.2 (HDR scene, bloom, shadows) do not exist yet; the rule written there (express offsets in target pixels) still applies when they are added.

### 8.5b Browser test (Chromium 150, headless)

Harness: `tools/web-test/` (page, Chromium wrapper, README). Release `ss_web.wasm`: 5.4 MB (87 MB in debug).

| Observation | Tag |
|---|---|
| The release module processed by the local `wasm-bindgen` CLI (`ss/.tools/bin`) loads in Chromium; the exported `start` and `resize` are callable. | [obs] |
| With a software WebGPU adapter (SwiftShader, flags in `chromium-gpu.sh`), `start` and ten `resize(800, 450)` calls return without error. | [obs] |
| Default headless Chromium has `navigator.gpu` but no adapter. `start` now returns a clean error (`no GPU adapter: ... webgpu found no adapters`) instead of aborting on `unwrap`; `Renderer::new` returns `Result<Self, RenderError>`. | [obs] |
| The error text lists `gl support not compiled in` although the workspace enables the wgpu `webgl` feature: the WebGL2 fallback is not active in the built module. | [obs], cause [?] |
| Canvas readback (`drawImage`, `createImageBitmap`) returns transparent pixels in headless SwiftShader, immediately and 500 ms after rendering: it does not show whether the triangle is drawn. | [obs] |

**[?]** Whether the triangle appears in a real browser (WebGPU hardware or WebGL2). The test needs a visible Chrome: open `http://127.0.0.1:8765/index.html` after following `tools/web-test/README.md`.

**Update ([docs/45](45-web-build.md)).** The visible-browser check was done in Chrome 155 on Windows (hardware WebGPU, Intel Iris Xe): `start` draws the triangle, and the whole first lap of downtown (1,348 models, 71,210 draws, 184 pipelines, no build error) renders from a `Worker` onto an `OffscreenCanvas`. The WebGL2 question is answered there too: with `backend=gl` the GL backend initialises (ANGLE over Direct3D 11, WebGL 2.0) and the scene stops at the first pipeline that needs `textureLoad` on a depth texture, which GLSL cannot express (docs/45 section 7).

### 8.6 Not determined yet
- The mapping between the control screen's 12 actions and the row ids; the exact action ids of power plays, camera switch and rewind.
- The classes 2..13 (wheels) beyond their tables, and the keyboard layer.
- Where the vehicle model consumes steering (the curves `Sensitivity`, `TimeSteeringToSensitivity` of the vehicle parameters) and whether anything between the action value and the driving model adds a dead zone or curve.
- Trigger polarity and Y orientation of the Xbox 360 DirectInput driver (needs a device or the driver documentation).
- Force feedback and rumble behaviour (`Rumble/OnDrift` strings, magnitude formula at `0x40feec`).
- A test of the loops with a real pad. Wiring of `ss_pad::pump` into the native and web loops is done (docs/32 section 7); the Windows build runs through `tools/win-run.sh`.

### 8.7 Virtual controller (touch devices, decision C8): an addition, not a reproduction

The original has no touch input **[obs]** (DirectInput and one XInput rumble import, section 8.1). The wasm build adds an on-screen pad because phones and tablets have no other device (decisions C7 and C8, `docs/21`). It is an addition: it produces `PadEvent`s for a virtual pad (`TOUCH_PAD_ID`), so `EventInput`, `Pad::to_di` and the 45 rows of `XBOX360_PAD` apply unchanged. Check: `specs/checks/check_touch.py`. Pure logic: `ss-engine/src/touch.rs` (no I/O, `forbid(unsafe_code)` at the crate root). Browser glue: `ss-web/src/touch.rs`.

```mermaid
flowchart LR
  PTR["pointer events<br/>down, move, up, cancel"] --> TP["TouchPad<br/>hit test, stick vector,<br/>pointer id to control"]
  TP -->|"diff against last state"| EV["PadEvent<br/>pad TOUCH_PAD_ID"]
  EV --> EI["shared EventInput"]
  EI --> TBL["Pad::to_di + XBOX360_PAD<br/>unchanged"]
  LAY["Layout::new(w, h, insets)"] --> TP
  TP --> DRAW["2D overlay canvas"]
```

Layout (landscape, in pixels inside the viewport minus the safe-area insets; unit `u` = safe height, capped at safe width / (16/9) so a 4:3 screen keeps the arrangement; everything is anchored to the bottom corners, so any resolution works):

| Control | Region | Pad output | Action in the exe table | Tag |
|---|---|---|---|---|
| Steering stick | left 40% of the safe width, lower 0.6 u; radius 0.2 u | left stick X and Y, radial, up positive | 43 / 44 (axis halves of lX, tokens 1 / 0) | [obs] rows, [inf] names |
| Throttle ("GAS") | right-edge strip, 0.2 u wide | right trigger = 1.0 | 41 (token 5) | [obs] rows, [inf] name |
| Brake / reverse ("BRAKE") | strip left of the throttle | left trigger = 1.0 | 42 (token 4) | [obs] rows, [inf] name |
| Look back ("REAR") | top-left circle | right stick Y = -1 (down) | 56 (token 8, lRy positive half) | [obs] row, [inf] name |
| A, B, X, Y | diamond left of the strips, radius 0.095 u | buttons 0 to 3 | 11, 13, 12, 10 (first rows of the table) | [obs] rows |
| LB, RB | top-right | buttons 4, 5 | 14, 7 | [obs] rows |
| Back, Start | top centre | buttons 6, 7 | 66, 1 (Start is the first row of the table: pause / menu) | [obs] rows, [inf] pause |

**[?]** The action ids of handbrake / drift, camera switch, power plays and rewind are not determined (section 8.6): the face buttons and shoulders reach whichever rows the exe binds to them, and the labels on screen are the pad button names. Names such as "GAS" or "REAR" come from the keyboard defaults of the same rows **[inf]**; the layout is a design choice, not a measurement.

Behaviour:
- Triggers are pressure-less buttons (0 or 1); the 0.5 threshold downstream makes them digital anyway.
- No dead zone: a deflection of half a pixel gives a non-zero axis (the original applies none, section 8.1). The stick vector is clamped radially, not per axis.
- Stick origin: `StickMode::Floating` (default, **[inf]** better for thumbs) puts the origin at the touch-down point and drags it along once the finger passes the radius; `StickMode::Fixed` uses the drawn centre. Both start inside the stick region.
- Multitouch: each pointer id captures the control it landed on until it ends (sliding off a button keeps it held; two fingers on one button keep it until both leave); a second finger on the stick is ignored; a pointer outside every region is not tracked. Pointer up and pointer cancel are the same release.
- A resize or orientation change re-computes the layout and releases every touch (the regions moved).
- The pad is `Connected` when the overlay appears and `Disconnected` when it hides, so the number of pads stays free (C7).

Web glue (`ss-web`, wasm only; `touch_start(force)`, `touch_set_haptics(on)`, `touch_state()`):
- A fixed full-viewport `<canvas>` created from Rust (`web-sys` features added to the existing dependency only; no new crate). It captures all pointer events while shown (`touch-action: none`), so it is meant for the game screen; the 2D drawing is redrawn after each event.
- Shown when forced, or when `(pointer: coarse)` matches and no `gamepadconnected` event is outstanding; hidden again when a gamepad connects. Browsers fire that event only after the first pad input **[inf]**, so a pad already plugged in is noticed late.
- Safe-area insets are read from CSS `env(safe-area-inset-*)` through a hidden probe element; they are non-zero only if the page sets `viewport-fit=cover`.
- Haptics: `navigator.vibrate(12 ms)` on each button press, off by default (modern option; the original rumble is driven by game events, not by pressing controls).
- Events go to a thread-local `EventInput`; the web loop (`start_loop`, docs/32 section 7) drains the `ss-pad` / Gamepad API events into it and polls it with `Input::poll` once per update.

Tests: `cargo test -p ss-engine`, 17 tests in `touch.rs`: stick extremes and release (fixed), radial clamp, no dead zone, floating origin travelling, steering / throttle / brake / look-back / eight buttons through the real table, two simultaneous touches, second finger on the stick, two fingers on a button, slide-off, cancel and unknown pointers, resize re-layout, layouts inside the safe area without overlap for six resolutions and insets, degenerate viewport, disconnect.

Browser: `tools/web-test/touch.html` loads the release wasm in headless Chromium 150, calls `touch_start(true)` and sends synthetic `PointerEvent`s to the overlay; four assertions on `touch_state()` (pad connected, throttle, steering with a second finger while throttle is held, release) pass **[obs]**.

**[?]** Not verified: a real touch screen or phone (real multitouch, `pointercancel` from the OS, system gestures at the screen edges), the visual rendering of the overlay (no screenshot taken), the `(pointer: coarse)` auto-show on a device (the headless run reports `coarse=false` and uses `force`), `env(safe-area-inset-*)` on a notched device, `navigator.vibrate` (not on iOS Safari), and the ergonomics of the layout.

### 8.8 Command-line flags of `ss-native` (display and adapter)

| Flag | Value | Default | Effect |
|---|---|---|---|
| `--display-rate` | `original`, `match`, `uncapped` or Hz (`144`, `143.9`) | `original` (30 Hz) | display-rate setting, clamped to the monitor rate (decision C9, `docs/32`) |
| `--adapter` | `auto`, an index, or a name substring | `auto` | adapter override; `SS_ADAPTER` is the environment equivalent, the flag wins (decision C10) |

| `--audio-test` | seconds | off | with `--features audio` on Windows: plays a scripted sound feed through the default output device, prints the callback counters, exits (docs/42 section 5.4) |
| `--music-track` | `1`..`15` | `1` | which `InGame_Track_NN` music event set the race uses (the original's choice per level is not decoded) |

Environment: `SS_FRAMES=<n>` exits after n frames and prints the rate report, `SS_SPIN_MS=<ms>` overrides the spin tail of the timer pacing. Both flags accept `--flag value` and `--flag=value`. The first other argument is still the `.ark` archive. An unknown `--option` exits with code 2. At start, the adapter list, the choice, the monitor rate, the offered rates and the plan are printed.

### 8.9 Sound and web polish in the platform layers (task P19)

- **Sound.** `ss-native` (feature `audio`, Windows) and `ss-web` implement `ss_audio::backend::AudioBackend`'s role with the same `GameAudio` director fed by `ss_sandbox::audio::Feeder` once per simulation tick: cpal/WASAPI on the native side (device, banks and counters in `ss-native/src/audio.rs`), a `ScriptProcessorNode` on the page in the browser, with the worker broadcasting the packed feed because a worker has no `AudioContext`. Measured: cpal 100 callbacks per second with no deadline miss, WebAudio 23.4 blocks per second with no miss; the browser context starts `suspended` and needs a user gesture ([`docs/42`](42-audio.md) section 5). `tools/win-run.sh` takes `SS_FEATURES=audio`.
- **Browser polish.** `ss-web` now has a `Storage` for the settings over `localStorage` (page) and `postMessage` (worker, which has none), the settings screen and the menu flow in the worker (`lap.html?menu=1`) with the level list limited to the archives picked, a canvas that follows the window and `devicePixelRatio` (`size=WxH` overrides it), and a touch overlay that reads mode, scale, opacity, left-handed layout and haptics from the stored settings ([`docs/45`](45-web-build.md) section 10, [`docs/47`](47-frontend-settings.md)). This supersedes the remarks of sections 8.5b and 8.7 that the overlay does not read the touch options and that `lap_resize` is not wired; `touch_state()` now reports the last (touch) pad.

## 9. Errors

| What | Cause | Fix |
|---|---|---|
| `cargo check` of the native crate succeeded but the binary panicked at launch: "No wgpu backend feature... enabled" | `default-features = false` at workspace level, no native backend enabled; `check` does not catch it | `ss-native` adds `vulkan`, `gles`, `dx12`, `metal` |
| `frame.present()` no longer exists | `wgpu` 30 API: presentation through the queue | `self.queue.present(frame)` |
| `find / -name ...` call moved to the background after 120 s | search over the whole disk (including `/mnt/c`), careless shortcut | path found with a targeted `ls`/`find` in the installation folder |
| `pkill -f "find / -name"` killed the agent's own shell (code 144) | the pattern matched the command line of the agent's own shell | rerun without `pkill`; build redone |
| `/usr/bin/time -v` printed nothing; memory peak not measured | output filtered by `grep`; binary possibly absent | not fixed: measurement left as **[?]** |
| Native launch: three different results for the same command (success, `NoCompositor`, Vulkan error "Surface does not support the adapter's queue family" with the x11 backend) | WSLg unstable at times **[?]**; llvmpipe via XCB without presentation support **[?]** | not fixed: only the Wayland+Vulkan/GL success is asserted. No automatic fallback implemented |
| `gilrs` added to the `Cargo.toml` of `ss-native` without being used | anticipation | removed (YAGNI); it was added back as the `ss-pad` crate, see section 8.4 |

## 10. Questions
- **Q1** The browser: is async `Storage` enough, or is a synchronous path via Worker (`FileReaderSync`) also wanted to simplify archive loading? Answered by docs/45 section 2: the async `Storage` cannot feed the synchronous `ArkSource` of the sandbox, the worker path is the one that runs.
- **Q2** ~~Who verifies `ss-web` in a browser~~ Answered in section 8.5b and docs/45 (headless run, then Windows Chrome with a hardware adapter, the touch overlay and the first lap). Original text: a visible-browser check of the triangle and the WebGL2 fallback remain.
- **Q3** Which color chain to reproduce (sRGB/gamma, HDR + tone mapping, `cSSColourCube`)? The skeleton writes in linear without conversion.
- **Q4** ~~Constant vertical or horizontal FOV on ultra-wide?~~ Answered by decision C4 (`docs/21`, chapter 4 of the review): width fixed for 16:9, "Hor+" is an option, off by default. Implemented in `ss-engine/src/view.rs`.
- **Q5** Keep the `ss-render` → `ssark` link mentioned in `docs/11` or let it disappear (current state)?
- **Q6** ~~Exact gamepad thresholds and mapping in the original exe~~ Answered in section 8.1 (no dead zone, threshold 0.5, 45 binding rows); the `gilrs` blocker is in `docs/QUESTIONS.md`.

## What this note settled

| Question | Answer | Mark |
|---|---|---|
| Does the workspace build natively and for wasm? | yes, `cargo check --workspace` and `--target wasm32-unknown-unknown` | **[obs]** |
| Where do native and web diverge? | the `Surface` and the `Storage` only; `Storage` is `async` because `Blob.arrayBuffer()` is | **[inf]** |
| Does the original read the pad through XInput? | no: DirectInput 8; XInput is one import (ordinal 3), a rumble call at `0x40fe4f` | **[obs]** shape, **[inf]** identity |
| Does the original apply a dead zone? | no: the software value is 0.0 at every store (`0x40f400`, `0x4033a0`, `0x40f762`) | **[obs]** |
| At which value is an analog input pressed? | above 0.5 (`0xba0ec4`) | **[obs]** |
| What happens to an unknown pad in the original? | class 1, table 1 has no bound row, so it does nothing until bound; the port binds every pad with table 0 (C7) | **[obs]** |
| Does the standard browser mapping match what `ss-pad` expects? | yes, on a wired Xbox 360 pad in Chrome 155 | **[obs]** |

**What is not known yet.** Trigger polarity and Y orientation of the Xbox 360 DirectInput driver; whether anything between the action value and the driving model adds a dead zone or curve; the mapping between the control screen's 12 actions and the row ids; force-feedback behaviour; the colour chain to reproduce (Q3); a real touch screen and the physical pad on the first-lap page. The full list is section 8.6 and the touch limits of section 8.7.
