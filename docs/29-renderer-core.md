# 29 — Renderer core: the post-processing chain of a 2010 PC build (`ss-render`, task P5a)

**The question.** Before any car or road is drawn, the renderer needs the parts that do not depend on the scene: a projection that survives other aspect ratios, a set of render targets whose sizes and formats match what the game allocates, and the chain of fullscreen passes that turns an HDR scene into a displayable image. **What does the original allocate and run every frame, in which order, and which of these facts are measured rather than guessed?** The constraint is the usual one: no source, so every size, format and formula below comes from the executable's tables and from the shader bytecode, and the pass order from the data dependencies between them.

> Provenance: written by Claude under human direction; code in `ss/ss-render`. Tags: **[obs]** measured by a check, **[inf]** inferred, **[?]** open, **[ctx]** general historical knowledge, never measured here (**[ctx?]** when uncertain). Checks: `specs/checks/check_renderer_core.py` (new measurements and the crate against the exe), `specs/checks/check_render_chain.py` and `check_frame_order.py` (the earlier measurements it reuses). Tests: unit tests in the modules, `ss/ss-render/tests/gpu.rs` (headless, software adapter). Sources: [`review/04-rendering.md`](review/04-rendering.md), `docs/21` (C3, C4, C9).

## 1. The crate adds platform-neutral parts around the existing triangle

**[obs]** The crate keeps `Renderer` (triangle, used by `ss-native` and `ss-web`) and adds platform-neutral parts that take a `&wgpu::Device`: render-target management (`targets.rs`), the fullscreen post-processing passes with their uniform packing and a CPU reference (`post.rs`, `post.wgsl`), the pass list and its executor (`graph.rs`), and the per-frame interface with the projection feed (`frame.rs`). `#![forbid(unsafe_code)]`, no file or network access, `wasm32-unknown-unknown` builds. The WGSL is hand-written from the formulas of `check_render_chain.py` and `check_renderer_core.py`; the general SM3-to-WGSL translator is `ss-shader` ([24](24-shader-pipeline.md), not this crate). Headless tests render to textures on llvmpipe (Mesa 25.0.7 over Vulkan) and compare with the CPU reference; they skip when no adapter exists.

## 2. Projection: the data angle is vertical at 16:9, and the renderer holds no simulation state

| Item | Content | Basis |
|---|---|---|
| Extents and matrix | `ss_engine::view` (`extents`, `projection`): width fixed for 16:9, data angle = vertical angle at 16:9, D3D left-handed, depth 0..1 | **[obs]** `0x4513e0`, `0x50aaf0`, decision C4 |
| `Camera::projection` | fov (radians), near, far plus a `FrameInput` give the row-major matrix | tests: edge of the field maps to NDC 1 at 16:9, 4:3 and 2560x1097; depth 0 at near, 1 at far, `w` = view z |
| Upload convention | the 16 floats are uploaded row-major as they are; WGSL multiplies `m * v` (its columns are the D3D rows). `matrix_bytes` packs them | **[inf]** convention of this crate |
| Hor+ | `FovMode::HorPlus` from `ss-engine`, off by default | C4 |

**C9 interface.** `FrameInput { alpha, width, height, fov_mode }` is what the game hands the renderer each displayed frame; `alpha = accumulator / step` in [0, 1]. The renderer stores no simulation state. It interpolates only what it is given (`Camera::lerp`, `frame::lerp`, `alpha` clamped). Object and rewind-state interpolation live in `ss-game`, which keeps the last two simulation states **[inf]**.

## 3. Fifteen render targets come straight from one table in the executable (`targets.rs`)

**[obs]** `TABLE` equals the table of `0xae7bd0` (`check_renderer_core.py` re-derives names, `shr` counts and format codes by symbolic execution of the function, and compares them with the Rust rows):

| Target | Size | Code | wgpu format |
|---|---|---|---|
| `FullScreenPingPong`, `HalfScreenLDR_0/1`, `QuartScreenLDR_0/1` | full, >>1, >>2 | 9 | `Rgba8Unorm` |
| `HalfScreenHDR`, `HalfScreenHDR_Temp`, `QuartScreenHDR`, `EightScreenHDR`, `EightScreenHDR_1` | >>1, >>1, >>2, >>3, >>3 | 0x13 | `Rgba16Float` |
| `AL_Zero_`, `AL_One_`, `AL_Two_`, `LastAvgLuminance_` | 16x16 | 8 | `R32Float` |
| `ColorCubeRenderTarget` | 1024x32 | 9 | `Rgba8Unorm` |

- **[obs]** The four luminance targets are 16x16 (earlier text said "16x16" without a measurement; now measured), registered by a loop run twice; their flag at entry `+0x6c` is 0, 0, 1, 1. The meaning of that flag and of the second instance set is **[?]**; `ss-render` creates one set.
- **[obs]** Sizes use the exe's integer shift (1366>>3 = 170). The only addition is the wgpu guard `max(1)`.
- **[obs]** Only `EightScreenHDR_1` falls back (to 8 bits) when A16B16G16R16F cannot be filtered; the other HDR targets are unconditional in the exe. `format_for` does the same: for them it returns `None` and `RenderTargets::new` reports the target by name instead of silently adapting.
- Capability probing (`Caps::probe`): `get_texture_format_features` of `Rgba16Float` (renderable, sampleable, filterable) and `R32Float` (renderable, sampleable). **R32Float is never filtered**: the luminance chain is read with `textureLoad`.
- Depth: **[obs]** The exe probes `INTZ`, `RAWZ`, `DF24`, `DF16`, then `D24S8` (`0x50d340`). **[ctx]** Those four FourCC codes were vendor extensions that Direct3D 9 drivers exposed so that a shader could read the depth buffer as a texture; they have no counterpart in wgpu. `pick_depth` keeps the order with `Depth24Plus`, `Depth16Unorm`, `Depth24PlusStencil8` **[inf]** as counterparts.
- `TargetId::Scene`: a full-resolution `Rgba16Float` colour target owned by the caller's scene pass. It is **not** in the table of `0xae7bd0`; its counterpart is the node `color` of the lighting pass (`0xb217c0`, code 0x13, render size), on which `alpha` and `corona` also draw **[obs]** (`docs/37` section 2.2).

## 4. Seven fullscreen passes reproduce the original formulas (`post.wgsl`, `post.rs`)

All entries are one fullscreen triangle, uniforms as 16 `vec4` (the layout of the original constants `c100...`; the packing structs document each slot).

| Entry | Shader of the container | Formula | Basis |
|---|---|---|---|
| `fs_copy` | `DownSample2x2` | a single bilinear sample; `UNPACK` variant `0.5x/(1.0001-x)` on rgb, alpha kept | **[obs]** 2 plain + 2 unpack shaders; the unpack reading ("decodes 8-bit storage") is **[inf]**, no matching encoder found |
| `fs_gauss` | `GaussianFilter` | `sum_i tex(uv + off_i.xy) * off_i.z`, 13 taps; two container variants clamp the tap to a rectangle `v1` (not implemented) | **[obs]** |
| `fs_log_lum` | `LogLuminance` | `ln(clamp(Y, lo, hi) + 1e-4) + 9.21034` over the mean of 4 point-sampled taps at +-1/32, on the frame inset by 1/16 (`LogLum::rect`) | **[obs]** (`check_render_chain.py`; taps and rectangle `check_c22_tone_exposure.py`) |
| `fs_lum_box` | `GaussianFilter` with sigma 0 | 13-tap box on the 16 x 16 target, `Average Luminance Blur Passes` H+V pairs, clamp-to-edge | **[obs]** passes, weights and clamp (C22: sampler block `+0x10` of `0xae00d0`) |
| `fs_exp_lum` | `ExpLuminance` | log-domain adaptation, output `1/clamp(L')` or 10000; constants (Speed, Exposure Scale), MulAdd (1, 0) | **[obs]** (C22) |
| `fs_bright` | `SSBloomBrightPassExp` | `c = s*scene`, `Y = max(dot(c,w), 1e-4)`, `t = Y - thr`, `t >= 0 ? c*t/Y*Tone : 0`, alpha 1; reads `EightScreenHDR`, writes `EightScreenHDR_1` (C22) | **[obs]** |
| `fs_tonemap` | `SSToneMapper` / `SSFilmicToneMapper` + `SSBloomAdd` + gamma | `override` constants `FILMIC`, `BLOOM`, `GAMMA` select one of the 8 variants | **[obs]** |

- Luminance texel `L` is read at the centre texel (`textureLoad(dim/2)`); the original samples `(0.5, 0.5)` of a 16x16 texture, i.e. between texels with point sampling, which is the texel `(8, 8)` **[inf]**.
- Bloom blur weights **[obs]** (C22, docs/40 section 26.3): `gaussian()` is `exp(-x^2 / 2 sigma^2)` at integer offsets -6..6 of the 1/8 target, renormalised, sigma = `Blur Amount` (equal weights for sigma 0). The settings correspondence is read from `0x550900`, `0x48d8f0`, `0x491b10`, `0xae0f80` (docs/40 section 26.1): `A = Key`, `B = Exposure Scale`, filmic `(g, w) = (Toe, Shoulder)`, `K = (1 + w / W^g)`, Reinhard `W^2`, bloom curve `max(Curve, 1)`; the filmic curve is always on (section 26.2).
- **Output conversion (C3).** The only conversion is the `GAMMA` variant, `pow(c, 0.454545)` written in the shader **[obs]**. Superseded in the port by the piecewise sRGB curve **[inf]** (docs/40 section 25; the exe's bytecode keeps the 1/2.2 constant, shader power plus hardware write would be far too bright). `PostChain::frame` refuses an sRGB output format (`check_output_format`), since an sRGB surface plus that power would convert twice; `Renderer` already strips the sRGB suffix. The labels `PWL to sRGB`, `sRGB to sRGB`, `Linear to sRGB` and the hardware ramp are not implemented **[?]**. `0x492f50` brackets exactly the tone-mapper draw `0x491f10` with `SRGBWRITEENABLE` **[obs]** (C22), so the final pass is that draw.

## 5. The pass order is inferred from data dependencies (`graph.rs`)

**[inf]** The order is the data-dependency order of the shader inputs; chapter 3 section 6.1 shows that the post-loop part of the update never draws, so it gives no draw order. The list, with explicit TODO slots, is `SLOTS`; `dataflow_errors()` checks that each pass reads only what an earlier pass wrote (or `Scene`, or a persistent target).

| # | Slot | Reads | Writes |
|---|---|---|---|
| 1 | scene: G-buffer, lighting, `alpha`, `corona` (`ss-scene`, docs/37; lighting and the low-res composite still TODO) | | `Scene` |
| 2-4 | `DownSample2x2` x3 | `Scene`, `HalfHdr`, `QuartHdr` | `HalfHdr`, `QuartHdr`, `EightHdr` |
| 5 | `LogLuminance` | `EightHdr` | `AL_Zero_` |
| 6 | 16 x 16 box blur, `Average Luminance Blur Passes` H+V pairs (C22; scratch `AL_Two_` here, `AL_One_` in the exe) | `AL_Zero_` | `AL_Zero_` |
| 7 | `ExpLuminance` | `AL_Zero_`, `LastAvgLuminance_` | `AL_One_` |
| 8 | texture copy | `AL_One_` | `LastAvgLuminance_` |
| 9 | `SSBloomBrightPassExp` | `EightHdr`, `AL_One_` | `EightHdr_1` |
| 10 | `GaussianFilter` x (H, V) x `blur_passes` | `EightHdr_1` | `EightHdr`, `EightHdr_1` |
| 11 | TODO optional effects (DOF, motion blur, lens flare, light shafts, colour cube) | | |
| 12 | tone mapper (+ bloom, gamma) | `Scene`, `AL_One_`, `EightHdr_1` | caller's view |
| 13-14 | TODO overlays, present | | |

The half/quarter/eighth chain from `Scene`, the placement of `AL_One_` as exposure source and the single copy to `LastAvgLuminance_` are **[inf]**; the sources of the luminance (`EightScreenHDR`, `0xae0be4`) and bright-pass (`0x4926f5`, `0x4928f0`) steps and the bloom targets are **[obs]** (C22); the exe's luminance roles are `AL_Zero_` (log), `AL_One_` (blur scratch), `AL_Two_` (`ExpLuminance` output, pointer-swapped with `LastAvgLuminance_` instead of copied: `0xae1323`, `0xae1373`, `0xae14d9`), the port has the scratch and output the other way round with the same result (names, sizes and which shader reads which texture are **[obs]**).

## 6. Not done / open

- **[?]** Scene render itself: the G-buffer and forward phases are in `ss-scene` (`docs/37`); lighting, shadows, particles and the sector draw are not.
- The older `ToneMapper_*` set (`ToneMapper_Consts` +0x20..: (0.5, 1, 0.6)) is never drawn by `cSSBloomEffect`.
- **[?]** Clamped-rectangle variants of `GaussianFilter`, depth-of-field, motion blur, lens flare, light shafts, colour cube, letterbox, vignette, `Scene` owner.
- Windows `Renderer` integration: the triangle `Renderer` is untouched; wiring `PostChain` into the window loop belongs to the game-loop task.
- Validation: headless on llvmpipe only; no hardware GPU, no browser (WebGL2 needs the float colour-buffer extension for `Rgba16Float`/`R32Float` targets, probed by `Caps` but not exercised).

## What this note settled

| Question | Answer | Mark |
|---|---|---|
| Which render targets does the original allocate? | the table of `0xae7bd0`, re-derived by symbolic execution and equal to the Rust rows | **[obs]** |
| What are the luminance targets? | four 16x16 targets; the meaning of their entry flag (0, 0, 1, 1) and of the second instance set is open | **[obs]** / **[?]** |
| Which HDR target can fall back to 8 bits? | only `EightScreenHDR_1` | **[obs]** |
| Which formulas do the passes use? | those of `check_render_chain.py` and `check_c22_tone_exposure.py` (C22) | **[obs]** |
| In which order do the passes run? | data-dependency order; the update loop gives no draw order | **[inf]** |
| Where does the sRGB conversion happen? | in the final tone-mapper draw `0x491f10`, bracketed by `SRGBWRITEENABLE` at `0x492f50` | **[obs]** |

**What is not known yet.** The meaning of the entry flag of the luminance targets; the clamped-rectangle variants of `GaussianFilter`; the effects slots (depth of field, motion blur, lens flare, light shafts, colour cube, letterbox, vignette); the scene pass itself. Validation so far covers llvmpipe only, with no hardware GPU and no browser.
