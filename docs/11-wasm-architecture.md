# 11 — Planning a browser version (WebAssembly)

New user requirement: the graphics layer must be compilable to wasm to play in a browser. This is not an
end-of-project addition: it constrains the choices **from now on**.

## Decisions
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

## Proposed crate split
- `ssark` — formats (pure, no I/O): **already compiles for `wasm32-unknown-unknown`** (verified).
- `ss-engine` — game logic, no files or window, talking to traits (`Storage`, `Input`, `Audio`).
- `ss-render` — `wgpu`, no platform dependency.
- `ss-native` / `ss-web` — trait implementations (files + winit / `wasm-bindgen` + fetch/File API).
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

Rule: no `std::fs`, `std::thread` or `Instant::now` in the core crates.

## Done so far
- `rustup target add wasm32-unknown-unknown`, `cargo check --lib --target wasm32-unknown-unknown` on `ssark`: OK.
- `ssark::decode` / `stored_range` added (range reading); `read_entry` reuses them; native extraction
  unchanged (21/21 on `frontendpowerplays.ark`).
