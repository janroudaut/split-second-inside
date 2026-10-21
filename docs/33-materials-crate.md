# 33 — The material crate `ss-materials`: from a model's material key to a pair of D3D9 shaders, with no loader source

**The question.** A mesh in a level names a pass key and a material key; the pixels need a vertex and a pixel shader, the constants and samplers to bind to them, and the device state to draw with. The game's own material loader is in the executable, and the render pipeline is console-first and built for Shader Model 3 hardware ([01](01-first-contact.md)). Which of these links are **data we can read, which are computed by code we have to read from the disassembly, and which are simply not there**? Task P1b (phase 2). Code in `ss/ss-materials/`, check `specs/checks/check_materials.py`, Python reference parser `tools/formats/cxf.py`.

> Provenance: written by Claude under human direction. Tags: **[obs]** measured by the check or a test on the game data or on the exe, **[inf]** deduced, **[?]** not verified, **[ctx]** general historical knowledge, never measured here (**[ctx?]** when uncertain). Formats of `IRDS` and `RDHS` are those of `docs/17`; this chapter adds the `CXF` format, the link from a model to a shader pair, and what the exe does with a material.

**[ctx?]** Direct3D 9 had no standard way to read the depth buffer as a texture; GPU vendors added FourCC formats (`INTZ`, `RAWZ`, `DF16`, `DF24`) for it around 2008 to 2009. **[obs]** The executable probes exactly these four formats at start-up and picks a shader variant from the result (section 4.2). **[ctx]** Vertex texture fetch, used by the `vertexTextureSkinning_*` shaders, is a Shader Model 3 feature. The findings below keep to what the data and the code show; the period only explains why a material system of 2010 asks the device what it supports before choosing a shader.

## 1. Result in one sentence

**[obs]** From bytes, the crate parses the 3,918 `IRDS`, 1,280 `RDHS` and 1,280 `CXF` entries (43,079 material records, 37,815 shader blocks, 75,630 shader stages) with no failure, resolves 317,389 of the 317,767 (pass, material) entries of the 12,361 models to a record and a vertex+pixel bytecode pair, binds the constants and samplers of both stages by name, and leaves 378 entries unresolved because no `IRDS` record has their key; render states other than the sampler states are **not** in this data (section 6).

## 2. Structure: three file kinds, one library per archive

```mermaid
flowchart LR
  model["ss-assets::Model<br/>(pass key, material key) entries"] -->|"material key"| irds
  subgraph lib["Library (one archive)"]
    irds["IRDS records<br/>key, shader name, params, samplers"]
    rdhs["RDHS blocks<br/>schema (not needed to draw)"]
    cxf["CXF blocks<br/>name, vertex stage, pixel stage"]
  end
  irds -->|"shader name, first character = device variant"| cxf
  cxf -->|"bytecode"| shader["ss-shader::parse<br/>Shader + CTAB"]
  irds -->|"names"| bind["Binding list"]
  cxf -->|"stage tables"| bind
  shader -->|"CTAB"| bind
```

| Module | Content |
|---|---|
| `irds` | `Irds::parse`: records (key, shader name, vertex and pixel parameters, samplers with 8 states), substitution map (`PAMS`). |
| `rdhs` | `Rdhs::parse`: schema blocks (4 parameter groups, 4 sampler lists, vertex inputs). |
| `cxf` | `Cxf::parse`: blocks with a vertex and a pixel stage (constant table + bytecode range); `Cxf::code`. |
| `library` | `Library::from_ark(&dyn ArkSource)`: every IRDS/RDHS/CXF entry of one archive; `record`, `candidates`, `shader(name, variant)`, `schema`. |
| `materials` | `resolve(libs, key, variant)`, `Material::bindings`, `model_materials(model, libs, variant)`: every (pass, material) entry with its draw, `by_draw()` grouping them per draw. |
| `passes` | `crc32`, `pass_key`, `pass_name`, the 24 pass names of the exe. |
| `sampler` | `SamplerStates::of`: the 8 raw state pairs as named fields. |
| `variant` | `depth_variant(&DepthSupport)`: the device variant digit as `0x50d340` computes it. |
| `render_state` | The render states the exe writes per pass (baseline, setters, pass state sets, scene program), the file-to-D3D vertex element maps and `vertex_layout`. Chapter 35. |

The crate depends on `ss-assets` (models, `ArkSource`) and `ss-shader` (bytecode parser, CTAB); no I/O, `#![forbid(unsafe_code)]`, builds for `wasm32-unknown-unknown` **[obs]** (`check_materials.py`).

Typical use, per model; `libs` are the libraries the model may name, in lookup order (its own archive; for a `.static` archive the level archive `NAME.ark`):

```rust
let lib = Library::from_ark(&level_main_ark);
let mm = model_materials(&model, &[&lib], /* device variant */ 1);
for e in &mm.entries {                       // one per (pass, material) pair, with its draw index
    match &e.material {
        Ok(m) => { let (vs, ps) = (m.shader.vs_code(), m.shader.ps_code()); let b = m.bindings()?; /* ... */ }
        Err(why) => { /* Missing::Record: no IRDS record has e.material_key */ }
    }
}
```

## 3. `CXF`: the shader library, where a block is a whole program **[obs]**

```text
 +0x00  "CXF\0" | 2 | word2 | nblocks
 block  str name | vertex stage | pixel stage
 stage  nconst | nconst x (str name, kind, register, count) | size | D3D9 SM3 bytecode (CTAB inside)
 end    "DNE\0"
        str = u32 length (NUL included) | bytes | length % 4 zero bytes;  kind 2 = float4 constant, 3 = sampler
```

- 1,280 files (by magic: 1,271 typed `.cxf` plus 9 numbered or `.fxc` files), 37,815 blocks, all parsed to the last byte; `docs/17` counted names with a regular expression (header word 3 is the block count, not a count of names). The block names are the `RDHS` block names, archive by archive (18 archives); the `RDHS` has 37,815 blocks too (36,987 in its 1,274 typed files).
- A block is **one shader program with both stages**. The two `SRDS` slots of an `RDHS` block, always empty, stood for the two stages whose code lives here **[inf]**.
- `word2` has 262 distinct values over the 1,280 files; it is neither the file size nor an obvious sum **[?]**.
- **Variant digit.** The first character of a block name is a device variant (section 4.2): per file, a base name has either the digits `{0,2}` (10,600 sets) or `{0,1,2,3,4}` (3,323 sets). In the 3,323 five-digit sets, digits 0, 1, 3, 4 share one pixel shader, digits 1, 3, 4 share one vertex shader, and digit 0 has another vertex shader and digit 2 another pixel shader in every set **[obs]**; what the shaders of a digit do differently is **[?]**.
- No shader name has two different bytecodes inside one archive (0 conflicts), so the lookup by name is unambiguous in a `Library`. `Library` keeps the first definition anyway.
- **The stage table is not the CTAB.** Each table row is a constant or sampler the engine binds; the bytecode's own CTAB (read by `ss-shader`) agrees on (register, count) for 556,608 rows and differs on 15,230 (15,176 of them `gPackedOutput`: CTAB register 16, table register 46 to 48), 10,526 table rows have no CTAB entry (vertex-texture skinning `vertexTextureSkinning_*`, `DeformVertexPosition_*`, `StandardParticle_*`) and 335 CTAB entries have no table row (`DeformVertexPosition_*_export_*`, `color_cube_float_texel_size`) **[obs]**. The stored bytecode itself reads the **CTAB** register: for `gPackedOutput` all 15,176 stages read the CTAB register (16) and never the table one; the other 38 float rows with another register are read at both registers (36) or at the CTAB one (2); the 6,418 float rows and 4,108 sampler rows that only the table lists are not used by the stored code (6,413 of the float rows unread, 5 read; none of the samplers declared) **[obs]** (`registers_read_by_the_code`, `check_materials.py`). **[inf]** The table describes the program after the engine links fragments to the stored code (skinning from `skin.ops`/`skin.ovs`, deform, particle code), with registers renumbered by the linker; `Binding::code_register()` gives the register the stored code reads. The exe's reader of this file was not located (`docs/17` §5.5: no reader located for the variant B prefix either), so whether the engine patches the code, relinks it, or writes `gPackedOutput` at the table register is **[?]**.
- `RDHS` groups against the tables: groups A and B only ever hold vertex-stage constants and C and D pixel-stage ones (A and B are never inside a pixel table, C and D never inside a vertex table), and S1 holds vertex samplers (820 of 820 inside the vertex table) **[obs]**; the groups list the constants a material can set and the compiler removed the unused ones, so a group is a superset of what the stage table keeps.

## 4. From a material key to a shader pair: the key is a build-time identifier

### 4.1 The record **[obs]**

- A model entry (`docs/17` §5.2) carries a pass key and a material key. The material key is the key of an `IRDS` record (`Library::record`).
- **The key is not computed by the exe.** `0x512d00` (`SSNI` reader) builds one material per record with the constructor `0x508130` and the loader `0x507f90`, which stores the first 32-bit value read from the stream at `+0x6c` of the material (a virtual read through slot `+0x2c`) and then reads the class string and the shader name; the materials are inserted in a key-sorted array and `0x512ee0` finds a record by binary search (`0x53c5e0`). Nothing hashes a string into the key, so it is a build-time identifier. This closes the point left open by `docs/17` §5.6 (19,577 candidate strings tried, none matched): none can match.
- `0x512ee0` reports `Can't find material combo with CRC 0x%08x.. replacing with error combo!` (string `0xbc05d0`) and then builds, once, a material named `error` (string `0xbc05c8`, constructor `0x508130`); its shader is presumably `0xa222438e`, the hash of `error` **[inf]**. It is called only by the `PAMS` reader `0x513020` (two call sites), so it is the substitution-map lookup that has this fallback; the lookup that resolves the key of a *model* was not located **[?]** (the r0108 reader is not located either), and the crate therefore reports an unknown key as `Missing::Record` and does not substitute the error combo.
- **Duplicates.** 23,425 records repeat the key of a record of another `IRDS` file of the same archive; 474 of them differ from the first one, always in the sampler states (the same texture hashes). `Library::record` returns the first, `Library::candidates` all of them; 298 of the 317,389 resolved entries have such an ambiguity. Which file a model's key is looked up in is **[?]**: each `IRDS` file is its own object with its own array in the exe (`0x512d00`, array at `+0xc`).
- **Scope.** A key is looked up in the library of the model's archive: powerplays and resident in themselves, a `.static` archive in the level archive `NAME.ark` (`docs/17` §6.1). With this rule 317,389 of 317,767 entries resolve **[obs]**; none of the 378 others resolves in any of the 18 libraries.

### 4.2 The shader and the device variant: the exe patches one character of the name **[obs]**

`0x5105f0(libraryName, shaderName)` formats the shader name of the record with `sprintf("%s")` into a static buffer (`0xd72364`), then overwrites its first character with `'0' + byte [[0xd64708] + 0xb50]`, looks the patched name up in the shader library, and, when no block has it, looks up the name as stored; neither found: `couldn't find shader %s` (`0xbc0488`). `Library::shader(name, variant)` is this rule.

The byte is set by `0x50d340`, run on the object `[0xd64708]` (call site `0xa1392f`), by `IDirect3D9::CheckDeviceFormat` (the Direct3D object at `+0x574` of `[0xd64708]`, vtable slot `+0x28`; arguments adapter 0, HAL, display format, `D3DUSAGE_DEPTHSTENCIL`, `D3DRTYPE_TEXTURE`, the four-character format) tests in this order: `INTZ` (`0x5a544e49`) gives 1, `RAWZ` (`0x5a574152`) 2, `DF24` (`0x34324644`) 3, `DF16` (`0x36314644`) 3, none 0. When it is 3 or 4 and a further test of `D3DFMT_A16B16G16R16F` (`0x71`) with usage `0x100000` (`D3DUSAGE_QUERY_VERTEXTEXTURE` **[inf]**) fails, it becomes 5. `variant::depth_variant` reproduces this rule from the test results. A write of 4 on this object was not found (other classes store at `+0xb50` too).

Consequences, measured over the 43,079 records: the base block exists for every record, the digit 2 block too; digits 1, 3, 4 exist for 8,554 records (19.9%); digit 5 for none. The variant is therefore a **parameter** of the crate, not a property of the pass; `depth_variant` gives 1 on a device that supports `INTZ` (the first test, which every Direct3D 10 class GPU passes), the fallback gives the base block when no `1x` block exists. The digit does not select a pass: records are per (material, pass), see section 5.

### 4.3 Bindings **[obs]**

`Material::bindings` lists, for both stages, every row of the CXF stage table with: the kind (float4 or sampler), the register and count of the table, the CTAB entry of the same name when there is one, and the source of the value.

| Source | Rule | Count (19,654 materials, variant 0) |
|---|---|---|
| `Material(&Param)` | name found in the record's vertex group (vertex stage) or pixel group (pixel stage) | 57,325 |
| `Sampler(&Sampler)` | pixel stage, name found in the record's samplers | 24,447 |
| `Engine` | everything else (lighting, transforms, motion blur, vertex-texture skinning, dither matrix) | 183,812, of which 7,489 vertex samplers |

For every record, every parameter or sampler **whose name is in the stage table** has the same register or slot and the same count (121,252 of 134,169 parameters, 50,974 of 51,483 samplers: 100% of those present); the missing ones (12,917 parameters, 509 samplers) are constants the compiler removed from that stage **[obs]**. The `IRDS` "id" of `docs/17` §3.1 is therefore the constant register, and the sampler slot (10 to 15) is the pixel sampler register.

### 4.4 The substitution map (`PAMS`) **[inf]**

`0x513020` reads `version 1, n, nsub` and `n` entries `(key, nsub keys)`; each key is turned into a material pointer with `0x512ee0` (0 stays 0) and stored in a map from material to an array of substitutes. The draw submission `0x484b50` (two sites `0x484fca`, `0x485109`) calls `0x512fc0(material, i)` for an index `i` below `nsub` and uses the result instead of the material when it is not null. `i` is a byte argument of the caller; what it indexes (a pass slot, a quality level) is **[?]**. `Irds::smap` keeps the entries as read (628 files, `nsub` 1 to 3).

## 5. Passes and sampler states: a record is per (material, pass)

### 5.1 Passes

- A pass key is the CRC-32 (no final inversion) of the lower-case name: `docs/17` §5.6. The crate has the 24 names (`passes::PASSES`: 19 used by models, 5 registered and unused); a check asserts that the 19 keys of the models are exactly the hashes of 19 names.
- **A record is per (material, pass).** Of the 18,300 (archive, key) pairs used by models, 18,095 are used under one pass key only, 203 under two, 2 under three. So a pass does not choose a shader variant: the model's own pass record carries the material of that pass, and the shader name inside the record differs between the passes of one mesh **[obs]**.
- The pass `default` is where most unresolved keys sit: 377 of the 378 unresolved entries (the other one is `opaque`); 223 of its 600 entries resolve. The 24 distinct unresolved keys are shared between levels (`0x97d05509` in four levels) and none is the CRC of an exe string **[obs]** (script outside the check).

### 5.2 Sampler states **[obs]/[inf]**

The eight pairs of an `IRDS` sampler are always the keys `0 1 2 4 5 6 7 9` in this order (51,334 of 51,334). `0x516a80` is the routine that applies a sampler state block to the device: sixteen `SetSamplerState` call sites (device slot `+0x114`), thirteen on any one path, with the types 1, 2, 3, 4, 5, 6, 8, 7, 9, 10, 13, 12, 11 in this order (the no-filter branch rewrites 7, 9 and 10 with constants; field offsets in docs/35 section 9) (when the block's filtering flag is off, the mip filter is 0, the mip level 0 and the anisotropy 1), the vertex samplers at index `+ 0xf1` (`D3DVERTEXTEXTURESAMPLER0` = 257), a magnification filter of 3 mapped to 2 (anisotropy is minification only) **[obs]**.

| Key | `D3DSAMP` | Raw values in the data | Reading |
|---|---|---|---|
| 0, 1, 2 | `ADDRESSU/V/W` | 0 (42,570), 2 (8,764) for U; V alike; W always 0 | wrap, clamp if `D3DTADDRESS` = raw + 1 **[inf]** |
| 4, 5 | `MAGFILTER`, `MINFILTER` | 2 or 3 | `D3DTEXF_LINEAR`, `D3DTEXF_ANISOTROPIC` |
| 6 | `MIPFILTER` | 2 | linear |
| 7 | `MIPMAPLODBIAS` | 0 or `-1.0f` (65) | bias |
| 9 | `MAXANISOTROPY` | 1, 4, 8 | level |

The mapping key = `D3DSAMP` - 1 is **[inf]** (the loader that fills the block from the pairs was not located); the raw filter values equal `D3DTEXF_*` directly, as the special case "3 becomes 2" for magnification in `0x516a80` implies. A raw address of 0 cannot be a `D3DTADDRESS` value (1 to 5), hence the +1 **[inf]**. `SamplerStates::of` exposes the raw values.

## 6. What is not in the data: render states are written by code, not stored

- **Blend, depth, cull, alpha test as data: not found, and found in code.** None of `IRDS`, `RDHS`, `CXF` or the model carries them. The exe writes them through a state cache (`0x50a0e0`, flush `0x405750`) from the scene renderer `0x4b7bb0` and its sections; `ss-materials::render_state` carries the baseline, the 20 typed setters, the writes in effect at each pass-key use and the scene program. Chapter 35 gives the method, the per-pass sets and what stays open (render-target and viewport binding per pass). The pass name does not select a state by itself: the sets belong to the code sections (`0x4b6300`, `0x4b6e50`, `0x4b71b0`, `0x4b7340`, `0x78bc20`, `0x78c2a0`...). **[obs]**
- The model-side lookup that turns a material key into a material, and the behaviour for a key it does not find (the 378 entries, 12 key values): **[?]**; `0x512ee0`'s error combo applies to the substitution map only.
- Which `IRDS` file of a library a model's key is looked up in when several define it (298 entries): **[?]**.
- Meaning of `word2` of the `CXF` header, of `PAMS` `nsub` and of the index passed to `0x512fc0`: **[?]**.
- Which register of `gPackedOutput` the engine writes (the stored code reads the CTAB one, the stage table says another): **[?]**.
- Writers of the value 4 in the variant byte: not found on the object `[0xd64708]` **[?]**.
- Mapping of the sampler address values (section 5.2) **[inf]**.
- Texture binding: the `texture` hash of a sampler is the key of an `SXET` entry (`docs/17` §6.1); `ss-materials` keeps the hash and does not resolve it.

## 7. Measured figures: 317,389 of 317,767 entries resolve **[obs]**

Rust tests (`ss/ss-materials/tests/materials.rs`, 6 data tests) print `FIG` lines; `check_materials.py` recomputes the counts in Python from `tools/formats` (`cxf.py`, `irds.py`, `rdhs.py`, `r0108.py`) and from the exe bytes.

| Quantity | Value |
|---|---|
| archives with material data | 18 |
| `IRDS` files / records | 3,918 / 43,079 |
| `RDHS` files / blocks | 1,280 / 37,815 |
| `CXF` files / blocks / stages parsed | 1,280 / 37,815 / 75,630 |
| stage table rows equal to the CTAB / differing / table only / CTAB only | 556,608 / 15,230 / 10,526 / 335 |
| records whose shader exists (digit 0) | 43,079 of 43,079 |
| blocks by digit (records having it): 0, 1, 2, 3, 4, 5 | 43,079, 8,554, 43,079, 8,554, 8,554, 0 |
| models / (pass, material) entries / draws | 12,361 / 317,767 / 305,620 |
| entries resolved to a record and a shader pair | 317,389 |
| entries unresolved (`Missing::Record`) / (`Missing::Shader`) | 378 / 0 |
| unresolved by archive | downtown 287, airport_test_03 34, docks 30, graveyard 8, end_sequence 7, powerplant 7, nem_training 3, nem_downtown 1, nem_warehouse 1 (all `.static` archives of levels) |
| draws referenced by no entry / entries whose node has no draw | 32 / 36 |
| duplicate record keys / with different content | 23,425 / 474 |
| resolved entries with an ambiguous key | 298 |
| truncated copies of real files tried (all rejected without panic) | 47,700 |

Unresolved histogram: 378 entries, 24 (archive, key) pairs (12 distinct key values), 281 models, 377 under the pass `default` and 1 under `opaque`.

## 8. Checks and tests

- `specs/checks/check_materials.py` (27 statements): runs `cargo test --release -p ss-materials`, the wasm32 build, the `unsafe`/I/O scan; recomputes in Python the CXF structure, block equality with `RDHS`, digit sets, CTAB classification, the registers the code reads, record-to-table agreement, digit hits, pass key hashes, the model resolution over the 12,361 models, and eight facts about the exe (`0x5105f0`, `0x50d340` and its call site, `0x507f90`, `0x512d00`/`0x512ee0`, `0x516a80`).
- `ss/ss-materials`: 4 unit tests (synthetic `IRDS`, truncation, pass keys, variant rule), 6 data tests (parse and agreement over all archives, record-to-table binding, model resolution with grouping per draw, bindings, truncation, registers read by the code); they skip when the game data is absent.
- Performance: the whole suite takes about 75 s in release (it reads the 833 MB resident archive three times).

## 9. History (statements corrected)

| Claim | Why it failed | Fix |
|---|---|---|
| "A CXF holds a list of names" (`docs/17` §4.1) | header word 3 is the block count; each block is a full program with two stages | structure in section 3 |
| "the stage table equals the CTAB" | 17,316 of 75,630 stages differ (remapped register, rows on one side only) | per-row classification; the code reads the CTAB register |
| "record keys are unique inside an archive" | 23,425 repeats across `IRDS` files, 474 with different sampler states | `Library::candidates` |
| "the leading digit of a block name is the pass" | records are per pass already; the exe overwrites the digit with a device byte | section 4.2 |
| "unresolved keys are hashes of strings" | the exe reads the key from the stream and never hashes it | section 4.1 |
| the `IRDS` files under other extensions were left out of the Python scope (3,899 of 3,918) | 20 model entries of `downtownpowerplays` and `resident` seemed unresolved | scope by magic |

## What this note settled

| Question | Answer | Mark |
|---|---|---|
| Does the exe compute the material key by hashing a string? | no: it reads it from the stream and sorts by it; none of the 19,577 candidate strings can match | **[obs]** |
| How many (pass, material) entries resolve to a shader pair? | 317,389 of 317,767; the 378 others have no `IRDS` record in any of the 18 libraries | **[obs]** |
| Is a CXF block a list of names? | no: one full program with a vertex and a pixel stage | **[obs]** |
| Does the pass select the shader variant? | no: records are per (material, pass); the leading digit is a device variant set by `0x50d340` | **[obs]** |
| Are blend, depth, cull and alpha test in the material data? | no: the exe writes them from code (`render_state`, chapter 35); only sampler states are in the data | **[obs]** |
| Which register does the engine write for `gPackedOutput`? | the stored code reads the CTAB register (16); the table says 46 to 48 | **[?]** |

**What is not known yet.** The model-side lookup that turns a key into a material and its behaviour for a missing key; which `IRDS` file of a library is used when several define a key (298 entries); the meaning of `word2` of the `CXF` header, of `PAMS` `nsub` and of the index passed to `0x512fc0`; what the shaders of a given variant digit do differently; the writers of the value 4 in the variant byte; the mapping of the sampler address values; texture binding, which this crate keeps as a hash.
