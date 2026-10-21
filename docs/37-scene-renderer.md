# 37 — The scene renderer: reading a deferred pipeline out of one executable (`ss-scene`, task P5d)

**The question.** Chapters [29](29-renderer-core.md) and [35](35-render-states.md) left three things open: which render targets a pass draws into, at what size and format, and in what order the whole frame runs. Without them, there is nothing to draw a level into. **What does the original's frame look like from the first clear to the present call, and can a wgpu renderer replay it with the original's own models, materials and shaders?** The constraint is the usual one: the passes are not described by any data file, so the answer comes from a render-graph builder in the executable, a scene function whose call sites were checked one by one, and a G-buffer whose channel meaning has to be read from debug toggles.

> Provenance: written by Claude under human direction. Code in `ss/ss-scene/` (new workspace member), check `specs/checks/check_scene_renderer.py` (44 statements), tests `ss/ss-scene/src/{graph,state,pipeline}.rs` (8 unit tests), `tests/vertex.rs` (vertex-shader numeric check) and `tests/level.rs` (pipelines for the levels, run by the check on all 11). Tags: **[obs]** measured by the check on the exe or by a test on the game data; **[inf]** deduced; **[?]** open; **[ctx]** general historical knowledge, never measured here (**[ctx?]** when uncertain). The exe addresses are those of the build in `analysis/`. This chapter closes the render-target and viewport points left open by `docs/35` section 11 and builds the renderer that `docs/29` section 6 listed as missing.

> **Update (docs/40):** the lighting stage `0x88c180` is decoded (section 4 of docs/40: the `ss_global_light_pass` combination, its registers and the real G-buffer packing, which replaces the channel guesses of section 2.3 below), the sky object is drawn, and `Scene::render_all` is split into `render_gbuffer` and `render_forward`. See [40](40-lighting.md).

**[ctx]** Deferred shading, which lays down albedo, normals and depth in several render targets first and lights them afterwards, was an established technique on the consoles of 2009-2010. **[ctx]** Direct3D 9 hardware could write up to four colour targets in one draw (multiple render targets), which is what a three-target G-buffer needs. **[obs]** The exe is built that way: three `A8R8G8B8` targets and a depth target (section 2), lit in a separate stage.

## 1. The targets come from a render graph and the frame follows one fixed call order

**[obs]** The targets of the passes are declared by a *render graph* that `0xa06f80` builds in one of three kinds; `0x470b60` (it copies the nine-word video block to `0xd56648` first, so it is the video-mode reset **[inf]**) rebuilds kind 2 (`0xa06de0`). Its deferred part is `GBuffer_RT`: three `A8R8G8B8` colour targets (`g_color_0..2`) and a depth target at the render size (section 2). The pass keys `opaque`, `opaquebackdrop`, `alphatest`, the four decals, the sky and `posh_alpha` draw between `0x4b8870` and `0x4b89c0` into that group (`pre_zed` too when the tweak `Rendering/Render Sector Pre-Z` is on, which it is not by default); the lighting stage `0x88c180` follows and writes the full-size half-float target `color`, on which `alpha` and `corona` draw afterwards. `color` is the `Scene` target that `docs/29` could not identify. The crate `ss-scene` takes models from `ss-assets`, materials from `ss-materials`, shaders from `ss-shader` and the state sets of `docs/35`, builds one wgpu render pipeline per distinct (pass, vertex shader, pixel shader, vertex declaration) and records the G-buffer and forward phases in the original order. For the static models of the 11 levels every combination that the data uses builds a pipeline on a software adapter (1,347 pipelines, summed per level, 0 failures); no image is verified (section 6).

## 2. Render targets and viewports: a graph declares them, the code binds them

### 2.1 One builder declares the nodes; the draw order lives elsewhere

```mermaid
flowchart TD
  reset["0x470b60 (video-mode reset, inferred)<br/>push 2; call 0xa07260"] --> k2["kind 2: builder 0xa06de0"]
  load["0x415480 FrontEndLoadState<br/>0xa06f80(2, 0)"] --> k2
  other["four other callers<br/>0xa06f80(0, x)"] --> k0["kind 0: 0xa06f10<br/>frame buffer only"]
  k2 --> G["GBuffer_RT 0xb21610"]
  k2 --> S["shadow maps 0xb20db0, 0xb210c0<br/>shadow_edge 0xb212e0"]
  k2 --> R["reflection 0xb20790<br/>planar 0xb209d0"]
  k2 --> L["lighting 0xb217c0"]
  k2 --> F["forward_alpha 0xb20c30<br/>GPUGeometry 0xb21520"]
  k2 --> P["post targets 0xae82d0<br/>PostProcessFinish 0xae7a50"]
  k2 --> FB["frame buffer 0xa073f0"]
  G -->|"g_color_0..2, g_depth"| L
  S -->|"shadow (mask_16th)"| L
  L -->|"color, depth"| F
  R -->|"reflection1/2"| F
  F --> P
  P --> FB
```

**[obs]** `0xa06f80(kind, flag)` selects a builder with a switch on its first argument: kind 0 builds `frame_buffer_0` (`color_front_fb`, `depth_front`, `stencil_depth_fb`, `0xa073f0`) and nothing else; kind 1 (`0xa06c80`, 16 builder calls) and kind 2 (`0xa06de0`, 17) declare the same groups of nodes with different arguments. Callers: four pass kind 0 or a variable, `0x415480` passes 2, and `0x470b60` calls `0xa07260` with 2. Kind 1 is stored in the switch but no static call selects it. The builders are not executed in draw order: they declare nodes (named passes with inputs, outputs and attachments); the draw order is the scene renderer's (section 3).

### 2.2 Nodes, sizes and formats **[obs]**

`W x H` is the render size, the pair `[0xd56648]`, `[0xd5664c]` (both doubled when `[0xd0f7e8]` is 3, initial value 1). The engine format code goes through the switch `0x9fb8e0` (`docs/review/04` section 3.5): 9 and 4 give `A8R8G8B8`, 8 `R32F`, 0x13 `A16B16G16R16F`, 0x16 and 0x17 `D24S8`; a depth entry whose byte `+0xd4` is set (the default of every entry, `0x9fa730`) takes the probed depth-texture format `[0xd64708]+0xb54` instead (INTZ and the like, `docs/33` section 4.2).

| Node (builder) | Size | Format | Role |
|---|---|---|---|
| `g_color_0`, `g_color_1`, `g_color_2` (`0xb21610`, slots 1..3) | W x H | code `[0xd63da0]` = 9: `A8R8G8B8` | the three targets of `GBuffer_RT` |
| `g_depth` (slot 0) | W x H | code `[0xd63da4]` = 23: probed depth texture, `D24S8` otherwise | G-buffer depth, sampled by the lighting stage |
| `color` (`0xb217c0`, slot 1) | W x H | 0x13: `A16B16G16R16F` | output of `lighting`, target of `forward_alpha` and `GPUGeometry`; the `Scene` target of `docs/29` |
| `depth` | W x H | depth | scene depth (the frame buffer's `depth_front`), or `g_depth` in mode 2 |
| `mask_4th`, `mask_depth_4th`, `mask_16th` (`0xb212e0`) | W/2 x H/2, W/2 x H/2, W/4 x H/4 | default colour (9), depth | `shadow_edge`, `shadow_edge_downsample`; `mask_16th` is the `shadow` input of `lighting` |
| `DepthMapWxH_n` (`0xb20db0`) | kind 1: 1024 x 3072 (or two 1024 x 1024 when `[0xd98459]` is set); **kind 2: 1 x 3** | 0x16: depth; mode 2 adds `DepthMap..._Color` (code 4, `A8R8G8B8`) | shadow maps |
| `DepthMap512x512_0/1` (`0xb210c0`) | kind 1: 512 x 512; **kind 2: 2 x 2** | 0x16: depth | local shadows |
| `particle_shadow_map(_final)` (`0xae79a0`) | the size argument (kind 2: 1) | 0x13 (mode 1: 0x11 and 0xf) | particle shadows |
| `reflection1`, `reflection2` (`0xb20790`) | 512 x 512 in mode 1, 768 x 384 in modes 0 and 2; width halved on the flag | colour default (9), 4 in `+0xa8`; depth | reflection maps |
| `planar_reflection_color/_depth` (`0xb209d0`) | W/4 x H/4 | 0x13; depth | planar reflection (kind 2 only) |
| `lowres_color`, `lowres_depth` (kind 1 `0xae74e0`; kind 2 uses `0xae7740`, not read) | 3W/4 x 3H/5 | 0x13; depth | low-resolution particles |
| `hud_color` (kind 1 `0xb1c540`; kind 2 uses `0xb1c650`, not read) | 512 x 288 (256 x 128 on the flag) | default | HUD pass |

- **[obs]** In kind 2 the shadow maps are dummies (1 x 3, 2 x 2), the local shadows are not bound to `GPUGeometry` (its argument is 1), the reflections have no second map and `b20db0`'s fifth argument is 1. Whether the game draws its shadows through another route is **[?]**: the shadow passes have callers (`0xac5aa0`, `0x4648f0`, `0x78b260`), but no other code declares a `DepthMap` node, so the effective shadow-map size is not established. A faithful reimplementation takes the sizes of kind 1 as the working hypothesis and leaves the choice to the supervisor.
- **[?]** The word every builder tests (`*param_2`: 0 takes `depth_restore`, 1 the `spu_*` names of a console path, 2 dummy `DepthMap*_Color` targets) is filled by the callback glue of `0xa06f80` / `0xa07260`; which value the PC build holds was not traced. On a D3D10-class GPU with INTZ the exe's depth-texture mode byte is 1 (`docs/33` section 4.2), which is not necessarily this word.

### 2.3 `GBuffer_RT` is bound once per frame, and its channels are named by debug toggles

**[obs]** `[0xd6f840]` is the deferred-renderer object (constructor `0x888fa0`, which also registers the constant set `ss_deferred_gbuffer_globalFace`); `0x888e80` stores the group found under the name `GBuffer_RT` at its offset 0. `0x4b8870` calls `0x888ef0`, which unbinds the 16 texture stages, calls the group's set-targets method `0x5139b0` (colour surfaces at `+0x64 + 4i` with their count at `+0x60`, depth at `+0x74`, each marked in a bit set; `[device+0x1c]` becomes the group) and then the clear `0x513b70`. The sampling side reads `+0x78 + 4i` and `+0x88` of the group (`0x888e60`, `0x888e70`) **[inf]**: the textures of the same targets. When `[this+0xc]` is 0 (no deferred rendering) `0x4b8870` only clears the argument target (`0x50e0b0`, flags 3). `0x4b89c0` undoes the three colour-write scopes and calls `0x888eb0` (unbind).

**[obs]** The clear flags are 6 plus 1 when the second argument is non-zero: `0x4b8870` passes 0, so depth (1.0) and stencil are cleared and colour is not. The four tweak floats `Lighting/Debug/GBuffer/f..i` (clear colour, range 0..1, BSS, written by nothing else) would give (0, 0, 0, 0) and are unused with the flag at 0.

**[obs]** The five debug toggles `Lighting/Debug/GBuffer/a..e` (`[0xd71660]` to `[0xd71680]`, BSS bool tweaks) clear bits of the write masks that `0x4b8870` sets with `ColorWrite(r, g, b, a, target)` on RT0..RT2; the grouping is exact, the names are the exe's, and the meaning of a channel is **[inf]** from the toggle that clears it:

| Target | r | g | b | a |
|---|---|---|---|---|
| RT0 `g_color_0` | albedo.r (`a`) | albedo.g (`a`) | albedo.b (`a`) | unlit (`b`) |
| RT1 `g_color_1` | normal.x (`c`) | normal.y (`c`) | normal.z (`c`) | unlit (`b`) |
| RT2 `g_color_2` | unlit (`b`) | specular (`e`) | motion.x (`d`) | motion.y (`d`) |

The packing of the normal (three unorm bytes, so encoded) and of the motion vector is **[?]**; the post-processing blur reads `gbuffer_MotionID` (`docs/review/04`).

### 2.4 Which pass draws into which target

| Pass keys | Target set | Evidence |
|---|---|---|
| `opaque`, `opaquebackdrop`, `alphatest`, `decal_alphablend`, `decal_add`, `decal_mul`, `decal_alphatest`, `skydome`, `posh_alpha` (and `pre_zed` when its tweak is on) | `GBuffer_RT` (3 x `A8R8G8B8` + depth) | **[obs]** the calls sit between `0x4b8870` and `0x4b89c0`; the colour masks of `docs/35` section 6 are per target of this group |
| `alpha`, `corona` | `color` (`A16B16G16R16F`) with the scene depth | **[inf]** they run after `0x88c180` (lighting); the node `forward_alpha` outputs `color` and `depth`; their masks name RT0 only |
| `shadow_opaque`, `shadow_alphatest` | a `DepthMap` target | **[inf]** |
| `opaque_reflection`, `alphatest_reflection` | `reflection1/2` | **[inf]** |

A pixel shader that writes `oC0` only (23,283 `opaque` entries, `docs/35` section 7) sits in the G-buffer group with RT1 and RT2 unwritten; WebGPU rejects a non-empty write mask on an unwritten output, so `ss-scene` masks the target off (a stand-in for an undefined D3D9 result).

### 2.5 Viewports: one to four views, two layouts

**[obs]** `0x794750(view, ...)` stores, per view, the rectangle that `0x7943e0` returns, and `0x50db90` converts it to pixels (each product rounded to the nearest integer, scale by the target width and height at `+0x4c`, `+0x50`) for `SetViewport` (slot `+0xbc`) and, when the height is positive, `SetScissorRect` (slot `+0x12c`). The function, run on the emulator for the 20 (views, layout, index) cases, gives (x, y, w, h):

| Views | Layout flag 0 | Layout flag 1 |
|---|---|---|
| 1 (or the override word = 1) | (0, 0, 1, 1) | same |
| 2 | (0, 0, 1, .5), (0, .5, 1, .5) | (0, 0, .5, 1), (.5, 0, .5, 1) |
| 3 | (0, 0, 1, .5), (0, .5, .5, .5), (.5, .5, .5, .5) | (0, 0, .5, 1), (.5, 0, .5, .5), (.5, .5, .5, .5) |
| 4 | the four quadrants, row by row | same |

`ss_scene::graph::viewport` carries the table. The other half of `0x794750` (`0x794610`, a split-screen margin scale that depends on a frame counter and `[0xd36f5c]`) and the debug override `Viewport/a..e` are not modelled **[?]**. The stencil blocks of `docs/35` section 5 test `views >= 2` and the multi-view mode `[0xd714e4] == 3`: they belong to this split-screen path **[inf]**.

### 2.6 Skydome, shadow states and flag defaults: most guarded passes are off by default

- **[obs]** The sky is not drawn through the pass lists. `0x78ba90` runs inside the G-buffer, after the alpha-test section and before `posh_alpha`, guarded by `[0xd11740]` ("Rendering/Render Skydome") and `[0xd368ac]` (both initialised to 1 in `.data`): one scope with `Depth(test 1, write 0, LESSEQUAL)` and `Cull(CCW)` around the sky object's draw `0x7fd0f0`, which reads the view's matrices at `+0x74` of the 0x2f4-byte view record. The `skydome` key of the 124 model entries has no use in the code (`docs/35` section 6), consistent with the sky object being drawn by its own function; whether the sky model is among those entries is **[?]**. `ss-scene` draws the entries of that key in that position.
- **[obs]** The shadow-map draws write only the cull mode (`docs/35` section 6): the state is the baseline (depth test and write on, LESSEQUAL, no blend) plus a cull mode from the light settings, the target being depth-only (and a dummy colour target in mode 2). The reflection passes are baseline in the same way. Both keep the colour mask 7 for the one colour target.
- **Flags and defaults [obs].** Every flag that guards a block or a state write is a tweak variable (a node pointing at a C++ boolean, registered by `0x487b40`; `docs/review/13`) that nothing in the code writes; a search of the 6.6 GB `out/` tree for their paths found no `.params` line that sets them. A variable in `.data` keeps its compiled value, one in BSS is 0. The result with the defaults (`FLAG_DEFAULTS`, `guard_passes` and a unit test that applies the guards of the pass tables to them):

  | Flag | Default | Effect |
  |---|---|---|
  | `[0xd71550]` "Rendering/Render Sector Pre-Z" (BSS) | 0 | `0x4b6300` skips `0x78bb40`: **`pre_zed` is not drawn** |
  | `[0xd71578]` "z; Show Sector Pre-Z" (BSS) | 0 | the pre-z and decal state writes run (`jne` skips them when set) |
  | `[0xd71560]` "Lighting/AlphaTest/a;Enabled" (BSS) | 0 | the alpha-test state block of `0x4b6e50` is skipped: **`alphatest` runs with the baseline** (colour masks 0xf on all three targets, no `ALPHATESTENABLE`); all 26,705 `alphatest` pixel shaders of the levels contain `texkill` and discard themselves |
  | `[0xd11720]`, `[0xd3689c]`, `[0xd36884]`, `[0xd3688c]`, `[0xd36894]` (`.data`) | 1 | the decal section and its four sub-passes run |
  | `[0xd0e54c]`, `[0xd11758]`, `[0xd0e53c]` (`.data`) | 1 | the `posh_alpha` scope of `0x455436` (another path than `0x4b71b0`, whose writes are unconditional) and the `alpha` scope of `0x4555bc` run |
  | `[0xd11740]`, `[0xd368ac]` (`.data`) | 1 | the sky draws |

  `ss_scene::Tweaks` holds the first and third switch (both off, `Scene::with_tweaks` turns them on). Other inputs: alpha reference `[0xd11788]` = 0x7f; `DepthBias(1, [0xd368bc] = 1e-6, [0xd7e678] = 0)` for `pre_zed` and `DepthBias(1, -1e-4, 0)` for the decals (a constant at `0xbaaa08`); `[0xd71590]` (the posh_alpha blend factor) is BSS and unused by a SRCALPHA/INVSRCALPHA blend.

## 3. The frame program: G-buffer, lighting, forward, post, present

**[obs]** Call order of the scene renderer `0x4b7bb0` (sites checked one by one; `FRAME` and `OPAQUE_SECTION` in `graph.rs`):

```mermaid
flowchart LR
  A["BeginFrame<br/>0x50e8d0"] --> B["GbufferBegin<br/>0x4b8870"]
  B --> C["opaque section 0x4b6300<br/>pre_zed 0x78bb40<br/>opaque ...<br/>decals 0x78bc20<br/>backdrop 0x78b550"]
  C --> D["alphatest<br/>0x4b6e50"]
  D --> E["skydome<br/>0x78ba90"]
  E --> F["posh_alpha<br/>0x4b71b0"]
  F --> G["GbufferEnd<br/>0x4b89c0"]
  G --> H["lighting<br/>0x88c180"]
  H --> I["alpha<br/>0x4b7340"]
  I --> J["corona<br/>0x4b6840"]
  J --> K["post chain<br/>0x48e570"]
  K --> L["Present<br/>0x50e400"]
```

The decal sub-passes run alphablend, add, mul, alphatest (`0x78bd26..0x78be57`, `docs/35` section 6). `0x88c180` is the deferred lighting stage **[inf]**: it sets stencil state, binds a target (`0x50e0b0`) and draws with the G-buffer as input, and nothing else between the G-buffer end and `alpha` binds a lit colour target. The stencil replay and use blocks, `0x4b60c0`, `0x4b6be0` and `0x4b9100` are not drawn by `ss-scene`.

## 4. The crate builds one pipeline per distinct (pass, shaders, declaration)

| Module | Content |
|---|---|
| `graph` | `FRAME`, `OPAQUE_SECTION`, `Phase` (G-buffer, forward, shadow, reflection) with its colour formats, `CHANNELS`, `gbuffer_write_masks`, `viewport`, `viewport_pixels` |
| `state` | `Pass` (the 16 drawn passes with key, phase, draw order and `PassState`), `PassState` (depth, cull, blend, alpha test, per-target masks, depth bias) and the D3D to wgpu conversions |
| `pipeline` | `ShaderCache` (translation and module per bytecode), `pixel_source` (pixel-shader adaptation), `VertexInput` (declaration matched to the vertex shader), `create` (error-scoped pipeline creation) |
| `scene` | `Scene::add_model` (materials, pipelines, buffers), `set_camera`, `draw_passes`, `render` (G-buffer pass then forward pass), `Targets`, `Camera`, `engine_constant` |

```mermaid
flowchart LR
  M["ss-assets::Model + stream"] --> A["Scene::add_model"]
  Lb["ss-materials::Library<br/>model_materials"] --> A
  A -->|"vs/ps bytecode"| SH["ss-shader<br/>parse + translate"]
  SH --> PS["pixel_source<br/>group 2, no centroid, alpha test"]
  A -->|"decl + vs"| VI["VertexInput"]
  ST["state::Pass::state()<br/>docs/35 tables"] --> PL["pipeline::create"]
  PS --> PL
  VI --> PL
  PL --> D["Scene::render<br/>G-buffer pass, forward pass"]
```

**Binding layout.** `ss-shader` numbers both constant banks `@group(0) @binding(0)` (floats; `ci` at 1, `cb` at 2) and puts textures and samplers in `@group(1)` (pixel 0..15 and 32..47, vertex 16.. and 48..). D3D9 keeps separate vertex and pixel register files, so `pixel_source` moves the pixel banks to `@group(2)`; a single pipeline then has three groups, built from the auto layout. Constants come from the material record by name (`Material::bindings`, register `code_register()`); the engine-fed ones are written by `Scene::set_camera` from `engine_constant`: `TransViewProj` (columns of view x projection, register k = column k, **[obs]** against the interpreter for 56 real vertex shaders), `Trans`, `NormalTrans` (identities: statics are in world space) and `WorldCameraPos`. The other engine constants (lighting, motion blur, mip bias, fades, `gPackedOutput`) stay zero. `cargo run -p ss-scene --example engine_names <level>` lists them; on `downtown` the most frequent (entries) are `TransViewProj` 71,158, `MB_MipBiasConsts` 62,012, `sslighting_radiosityTweaks` 62,006, `NormalTrans` 61,628, the pixel constants `sslighting_reflectionConstants` 61,542 and `gbuffer_MotionID` 59,568, `gPackedOutput` (several registers) 29,460, `WorldCameraPos` 25,828 and `Trans` 25,754.

**State conversion.** Blend factors and operations, comparison functions and the cull mode map one to one (`D3DCULL_CCW` is `FrontFace::Cw` + cull back; D3D winds front faces clockwise); the depth bias is the D3D value times 2^24 for the constant term; per-target masks are `COLORWRITEENABLE` ANDed with "the pixel shader writes this output". The fixed-function **alpha test** does not exist in WebGPU and is off by default (section 2.6); with `Tweaks::alpha_test` the `alphatest` pass wraps `fs_main` in a function that discards when `oC0.a <= ALPHAREF / 255` (127 / 255), the GREATER test of `0x4b6e50`. `centroid` is removed from the pixel-shader inputs because the translated vertex outputs carry no sampling and the first sweep failed 82 of 98 pipelines on that mismatch; with one sample per pixel it has no effect **[inf]**. Per-target blend and masks need `INDEPENDENT_BLEND`-class features that WebGL2 lacks **[?]** (the wasm32 build passes; no browser run).

## 5. Verification: 1,347 pipelines build, no image is checked

**[obs]** `check_scene_renderer.py` re-reads the exe (44 statements: the graph kinds and their callers, the builders' calls and sizes, the format switch and entry defaults, the toggle masks, the clear flags, the viewport function on the emulator against the Rust table, the frame order, the sky scope and flags, the dynamic defaults, the guard polarity and defaults) and runs `cargo test -p ss-scene` with all 11 levels, the wasm32 build and the source scans. Figures printed by `tests/level.rs` (release, software adapter llvmpipe on Mesa 25.0.7; 65 s for the 11 levels):

| Level | Models | Draws | Pipelines | VS / PS modules | Meshes skipped | Entries without a record |
|---|---:|---:|---:|---:|---:|---:|
| `airport_test_03` | 1,160 | 24,505 | 158 | 89 / 122 | 2 | 0 |
| `docks` | 1,780 | 69,352 | 192 | 115 / 149 | 0 | 0 |
| `downtown` | 1,348 | 71,146 | 184 | 96 / 141 | 0 | 0 |
| `end_sequence` | 46 | 1,015 | 98 | 56 / 73 | 0 | 0 |
| `graveyard` | 1,136 | 31,328 | 154 | 83 / 118 | 0 | 0 |
| `nem_downtown` | 76 | 1,909 | 86 | 42 / 72 | 0 | 1 |
| `nem_graveyard` | 78 | 2,228 | 83 | 39 / 68 | 0 | 0 |
| `nem_storm` | 90 | 1,908 | 60 | 34 / 47 | 0 | 0 |
| `nem_training` | 86 | 2,420 | 87 | 50 / 75 | 0 | 0 |
| `nem_warehouse` | 112 | 1,931 | 95 | 49 / 78 | 0 | 0 |
| `powerplant` | 2,512 | 43,145 | 150 | 83 / 119 | 76 | 0 |

0 pipeline-creation errors and 0 vertex-input gaps on all levels, and on `end_sequence` and `airport_test_03` again with both tweaks on (the `pre_zed` draw and the alpha-test wrapper): every vertex-shader input is declared by the model's declaration, every vertex output the pixel shader reads exists (once `centroid` is stripped, section 4), every colour output matches the target set of the pass. The pipeline counts are per level: a combination shared by several levels is counted in each. "Meshes skipped" are entries whose draw fails the checks of `Model::meshes` (stride mismatch, indices out of range). The draw counts are entries, not drawn calls: a frame with an identity camera records a few dozen. The numeric check pushes 224 vertices of 56 real vertex shaders through the interpreter with `engine_constant("TransViewProj")` and gets exactly `v * ViewProj`.

## 6. Scope cuts and what is not verified

> **State at the end of P5d.** Textures, the lighting stage, the sky, wheels and the car body have been added since ([39](39-first-lap.md), [40](40-lighting.md)); the lists below are the cuts of this task, not the current state.

- **Textures** are 1 x 1 white placeholders (2D, cube, volume); the sampler states of the records are not applied; the `SXET` containers are not decoded to GPU textures here.
- **Constants:** only the four names of section 4 are fed; the rest of the engine-fed constants are zero, so lighting-dependent shaders produce meaningless colours.
- **Not drawn:** the lighting stage, shadow-map and reflection rendering (the phases and pipelines exist, no light or mirror camera is set up), particles, coronas as sprites, the sky object, the stencil blocks, split-screen (one view per submission: constants are written per submission), the post chain wiring (`ss-render::PostChain` takes the `color` target as its `Scene`, not connected here).
- **Visibility** follows the exe's sector rule since P15 (section 8): level per sector from the distance, the visibility row and the frustum, one light rig, node boxes against the frustum.
- **Placement:** static models only; instance transforms of props and powerplay models are undecoded (`docs/34`).
- **Image correctness** is not verified: no pixel is read back, no reference image exists. Pipelines were created on llvmpipe; a driver may defer shader compilation to the first draw, so "builds" means validated by wgpu, not compiled by a GPU. Hardware GPUs and browsers were not used.
- The depth format is `Depth24PlusStencil8` for the original `D24S8`/INTZ; the G-buffer is cleared to 0 each frame (the original does not clear colour).
- **Open from the exe:** the PC value of the builders' mode word; the effective shadow-map size; packing of normals and motion; `0x794610`. The flag defaults of section 2.6 assume that no code outside the tweak system writes the flags: the tweak system itself can (a `.params` line, the debug menu) and no data sets them.

## 7. Mistakes of this task (for `docs/mistakes.md`)

The list is in the final report of the task: the in-game builder's arguments were first read from the unused kind 1; disassembly from "address minus N" landed inside instructions (three times); a tool call with a decimal address produced no output; the clear descriptor of `0x888ef0` was first read with a shifted layout; the first pipeline sweep failed 82 of 98 pipelines on `centroid`; the decal depth-write test looked for the state in the pass table instead of the code writes; the first pass table hard-coded the writes behind the BSS flags `[0xd71560]` and `[0xd71550]` as if they ran (alpha test on, `pre_zed` drawn) instead of applying the guards to the defaults.

## 8. Sector visibility, LOD and the light rig (P15): one rig of six, not all six stacked

**[obs]** The draw lists of the scene passes are built per view by `0x78b0c0` -> `0x7c5570` (once per view and frame) and drawn by `0x7c3720` -> `0x7c1b10` -> `0x82eb30` (checks: `specs/checks/check_sector_visibility.py`, 35 statements, data from `cargo test -p ss-sandbox --test sectors`). The rule, with the tweak names behind each global:

```text
 c   = first sector whose quad A contains the eye (x, z)                       0xae6430 (records built by 0xae6300 from sector+0x28 = quad A), -1 = none
 d   = distance from (eye x, eye z) to the (x, z) box of the sector's models   0x82cc20 (negative inside)
 lvl = 3 (high) if d < a; 2 (mid) if d < b; 1 (low) if d < c; else 0           EnvironmentSS/LODs/{a High, b Mid, c Low} LOD Draw Dist; .data 150 / 300 / 600,
                                                                               split screen 60 / 120 / 300; params/citylod.params of the level overrides
 lvl = min(lvl, row[c][s])        row = SectorVisibility.xml of the subtrack   0xd82788 'Disable Sector Visibility' = 0; element = c, attribute = s, absent = 3, -1 = 3
 lvl = 0 if the 8 corners of quad B (extruded over the models' height) are outside one of the 6 frustum planes     0x82d3a0
 ForceLOD (0xd38ae0, enum OFF LOW MID HIGH 'ONLY HIGH' 'Non-Active LOW' 'Not Forced', default 6): 0..4 forces the level, 5 gives 3 to the camera sector and 1 to the others
```

Level 1 draws the low model of the sector, 2 the mid part, 3 the mid and the detail parts, 4 the detail part alone (`0x82db70` / `0x82dbf0`). Every visible sector is drawn as type 2: its nodes go through the box test `0x82d7a0` (the corner each plane normal points to), so the nodes outside the frustum are not submitted. The exe's `MaxNumSectorsRendered` of the `.params` files has no string in the exe (no cap implemented); `Sectors/Streaming/e; Max Sector Stream Dist` (400) concerns streaming only. `Detail_FadeIn_nearDistance / fadeRange / Far_nearDistance / Far_fadeRange` (vertex constants read by 13,488 and 20,296 materials of downtown) are written by `0x7c21c0`: (High - HighFade, 0, 0, 1), (HighFade, ...), (Low - LowFade, ...), (LowFade, ...); `ss-scene` feeds them from the level's distances (they were zero before).

**[obs]** The static models of a level are the sector models, named `<sector>_rig<k>l.model` (low, resident) and `<sector>_rig<k>md.model` (mid and detail, external stream): all 1,348 downtown entries and all the static entries of the other 10 levels (8,424 in all) resolve to exactly one (sector, rig, kind) by the hash of that name (the constants of the hash differences between sectors revealed the `rig` digit; the format string is `CityStatic|%s_rig%d`, `0xc19134`). Item flag 0 of the sector info is the presence of the L model, flag 3 the presence of the MD model (`0x82eda0`: `[item+0x98]`, `[item+0x9b]`), flags 1 and 2 gate the MD bounds element 0 (mid) and 1 (detail) (`0x82d810`: `[item+0x99]`, `[item+0x9a]`); the bounds elements 2..7 are empty in every model. `k` is `[[0xd6f860] + 0x5f0]` at the load: one light rig per race. The number of rigs of a level equals its lines in `environments/subtracklightrigs.txt` (downtown 6, docks 6, graveyard 4, powerplant 4, airport 2, the others 1) and `k` is the line index: downtown A = lines 0 (midday) and 3 (sunset_02), B = 1 and 4, C = 2 and 5 (the sectors that exist for one route only occupy slots 1 and 4 for B, and so on). **Everything drawn before P15 was the six rigs stacked** (71,210 entries, z-fighting road markings and the black docks asphalt of earlier notes); the sandbox now loads rig `k` only (`Rig::index_for`, `SS_RIG_INDEX=<k>` to force one, `SS_ALL_MODELS=1` for the old set): downtown A 226 models and 12,221 draw entries.

**[inf]** The sandbox takes `k` as the line index of the first rig whose file exists for the subtrack (A: midday, k = 0). Quad A against quad B: the camera sector uses quad A, the frustum volume quad B; every model centre lies inside quad B of its sector (all 11 levels) and inside quad A for all but 31 of 8,424. The mid and detail parts are the MD model's bounds element 0 and 1 (by flags 1 and 2); that element 0 is the "mid" one and 1 the "detail" one follows the order `+0x20`, `+0x24` of `0x82db70` and the order of the bounds in `0x82d810` (`6k`, `6k+1`) **[inf]**. The shadow cascades select sectors by their own planes (`0x7c5930`): a sector the main view draws keeps its level clamped to `Sectors/Shadows/Max Shadow Lod` (3 in `.data`), the others take the level of their distance and row (`0x7c1bd0`).

**[?]** Far plane. The camera data's clip planes (`cClipPlaneBehaviorData`, 118 sections) have Far 1000 as minimum and median and 2365 as maximum; the chase camera has no such section. The level view now projects with `max(1000, 4/3 x Low LOD distance)` (downtown 2,000 m, `SS_FAR` overrides) so that the rule, not the far plane, decides what is drawn; the original's value is not read. **[?]** whether the route of the original screenshot `race_live.png` is A: route A (rigs 0 and 3) has no tall tower in sector 9 (the Space Needle of the earlier pictures belongs to the geometry of B and C, rigs 1, 2, 4, 5) while that screenshot shows one from the same start; with `SS_RIG_INDEX=1` the picture has the palm, the red arch, the excavator and the tower of the screenshot.

### 8.1 Frame cost (docs/45 for the browser, `specs/data/p15-frame-measurements.tsv`)

| Stage (RTX 3070 Ti, every stage waited) | all rigs, per-material writes | one rig, arena |
|---|---:|---:|
| shadow (3 cascades) | 115 to 162 ms | 1.95 ms |
| camera constants (`place`) | 25 to 34 ms | 1.9 ms |
| G-buffer | 57 to 77 ms | 3.6 ms |
| lighting and forward | 3 to 4 ms | 1.7 ms |
| post | 5 to 11 ms | 3.0 ms |
| total | 212 to 283 ms | 12.2 ms |

Window, uncapped: 7.0 fps at HEAD, 100 fps now (the 1280x720 and 1920x1080 offscreen runs without read-back give 60 to 98 fps depending on the laptop GPU clock). Two changes carry it: the draw set (one rig of six, levels, box culling: 71,210 -> 12,221 entries, 811 draw calls per frame with the three shadow cascades) and the constant arena: all the materials' constant banks live in one buffer per class (camera passes, shadow passes), the camera constants are patched into a CPU copy through a table built once per call and written with one `write_buffer`, and a shadow cascade rewrites only the 495 KB shadow class (1,293 materials, 9.2 MB for the camera class). The frame is byte-identical to the one before the arena (llvmpipe, `cmp` of frames 30 and 60).

## What this note settled

| Question | Answer | Mark |
|---|---|---|
| Who declares the render targets? | a render graph built by `0xa06f80` (kind 2, `0xa06de0`, in the game) | **[obs]** |
| What is the deferred part? | `GBuffer_RT`: three `A8R8G8B8` targets plus depth at the render size; `lighting` writes the full-size `A16B16G16R16F` target `color` | **[obs]** |
| In which order does the frame run? | begin, G-buffer, opaque section, alpha test, sky, `posh_alpha`, G-buffer end, lighting, `alpha`, `corona`, post chain, present | **[obs]** |
| What do the G-buffer channels mean? | read from the five debug toggles (section 2.3); superseded by the packing decoded in [40](40-lighting.md) | **[inf]** |
| Which guarded passes are off by default? | `pre_zed` (not drawn) and the alpha-test state of `alphatest` | **[obs]** |
| Can the renderer build every combination the levels use? | yes: 1,347 pipelines over the 11 levels, 0 failures | **[obs]** |
| Is any image verified? | not in this task; images are compared with the original in [38](38-reference-captures.md) and [40](40-lighting.md) | **[?]** here |
| What did sector visibility change? | the sandbox drew six light rigs stacked (71,210 entries); one rig is 12,221 entries and a frame of 12.2 ms instead of 212 to 283 ms | **[obs]** |

**What is not known yet.** The PC value of the builders' mode word; the effective shadow-map size (kind 2 declares dummies); the packing of normals and motion at the time of this note; `0x794610`; whether the route of the original screenshot is A; the far plane the original uses. Image correctness waits for a pixel comparison on a hardware GPU.
