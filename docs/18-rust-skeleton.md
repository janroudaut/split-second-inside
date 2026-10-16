# 18 — Rust workspace skeleton (native + WebAssembly, `wgpu`)

Task T8 (skeleton) and plan T9 (gamepads, resolutions, shaders). Code in `ss/` (standalone workspace, no `Cargo.toml` at the project root). Marks: **[obs]** observed/executed, **[inf]** deduced, **[?]** not verified.

## 1. Result in one sentence
**[obs]** The workspace compiles natively and for `wasm32-unknown-unknown`; a WGSL triangle is displayed in a `winit` window under WSLg (software GPU `llvmpipe`, Vulkan). **[?]** Nothing was run in a browser: `ss-web` is verified at compile time only.

## 2. Structure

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

**[obs]** `ss-render` does not depend on `ss-engine` (unlike the diagram of `docs/11`, where it depended on `ssark`): there is no reason to link them as long as the renderer consumes no game data. **[inf]** This link will come with meshes/textures.

| Crate | Content **[obs]** |
|---|---|
| `ss-engine` | `trait Storage` (`async read_range(name, range)`), `read_table` and `read_entry` (on top of `ssark::parse_table`/`stored_range`/`decode`), `trait Input` + `InputState`/`Pad`, `dead_zone`. No I/O. |
| `ss-render` | `Renderer::new(&Instance, Surface, w, h)`, `resize`, `render`. The triangle and the background are drawn by `triangle.wgsl` (hard-coded vertices, `vertex_index`). Does not create the surface: the caller supplies it (window on native, canvas on the web). |
| `ss-native` | `FileStorage` (`std::fs`, seek + read_exact), `winit` 0.30 loop (`ApplicationHandler`), argument = `.ark` archive whose table is listed. `SS_FRAMES=N` quits after N frames (test). |
| `ss-web` | `#![cfg(target_arch = "wasm32")]`; `start(canvas)`, `resize(w, h)` exported by `wasm-bindgen`; `BlobStorage` (`File.slice` + `arrayBuffer`). |

## 3. Native and web flow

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

## 4. Minimal render pipeline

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
| `gilrs` | not added | **[obs]** removed from the skeleton: unused. **[?]** On Linux, probable dependency on `libudev`; not verified. |

Edition 2024, resolver 3. **[obs]** The `wgpu` 30 API diverged from the previously known one: `multiview_mask` in `RenderPipelineDescriptor`, `depth_slice`, `CurrentSurfaceTexture` (enum, not `Result`), `Queue::present`, `request_adapter` returns a `Result`.

## 6. Verifications run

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
- **[obs]** The produced `ss_web.wasm` is **not usable as is** in a browser: the `wasm-bindgen` CLI is required. Missing command (not run, global installation forbidden), version to align with the crate: 
  `cargo install wasm-bindgen-cli --version 0.2.129` then `wasm-bindgen --target web --out-dir pkg target/wasm32-unknown-unknown/release/ss_web.wasm`, then a page that imports `pkg/ss_web.js` and calls `start(canvas)`. **[?]** Chain not tested.
- **Memory [?]**: the peak RSS of `rustc` was not measured (`/usr/bin/time -v` printed nothing). Available before: ~5.4 GB; no compilation was interrupted and none brought the machine down. `ss/target` weighs 2.7 GB on disk (native + wasm, debug).

## 7. Plan T9

### 7.1 Xbox gamepads (`gilrs`)
1. **[inf]** `Input` trait (already in place): `poll() -> InputState`. Native and web each provide a `gilrs` implementation; the engine sees only `Pad` (sticks `[-1,1]`, triggers `[0,1]`, button mask `button::*`).
2. Standard Xbox mapping: left/right sticks = `Axis::LeftStickX/Y`, `RightStickX/Y`; triggers = `LeftZ`/`RightZ` or buttons `LeftTrigger2`/`RightTrigger2` depending on the platform (**[?]** to verify: native XInput gives axes, the "standard" Gamepad API gives analog buttons); A/B/X/Y, LB/RB, Start/Back = buttons `South/East/West/North`, `LeftTrigger`/`RightTrigger`, `Start`/`Select`. Y convention: invert `Y` so that up is positive.
3. Dead zones: `dead_zone` (radial with rescaling, threshold `DEAD_ZONE = 0.15`) is already written and tested. **[?]** Original thresholds (XInput recommends 7849/32767 left, 8689/32767 right, 30/255 triggers) to compare with the game's behavior: the exe imports XInput 1.3 (`docs/15`), the `XInputGetState` call and its thresholds can be read in the binary.
4. Hot plug/unplug: `gilrs::Event::Connected/Disconnected` → `InputState.pads` changes size; the engine never assumes a fixed number.
5. Vibration: out of scope as long as the game does not use it **[?]** (to verify in the exe).
6. Test: replay synthetic event sequences in `ss-engine`; manual test with a real gamepad on native (Windows) and in a browser (the Gamepad API requires a first button press).

### 7.2 Arbitrary resolutions
1. **[obs]** The surface is reconfigured on every `Resized` (`Renderer::resize`, 0 ignored). Dimensions are never hard-coded in the engine.
2. Steps: (a) all off-screen renders (depth, HDR scene, shadows, post-processing) are created by a factory taking `(width, height, scale factor)` and recreated in `resize`; (b) the projection takes the surface ratio (constant vertical FOV, or constant horizontal: choice to make, see Q4); (c) the interface (Scaleform in the original, `docs/15`) is scaled independently of the 3D; (d) limits: `Limits::max_texture_dimension_2d` of the adapter (fallback WebGL2: 2048 by default without `using_resolution`).
3. **Size-dependent effects [inf]** (classes `cSSBloomEffect`, `cPostProcessManager`, `cRenderTargetManager`; **[?]** no shader read): bloom and blurs usually operate on reduced targets (1/2, 1/4) and texel offsets of `1/width`; they will have to be expressed in target pixels, not in constants, otherwise the halo becomes thinner at high resolution. SSAO/depth of field, if present, also depend on the pixel. Shadows depend on the camera, not on the resolution.
4. To do in a second phase: MSAA (sample count verified per format), internal render scale, fullscreen/resizing via `winit`; on the web, CSS canvas vs physical pixels (`devicePixelRatio`).

### 7.3 Rewriting the 931 shaders
**[obs]** These are `vs_3_0`/`ps_3_0` (D3D9 bytecode); `docs/15` §7: "material, shader combination" organization (`cMaterialComboManager`). Steps, without rewriting them here:
1. **Inventory**: extract the 931 blobs (`ssark`), deduplicate by hash, group them by family (technique/constants name if recovered) and by frequency of use in the levels.
2. **Disassemble**: local tool (a library reading the token stream, inverse of `D3DXAssembleShader`; write a small SM3 disassembler in Rust or reuse an existing tool **[?]** to choose; the SM3 format is publicly documented).
3. **Understand the inputs**: constant table (CTAB in the bytecode), `c#` registers, vertex semantics (`POSITION`, `TEXCOORD`...), samplers. This gives the signature to reproduce in WGSL.
4. **"Material" abstraction** in `ss-render`: a material = WGSL module + bind group layout (per frame, per material, per object) + render state (blending, depth, culling). A `MaterialCombo` selects the variant (`override` specialization constants or source permutations) instead of 931 hand-written pipelines **[inf]**.
5. **Translation**: per family, the most frequent first (lit opaque, sky, water, particles, post-processing), WGSL hand-written from the disassembly; automatic SM3→WGSL generator only if the families turn out to be numerous and regular **[?]**.
6. **SM3 vs WGSL particularities**: no implicit gradient `tex2D` in non-uniform control flow (WGSL requires uniformity for `textureSample`); `clip`/`texkill` → `discard`; `[0,1]` ranges of the D3D9 half-texel (0.5 px offset); D3D depth convention `[0,1]` identical to `wgpu`; screen Y inverted between D3D9 and wgpu clip-space; matrix register order (row-major vs column-major).
7. **Verification**: reference images from the original game (screenshots on Windows taken by the user) compared with an image metric; a test bench of one material at a time on a known object.
8. **Textures**: DXT → BC1/3 if `texture-compression-bc`, otherwise a CPU decoder (`docs/11`).

## 8. Errors

| What | Cause | Fix |
|---|---|---|
| `cargo check` of the native crate succeeded but the binary panicked at launch: "No wgpu backend feature... enabled" | `default-features = false` at workspace level, no native backend enabled; `check` does not catch it | `ss-native` adds `vulkan`, `gles`, `dx12`, `metal` |
| `frame.present()` no longer exists | `wgpu` 30 API: presentation through the queue | `self.queue.present(frame)` |
| `find / -name ...` call moved to the background after 120 s | search over the whole disk (including `/mnt/c`), careless shortcut | path found with a targeted `ls`/`find` in the installation folder |
| `pkill -f "find / -name"` killed the agent's own shell (code 144) | the pattern matched the command line of the agent's own shell | rerun without `pkill`; build redone |
| `/usr/bin/time -v` printed nothing; memory peak not measured | output filtered by `grep`; binary possibly absent | not fixed: measurement left as **[?]** |
| Native launch: three different results for the same command (success, `NoCompositor`, Vulkan error "Surface does not support the adapter's queue family" with the x11 backend) | WSLg unstable at times **[?]**; llvmpipe via XCB without presentation support **[?]** | not fixed: only the Wayland+Vulkan/GL success is asserted. No automatic fallback implemented |
| `gilrs` added to the `Cargo.toml` of `ss-native` without being used | anticipation | removed (YAGNI); will be added in T9 |

## 9. Questions
- **Q1** The browser: is async `Storage` enough, or is a synchronous path via Worker (`FileReaderSync`) also wanted to simplify archive loading?
- **Q2** Who verifies `ss-web` in a real browser (WebGPU, WebGL2 fallback)? It needs the `wasm-bindgen` CLI and a local static server; permission to install the tool in the project?
- **Q3** Which color chain to reproduce (sRGB/gamma, HDR + tone mapping, `cSSColourCube`)? The skeleton writes in linear without conversion.
- **Q4** Constant vertical or horizontal FOV on ultra-wide? Depends on the behavior of the original game **[?]**.
- **Q5** Keep the `ss-render` → `ssark` link mentioned in `docs/11` or let it disappear (current state)?
- **Q6** Exact gamepad thresholds and mapping in the original exe (reading `XInputGetState` and `PlayerInput`): to entrust to the analysis session.
