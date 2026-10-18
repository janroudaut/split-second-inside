# Chapter 4 — Rendering: from camera angle to pixel

**The question.** When a player moves from a 16:9 screen to a 21:9 screen, what is gained: more width, or less
height? And between the rendering engine and the screen, what formula turns "HDR" light into displayable colours?
Two decisions of the register (`docs/21`, **C3** colour chain and **C4** FOV) were waiting for the answer from the code.

The chapter follows the investigation in this order: the projection matrix (§1), the shader format and how shaders are read without
running them (§2), the HDR chain and the tone mapper (§3), the rest of the rendering engine (§4). The **[obs]** marks refer to
[`specs/checks/check_render_chain.py`](../../specs/checks/check_render_chain.py) (50 verifications, ≈ 10 s); **[inf]** is an
inference; **[?]** an unknown. The excerpts are **decompiler or disassembler output**, not original code.

## Summary: what the code settled

| Question | Answer | Mark |
|---|---|---|
| Vertical or horizontal FOV? | the **horizontal** extent of the field is **constant** (computed for 16:9); the angle in the data is the **vertical angle at 16:9** | [obs] code, [inf] scope |
| 4:3 versus 16:9 FOV value | no run-time choice: `FieldOfView16To9` is used, `FieldOfView4To3` is stored and blended but never read (the ratio test is dead code at three sites) | [obs] sites listed, [?] whole executable |
| Projection | in-house matrix, D3D left-handed, near/far planes read from the view; no D3DX call | [obs] |
| Tone mapper | two curves (extended Reinhard and a power-law "filmic" curve) in pixel shader, exposure through a 1×1 texture | [obs] formulas, [inf] names |
| Output conversion | `pow(x, 1/2.2)` written in the shader; **no** piecewise sRGB constant in 75,262 shader bytecodes (the programs inside the 1,271 `.cxf` files and two `.fxc` containers) | [obs] |
| Shader format | Direct3D 9 Shader Model 3, compiled by HLSL compiler 9.26.952.2844 | [obs] |

---

## 1. The projection matrix

### 1.1 Wrong lead first
The string `pixelAspectRatio` looked like the 3D camera; it was Scaleform (mistake no. 59). The right entry point is
the **function that converts the angle to degrees** (`× 0.017453292`) and those that call `fptan` (the game imports no D3DX
matrix function **[obs]**). Among the 35 functions containing the `fptan` instruction, a few write "width, height"
pairs: this is the signature of a view.

### 1.2 The path
```mermaid
flowchart LR
    DATA["Camera data<br/>FoV in degrees<br/>(DefaultFoV, FieldOfView16To9…)"] -->|"× pi/180<br/>0xa62e10"| CAM["Tripod camera<br/>field +0x44 in radians"]
    CAM -->|"0x4513e0<br/>every frame"| VIEW["View[0]<br/>W = 2 tan(fov/2) × 16/9<br/>H = W / aspect"]
    VIEW -->|"0x50c0d0"| MAT["0x50aaf0<br/>projection matrix"]
    VIEW -.->|"0x50b420 + 0x579500 [inf]"| FRU["Culling frustum<br/>(same W and H)"]
    SCR["Device<br/>width / height"] --> VIEW
    CAM2["Streaming camera<br/>0x4b2670"] -->|"0x50aac0<br/>W = H × 16/9"| STR["Sector<br/>frustum test"]
```

- **[obs]** In `0xa62e10` (update of a fixed camera), the data field `+0x6c` is multiplied by `π/180` (constant `0xba4c8c`)
  and stored at `+0x44` of the camera: this angle is therefore in **radians** *for this camera type*; the other types
  were not all read **[?]**.
- **[obs]** `0x4513e0` (called by `0x454df0`) reads `+0x44`, computes `t = 2·tan(fov/2)` then writes into the view:
  `H = t × (16/9) / aspect` and `W = H × aspect = t × 16/9`. `aspect` is `width / height` (two device integers).
  The verified disassembly:

```text
0x451666  fmul dword ptr [0xba0ec4]      ; fov * 0.5
0x451672  fptan ; fstp st(0) ; fadd st(0),st(0)   ; t = 2 tan(fov/2)
0x451678  fld  dword ptr [esp+0x14]      ; aspect
0x45167c  fdiv st(1), st(0)              ; t / aspect
0x451680  fmul dword ptr [0xbaa9dc]      ; * 16/9   (constante 1.7777778)
0x451688  fmulp st(2)                    ; W = H * aspect
0x45168c  fstp [esi]  ; fstp [esi+4]     ; vue.W, vue.H
```

- **[obs]** `0x50aaf0` builds the matrix (the decompiler showed it in x87, the binary is in SSE):
  `m00 = 2/W`, `m11 = 2/H`, `m22 = zf/(zf−zn)`, `m23 = 1`, `m32 = −zn·zf/(zf−zn)`, `m33 = 0`, with `zn` at `view+0x50` and `zf` at
  `view+0x54`. This is the **Direct3D left-handed form, depth 0..1**, with the extents expressed at distance 1.
- **[obs]** Default values of the constructor of a view set (`0x794950`): 60° (`0x3f860a92`) and 16/9 (`0x3fe38e39`);
  near plane 1, far plane 10,000 for the special views (`0x7a2ed0`) **[inf]** (decompiler reading).

### 1.3 What this gives
In this path, **W does not depend on the screen ratio**. The FoV in the data is therefore the **vertical angle of a 16:9 screen**; when
the ratio changes, it is the horizontal extent that stays fixed:

| Ratio | Effective vertical angle (given FoV = 50°) | Horizontal angle |
|---|---|---|
| 4:3 | 63.7° | 79.3° |
| 16:9 | **50.0°** | 79.3° |
| 21:9 | 39.1° | 79.3° |

*(Application of the verified formula; this table is not an additional measurement.)* An ultra-wide screen therefore gets **less
height**, not more width: the opposite of a "Hor+".

**Which of the two data values is used [obs].** The fixed cameras carry `FieldOfView16To9` (median 50.0°) and `FieldOfView4To3`
(median 37.5°). In `cFixedToWorldCameraData` the setter `0xa75c80` stores them at `+0x6c` and `+0x70`; the update of each of the four
fixed or free cameras (`0xa62e10`, `0xa63a40`, `0xa630e0`, `0xa62540`) converts both to radians (`0xba4c8c`) and writes them to the
camera at `+0x44` (16:9) and `+0x48` (4:3). The blenders (`0xa73c80`, `0xb2d260`, `0xb2cd00`) interpolate `+0x44` to `+0x50` together.
The consumers of the final camera (the four callers of `0x45fff0`, and the nine other functions taking a tangent of the camera angle:
`0xa74960`, `0xa56ea0`, `0xa59950`, `0xa5c540`, `0xa5c940`, `0xa61670`, `0xa619d0`, `0xa61ea0`, `0xa97150`) read `+0x44` and never `+0x48`.

The ratio test that looks like a selection exists three times (`0x4513e0`, `0xa74960`, `0x4b8dd0`): `|aspect − 1.778| < 0.01`
(`0xbaa9e4`, `0xbc07ac`), else `|aspect − 1.333|` (`0xbaa9e0`). In each, the result goes to a stack slot that is then overwritten
(`0x4513e0`: `[esp+0x10]` rewritten at `0x45165b` from `[ebp+0x44]`; `0xa74960`: same slot rewritten at `0xa74b72`) or never read again
(`0x4b8dd0`). Both outcomes of the jump lead to the same instruction. **Verdict: the choice between the two values is not made at run time in
the code that was read** (no test on the ratio, no setting, no other input). The reference behaviour is therefore: always the 16:9 value.
`FieldOfView4To3` is stored, blended and never consumed. By the numbers, 37.5° on a 4:3 screen would give a vertical angle of 48.7°, close to the
50° of 16:9 (the check computes the 1.3° gap), so the 4:3 values look like data authored for a selection that the shipped code
no longer performs **[inf]**; the dead ratio test points the same way **[inf]**.

**Limit [?].** Absence of a reader of `+0x48` is shown for the functions listed above, not for the whole executable (an access through
another pointer or a copy of the structure would not be seen). Checks: [`check_camera_classes.py`](../../specs/checks/check_camera_classes.py).

**Exact scope of the conclusion.** It holds for view[0] updated by `0x4513e0`. Not shown:
(a) that nothing modifies it afterwards (split screen: a "FOV Scale" exists in the settings), (b) that all game views
go through there, (c) that cameras other than the four fixed or free ones have the same unit contract (these four do: degrees times `0xba4c8c`).

**Two other uses of the hard-coded 16/9 [obs]**: `0x4b2670` (main loop) builds two frustums with `0x50aac0(fov)` then
`width = height × 16/9` (the real ratio is not read) for the sector frustum test; `0xa59950` (a camera) computes
`atan(tan(fov/2) × 16/9)` **[inf]**. The "reference 16:9" is therefore an engine constant, not a setting.

**Decision for the port (update of C4).** Reference behaviour: reproduce the formula as is (fixed width
computed for 16:9). Option **disabled by default**: "Hor+", which multiplies `W` by `aspect / (16/9)`. The earlier
provisional decision ("constant vertical") is abandoned for the reference: it does not match this path.

---

## 2. Shaders: a simple format, readable outside the game

**[obs]** The materials (1,271 `.cxf` files, `docs/17`; 1,280 by magic, libraries of vertex+pixel programs, `docs/33`) and the global passes (two `.fxc` containers in
`resident/global_shader_combos/`) contain raw **Direct3D 9 SM3** bytecode. The `.fxc` container announces `n` combinations and
contains exactly `2n` bytecodes (n `vs_3_0`, n `ps_3_0`): **394** combinations in `global_shader_combos`, **294** in
`global_light_shader_combos`; each bytecode carries its constant table (`CTAB`) with names and registers, which makes it possible to
recover the role of each pass without the game. All were compiled by the same compiler, "Microsoft (R) HLSL Shader
Compiler 9.26.952.2844" **[obs]**.

The tools are two small modules: `tools/shaders/d3d9dis.py` (disassembler and `CTAB` reader) and `tools/shaders/sm3sim.py`
(single-pixel interpreter for the linear subset of the post-processing shaders). The interpreter serves as **proof**: a shader
is declared equal to its formula only if interpretation on random inputs gives the same result (tolerance 10⁻⁴).

Families of global passes (number of pixel shaders per constant set, `global_shader_combos`) **[obs]**:

| Family | Examples of constant names | Probable role [inf] |
|---|---|---|
| deferred lighting | `deferred_*`, `sslighting_*` (288 of the 294 of `global_light_shader_combos`) | light accumulation on the G-buffer |
| tone mapper and bloom | `SSToneMapper`, `SSFilmicToneMapper`, `SSBloomAdd`, `BloomBrightPassExp` | §3 |
| luminance | `LogLuminance`, `ExpLuminance`, `LuminanceDebug` | automatic exposure |
| anti-aliasing | `MultiSampledAntiAliasing2X/4X`, `…ColorOnly2X`, `EdgeExtract` | MSAA resolve done by hand |
| blur | `GaussianFilter`, `DownSample2x2/4x4`, `LowResEdgeBlur`, `dof_16bit`, `dof_24bit`, `MB_*`, `ScrVelBlur`, `SimpleMotionBlur` | depth of field, motion blur |
| overlays | `LensFlare`, `LightShaftsAdd`, `Letterbox`, `vignette`, `colourgrad`, `SpriteShader` | screen effects |
| transparency | `AlphaBlendingCombiner`, `AlphaBlendingRePopulate(ZBuffer)`, `LowResComposite` | compositing of low-resolution particles |

**[obs]** Names inherited from the Xbox 360 version remain (`deferred_lighting_Target1Tex360`, `MB_matMotion360`).

---

## 3. The HDR chain and the tone mapper

### 3.1 The flow
```mermaid
flowchart TB
    SCENE["HDR scene frame<br/>targets EightScreenHDR / QuartScreenHDR / HalfScreenHDR [obs : names]"] --> LOG["LogLuminance<br/>4 samples, Y = dot(rgb, 0.2125 / 0.7154 / 0.0721)<br/>ln(clamp(Y) + 1e-4) + 9.21034"]
    LOG --> DOWN["reduction (blur / downsample) [inf]"]
    DOWN --> EXP["ExpLuminance<br/>adaptation in the log domain<br/>1x1 texture"]
    EXP -->|"s11 = AveLum"| TM["SSToneMapper or SSFilmicToneMapper<br/>+ SSBloomAdd (option)<br/>+ power 1/2.2 (option)"]
    SCENE --> BP["SSBloomBrightPassExp<br/>exposed high-pass"]
    EXP --> BP
    BP --> BLUR["blur (Blur Passes / Blur Amount) [inf]"]
    BLUR -->|"s12 = bloom"| TM
    SCENE --> TM
    TM --> OUT["Displayable image"]
    EXP -.->|"last value"| EXP
```

The exact order of the passes within the frame is **[inf]** (deduced from the textures each shader reads, not from the code that chains them); the call order of the scene renderer is in §3.6, the target formats in §3.5.

### 3.2 The average luminance **[obs]**
- `LogLuminance`: average of 4 samples, luminance `Y = 0.2125 R + 0.7154 G + 0.0721 B`, clamped to `[lo, hi]` (constants), then
  `ln(Y + 10⁻⁴) + 9.21034` (= `ln((Y + 10⁻⁴)/10⁻⁴)`, positive).
- `ExpLuminance`: converts the average back (`e^(x − 9.21034)`), blends it with 0.5 by a factor `m`, then drives
  the adaptation luminance toward this target **in the logarithmic domain**:
  `ln L' = ln L + v·(ln target − ln L)` (`v` is the adaptation speed, `Exposure Speed` in the data **[inf]**).
  The texture contains the **inverse** `1 / clamp(L'·a + b)` (10,000 if the value is ≤ 10⁻⁴); `L` is read back as the inverse of the
  previous texel. This "previous texel" explains the two input textures `CurLum` and `LastLum`.

### 3.3 The tone mapper: two curves, three options **[obs]**
Common inputs: `c100.x = A`, `c100.y = B` and `L` = the 1×1 luminance texel. The exposure coefficient is
`s = B·(A·L − 1) + 1`, that is `(1 − B) + B·A·L`: `B` blends between "no automatic exposure" (s = 1) and "automatic
exposure" (s = A·L). The colour is multiplied by `s`, the luminance `Y` is computed, then only the **luminance** is
compressed while preserving the hue (`rgb × Ld / Y`).

| Variant | Compression `Ld(Y)` | Constants |
|---|---|---|
| `SSToneMapper` | `Y·(1 + Y/W) / (1 + Y)` (extended Reinhard) | `c100.z = W` |
| `SSFilmicToneMapper` | `K · Y^g / (Y^g + w)` | `c100.z = g`, `c100.w = w`, `c101.x = K` |

Options (4 combinations per curve, two copies of each in the container: 16 shaders, all verified):
- **bloom**: `b = bloom^c` (per channel, `c` = `SSBloomAdd_Curve`) then `rgb ← rgb·(1 − sat(b)) + b`;
- **gamma**: `rgb ← rgb^0.454545`, computed by `exp2(log2(x)·0.454545)`.

```text
; SSToneMapper (extrait annoté, ps_3_0)
texld r1, c0.xxxx, s11        ; L : texel 1x1 (centre de la texture)
mad   r0.y, c100.x, r1.x, -1  ; A*L - 1
mad   r0.y, c100.y, r0.y, +1  ; s = B*(A*L-1) + 1
mul   r0.yzw, r0.y, scene.rgb ; exposition
dp3   r1.x, r0.yzw, c1        ; Y
mad   r0.x, Y, 1/W, 1         ; 1 + Y/W
...   ; * Y / (1 + Y) / Y  -> rgb * (1 + Y/W) / (1 + Y)
```

**The names "Reinhard" and "filmic" are labels assigned in this review [inf]**; the second curve belongs to the Michaelis-Menten (Naka-Rushton) family,
not to Hable's shoulder-and-toe curve. The correspondence between the data settings (`Toe` 1.5; `Shoulder` 0.3; `White
Luminance`; `Exposure Key`, `docs/21` C3) and `A`, `B`, `W`, `g`, `w`, `K` is **not traced [?]**: the code that fills the
registers every frame is not read. Plausible reading **[inf]**: `White Luminance` ↔ `W` (the only setting that ranks
like the Reinhard white point), `Exposure Key` ↔ `A`.

### 3.4 The output conversion (C3)
- **[obs]** In 75,262 bytecodes (all the `.cxf` files and the two `.fxc` files) there is **no** constant of the piecewise sRGB curve
  (`12.92`, `1.055`, `0.055`, `0.0031308`). The only conversion present in the chain is the **1/2.2 power** (12 occurrences);
  the 2.2 power appears only in 10 debug visualization shaders.
- **[inf]** The labels of decision C3 (`PWL to sRGB`, `sRGB to sRGB`…) therefore point to a mechanism other than these shaders:
  a hardware gamma ramp (`PWL` = "piecewise linear": a table), or the `SRGBWRITEENABLE` render state on the Direct3D side, which was not
  examined. **"No sRGB constant in the shaders" does not prove "no sRGB conversion"** (§5).
- **Decision for the port.** Reference: reproduce the formulas above exactly, including the `pow(1/2.2)` when the "gamma"
  variant is chosen. The variant without gamma combines with an external conversion (ramp): port option.

There is a **third**, older tone mapper: `ToneMapper_*` (`base_tone`, `base_saturation`, constants of the
set `0x29ec2`), initialized by `0xae1510` with `LogLuminance`/`ExpLuminance`. Its shaders are in the data but **not
covered by the checks** and its default usage is unknown **[?]**.

### 3.5 The formats of the render targets **[obs]**
The targets are declared in a table built by `0xae7bd0` (name, size divisor, **format code**) and handed to the texture entries by
`0xae82d0`, which stores the code at entry `+0xb4`. The texture creation `0x9fb8e0` turns the code into a Direct3D 9 format with a
switch (jump table `0x9fbe60`, byte table `0x9fbe74`, 24 codes; anything above is `0x15`).

| Code | Direct3D 9 format | Targets |
|---|---|---|
| `9` | `0x15` `A8R8G8B8` (8 bits per channel) | `FullScreenPingPong`, `HalfScreenLDR_0/1`, `QuartScreenLDR_0/1` |
| `0x13` (19) | `0x71` `A16B16G16R16F` (**16-bit float, 4 channels**) | `HalfScreenHDR` (size/2), `HalfScreenHDR_Temp`, `QuartScreenHDR` (size/4), `EightScreenHDR` (size/8), `EightScreenHDR_1` |
| `8` | `0x72` `R32F` (32-bit float, 1 channel) | luminance chain `AL_Zero_`, `AL_One_`, `AL_Two_`, `LastAvgLuminance_` (16×16) |
| 15, 20, 21 | `0x74` `A32B32G32R32F` | none of the targets listed above |
| 22, 23 | `0x4b` `D24S8` (depth) | none of the targets listed above |

- **[obs]** The format of the HDR targets is therefore **half-float RGBA (`A16B16G16R16F`)**, not 32-bit. The luminance textures of §3.2
  are single-channel 32-bit floats.
- **[obs]** `EightScreenHDR_1` is the only HDR target with a fallback: its code is `9` (8 bits) when the device field `+0xb60` is `0x15`, else `0x13`.
  The field is set by the capability probe `0x50d340`: `CheckDeviceFormat` (usage `0x20000`, `QUERY_FILTER`, texture type, HAL) of `A16B16G16R16F`;
  `+0xb60` = `0x71` if it passes, `0x15` otherwise. The other HDR targets are declared `0x13` without this test, so on a card that cannot
  filter half-float textures the table itself is not adapted, only this target **[inf]**.
- **[obs]** The back buffer (`0x78f2f0`) is `A8R8G8B8` with a `D24S8` depth buffer: the HDR targets are intermediate; the final image
  is written at 8 bits per channel. No full-resolution HDR target appears in the table: the scene colour target that feeds the half,
  quarter and eighth reductions is not in this table; it is the node `color` of the lighting pass, `A16B16G16R16F` at the render size (`docs/37` section 2.2) (`FullScreenPingPong` is 8-bit).
- **[obs]** The probe `0x50d340` also tests depth-texture formats (`INTZ`, `RAWZ`, `DF24`, `DF16`) and `D24S8` as a last resort, stored at
  `+0xb54`.

### 3.6 Order of the passes in the frame
**[obs]** The scene renderer `0x4b7bb0` (114 direct calls) starts with `BeginFrame` (`0x50e8d0`) and ends with `Present` (`0x50e400`,
[chapter 3](03-main-loop.md) §8.1); the draw calls in between are in a fixed order, locked as a sequence by `check_frame_order.py`
(first calls: `0x5a0130`, `0x4936e0`, `0x4936f0`, `0x50e8d0`, `0x559950`, `0x88ac50`; last: `0x4b8a00`, `0x4b6010`, `0x4b8740`, `0x4b7910`, `0x7c1e50`, `0x50e400`).
**[?]** The match between these calls and the passes of §3.1 (log-luminance, bloom, tone mapper) is not traced: the shaders are looked up by
name (`0x5136d0`) and bound by the render environment, so the textures read by each shader give the dependencies, not the call order.

---

## 4. The rest of the rendering engine **[obs: existence]**

Only the **existence** is measured (RTTI classes and strings); behaviours are **[?]** unless stated.

- **Crayon2 layer**: `cRenderTargetManager`, `cMaterialComboManager` (shader combinations), `cLocalRenderEnv`, `cTextureManager`,
  `cDrawPrimitive`, `cRenderable`/`cRenderableGeom` (`docs/15` §7).
- **Post-processing** (`SplitSecondPostProcess`): `cPostProcessManager`, `cSSBloomEffect`, `cSSColourCube`, `cSSMotionBlur`,
  `cSSLensFlareEffect`, `cSSParticleFlareEffect`, `cSSLowResRender`; and `PostProcess::cDepthOfFieldEffect`. The settings come from
  `PostProcessDatabase/*.params` (different per zone, C3).
- **Shadows**: `Lighting::cShadowMap`, `cShadowMapCascade` (+ `Max`, `BC`, `Fixed`), cascaded maps (strings `Lighting/CSM/…`).
- **Particles: 7 families** (distinct C++ traits): `Environment`, `Flare`, `Geometry`, `Light`, `Screen`, `Standard` (timeline) and
  `Vehicle`, each with its factory, its controller pool and its rewind manager (`Rewind…`, `docs/13`).
  The string `StandardParticle_AspectRatio` indicates that standard particles receive the screen ratio **[inf]**.
- **Sectors and occlusion**: `EnvironmentSS::cSectorModel`, `cSubSector`, `cSeclusionZoneGrid`, `cSeclusionZoneContainer`,
  `cOcclusionQueryClient` (GPU occlusion queries **[inf]**) and `InGame::cSeclusionZonesAlongTrack`. Debug settings
  (`Sectors/Streaming/…`, `Sectors/Occlusion/Render HUD`, `Seclusion/Track/…`) show a **division into sectors with occlusion
  zones attached to the track** (`….seclusion` files per sub-track, `Seclusion.ark`, whose `out/seclusion` contains 16 `.bin` members, not measured by a check); the visibility
  algorithm is not decoded **[?]**.
- **Frustum test**: a job `FrustumCullingJob` exists and uses the same `W×H` rectangle as the projection (`0x50b420`
  → `0x579500`) **[inf]** (decompiler reading).

> **Dig: a 2009 compiler in a 2010 game.** *[obs]* All global shaders carry the signature
> "HLSL Shader Compiler 9.26.952.2844", and `…Tex360` names recall the Xbox 360 version. *[ctx?]* This version corresponds,
> as far as known, to the August 2009 DirectX SDK, nine months before the executable's link date (`digs.md`, E1).

---

## Port update (2026-10-18): the renderer that was built from this chapter

The port now draws real levels with the executable's own shaders (`docs/24`, `29`, `33`, `35`, `37`, `40`, `48`). What it settled, against the questions of §5:

- **Shaders.** All 75,262 Direct3D 9 bytecodes of the corpus (37,631 `vs_3_0` and 37,631 `ps_3_0`, 3,992 distinct) parse and translate to WGSL in `ss-shader`, with an interpreter as test oracle (`docs/24`) **[obs]**. 37,815 CXF blocks are bound to materials; 317,389 of 317,767 (pass, material) entries resolve on 12,361 models (`docs/33`) **[obs]**.
- **Render states** (the "Direct3D 9 render states were not collected" item). They are written by code, never by data. The executable never calls `SetRenderState` per draw: a cache object (`[0xd64b3c]`, 210 states) keeps a shadow table with an undo log and scope push and pop, and `0x405750` flushes the differences before a draw; 20 typed setters wrap it, and the baseline forced at start (`0x50a830`, 39 states) is the default of every pass. 608 state writes in 83 functions were collected (`docs/35`) **[obs]**.
- **Targets and pass order** (the "order of the passes" item). A render graph built by `0xa06f80` declares the targets; the deferred part is `GBuffer_RT`, three `A8R8G8B8` colour targets (`g_color_0..2`) and a depth target at the render size, lighting goes to an `A16B16G16R16F` target, and the viewports for one to four views were replayed on the interpreter. The frame program of `0x4b7bb0` is documented pass by pass (`docs/37`) **[obs]**. 1,347 pipelines build over the 11 levels with no error on a software adapter (`docs/37`).
- **Sector visibility and LOD** (the "algorithms of sectors" item, in part). The draw lists are built per view by `0x78b0c0` calling `0x7c5570`: the camera sector is the first whose quad A contains the eye, the distance is taken from the eye's (x, z) to the sector's model box, and the LOD level is 3 under the first tweak distance, 2 under the second, 1 under the third, else 0 (tweaks `EnvironmentSS/LODs`; per-level overrides in `params/citylod.params`, downtown 150 / 300 / 1500). Thirty-five statements are pinned by `check_sector_visibility.py` (`docs/37` §8) **[obs]**. The effect was large: the browser build had been recording 71,210 draw entries (six stacked copies of every sector) and dropped to 12,221 draws on downtown (`docs/45` §6.1).
- **Lighting.** The lighting stage `0x88c180` runs the executable's own `ss_global_light_pass` shader; its combinations are named by the CRC-32 of the feature string (bits: light scattering, MSAA edge, shadow, sun light, sky, local light). The sun axis is `(sin r cos e, -sin e, cos r cos e)` with `r` in turns of 2 pi (the first reading of it was wrong and is corrected in `docs/40` §16 to 20), the constants are written by `0x88ac50`, the light scattering registers `c27..c30` are fed from `0x8944a0`, the body reflects a paraboloid map of 768 x 384 rendered around the car, and the livery is composited from 47 `<car>_bodypaint` DXT1 images of 1024 x 2048 (`docs/40`) **[obs]**; the diffuse ramp spacing and the tone-curve form stay **[inf]**.
- **The tone mapper** (the "which tone mapper" item). The filmic form `K Y^g / (Y^g + w)` with `Filmic Toe` and `Filmic Shoulder`, `Exposure Key` 0.19, `White Luminance` 1 and `Min/Max Average Luminance` 0.045 / 5 is **[inf]** (with white 1 the alternative `Y(1 + Y/W)/(1 + Y)` is the identity, so it cannot be the default); the final overlay (tone mapper, then a colour-cube blend and a gradient and vignette) uses 66 cubes of 1024 x 32 (`docs/40` §13, task P5g).
- **Particles and post effects** (`docs/48`). The 161 particle-class fields are read from the executable's visitors; 2,606 records hold 316,486 values within their declared ranges. `SimpleMotionBlur` (camera only, four taps) and `dof_24bit` are ported from their bytecode, but the feed is a stand-in. Findings that close questions: `TiledLighting_LightConstants` is declared by 144 light pixel shaders and read by none, and the light-shaft shaders have no tweak, constant name or code reference (dead library code) **[obs]**.
- **FOV.** The vertical field of the player chase camera at rest is 40.2 degrees for `Musclecar_12` (file `MuscleChaseLowEnd`), rising to about 75 with speed (`docs/27`, task P7b) **[obs]**.

Not addressed by the port: the occlusion-zone algorithms and the format of the 16 `.bin` files of `Seclusion.ark` (§5) are not addressed by this update; the diffuse ramp spacing and the tone-curve form stay **[inf]**, and the motion-blur feed is a stand-in.

## 5. What is not known yet
- ~~**[?]** What, in the game, chooses between `FieldOfView4To3` and `FieldOfView16To9`~~: nothing at run time in the code read (§1.3): the ratio test is dead
  code at `0x4513e0`, `0xa74960` and `0x4b8dd0`, the 4:3 value is copied to the camera (`+0x48`) and never read. Still unknown **[?]**: what happens at a ratio
  that is neither 16:9 nor 4:3 (answer: the same formula, only the width of the field is fixed) and whether another path reads `+0x48`.
- **[?]** Split screen: the computation of `0x4513e0` uses the size of the whole device; the effect of the "FOV Scale" of the split-screen
  settings is not read. Other camera types: units and path not verified.
- ~~**[?]** The format of the HDR targets (16- or 32-bit floats, or other)~~ — answered in §3.5: `A16B16G16R16F` (half-float RGBA); luminance in `R32F`; the full-resolution scene colour target stays unidentified **[?]**.
- **[?]** The code that fills `A`, `B`, `W`, `g`, `w`, `K` every frame and the correspondence with `Toe`, `Shoulder`, `Exposure Key`.
  Which tone mapper (Reinhard, "filmic", old `ToneMapper_*`) is used by default.
- **[?]** The default output conversion (`SRGBWRITEENABLE`, hardware ramp or nothing). ~~the Direct3D 9 render states were not collected~~ — answered in the Port update (`docs/35`: 210 states, 608 writes).
- ~~**[?]** The exact order of the passes within the frame~~ — answered in the Port update (`docs/37`: render graph and frame program of `0x4b7bb0`). **[?]** The precise role of the blurs (number of passes and `Blur Passes` setting) is open.
- ~~**[?]** The algorithms of sectors and particles~~ — answered in part in the Port update (sector visibility and LOD, `docs/37` §8; particle records, `docs/48`). **[?]** The occlusion-zone algorithms and the format of the 16 `.bin` files of `Seclusion.ark`.
- **[?]** The rendering order (G-buffer, deferred lighting, transparency): the shaders are known, not their sequence.

## 6. Checks that lock the figures of this chapter
[`specs/checks/check_frame_order.py`](../../specs/checks/check_frame_order.py) (§3.5 formats, §3.6 order): render-target table, code → format switch, device probe; [`specs/checks/check_render_chain.py`](../../specs/checks/check_render_chain.py): constants (0.5; 16/9; 1.0; π/180); disassembly
of `0x4513e0`, `0x50aaf0`, `0x50b180`, `0x794950`, `0x4b2670`, `0xa62e10`; counts of the two `.fxc` containers; equivalence of **16**
tone mapper shaders to their formula (8 variants); `LogLuminance` and `ExpLuminance`; 75,262 bytecodes without sRGB constant; RTTI
classes (16) and 7 particle families; single compiler; vertical angle gap of the data medians. The rest of the chapter
(§3.1 pass order, §4 roles) is marked **[inf]** or **[?]** for lack of a check.

## 7. Mistakes made along the way
See `docs/mistakes.md`, nos. 66 to 70. In summary: FOV verdict drawn too broadly from a single function, check labels stronger than their
code, x87 pseudo-code mistaken for the SSE binary, wrong sign hypothesis in `ExpLuminance` (corrected without weakening the check).
