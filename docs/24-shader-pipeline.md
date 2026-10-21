# 24 — Shader pipeline: Direct3D 9 SM3 bytecode to WGSL (`ss-shader`)

**The question.** The game ships no shader source, only compiled Direct3D 9 Shader Model 3 bytecode: 1,271 `.cxf` files and two `.fxc` containers. The port renders through `wgpu`, which accepts WGSL. **Can all of that bytecode be translated mechanically, and how do we know the translation computes the same numbers as the original?** There is no Direct3D 9 driver in the loop to compare against, so the answer has to be built from an independent oracle.

> Provenance: written by Claude under human direction. Tags: **[obs]** measured by a check, **[inf]** inferred, **[?]** unknown, **[ctx]** general historical knowledge, never measured here (**[ctx?]** when uncertain). Check: `specs/checks/check_shader_crate.py`. The bytecode format is in `docs/17` and [`review/04-rendering.md`](review/04-rendering.md) section 2.

## 1. The input is bytecode, so the translator needs an oracle

**[obs]** The data archives carry 1,271 `.cxf` Direct3D 9 shader containers (1,280 `CXF` files by magic, `docs/17`), all Shader Model 3 (`vs_3_0`, `ps_3_0`), none of Shader Model 2 ([01](01-first-contact.md)). **[ctx]** Shader Model 3 arrived with Direct3D 9.0c and the GeForce 6 generation in 2004, and was the level that the Xbox 360 and PlayStation 3 GPUs also targeted. **[inf]** The team compiled one set of shaders for every target and shipped the compiled form; the data holds compiled bytecode, so the only input available to a port is the token stream.

The crate `ss/ss-shader` therefore contains four things: a scanner that finds bytecodes in `.cxf` / `.fxc` buffers, a parser that produces a typed program (IR), a translator from the IR to WGSL, and a scalar interpreter that serves as the test oracle. The oracle matters more than the translator: a translator validated only by a WGSL compiler would be well-formed, not correct.

```mermaid
flowchart LR
  CXF[".cxf / .fxc bytes"] -->|"scan"| BC["bytecode"]
  BC -->|"parse"| IR["Shader (IR)<br/>ctab, decls, defs, insts"]
  IR -->|"translate"| WGSL["WGSL + ShaderInfo"]
  IR -->|"interp::run"| ORC["oracle (f32, scalar)"]
  WGSL -->|"naga: parse + validate"| OK["valid module"]
  WGSL -->|"compute pass on a GPU"| GPU["outputs"]
  GPU <-->|"compare"| ORC
  PY["sm3sim.py (f64)"] <-->|"golden vectors"| ORC
```

## 2. The crate is small, pure and builds for wasm

No I/O, no `unsafe` (`#![forbid(unsafe_code)]`), no dependency; `wasm32-unknown-unknown` builds **[obs]**.

| Item | Role |
|---|---|
| `scan(&[u8]) -> Vec<(offset, &[u8])>` | finds bytecodes in a `.cxf` / `.fxc` buffer: version token preceded by a `u32` length, ended by `0x0000FFFF` |
| `parse(&[u8]) -> Result<Shader, ParseError>` | version, `CTAB`, `dcl`, `def/defi/defb`, instructions, nesting validated |
| `support::unsupported(&Shader) -> Option<String>` | first construct refused by both back ends, as a stable key (`op:lit`, `dst-file:RastOut`, ...) |
| `wgsl::translate(&Shader) -> Result<Translated, String>` | WGSL text plus `ShaderInfo` (bindings, locations, struct fields) |
| `wgsl::translate_with(.., Options { expose_temps })` | adds every temporary to the result struct (debugging and oracle tests) |
| `interp::run(&Shader, &Inputs, &mut dyn Host) -> Result<Outputs, String>` | scalar `f32` interpreter; `Host` supplies texture fetches and derivatives |

### 2.1 The token layout is compact and the Python decoder cut corners (little-endian `u32`)

```
instruction token                     destination parameter              source parameter
 31 30 29 28 27   24 23    16 15    0  31 30   28 27  24 23  20 19  16  31 30 28 27  24 23     16
+--+--+--+--+-------+--------+-------+ +--+------+------+------+------+ +--+-----+------+--------+
| 0|co|pr|..|length | ctl    | opcode| | 1| type |shift | mod  | mask | | 1|type | mod  | swizzle|
+--+--+--+--+-------+--------+-------+ +--+------+------+------+------+ +--+-----+------+--------+
   bit 28 = predicated, 24-27 = number of following tokens          bits 11-12 = type bits 3-4, bit 13 = relative,
   opcode 0xFFFE = comment (length in bits 16-30), 0xFFFF = END      bits 0-10 = register number
relative address: one extra token after the parameter (type a0 or aL, bits 16-17 = component)
dcl: token 0 = usage (bits 0-4), usage index (16-19), sampler type (27-30: 2 = 2D, 3 = cube, 4 = volume); token 1 = register
```

Details that differ from `tools/shaders/d3d9dis.py` (which only needs token counts): the relative-address token is attached to
its parameter instead of being read as an extra source; `def` = 81, `defi` = 48, `defb` = 47 (the Python decoder treats 81, 82
and 83 as immediates; 82 and 83 do not occur in the data and the crate does not accept them); `texkill` takes a destination-form
parameter (write mask) that is read, not written. **[obs]** the first corpus run, with 82/83 copied from the Python table, rejected
780 bytecodes as `unknown opcode 48`; the corpus test caught it.

## 3. Every one of the 75,262 bytecodes parses, translates and validates

Corpus: all 1,271 `.cxf` files of `out/` plus the two `.fxc` containers (by extension; 1,280 `CXF` files by magic in all, `docs/17`). **[obs]**

| Measure | Value |
|---|---|
| bytecodes | **75,262** (37,631 `vs_3_0` + 37,631 `ps_3_0`), of which **3,992** distinct |
| parsed | 75,262 / 75,262 |
| translated to WGSL | 75,262 / 75,262 |
| accepted by `naga` (parse + validation, all capabilities) | 75,262 / 75,262 |
| with a `CTAB` constant table | 63,610 |
| unsupported-construct histogram | empty |

Counts are over all bytecodes; a distinct bytecode is parsed once and weighted by its multiplicity. Opcode histogram (instructions
only, `dcl`/`def` excluded), all 34 opcodes present and equal to an independent Python walker:

| Opcode | Count | Opcode | Count | Opcode | Count |
|---|---|---|---|---|---|
| `mov` | 467,248 | `max` | 46,793 | `sincos` | 5,122 |
| `mul` | 400,622 | `nrm` | 46,107 | `dp2add` | 3,828 |
| `mad` | 395,298 | `frc` | 30,897 | `dsx`, `dsy` | 3,749 each |
| `add` | 383,962 | `slt` | 30,370 | `texldd` | 3,745 |
| `dp4` | 238,864 | `exp` | 24,458 | `ifc`, `else`, `endif` | 1,845 each |
| `rcp` | 191,859 | `log` | 17,779 | `mova` | 1,092 |
| `dp3` | 142,226 | `texkill` | 14,444 | `rep`, `endrep` | 788 each |
| `rsq` | 78,670 | `min` | 14,424 | `abs` | 374 |
| `texldl` | 53,656 | `pow` | 11,160 | | |
| `lrp` | 53,353 | `sge` | 8,732 | | |
| `cmp` | 52,150 | | | | |
| `texld` | 50,799 | | | | |

Other facts of the corpus **[obs]** (measured while designing the translator, not asserted by the check): no predicated instruction,
no `call`/`loop`/`label`/`ret`, no destination-relative addressing, no destination shift; relative addressing appears only as
`c[a0.c + n]` (1,864 operands; the component is `x` in 1,688 and `w` in 176, so `a0` is modelled as `vec4<i32>`);
texture instructions: `texld` 47,148 plain, 2,575 with bias, 1,076 projective; sampler declarations: pixel shaders 2D 49,410, cube 5,435, volume 997, vertex shaders 2D 14,624;
vertex outputs: position, `color0/1`, `fog0`, `texcoord0..8` (no `psize`, no `normal`); pixel inputs: `color0/1`, `texcoord0..8`, `vPos`, `vFace`.

### 3.1 Constructs refused because the data never uses them (no occurrence in the corpus)

`lit dst crs sgn m4x4 m4x3 m3x4 m3x3 m3x2 call callnz loop endloop label ret setp breakp`, predication, destination
relative addressing or shift, source modifiers `dz dw not`, register files other than the SM3 ones, `ps_2`/`vs_2` versions.
`parse` accepts all of them structurally; `translate` and `interp::run` return the same key from `support::unsupported`.

## 4. Each D3D9 construct maps to a WGSL expression, and the doubtful ones are marked

Every program becomes `fn sm3_main(inp: In) -> Res` over `vec4<f32>` registers (locals `r#`, `o#`, `oc#`, `a0`), plus an entry point
(`vs_main` or `fs_main`) that connects it to WGSL builtins and locations. `In`/`Res` field names are listed in `ShaderInfo`
(`body_inputs`, `body_outputs`); tests call `sm3_main` from a compute entry point.

| D3D9 construct | WGSL | Tag |
|---|---|---|
| `r#` temporaries | `var r# = vec4<f32>();` (zero-initialised; D3D leaves them undefined) | [inf] |
| `c#` float constants | `@group(0) @binding(0) var<uniform> cf: array<vec4<f32>, 256>` (224 in pixel shaders); `def c#` become module `const c#`, which override the buffer | [obs] |
| `i#` / `b#` | `@binding(1) ci: array<vec4<i32>, 16>`, `@binding(2) cb: array<vec4<u32>, 8>` (bool `n` = `cb[n/4][n%4] != 0`); `defi`/`defb` are consts | [obs] |
| `c[a0.c + n]` | `cr(a0.c + n)`: returns 0 outside `0..size` (D3D9 behaviour) and honours `def` constants | [inf] |
| `mova a0, x` | `a0 = vec4<i32>(floor(x + 0.5))`, masked per component | [?] rounding mode |
| source swizzle then modifier | `e.xyzw` then `-e`, `abs(e)`, `1-e`, `e-0.5`, `(e-0.5)*2`, `e*2` | [obs] D3D order |
| result `_sat` | `saturate(expr)`; `_pp` and `_centroid` on results are ignored (full precision is a superset) | [inf] |
| write mask | one scalar assignment per enabled component from a `let` holding the full result (swizzle assignment is not WGSL) | [obs] |
| `rcp`, `rsq`, `exp`, `log`, `pow`, `sincos` | scalar on `src.x` (the compiler emits replicate swizzles): `1/x`, `inverseSqrt(abs(x))`, `exp2(x)`, `log2(abs(x))`, `exp2(y * log2(abs(x)))`, `(cos, sin, 0, 0)` | [inf] |
| `nrm` | `x * inverseSqrt(dot(x.xyz, x.xyz))`, zero vector gives 0 | [inf] |
| `lrp`, `cmp`, `slt`, `sge`, `dp2add` | `s0*(s1-s2)+s2`, `select(s2, s1, s0 >= 0)`, `select(0, 1, s0 < s1)`, `select(0, 1, s0 >= s1)`, `dot(s0.xy, s1.xy) + s2.x` | [obs] |
| `mad` | `s0*s1+s2` (not `fma`) | [inf] |
| `ifc_op a, b` / `if b#` | `if (a.x OP b.x) {` / `if (cb...) {`; `else`, `endif` map to `} else {`, `}` | [obs] |
| `rep i#` ... `endrep`, `break`, `breakc` | `for (var k: i32 = 0; k < ci[#].x; k++) {`, `break;`, `if (cmp) { break; }` | [obs] |
| `texkill r` | `if (r.x < 0.0 \|\| ...) { discard; }` over the masked components among `x y z` (`w` is ignored) | [inf] |
| `dsx`, `dsy` | `dpdx`, `dpdy` | [inf] coarse vs fine unspecified |
| `texld` / `_p` / `_b` | `textureSample(t, s, c.xy)` / `c.xy / c.w` / `textureSampleBias(.., c.w)` (`.xyz` for cube and volume) | [obs] |
| `texldl` / `texldd` | `textureSampleLevel(.., c.w)` / `textureSampleGrad(.., ddx, ddy)` | [obs] |

### 4.1 Resources and interface: what the bytecode leaves to the renderer

- Textures: group 1, `binding = unit` in pixel shaders, `16 + unit` in vertex shaders (the D3D9 vertex samplers are separate units).
  The sampler object of unit `u` is at `binding = 32 + texture binding`. Types: `texture_2d`, `texture_cube`, `texture_3d` from the `dcl_*` type. `ShaderInfo.samplers` lists them.
- D3D9 sampler state (filter, address, sRGB read) is not in the bytecode: the renderer builds one `wgpu::Sampler` per unit from the material data (`RDHS` sampler addressing, `docs/17` section 6). **[?]** not yet wired.
- Vertex inputs: `@location(n)` with `n` = the `v#` register; the vertex layout is built from the `dcl` usage (`ShaderInfo.inputs`). **[?]** bone indices stored as `UBYTE4` need a float conversion on the vertex-format side (D3D9 delivers them as floats); WGSL would otherwise expect integers.
- Inter-stage `@location` depends on the semantic only, so any vertex/pixel pair connects: `color0/1` = 0/1, `texcoord0..9` = 2..11, `fog0` = 12, `normal0` = 13, `tangent0` = 14, `binormal0` = 15 (`wgsl::interstage_location`). The position output (`dcl_position o#`) is `@builtin(position)`; `psize` is dropped. A pixel shader input that its vertex partner does not write is an error in `wgpu`; D3D9 reads undefined values.
- Pixel outputs: `oC#` = `@location(#)`, `oDepth` = `@builtin(frag_depth)`. `vPos` = `frag.xy - 0.5` (D3D9 reports integer pixel positions, WGSL pixel centres); `vFace` = `+1` front, `-1` back as a float; `dcl_..._centroid` = `@interpolate(perspective, centroid)`.
- `diagnostic(off, derivative_uniformity)` is emitted in pixel shaders: D3D9 allows `texld` inside `ifc`/`rep`, WGSL would reject implicit-derivative sampling in non-uniform flow otherwise.

### 4.2 Coordinate and colour conventions: D3D9 and WebGPU mostly agree

| Topic | Decision | Tag |
|---|---|---|
| Clip-space depth | D3D9 and WebGPU both use `z/w` in `[0, 1]`: no remap | [obs] (spec equality) |
| Clip-space Y and framebuffer origin | both are +Y up in clip space and top-left in framebuffer coordinates: no flip | [inf] |
| Texture coordinates | both have the origin at the top-left texel; no flip | [inf] |
| Winding | D3D9 default front face is clockwise: the pipeline must set `FrontFace::Cw` and the matching culling mode | [inf] |
| Half-pixel offset | the translator does not apply the D3D9 `-0.5` pixel shift. Whether the original compensates in its vertex constants or in a full-screen quad is not known | [?] |
| sRGB | the shaders contain no piecewise sRGB curve and write `pow(x, 1/2.2)` themselves (`docs/review/04-rendering.md` section 4): the translator performs no conversion, so targets and textures must be sampled as linear (`Unorm`, not `UnormSrgb`) | [obs] / [inf] |
| `0 * inf` | D3D9 hardware yields 0, IEEE yields NaN; not emulated (cost on every multiply) | [?] |
| `log`, `pow`, `rsq` of a negative base | `|x|` is used; WGSL `pow` is undefined for `x <= 0`, hence the explicit `exp2(y * log2(abs(x)))`. The absolute value rule is the documented D3D9 behaviour for `log` and `rsq` **[inf]** (not measured against a driver) | [inf] |

## 5. Four validation levels, and one real bug found by bisection

| Level | What | Result |
|---|---|---|
| `naga` | parse + validate every translated module (negative controls in `tests/unit.rs` show it rejects bad WGSL) | 75,262 / 75,262 **[obs]** |
| interpreter vs `sm3sim.py` | `shader_golden.py` runs the f64 Python interpreter on random constants, inputs and affine texture functions; Rust replays them | 486 cases over 245 pixel shaders, 0 mismatches at 2e-3 relative; 4 further cases are excluded because `log`/`pow` met a non-positive base, where sm3sim returns NaN or 0 **[obs]** |
| translated WGSL vs interpreter, on a GPU | each texture-free shader is wrapped in a compute entry point and run for 32 random inputs (llvmpipe, Vulkan, Mesa 25.0.7); tolerance 3e-3 relative | 1,272 / 1,272 texture-free distinct shaders, 833,732 components compared, 35,452 skipped (non-finite or above 1e4 in the oracle), 0 mismatches **[obs]** |
| unit tests | hand-assembled programs: parse errors, relative addressing and `def`, `rsq`/`log`/`pow` of negatives, saturate of NaN, `rep` with `breakc`, `texkill`, resource declarations, refusal keys | 7 tests **[obs]** |

Debugging aid: `SS_GPU_TEMPS=1` compares every temporary, `SS_GPU_BISECT=<n>` truncates shader number `n` instruction by instruction
and prints the first divergence. It located the one real finding of the work: WGSL `pow(0, y <= 0)` is indeterminate while D3D9 gives
`+inf`; this is why `pow` is written with `exp2`/`log2`. The oracle also flags non-finite results (`Outputs::nonfinite`) because GPUs disagree on
`exp2(inf)` and `min(inf, x)`.

`cargo test -p ss-shader` skips cleanly when `out/` is absent (corpus, golden, GPU tests) or when no adapter exists (GPU test);
the golden test needs `SS_SHADER_GOLDEN=<file>` made by `specs/checks/shader_golden.py`. The corpus test takes about 15 s, the GPU test about 80 s.

## 6. Not verified and remaining

- **[?]** The 2,720 distinct bytecodes that sample textures, use derivatives or `texkill` are validated by `naga` and by construction only; they were not executed. A render-pass harness (a rendered quad with known textures) would cover them.
- **[?]** The translator output is correct against the D3D9 semantics as written above, not against a Direct3D 9 driver. The choices tagged [inf] (`mova` rounding, `nrm` of zero, `texkill` mask, `0 * inf`, `dsx` coarseness) are the places a pixel-level comparison would settle.
- **[?]** Pipeline layout, sampler objects, vertex layouts and the vertex/pixel pairing are the renderer's job (backlog P5). `ShaderInfo` carries what it needs.
- Translator limits: float constants 256/224, 64 temporaries in the oracle, no `call`/`loop`/predication (absent from the data).
- Not done: shader caching, a combined vertex+pixel `ShaderPair` that checks interface compatibility, `half` precision.

## What this note settled

| Question | Answer | Mark |
|---|---|---|
| Can every shipped bytecode be parsed and translated? | yes: 75,262 / 75,262 (3,992 distinct), unsupported-construct histogram empty | **[obs]** |
| Is the WGSL well-formed? | yes: 75,262 / 75,262 accepted by `naga` | **[obs]** |
| Does the interpreter match an independent implementation? | yes: 486 cases over 245 pixel shaders, 0 mismatches at 2e-3 relative | **[obs]** |
| Does the WGSL match the interpreter on a GPU? | yes for the texture-free shaders: 1,272 / 1,272, 0 mismatches | **[obs]** |
| Does the translation match a Direct3D 9 driver? | not measured | **[?]** |

**What is not known yet.** Whether the places tagged **[inf]** (`mova` rounding, `nrm` of zero, `texkill` mask, `0 * inf`, `dsx` coarseness) agree with a real Direct3D 9 driver; how the original handles the half-pixel offset; and how the 2,720 distinct bytecodes that sample textures behave once executed. Section 6 lists the harness that would settle them.
