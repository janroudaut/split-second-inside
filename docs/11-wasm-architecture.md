# 11 — Planning a browser version: what a WebAssembly target forbids, and what it forces on the architecture

**The constraint.** A new requirement arrived after the first formats were decoded: the graphics layer must compile to wasm so the game can be played in a browser. The original is a 2010 Direct3D 9 executable with Havok 5.5 and FMOD linked in ([01](01-first-contact.md), [22](22-middleware-usage.md)); none of that runs in a browser tab. This note asks **which choices a `wasm32-unknown-unknown` target rules out, and what architecture keeps both targets (native and web) on the same code**. The requirement is not an end-of-project addition: it constrains the choices from this point on.

> Provenance: written by Claude under human direction. This planning note carries no measurement tags of its own; the figures come from the checks it names, and the one build result (`ssark` compiles for wasm) was run, not inferred. Tags used below: **[inf]** inferred, **[ctx]** general historical knowledge, never measured here (**[ctx?]** when uncertain). The crate work that followed is in [18](18-rust-skeleton.md); the web build itself is in [45](45-web-build.md).

## 1. Where the original stops being portable

Three facts of the original decide most of the table below.

- **The shaders are D3D9 bytecode.** The game carries 1,271 `.cxf` shaders (1,280 by magic; corrected from 931, `check_cxf_links.py`), all Direct3D 9 Shader Model 3 (`vs_3_0` / `ps_3_0`). **[ctx]** Shader Model 3 bytecode is the Direct3D 9 shader format, and WebGPU consumes neither it nor the D3D9 API. They cannot be used as is: they must be disassembled and then ported.
- **Physics is a statically linked, proprietary library.** Havok 5.5 is linked into the executable and its source is not available. A rewrite is the only way to get it into wasm, and its behaviour will differ from the original.
- **The data is 6.9 GB and belongs to the user.** `resident.ark` alone is 833 MB, while wasm32 addresses 4 GB at most. The data therefore cannot be embedded in the page, and cannot be loaded whole either.

## 2. The decisions

| Topic | Choice | Why / consequence |
|---|---|---|
| Rendering | `wgpu` + `winit` | a single API: Vulkan/DX12/Metal natively, WebGPU (WebGL2 fallback) in the browser. No D3D9. Arbitrary resolution = resizable surface ("high resolutions" goal). |
| Shaders | to be rewritten in WGSL | the 1,271 original shaders (corrected from 931, `check_cxf_links.py`) are D3D9 SM3 bytecode (`vs_3_0`/`ps_3_0`), unusable as is. They must be disassembled, then ported. A "material/shader" abstraction layer is needed rather than direct calls. |
| Textures | DXT → BC1/BC3, RGBA8 fallback | WebGPU exposes BC only through the `texture-compression-bc` feature (absent on many mobile devices): CPU fallback decoder. |
| Data | **never embedded** | the game weighs 6.9 GB and belongs to the user. The browser reads its local files (folder picker / File System Access API), uploading nothing. |
| Archive reading | by ranges | wasm32 = 4 GB max, `resident.ark` = 833 MB: the table is read, then only the ranges of the needed entries (`File.slice`). This is why `ssark` exposes `stored_range` + `decode`. |
| Physics | rewrite (e.g. `rapier`) | Havok 5.5 is proprietary and statically linked; rapier compiles to wasm but its behavior will differ from the original. Large undertaking, to be isolated behind a trait. |
| Audio | Web Audio / `kira` | FMOD (`.fsb`/`.fev` banks) must be decoded in-house. |
| Controllers | Gamepad API via `gilrs` | the browser's "standard" mapping covers recent Xbox controllers: same abstraction for native and web, which serves the initial goal. |
| Threads | avoid | wasm threads = `SharedArrayBuffer` + COOP/COEP headers on the server side. Single-threaded game loop, async for I/O. |

**[inf]** Two of these rows trade fidelity for reach and are the ones to revisit if the goal "reproduce the original first" is at stake: the physics (a different engine behind a trait) and the shaders (a port, not a transcription). Both are isolated behind an abstraction so that the original behaviour can be reimplemented later without touching the callers.

## 3. The crate split that makes the rule enforceable

The rule is simple: **no `std::fs`, `std::thread` or `Instant::now` in the core crates**. Files, time and threads are exactly what differs between a desktop process and a browser tab, so the core crates talk to traits and the two platform crates implement them.

- `ssark`: formats (pure, no I/O). **Already compiles for `wasm32-unknown-unknown`** (verified).
- `ss-engine`: game logic, no files or window, talking to traits (`Storage`, `Input`, `Audio`).
- `ss-render`: `wgpu`, no platform dependency.
- `ss-native` / `ss-web`: trait implementations (files + winit / `wasm-bindgen` + fetch/File API).

```mermaid
flowchart TD
  native["ss-native<br/>files + winit"] --> engine
  web["ss-web<br/>wasm-bindgen + File API"] --> engine
  native --> render
  web --> render
  engine["ss-engine<br/>logic, traits Storage / Input / Audio"] --> ssark["ssark<br/>formats, no I/O"]
  render["ss-render<br/>wgpu"] --> ssark
  classDef core fill:#e8f4ea,stroke:#3a7d44
  class engine,render,ssark core
```

## 4. Done so far

- `rustup target add wasm32-unknown-unknown`, then `cargo check --lib --target wasm32-unknown-unknown` on `ssark`: OK.
- `ssark::decode` / `stored_range` added (range reading); `read_entry` reuses them; native extraction unchanged (21/21 on `frontendpowerplays.ark`).

## What this note settled

| Question | Answer |
|---|---|
| Can the original shaders be reused in a browser? | no: 1,271 D3D9 SM3 bytecodes, to be disassembled and ported to WGSL |
| How does a 6.9 GB game run in a tab? | it does not load it: range reads on the user's local files, nothing uploaded |
| What stays identical across targets? | `ssark`, `ss-engine`, `ss-render`; only `ss-native` / `ss-web` differ |
| What must the core crates never call? | `std::fs`, `std::thread`, `Instant::now` |
| Does the format layer already build for wasm? | yes, `cargo check --lib --target wasm32-unknown-unknown` on `ssark` |

**What is not known yet.** How close `rapier` can be brought to the original's Havok behaviour (it will differ; the gap is not measured); whether the BC-less fallback decoder is fast enough on the devices that need it; which browsers will grant the File System Access API in practice. None of these is settled by this planning note.
