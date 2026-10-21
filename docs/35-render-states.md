# 35 — Render states: how a Direct3D 9 game with no state data configures its draws (`ss-materials::render_state`, task P5c)

**The question.** A material file says which shaders and textures a surface uses. It does not say whether the surface blends, tests depth, culls or writes alpha. [`docs/33`](33-materials-crate.md) section 6 left that question open; this note answers it. **Where do the blend, depth, cull, alpha-test, stencil and colour-write states of a 2010 Direct3D 9 renderer live, and how do you reproduce them without the source?** The answer is that they live in code, behind a state cache, and that recovering them means reading 83 functions and 608 state writes.

> Provenance: written by Claude under human direction. Code in `ss/ss-materials/src/render_state.rs` and `render_state_table.rs` (generated), generator `tools/render_states.py`, check `specs/checks/check_render_states.py`, tests `render_state` (10 unit tests) and `ss/ss-materials/tests/render_state.rs` (data test, run by `check_materials.py` with the other tests of the crate). Tags: **[obs]** measured by the check or a test on the exe or the data; **[inf]** deduced; **[?]** open; **[ctx]** general historical knowledge, never measured here (**[ctx?]** when uncertain). The D3D9 enumeration names (render-state ids, blend factors, vtable slot order) are the public SDK values, taken from memory of the SDK headers, not from a file of this project **[inf]**; the check backs the ones it needs by argument counts and value ranges seen in the exe.

## 1. States are written by code, through a shadow cache, never by data

**[obs]** Blend, depth, cull, alpha test, stencil and colour-write states are written by code, never by data. The exe never calls `SetRenderState` per draw: it writes a shadow table through a cache object (`[0xd64b3c]`, 210 states) with an undo log and scope push/pop, and flushes the differences before a draw (`0x405750`). 20 typed setters wrap the cache (`Depth`, `Blend`, `Cull`, `ColorWrite`, ...); the baseline vector forced at start (`0x50a830`, 39 states) is the default of every pass. The crate carries the baseline, the setters, the 608 state writes of the 83 functions that make them, the 62 operations the scene renderer `0x4b7bb0` performs itself, and, for 15 of the 24 passes, the write sets in effect at each use of the pass key. Seven passes (`lightprepass`, `unlit`, `ss_water`, `skydome`, `default`, `alpha_motion`, `opaque_far`) have no state context in the code. The vertex declaration is built from the model file by two jump-table maps and cached by hash; for the 317,389 resolved (model entry, vertex shader) pairs of the game data, every vertex-shader input is declared by the model and every matched element has a wgpu format. Render-target and viewport binding per pass is resolved in `docs/37` (render graph `0xa06f80`; summary in section 11).

**[ctx]** Direct3D 9 exposes each fixed-function and pipeline state as an individual `SetRenderState` call on the device, and each call crosses into the driver. **[inf]** That cost is the likely reason for the cache found here: the exe records what it wants in a shadow table and sends only the differences, once, just before a draw. **[ctx?]** The `A16B16G16R16F` vertex-texture query and the vendor render-to-vertex-buffer channel of section 10 belong to the same period: SM3 cards from different vendors did not all offer vertex texture fetch.

## 2. A 210-entry shadow table with an undo log sits between the code and the device **[obs]**

```mermaid
flowchart LR
  code["pass / feature code"] -->|"typed setter<br/>Depth, Blend, Cull ..."| set["0x50a0e0 (id, value)"]
  code -->|"0x41fd80"| push["push scope<br/>(undo depth)"]
  code -->|"0x41fee0"| pop["pop scope<br/>(restore)"]
  set --> shadow["shadow table +0x14+4*id"]
  set --> undo["undo log (id, old)<br/>+0x6a8 / +0x6ac"]
  set --> dirty["dirty list<br/>+0x788 / +0x78c"]
  flush["0x405750 flush"] -->|"differs from applied (+0x35c)"| dev["device slot +0xe4<br/>SetRenderState(id, value)"]
  shadow --> flush
  dirty --> flush
```

| Offset | Content |
|---|---|
| `+0x14 + 4*id` | shadow value, 210 ids (`0x50a090` loops `< 0xd2`) |
| `+0x35c + 4*id` | value last applied to the device, -1 after a reset (forces the write) |
| `+0x6a8`, `+0x6ac` | undo log: count, array of (id, previous shadow value) |
| `+0x6b0 + id` | dirty byte; `+0x788` / `+0x78c` dirty list count and array |
| `+0x794`, `+0x798` | scope marker stack: count, array of undo depths |
| `+0x79c` | the `IDirect3DDevice9` |

- `0x50a0e0(id, value)` stores, logs the old value and marks the id dirty; `0x50a7b0(id, value)` forces a value without logging (the baseline); `0x41fd80` pushes the undo depth; `0x41fee0` pops it and restores every logged value above it; `0x50a310` undoes one write, `0x50a590(n)` / `0x50a610` / `0x50a620` / `0x50a660` / `0x50a670` undo n = argument, 2, 3, 4, 1. A scope push is often compiled inline (`mov [obj + 0x794], eax`).
- Two flushes: `0x405750` compares with the applied value (73 call sites, before draws), `0x453ee0` writes every dirty id (one caller, `0x4551b0`). The only other direct `SetRenderState` users are the Scaleform renderer (section 9) and eight vendor writes (section 10); five more functions load a field or a vtable entry at `+0xe4` of other classes. The two flushes are the only places that call the device slot `+0xe4` with cache values **[obs]** (check: 19 functions that load that slot and call it, classified).
- The device vtable slot of `SetRenderState` is `+0xe4` (index 57), of `SetSamplerState` `+0x114` (69), of `CreateVertexDeclaration` `+0x158` (86), of `SetVertexDeclaration` `+0x15c` (87) **[inf]** (SDK order); the call sites have 3, 4, 3 and 2 stack arguments including the device, as those methods take.

## 3. Twenty typed setters wrap the cache **[obs]**

Address, name, argument count (from `ret N`), states written in call order. Arguments are the stack order (first argument pushed last).

| Setter | Args | States written |
|---|---|---|
| `0x50a0e0` RS | id, value | the id |
| `0x50a150` Depth | test, write, func | ZENABLE = (test==1), ZWRITEENABLE = (test==1 and write==1), ZFUNC |
| `0x50a1a0` DepthBias | on, bias, slope | DEPTHBIAS, SLOPESCALEDEPTHBIAS (both 0.0 when off) |
| `0x50a200` AlphaTest | on, func, ref | ALPHATESTENABLE, ALPHAFUNC, ALPHAREF |
| `0x50a240` ColorWrite | r, g, b, a, target | COLORWRITEENABLE / 1 / 2 / 3 (table `0xd16bc4` = 168, 190, 191, 192), mask R, G<<1, B<<2, A<<3; skipped unless the device caps allow it (target 0: bit `0x80` of `[0xd64708]+0x5d4`; targets 1..3: bit `0x4000`) |
| `0x50a630` ColorWriteRgbA | rgb, a, target | `ColorWrite(rgb==1, rgb==1, rgb==1, a==1, target)` |
| `0x50a2b0` Blend | on, src, dst, op | ALPHABLENDENABLE, SRCBLEND, DESTBLEND, BLENDOP |
| `0x50a320` BlendAlpha | on, src, dst, op | SEPARATEALPHABLENDENABLE, SRCBLENDALPHA, DESTBLENDALPHA, BLENDOPALPHA |
| `0x50a370` BlendFactor | r, g, b, a | BLENDFACTOR (ARGB packed) |
| `0x50a300` Cull | mode | CULLMODE |
| `0x50a3a0` / `0x50a3b0` / `0x50a3d0` | v | STENCILENABLE / TWOSIDEDSTENCILMODE / STENCILWRITEMASK |
| `0x50a3e0` StencilFunc | func, ref, mask | STENCILFUNC, STENCILREF, STENCILMASK |
| `0x50a410` StencilOp | pass, fail, zfail | STENCILPASS, STENCILFAIL, STENCILZFAIL |
| `0x50a440` / `0x50a480` | | the CCW_ counterparts (`0x50a480` pops three arguments and reads one) |
| `0x50a4a0` Wireframe | | FILLMODE = 2 (debug overlay) |
| `0x50a4b0` SrgbWrite | on | SRGBWRITEENABLE = on and `[0xd722a4]` |
| `0x50a4f0` ResetBasic | | CULLMODE 1 (none), ALPHABLENDENABLE 0, ZENABLE 0, COLORWRITEENABLE 0xf (fullscreen quads) |

Call counts in the exe (608 writes, 83 functions, 47 values read at run time): Blend 204, Depth 144, Cull 48, ColorWriteRgbA 38, ColorWrite 34, BlendAlpha 32, AlphaTest 30, DepthBias 20, StencilFunc 15, StencilOp 12, ResetBasic 8, Wireframe 6. The full list with addresses is `CODE_WRITES`.

## 4. A 39-state baseline is the default of every pass **[obs]**

`0x50a830` calls `0x50a090` (reset) then forces 39 states: ZENABLE 1, ZWRITEENABLE 1, ZFUNC LESSEQUAL (4), CULLMODE CCW (3), FILLMODE SOLID (3), ALPHATESTENABLE 0, ALPHAFUNC ALWAYS (8), ALPHAREF 0, ALPHABLENDENABLE 0, SRCBLEND ONE, DESTBLEND ZERO, BLENDOP ADD, separate alpha off with ONE / ZERO / ADD, SCISSORTESTENABLE 1, LIGHTING 0, COLORWRITEENABLE 7 on the four targets (RGB, no alpha), SRGBWRITEENABLE 0, DEPTHBIAS 0, SLOPESCALEDEPTHBIAS 0, BLENDFACTOR 0xff000000, stencil off (func ALWAYS, ref 0, mask and write mask `0xffffffff`, ops KEEP). Where a pass sets nothing, this is its state (`BASELINE`).

## 5. The scene renderer sets few states itself; its section functions set the rest **[obs]**

The scene renderer `0x4b7bb0` writes few states itself (`SCENE`, 62 operations); most of the work is in section functions it calls, in this order (relevant callees only, each loop-guarded by the view count):

| Section | Pass keys used inside | State sets of the section |
|---|---|---|
| `0x4b8870` / `0x4b89c0` | none | begin / end of the G-buffer: bind `[0xd6f840]`, the deferred-renderer object whose group is registered under the name `GBuffer_RT` **[obs]** (`docs/37` section 2.3; three `A8R8G8B8` targets and a depth target), colour mask 0xf on three targets (RT0..RT2) minus five debug channel toggles (`[0xd71660]`, `68`, `70`, `78`, `80`), then three undos |
| `0x4b6300` | `pre_zed` (via `0x78bb40`), `opaque` (many), decals (`0x78bc20`), `opaquebackdrop` (`0x78b550`) | none of its own; sub-sections below |
| `0x4b6e50` (argument 1 once, 0 otherwise) | `alphatest` | scope, under the flag `[0xd71560]`: colour write RT0 rgb, ALPHATEST on, GREATER, ref `[0xd11788]` |
| stencil replay `0x4b7fba..0x4b807d` (inside the scene function) | the two lists above | ALWAYS / REPLACE, ref 1, no colour write, no depth test, no cull |
| stencil use `0x4b80a1..0x4b82d3` | | EQUAL / KEEP, ref 1, colour write RT2 only, no depth test; one flush |
| `0x4b71b0` | `posh_alpha` | scope: colour write 0xf / 0xf / 7 on RT0..RT2, BLENDFACTOR from byte `[0xd71590]`, blend SRCALPHA / INVSRCALPHA, separate alpha ONE / ZERO |
| `0x4b7340` (twice, the second with wireframe) | `alpha` | scope: blend SRCALPHA / INVSRCALPHA ADD, ZTEST on, ZWRITE off, LESSEQUAL |
| `0x4b6840` | `corona` | in `0x78c2a0`: blend SRCALPHA / ONE, ZTEST on, ZWRITE off, colour write RT0 rgb only |
| `0x4b6be0` (through `0x48f310`, `0x48f8d0`) | none | two fullscreen scopes: ZTEST on, ZWRITE on, ZFUNC ALWAYS, no blend, cull none, colour write 0xf; then no depth test, no blend, cull none, colour write RT0 rgb |
| `0x4b9100` | none | scope: no depth test, no depth write, cull none |

The conditions of the stencil blocks (`cmp eax, 2 ; jl`, `cmp [0xd714e4], 3`) point at a split-screen or multi-view mode, the roles of the stencil replay and use are **[?]**. Wireframe (`FILLMODE 2`) calls wrap the lists under debug flags.

## 6. Fifteen of the 24 passes have state sets, the other seven have none **[obs]** (what the code writes) / **[inf]** (the role)

`PASSES` holds, for each pass key use below the section roots, the writes in effect in the nearest scope: unconditional writes (`definite`), writes behind a condition (`guarded`, with the comparison and the jump that skips them) and the use sites. Several uses share a variant. The table below reduces them; "baseline" means no write.

| Pass | Depth | Blend | Alpha test | Colour write | Cull | Source |
|---|---|---|---|---|---|---|
| `pre_zed` | baseline, depth bias (dynamic floats `[0xd7e678]`, `[0xd368bc]`) | baseline | baseline | RT0..RT2 = 0 | baseline | `0x78bb40`; writes run when `[0xd71578]` is 0, inside the section flag `[0xd71550]` |
| `opaque` | baseline (test, write, LESSEQUAL) | baseline | baseline | RT0..RT2 = 0xf (section `0x4b8870`) | baseline, NONE for double-sided draws | `0x4b6300`, `0x832300` |
| `opaquebackdrop` | baseline | baseline | baseline | as opaque | baseline | `0x78b550` |
| `alphatest` | baseline | baseline | on, GREATER, ref `[0xd11788]`, under the flag `[0xd71560]` | RT0 rgb | per draw | `0x4b6e50` |
| `decal_alphablend` | test on, write off, LESSEQUAL, depth bias | SRCALPHA / INVSRCALPHA ADD | baseline | RT0 rgb, RT1 0, RT2 rgb | baseline | `0x78bc20`; section flag `[0xd11720]`, `[0xd71578]` 0, sub-pass toggle `[0xd3689c]` |
| `decal_add` | as above | ONE / ONE ADD | | | | toggle `[0xd36884]` |
| `decal_mul` | as above | ZERO / SRCCOLOR ADD | | | | toggle `[0xd3688c]` |
| `decal_alphatest` | as above | blending off | | | | toggle `[0xd36894]` |
| `alpha` | test on, write off, LESSEQUAL | SRCALPHA / INVSRCALPHA ADD | baseline | baseline | per draw | `0x4b7340` |
| `posh_alpha` | baseline | SRCALPHA / INVSRCALPHA, separate alpha ONE / ZERO, blend factor from `[0xd71590]` | baseline | RT0 0xf, RT1 0xf, RT2 rgb | per draw | `0x4b71b0` |
| `corona` | test on, write off, LESSEQUAL | SRCALPHA / ONE ADD | baseline | RT0 rgb, RT1 0, RT2 0 | baseline | `0x78c2a0` |
| `shadow_opaque`, `shadow_alphatest` | none found | none found | none found | none found | from the light settings (`[edi+0x10]` at `0xad5a14`, `[edi+0xc]` at `0xac9894`, constant 3 at `0x484c1c`) | `0xac5aa0`, `0x4648f0`, `0x78b260` |
| `opaque_reflection`, `alphatest_reflection` | none found | none found | none found | none found | | `0x484000` |
| `lightprepass`, `unlit`, `ss_water` | | | | | | getter only called by the label table `0x7a16b0` |
| `skydome`, `default`, `alpha_motion`, `opaque_far` | | | | | | no reference in the code |

- The decal sub-passes are drawn in this order (`0x78bd26`..`0x78be57`): alphablend, add, mul, alphatest; `decal_add` and `decal_mul` are keys of no model (the 19 keys used by models exclude them), so they are code-only.
- Each `guarded` write of `PASSES` carries its whole condition chain, outermost first (`cmp ... ; jcc` means the write is skipped when the jump is taken). The globals met: `[0xd11720]` (decal section), `[0xd71578]` (zero for the pre-z and decal writes), `[0xd71550]` (pre-z section), `[0xd3689c]`, `[0xd36884]`, `[0xd3688c]`, `[0xd36894]` (one toggle per decal sub-pass), `[0xd71560]` (alpha-test block), `[0xd0e53c]` (alpha scope), `[0xd0e54c]` and `[0xd11758]` (posh_alpha). What sets them is **[?]**.
- `0x7a16b0` maps the pass keys to labels: `LightPrePass`, `PreZed`, `Opaque`, `OpaqueBackdrop`, `OpaqueReflection`, `AlphaTest`, `AlphaTestReflection`, `Alpha`, `PoshAlpha`, `DecalAdd`, `DecalMul`, `DecalAlphaTest`, `DecalAlphaBlend`, `ShadowOpaque`, `ShadowAlpha`, `WaterSurfaces`, `Corona`, `Unlit`.
- `0x814bd0` / `0x7a6db0` / `0x7a6dd0` only compare or activate pass keys in the pass manager (`[renderer + 0xd00]`, `0x815150` / `0x8152f0`); the states do not come from there. The sites listed for `opaque`, `alphatest` and `alpha` inside the decal and list code are such key comparisons, which is why some variants of `PASSES` carry states of an unrelated scope: read a variant with its `root` and `function`.
- **Per-draw states [obs]:** `0x832300` (the mesh draw) pushes a scope and writes CULLMODE = 1 (none) when bit 0 of the draw flags is set, so double-sided materials are a draw flag, not a pass state; `0x4e3ad9` (alpha and alphatest draws) writes CULLMODE from a stack argument; `0x8b56a2` (a sprite or particle draw, under the `alpha` section) writes SRCBLEND, DESTBLEND and BLENDOP from fields `+0xf0`, `+0xf4`, `+0xf8` of a particle material, then CULLMODE CW (2) or CULLMODE NONE with ZFUNC ALWAYS in a second scope. Which data files fill these fields is **[?]**.

## 7. The pixel shaders' colour outputs agree with the render-target masks **[obs]**

Scan of the 12,346 models of `out/` (`check_render_states.py`; 317,210 entries resolved against the libraries found in the same extracted archive, pixel shader of variant digit 0): the register `oC#` written by the shader of each pass.

| Colour outputs | Passes |
|---|---|
| `oC0`, `oC1`, `oC2` | `alphatest`, `decal_alphablend`, `decal_alphatest`, `opaquebackdrop`, `posh_alpha`, `alpha_motion`; most of `opaque` (193,651 of 216,934 entries), `default`, `unlit`, `skydome` (44 of 124) |
| `oC0` only | `alpha`, `corona`, `pre_zed`, `opaque_far`, `opaque_reflection`, `alphatest_reflection`, `shadow_opaque`, `shadow_alphatest`, `ss_water`; the rest of `opaque` (23,283), `skydome`, `default`, `unlit` |

**[inf]** This is the three-target G-buffer (`GBuffer_RT`, section 5) for the deferred passes and a single target for forward and depth-only passes. It agrees with the masks: the decals write RT0 and RT2 and mask RT1; `corona` writes RT0 only; `pre_zed` masks all three. The grouping of the channels and their meaning (from the debug toggles) are in `docs/37` section 2.3.

## 8. Vertex declarations are built from the model file and every shader input is covered **[obs]**

```mermaid
flowchart LR
  file["r0108 declaration<br/>stride, n x (stream, offset, type, usage, index)"] --> h["0x5082a0<br/>hash of 20*n bytes"]
  h -->|"new"| b["0x507e20<br/>D3DVERTEXELEMENT9 array"]
  b --> m1["type: 0x513ea0"]
  b --> m2["usage: 0x513da0"]
  b --> c["CreateVertexDeclaration (+0x158)"]
  h -->|"seen"| r["cached declaration"]
  c --> r
```

- `0x507e20` copies stream and offset as 16-bit words, maps type and usage, copies the usage index, sets method 0, and ends with `{stream 0xff, type 0x11}` (`D3DDECL_END`). `0x5082a0` is its only caller; the same function builds the declarations that the exe defines itself.
- **Type map** (`0x513ea0`, jump table at `0x513f14`): the file type is the `D3DDECLTYPE` for 0..13, 14 becomes 8 (UBYTE4N, not DEC3N), 15 and 16 are FLOAT16_2 and FLOAT16_4, above 16 is UNUSED (17). **Usage map** (`0x513da0`, table `0x513dfc`): identity for 0..13 except 9 (POSITIONT) which becomes POSITION; above 13 is POSITION. `docs/17` read the file fields as D3D enums directly; that holds for every value the data uses, and the maps are what the exe does for the others.
- **The data uses nine (type, usage) pairs** over 12,346 models and 103 distinct declarations (variants A and B): position FLOAT3 or FLOAT16_4, and TEXCOORD with FLOAT1, FLOAT2, FLOAT3, FLOAT4, UBYTE4N, FLOAT16_2, FLOAT16_4. Normals, tangents, packed colour and uv sets are all `TEXCOORD n`; the shader decides what each one is.

| File (type, usage) | `D3DDECLTYPE` / usage | wgpu `VertexFormat` | Bytes |
|---|---|---|---|
| (0, 5) | FLOAT1 / TEXCOORD | `Float32` | 4 |
| (1, 5) | FLOAT2 / TEXCOORD | `Float32x2` | 8 |
| (2, 0), (2, 5) | FLOAT3 / POSITION, TEXCOORD | `Float32x3` | 12 |
| (3, 5) | FLOAT4 / TEXCOORD | `Float32x4` | 16 |
| (8, 5) | UBYTE4N / TEXCOORD | `Unorm8x4` | 4 |
| (15, 5) | FLOAT16_2 / TEXCOORD | `Float16x2` | 4 |
| (16, 0), (16, 5) | FLOAT16_4 / POSITION, TEXCOORD | `Float16x4` | 8 |

  `DeclType::vertex_format` also maps D3DCOLOR (BGRA, `Unorm8x4Bgra`, present in the pinned wgpu 30 **[inf]**) and the normalised 16-bit types; UBYTE4, SHORT2, SHORT4, UDEC3 and DEC3N return `None` because D3D9 converts integers to float and wgpu keeps them as integers (not used by the data).
- The most frequent declaration (151,791 occurrences in the models): stride 24, FLOAT3 position, FLOAT16_2 `TEXCOORD0`, UBYTE4N `TEXCOORD1`, UBYTE4N `TEXCOORD2`. Others: stride 28 with FLOAT16_4 `TEXCOORD0` (19,010), stride 32 with five elements (10,152), stride 16 (position + FLOAT16_2, 9,338), stride 12 (position only, 9,260).
- **Matching to the shader [obs]:** D3D9 binds an element to a vertex-shader input by (usage, usage index). `vertex_layout(elements, vs)` does it with the `dcl` inputs of `ss_shader::Shader`: the shader location is the input register, the format comes from the element. Over the 317,389 resolved (entry, declaration, vertex shader) triples of the game data, every vertex-shader input is declared (0 missing), no matched element lacks a wgpu format (0), 11,825 pairs have elements the shader does not read, and 1,135,022 attributes result (`tests/render_state.rs`, FIG line). An input without an element would read (0, 0, 0, 1) in D3D9; none occurs.
- **Built-in declarations [obs]:** the exe creates 12 declarations of its own; 11 have a recoverable element array (`BUILTIN_DECLS`): `0x403920` (position FLOAT3, COLOR0 FLOAT3, COLOR1 FLOAT1, stride 28), `0x403ae0` and `0x778e50` (position, TEXCOORD0 FLOAT2, COLOR0 FLOAT3, COLOR1 FLOAT1), `0x8b6000` (position, TEXCOORD0 FLOAT2, COLOR0 FLOAT3, TEXCOORD1 FLOAT1), `0x89a780` and `0x89e080` (position only), and five at `0x4a76f0` (position, optional NORMAL FLOAT3, TEXCOORD0..4 as FLOAT4, FLOAT4, FLOAT3, FLOAT2 and FLOAT2, the last also with TANGENT and BINORMAL FLOAT3). Their roles (debug lines, UI quads, particles) are **[?]**; `0xa36800` builds its array from a variable count and is not extracted.
- **Not covered:** the variant B extra streams (float16 position and normal, bone indices, weights; `docs/17` section 5.5) have no declaration of their own in the file, and the exe code that turns them into a second stream was not located **[?]**; hardware instancing and the vendor render-to-vertex-buffer path (section 10) are not modelled.

## 9. Sampler states, and a UI renderer with its own blend table

**Sampler states [obs]:** `0x516a80` applies a sampler block with 16 `SetSamplerState` call sites, 13 on any one path (the no-filter branch rewrites types 7, 9 and 10 with constants). Block field to D3DSAMP type: `+0x00` ADDRESSU (1), `+0x04` ADDRESSV (2), `+0x08` ADDRESSW (3), `+0x2c` BORDERCOLOR (4), `+0x18` MINFILTER (6), `+0x20` MIPFILTER (7), `+0x24` MIPMAPLODBIAS (8), `+0x14` MAXMIPLEVEL (9), `+0x10` MAXANISOTROPY (10), `+0x58` SRGBTEXTURE (11), `+0x54` ELEMENTINDEX (12), `+0x50` DMAPOFFSET (13) (`SAMPLER_BLOCK`); MAGFILTER (5) takes 2 when the block's filtering flag is off or the filter is 3; with the flag off the mip filter, mip level and anisotropy are 0, 0 and 1. The IRDS pairs (keys `0 1 2 4 5 6 7 9`) are `D3DSAMP - 1` for U, V, W, MAG, MIN, MIP, LOD bias, anisotropy **[inf]** (docs/33 §5.2); the loader that copies them into the block was not located **[?]**. Vertex-texture samplers use the index `+257`. The sRGB read state is a per-texture flag written by `0x511100` / `0x511490` / `0x5114e0` (type 11); the sRGB write state goes through `0x50a4b0` and the global `[0xd722a4]`. The 13 values of the sampler states of the pass-independent post-processing textures are set by their own code **[?]**.

**Scaleform UI [obs]:** **[ctx]** Scaleform GFx is a middleware that plays Flash content in a game's own renderer. the renderer `AppGfx::cRenderer` (vtable `0xbc93cc`) keeps its own state writes: `0x534320` selects one of 15 blend modes in two tables, `0x5398f0` / `0x539930` push and pop the mode. The flag `[this+0x16c]` selects the table with separate alpha factors (`0xd18478`, SEPARATEALPHABLENDENABLE 1) or the one without (`0xd183c0`). The 15 rows of `GFX_BLEND` (blend op, src, dst, src alpha, dst alpha) and the Scaleform names of the modes **[inf]**:

| Modes | Blend op | Colour src / dst | Alpha src / dst |
|---|---|---|---|
| 0 None, 1 Normal, 2 Layer, 4 Screen, 7 Difference, 10 Invert, 13 Overlay, 14 HardLight | ADD | SRCALPHA / INVSRCALPHA | ONE / INVSRCALPHA |
| 3 Multiply | ADD | DESTCOLOR / ZERO | DESTALPHA / ZERO |
| 5 Lighten | MAX | SRCALPHA / ONE | SRCALPHA / ONE |
| 6 Darken | MIN | SRCALPHA / ONE | SRCALPHA / ONE |
| 8 Add | ADD | SRCALPHA / ONE | ZERO / ONE |
| 9 Subtract | REVSUBTRACT | SRCALPHA / ONE | ZERO / ONE |
| 11 Alpha, 12 Erase | ADD | ZERO / ZERO | ONE / ONE |

Only the modes above 2 are applied (`0x5398f0` ignores the others), the 15 rows are the Scaleform `BlendType` order (None, Normal, Layer, Multiply, Screen, Lighten, Darken, Difference, Add, Subtract, Invert, Alpha, Erase, Overlay, HardLight) **[inf]**; rows 4, 7, 10, 13 and 14 have the Normal row, so Screen, Difference, Invert, Overlay and HardLight are drawn as Normal. The other state writes of the UI renderer (stencil masks, scissor, viewport; `0x535050`, `0x535b30`) are in `CODE_WRITES`.

## 10. A vendor channel hides behind `D3DRS_POINTSIZE` **[obs]** / **[inf]**

Eight direct `SetRenderState(D3DRS_POINTSIZE = 154, v)` calls with `v` = `0x70ff0000`, `0x70ff0001`, `0x71ff0052`, `0x71ff0002` in six functions (`0x8439f0`, `0x843e70`, `0xa353b0`, `0xa35ab0`, `0xad4b10`, `0xad51e0`). The mesh draw `0x832300` calls the wrappers `0xa35ab0` / `0xa353b0` only when the depth-texture mode byte `+0xb50` of the device object is 5, the value `0x50d340` assigns when the `A16B16G16R16F` vertex-texture query fails (docs/33 §4.2). **[inf]** A vendor command channel for render-to-vertex-buffer (ATI-style) on cards without vertex texture fetch; a renderer that targets modern GPUs does not need it. The exact protocol is **[?]**.

## 11. Open points (TODO)

- **Render targets and viewports per pass: resolved in `docs/37` (task P5d).** The targets are declared by the render graph that `0xa06f80` builds (kind 2 `0xa06de0` after a video-mode reset): `GBuffer_RT` = `g_color_0..2` (`A8R8G8B8`) + `g_depth` at the render size, `lighting` writes the full-size `A16B16G16R16F` target `color`, `forward_alpha` draws on `color` and the scene depth; the five debug toggles of `0x4b8870` give the channel grouping (RT0 albedo + unlit, RT1 normal + unlit, RT2 unlit, specular, motion); the viewport of each view is the rectangle of `0x7943e0` (1 to 4 views) scaled by `0x50db90`. Still open (docs/37 sections 2.2 and 6): the PC value of the builders' mode word, the effective shadow-map size (kind 2 declares 1 x 3 dummies), the packing of normals and motion, `0x794610`.
- The flags that guard the pass blocks (section 6): their values at start are known (`docs/37` section 2.6: `[0xd71550]`, `[0xd71560]`, `[0xd71578]` are BSS tweak booleans, so `pre_zed` is not drawn and `alphatest` has no alpha-test state by default; the others are 1); writers other than the tweak system were not found. The split-screen condition of the stencil replay: writers not traced.
- Depth bias, alpha reference and blend factor values (`[0xd7e678]`, `[0xd368bc]`, `[0xd11788]`, `[0xd71590]`): the settings that fill them.
- Shadow, reflection and skydome pass states: the shadow-map draws set only the cull mode and the target is depth-only (plus a dummy colour target in one mode), so the baseline plus the cull mode is the state set; the sky is drawn inside the G-buffer by `0x78ba90` under `Depth(1, 0, LESSEQUAL)` and `Cull(CCW)` (`docs/37` section 2.6).
- The five debug channel toggles of the G-buffer mask and the stencil replay conditions are debug features; whether they matter for a faithful reimplementation is a decision for the supervisor.
- Vertex declaration of the variant B extra streams and `0xa36800`'s variable-length declaration.
- Mapping from the IRDS sampler pairs to the sampler block (loader not located), and the `D3DTADDRESS` reading (docs/33 §5.2).

## 12. Mistakes of this task (for `docs/mistakes.md`)

The list is in the final report of the task: the 257 slot-`+0xe4` loads were taken for device calls (19 of 131 functions call the slot: two flushes, six Scaleform, six vendor, five unrelated), the first walker flattened the whole frame, the guard of a write was first the outermost condition, and a first vendor-value extraction read the device argument instead of the value.

## What this note settled

| Question | Answer | Mark |
|---|---|---|
| Where do blend, depth, cull, alpha-test, stencil and colour-write live? | in code, behind a 210-state shadow cache; never in data | **[obs]** |
| What is the default state of a pass? | the 39-state baseline forced by `0x50a830` | **[obs]** |
| How many state writes and functions? | 608 writes in 83 functions, plus 62 operations of the scene renderer `0x4b7bb0` | **[obs]** |
| Which passes have a state set? | 15 of 24; `lightprepass`, `unlit`, `ss_water`, `skydome`, `default`, `alpha_motion`, `opaque_far` have none in the code | **[obs]** |
| How is a vertex declaration built? | from the model file through two jump-table maps, cached by hash | **[obs]** |
| Are all vertex-shader inputs declared by the models? | yes, 0 missing over 317,389 resolved pairs; 0 matched elements without a wgpu format | **[obs]** |
| Where do render targets and viewports per pass come from? | the render graph `0xa06f80`, [`docs/37`](37-scene-renderer.md) | **[obs]** |

**What is not known yet.** What sets the guard flags of the pass blocks other than the tweak system; the values behind the depth bias, alpha reference and blend factor; the loader that copies the IRDS sampler pairs into the sampler block; the exact protocol of the vendor channel; the declaration of the variant B extra streams. Section 11 lists them.
