# 17 — `IRDS`, `RDHS` and `r0108`: three proprietary formats decoded from the data, then checked against the geometry

**The question.** Materials, shader schemas and models make up most of the 37,062 non-empty entries ([04](04-resource-contents.md)), and none of their formats is documented. With no source code and without reading the executable, how do you decode a binary format and know that the decoding is right? The answer used here has two parts. Each parser is strict: it raises an error at the first byte it does not understand, so a wrong hypothesis fails loudly. And each decoded structure is validated against something the file states independently, such as the bounding boxes written in a model, which serve as ground truth for its vertices. The note then links the three formats to each other and to the streams, shaders and textures they reference, measuring every link instead of assuming it.

> Provenance: written by Claude under human direction. Tags are defined below (**[obs]** requires an executable check, § 9); **[ctx]** marks general historical knowledge, never measured here. Containers and hashes: [02](02-ark-format.md), [03](03-names-and-hashes.md); Havok files: [16](16-havok-packfiles.md); the executable-side confirmations are in `docs/33`.

Decoding **from the extracted data alone** (`out/`), without the executable or Ghidra. Parsers: `tools/formats/`
(`irds.py`, `rdhs.py`, `r0108.py`, `link_streams.py`, `relations.py`). Raw measurements: `analysis/formats/mesures.txt`.

**Certainty levels**: **[obs]** measured by an executable check in `specs/checks/` (table in § 9); **[inf]** inferred, or measured only by a script outside any check (`analysis/formats/mesures.txt`); **[?]** unknown.

## 1. Summary: three formats parsed to the last byte, and the links between them measured

| Format | Files | Parse rate (measured) | What it is |
|---|---|---|---|
| `IRDS` | 3,899 | 3,899 / 3,899 analysed, all bytes consumed, invariants hold **[obs]** | material instances: parameter values of a shader |
| `RDHS` | 1,274 | 1,274 / 1,274, all bytes consumed, invariants hold **[obs]** | schema of a shader program: parameters, samplers, vertex inputs |
| `r0108` | 12,346 | variant A 11,385 / 12,346 (92.2%); variant B 961 / 961 of the `.model` files (965 / 965 of the 12,361 by magic), prefix decoded and body read as variant A (§ 5.5) **[obs]** | 3D model split into parts (indices + vertices + boxes) |

**[obs]** The `r0108` corpus is 12,361 files by magic; the 12,346 above are those with the `.model` extension (15 models carry another extension, `docs/23`). Variant counts follow the corpus: 11,385 A / 961 B on the 12,346, 11,396 A / 965 B on the 12,361 (the 15 add 11 A and 4 B); the sections below use the 12,346 unless said otherwise, the viewer check (§ 5.5) the 12,361.

- Relations established between files: IRDS → RDHS (100%), IRDS → SXET textures (99.8%), r0108 → IRDS (99.85% to 100%
  depending on the family), r0108 `.static` → `.bin` of the `.stream` by a naming rule (4,220 / 4,220 external) **[obs]**.
- **Extracted geometry**: 298,426 meshes (internal streams + external streams of the `.static` files);
  the box of the union of the meshes equals the header box (deviation < 0.5% of the diagonal) for 11,024 / 11,265
  models (97.9%) **[obs]**. Footers [1,0,0,P,0]: 7,100 / 7,139; [1,1]: 4,220 / 4,246 (the 26 others have no buffers) **[obs]**. Viewable examples: `analysis/formats/*.obj` and `*.png`.
- What remains **[?]**: see § 8.

## 2. Method: strict parsers, one hypothesis at a time, ground truth from the file itself

1. Structural statistics (magics, sizes, header words, repeated patterns): see § 3 to 5.
2. One hypothesis at a time, each parser strict (it raises an error if the structure differs); the failures drove
   the corrections (§ 10).
3. Each link between files is **measured** (never assumed one-to-one): see § 6.
4. Independent numerical validation: for `r0108`, the bounding boxes written in the file serve as ground truth
   for the decoded vertices. For names, the `h*31+c` hash relation (see `docs/03`) is tested by searching for a
   common constant (§ 6.3).

Corpus (`out/`, extension deduced from the magic) **[obs]**:

| Type | Count | Size min / median / max (bytes) | Total |
|---|---|---|---|
| irds | 3,899 | 20 / 2,106 / 777,656 | 16.8 MB |
| rdhs | 1,274 | 260 / 6,894 / 420,754 | 21.9 MB |
| r0108 | 12,346 | 180 / 24,200 / 9,544,342 | 1,479.7 MB |

Breakdown by archive family **[inf]**: r0108 = 8,424 in the `.static` files, 2,635 powerplays, 923 resident, 364
level archives; irds = 2,635 powerplays, 924 resident, 340 levels, **0** in the `.static` files.
The extractor gives the extension deduced from the magic only to entries without a resolved name: 6 `RDHS` and 9 `CXF` files keep another extension
(`resident/global_shader_combos/*.shaders` and `*.fxc`, numbered files in `resident`). By magic the corpus holds **1,280 `RDHS` and 1,280 `CXF`** files
(`check_formats_open.py` **[obs]**); the 1,274 and 1,271 of this chapter are the typed extensions only.
File counts are **not paired one-to-one globally** (3,899 irds against 12,346 r0108); pairing by name
exists only in some families (§ 6.3).

## 3. `IRDS`: material instances are shader parameter values, keyed by shader program name

### 3.1 Layout **[obs]**

```mermaid
flowchart TB
  H["IRDS · 8 · SSNI · nrec"] --> R["nrec records"]
  R --> E["ESNI"] --> S["PAMS (optional)"]
  subgraph REC["record"]
    K["key u32"] --> N1["str unnamed"] --> N2["str 0x........ (RDHS block name)"]
    N2 --> G0["group 0: n0, nvec0, n0 parameters (VS)"]
    G0 --> G1["group 1: n1, nvec1, n1 parameters (PS)"]
    G1 --> G2["0, nsamp, nsamp samplers"]
  end
  R --- REC
```

- Strings: `u32 length` (NUL included) + bytes + **`length % 4` NUL bytes** of padding (verified on the
  42,947 records; the padding is not an absolute alignment).
- Parameter: `str name, u32 2, u32 id, u32 count, 4*count f32`; `count` is 1 (131,742 times) or 2 (1,964 times); the
  sum of the `count` values of a group equals the second word of the group (`nvec`): 100%.
- Ids: group 0 from 68 to 111 and beyond, group 1 from 100 to 124; the id is the constant register of the stage: for every parameter whose name is in the stage table of the `CXF` block, register and count are equal (121,252 of 134,169; the others were removed by the compiler), and the sampler slot is the pixel sampler register (50,974 of 51,483) **[obs]** (`docs/33` § 4.3).
- Sampler: `str name, u32 3, u32 slot, u32 texture hash, u32 8, 8 × (state, value)`; slots 10 to 15; states
  `{0,1,2,4,5,6,7,9}` always in this order; value of state 7: `0` or the float −1.0 (65 cases) **[inf]**.
  Reading **[inf]**: keys = `D3DSAMP` − 1 (0..2 addressing U/V/W, 4/5 mag/min filters = 2 or 3, 6 mip filter, 7 LOD
  bias, 9 anisotropy 1/4/8); the addressing values 0 and 2 read as wrap and clamp if `D3DTADDRESS` = raw + 1 **[inf]**; the exe's apply routine `0x516a80` calls `SetSamplerState` in the order of `docs/33` § 5.2 **[obs]**.
- `PAMS` tail (628 files): `version 1, n, nsub`, then `n × (key, nsub × key)`; the `n` entry keys are always
  keys of records of the same file (628 / 628). The `nsub` values list substitute keys
  (0 = none) **[inf]**; the exe turns them into a material-to-substitutes map (`0x513020`) and the draw submission `0x484b50` replaces a material by `sub[i]` for a caller-supplied index `i` (`docs/33` § 4.4); what `i` is **[?]**.
- 100% of the records have the class `unnamed`; the constant integer `8` of the header is not interpreted **[?]**.

### 3.2 What the `0x…` name designates **[obs]**

The 1,722 distinct names are **all** `RDHS` block names of the same archive (42,947 / 42,947 records).
The record supplies the values of the schema: its group 0 is identical to group B of the block, its group 1 to
group D, its samplers to S4 (42,947, 42,947 and 42,931 cases out of 42,947). The `0x…` ids are therefore neither file
hashes nor material ids, but **shader program names**.

## 4. `RDHS`: the schema of a shader program, with the bytecode held elsewhere

### 4.1 Layout **[obs]**

```mermaid
flowchart TB
  A["RDHS · version 6 · nblocks"] --> B["block × nblocks"]
  B --> Z["DNE (terminator)"]
  subgraph BLK["block"]
    N["str name (0x, 1x, 2x, 3x, 4x)"] --> BR["BRDH"]
    BR --> P["4 parameter groups A B C D: n, nvec, n × id, count, name"]
    P --> S["4 sampler lists S1..S4: n, n × slot, name"]
    S --> I["vertex inputs: n, n × name, fmt, usage, index"]
    I --> ER["ERDH"] --> SD["2 × SRDS 0 ERDS"]
  end
  B --- BLK
```

- 36,987 blocks (4,650 distinct names). The leading digit of the name is the variant: `0` and `2` 13,542 times each,
  `1`, `3`, `4` 3,301 times each (typed files; by magic 37,815 blocks, 13,923 and 3,323). The digit is a **device variant**, not a pass: the exe overwrites it with a depth-texture capability byte (`docs/33` § 4.2) **[obs]**.
- The byte markers are FourCCs read backwards: `BRDH`=HDRB, `ERDH`=HDRE, `SRDS`=SDRS, `ERDS`=SDRE,
  `RDHS`=SHDR, `SSNI`=INSS, `ESNI`=ENSS, `PAMS`=SMAP **[inf]**.
- The `SRDS` sections are **always empty** (0) in all 1,280 `RDHS` files **[obs]**. The bytecode is outside: the 1,280 `CXF` files are libraries of shader programs, and the 5,330 distinct block names of the `RDHS` files are exactly the names of the `CXF`
  blocks, archive by archive (18 archives) **[obs]** (`check_formats_open.py`, `check_materials.py`). Header word 3 of a `CXF` is its **block count** (37,815 blocks in all, parsed to the last byte, `docs/33` § 3), not a count of names:
  a block is a name, a vertex stage and a pixel stage, each with its constant table and its D3D9 SM3 bytecode (`global_shader_combos.fxc`: 394 names). An `RDHS` block carries only the schema; the two `SRDS` slots stand for the two stages **[inf]**.
- Groups: observed ids A 68–100, B 68–112, C 100–108, D 100–124; S1 contains only slot 3, S2 is always
  empty, S3 and S4 slots 10 to 14 / 10 to 15 **[obs]**. A and B belong to the vertex stage and C and D to the pixel stage: the entries of A and B are never in the pixel table of the matching `CXF` block, those of C and D never in the vertex table, and S1 (vertex samplers) is inside the vertex table in 820 of 820 blocks **[obs]** (`docs/33` § 3). B and D are the material-specific parameters (comparison with IRDS, § 3.2); A and C **[inf]** engine-bound ones.
- Vertex inputs: `pos` (fmt 3, usage 0), `uv` (fmt 2, usage 5), `color` (usage 10), `indices`, `uv2_tangent` (usage 6),
  `uv2_binormal` (usage 7)… `usage` is a `D3DDECLUSAGE` **[inf]**; `fmt` is a custom code **[?]**.

## 5. `r0108`: models, in two variants that share one body

### 5.1 Variants **[obs]**

Word 0 = `0x00080001` (12,346 / 12,346). Word 1 is `0x10` for **11,385** files (variant A, § 5.2); the **961**
others (variant B: word 1 = 100 to 2,860, word 3 = `0x10`) carry the same body behind a longer prefix (§ 5.5). Variant B exists only in the
powerplay archives (`*powerplays.ark`, 758 files) and `resident` (203) **[obs]**.

### 5.2 Layout of variant A **[obs]**

```mermaid
flowchart TB
  H["header 0x10: 0x00080001, 0x10"] --> D["ndecl + vertex declarations"]
  D --> NT["nnodes + node offsets"]
  NT --> RT["root (multiple of 16): 4 pairs (n, ptr)"]
  RT --> ND["nodes 0x50: 0x88888888, min, max, sphere, link"]
  RT --> DR["draws 16 B: (index count, offset)"]
  RT --> BU["buffers 28 B: offset, size, stride, vertex count"]
  RT --> BO["bounds 0x40: sphere, min, max + pass records"]
  BO --> EN["entries 32 B: node, decl, material key"]
  ND -->|link| DR
  ND -->|link| BU
  BU --> ST["stream: index buffer then vertex buffers"]
  EN -->|key| IR["IRDS"]
```

- **Declaration**: `stride, 0, n, n × (stream, offset, type, usage, index)` with `type` D3DDECLTYPE (2 = FLOAT3,
  8 = UBYTE4N, 15 = FLOAT16_2, 16 = FLOAT16_4) and `usage` D3DDECLUSAGE (0 position, 5 texcoord, 6 tangent, 7 binormal);
  93 distinct signatures; the most frequent: stride 24, FLOAT3 + FLOAT16_2 + 2 × UBYTE4N (151,791 declarations). **[ctx]** Half-float vertex attributes and 4-byte normalised bytes are Direct3D 9 declaration types, a way to shrink vertices.
- **Root**: 4 pairs `(count, ptr)`, `ptr` relative to the root. The order varies from file to file; the code
  classifies them by content: `ptr = 0x30` = bounds, valid 28-byte records (`size ≥ stride × count` and `< + 16`)
  = buffers, 16-byte records `[0, n, 0, off]` = draws.
- **Node** (0x50 bytes): marker `0x88888888`, `min` (xyz, w = 1), `max`, centre + radius, link pointer at +0x40.
  299,460 nodes, 299,444 linked (check) **[obs]**.
- **Link** (16 bytes): `[0, draw ptr, buffer ptr, 4]`. It designates exactly the draw and the vertex buffer;
  `draw == node index` for 299,261 of the 299,444 linked nodes (99.94%; 183 exceptions) **[obs]**.
- **Draw**: `u64` stored as two words (high word first); `count` = number of u16 indices; the offset is expressed
  ×4: offset in bytes in the index buffer = `offset / 4` **[inf]** (unusual unit, the reason is **[?]**).
- **Buffer**: `[0, offset, size, stride, vertex count, 0, 0]`; the smallest offset is the size of the index buffer.
- **Bounds → records → entries**: each bounds element points to pass records
  `(ptr, 0, −1, count, 0, 0, 0, pass key, 0)`, which in turn point to entries `(…, node ptr, …, decl index,
  material key, …)`. The material key is the key of an IRDS record (§ 6). Most frequent pass keys:
  `0xf7748979` (216,944 entries of 317,608), `0x800c69b3`, `0xd926c6b4`, `0xebff0f9c`; 19 distinct keys. They are the hashes of pass names
  (`opaque`, `alphatest`, `shadow_opaque`, ...): § 5.6 **[obs]**. (The 213,667 first quoted counted the variant A files only.)
- **Stream**: index buffer (u16, triangle lists) then vertex buffers, at the buffer offsets.
  - *Internal*: appended at the end of the file, preceded by the footer `[1, 0, 0, P, 0]` (`P` = stream size): 7,139 files
    (of which 4,915 in the `.static` and resident files) **[inf]**.
  - *External*: the file ends with `[1, 1]`, the stream is in a `.bin` (§ 6.2): 4,220 files with `.bin`.
- **Vertices**: position FLOAT3 (stride 24 etc.) or FLOAT16_4 (first 3 half-floats) at the declaration offset.
  The other attributes (uv, tangents) are recognised by the declaration but **not decoded**.
- `X` (non-zero word just before the root) = length of the static file − root − 20 (internal stream, 7,043 / 7,082) or
  − 8 (external, 4,220 / 4,251) **[inf]**.

### 5.3 Byte coverage (variant A, 11,385 files, 1,240,560,498 bytes) **[inf]**

**Structural** coverage (a byte is "decoded" if it belongs to a field read by the parser; its meaning
is not necessarily known: zero words of the nodes and entries, for example).

| Category | Bytes | Share |
|---|---|---|
| internal stream (indices + vertices, not verified byte by byte) | 1,154,280,942 | 93.05% |
| decoded (header, declarations, root, nodes, draws, buffers, bounds, passes, entries, footers) | 74,890,444 | 6.04% |
| recognised buffer descriptors (signature `0x02000020 0x01000000`, not decoded) | 9,581,984 | 0.77% |
| zero ranges ≥ 8 bytes | 1,797,454 | 0.14% |
| **unknown** | **9,674** | **0.0008%** |

8,998 files (79.0%) have no unknown byte; the 11,385 have 64 or fewer.

### 5.4 Geometry: validation **[obs]**

- Check `check_r0108_format.py` (internal streams and external streams of the `.static` files): 298,426 meshes decoded out of 298,516 draws;
  **297,171 (99.58%)** have ≥ 95% of their vertices inside the box of their node (+5%) **[obs]**. The 1,255 meshes outside the box
  are all internal, in half-floats; 1,247 exceed the node box by at most **half a float16 step at their coordinate magnitude** (float16 spacing is 0.5 between 512 and 1,024 and 1.0 between 1,024 and 2,048, in
  units of the level, against a tolerance of 5% of a box a few units wide), so the box is exact and the vertex is rounded: no per-node scale **[obs]**
  (`check_formats_open.py`). The other 8 are in one model (`levels/graveyard/_unnamed/c14a787d.r0108`, nodes 259 to 267, x beyond the box by 15 to 124); draw = node index
  holds there, so the binding is not the cause; cause **[?]**.
- Box of the union of the meshes against header box (`tools/formats/validate_bbox.py`): 11,265 models compared,
  11,024 (97.9%) within 0.5% of the diagonal (check) **[obs]**; outside the check: 11,254 within 5%, median deviation 0.
- Examples (`analysis/formats/`):
  - `downtown_001c0f98.obj/.png`: 12 parts, 13,199 vertices, 9,149 triangles; box `[-27.00 -12.51 -152.12]`..
    `[25.83 9.34 67.56]` against `[-27.01 -12.51 -152.12]`..`[25.83 9.34 67.57]` in the header; rendering: road deck
    on regularly spaced pillars **[inf]**.
  - `docks_000ecb73.obj/.png`: 88 parts, 21,493 triangles, box identical to the header; rendering: high-voltage
    pylon, palm trees, billboard **[inf]**.
  - `docks_008973fe.obj/.png`: 70 parts, 13,205 triangles.
- Limit: the rendering is wireframe, without materials; a few degenerate triangles (≈ 10% in `downtown_001c0f98`).

### 5.5 Variant B: three more vertex streams per buffer **[obs]**

Variant B is the variant A body (declarations, nodes, root, draws, buffers, bounds) behind a prefix, with three extra vertex streams appended to the stream
(`tools/formats/r0108.py`: `parse(d, True)`, `parse_b_prefix`, `aux_streams`; `check_formats_open.py`, 961 / 961 files).

```
 +0x00  0x00080001 | W1 | W2 | 0x10        W1 = ptr + 36 G
 +0x10  G | ptr                            ptr = 0x18 + 24 W2 - 8
 +0x18  W2 records of 24 bytes             (declaration k, 0, element e, 2, offset o, 16)
        G groups of 36 bytes               (buffer b, c, m, size1, off1, size2, off2, size3, off3)
 W1+8   declaration count, declarations... the variant A body from here
 stream A index buffer + vertex buffers, then the 3 streams of every group; footer [1,0,0,P,0] ends on the last one
```

```mermaid
flowchart LR
  VB["vertex buffer b (variant A)"] -->|"group b"| S1["stream 1: 16 B per vertex<br/>float16 position xyz,1 + normal xyz,0"]
  VB --> S2["stream 2: 8 B, 4 × float16<br/>integers"]
  VB --> S3["stream 3: 8 B, 4 × float16<br/>weights ≥ 0, sum 1 or 0"]
  R["24 B records"] -->|"element e of declaration k → offset 0 or 8"| S1
```

- **Records**: element 0 (the position) goes to offset 0, another element `e` of the declaration (usually a packed texcoord, the normal) to offset 8, mostly as pairs of the same declaration; constants
  `0`, `2` and stride `16` in 961 / 961 files.
- **Groups**: `b` = the buffer index, at most one group per buffer; 1,899 of the 2,171 buffers have one (1,759 of the 1,785 buffers whose stride is not 16, 140 of the 386 of stride 16) **[inf]**. Rows: `c` = vertex count with `m` = 1, or `c` = 512 and `m` chunks; in 673 of the 1,899 groups there is
  **one extra unit** (a vertex, or a 512-chunk) beyond the buffer's count, whose purpose is **[?]**. The three sizes are `16·c·m`, `8·c·m`, `8·c·m`, contiguous.
- **Stream 1** repeats the positions of the buffer (equal up to float16 rounding on 3,472,846 of 3,473,222 rows; the rest is in 5 groups) with `w` = 1 and a normal decoded from the packed
  element (e.g. `(0.252, 0.945, -0.228)` against the bytes `(0.247, 0.937, -0.231)`). **Stream 2** holds integers (3,473,222 / 3,473,222) and **stream 3** non-negative values
  summing to 1, or exactly 0 in 1,234,165 rows (35.5%).
- **Reading [inf]**: bone indices and blend weights. Evidence: the `RDHS` vertex inputs `indices` (usage 2, `BLENDINDICES`, 4 components, 12,683 blocks) and `weights` (usage 1,
  `BLENDWEIGHT`, 1,838 blocks); the shader `skin.ops` of the data names `vertexBoneIndex` and `vertexWeight` among its constants; the exe has a vertex-texture skinning path
  (strings `vertexTextureSkinning_packedData` at `0xc27c40`, used by `0x846ca0`, and `…_motionIDTexture`, used by `0x846ed0`; RTTI `cVertTexSkinning`).
- **Where the meshes lie [obs]**: of the 6,035 meshes decoded (6,035 draws), the 2,889 whose vertices carry weights all lie inside their node box; the 1,730 meshes whose vertices
  have zero weight and which lie outside the box exceed it by more than a float16 step (it is not rounding); 135 zero-weight meshes lie inside; the 1,281 meshes of buffers without a group lie inside. **[inf]** The
  zero-weight meshes are in a local space moved by a bone or instance transform. Only 1,606 of the 10,568 variant B entries linked to a block of their own archive name an `RDHS` block that declares `weights`
  (against 4 of 55,519 for variant A, `analysis` script outside the checks **[inf]**), so "variant B = skinned model" is too strong: it is a model with these streams.
- **In the viewer [obs]**: `check_r0108_variant_b_preview.py` parses 965 of 965 variant B models (the 12,361-model corpus by magic, 4 more than the 961 above) and builds meshes for 965 of 965; a part is drawn only when at least 90% of its vertices lie inside its node box. The check prints 3,233 parts passing in the powerplay archives (all of them) and 1,688 parts left out, all in `resident.ark`, 4,379 passing in all; the 946 models that keep every part are a figure of the viewer run, not printed by the check **[inf]**. This is consistent with the local space above. Those parts are not drawn rather than drawn wrong.
- **Reader [?]**: no reader of the prefix was located in the exe (no signature test, `docs/08`); only the consumer side above is documented.

### 5.6 Pass keys and shader names are CRC-32 hashes **[obs]**

The engine string hash is a table-driven **CRC-32** (polynomial `0xedb88320`, initial value `0xffffffff`, **no final inversion**, no case folding): the function `0xa37720` xors each byte with the
table at `0xbc53d8` (standard table, checked byte by byte against the exe) and stores the register as it is. **[ctx]** `0xedb88320` is the reflected polynomial of the common CRC-32 (zlib, PNG, Ethernet); dropping the final inversion is what makes this variant differ from the library one. The pass registrars `0x7a0ce0..0x7a1658` each hash one lower-case literal into a static slot
(for instance `0x7a0de0`: literal `opaque` at `0xbabb00`, slot `0xd82468`), and `0x7a16b0` maps a hash back to a display name (`"Opaque"` at `0xc15634`...).

| Pass key | Name (literal in the exe) | Entries | Pass key | Name | Entries |
|---|---|---|---|---|---|
| `f7748979` | `opaque` | 216,944 | `63f5f0f3` | `decal_alphatest` | 1,492 |
| `800c69b3` | `alphatest` | 30,660 | `2f1fc695` | `alpha` | 1,419 |
| `d926c6b4` | `shadow_opaque` | 27,248 | `1ca1ff20` | `default` | 600 |
| `ebff0f9c` | `shadow_alphatest` | 15,702 | `187abcc0` | `posh_alpha` | 515 |
| `984930d9` | `corona` | 5,460 | `669719d0` | `alphatest_reflection` | 510 |
| `5426fba6` | `decal_alphablend` | 5,053 | `ff9d9911` | `opaque_reflection` | 359 |
| `019e6c8c` | `pre_zed` | 4,651 | `33a6fb64` | `skydome` | 124 |
| `8d80f6c4` | `opaque_far` | 4,313 | `a54b25b6` | `ss_water` | 52 |
| `4aeae701` | `opaquebackdrop` | 2,489 | `f101821c` | `alpha_motion` **[inf]** | 13 |
| `718cb0e2` | `unlit` | 4 | | | |

- 15 keys come from the registrars, 3 more (`default`, `skydome`, `opaque_far`) from other literals of the exe: 18 of 19 **[obs]**. Registered passes that no model uses: `lightprepass`, `decal_add`, `decal_mul`,
  `shadow_opaque_unoptimised`, `shadow_alphatest_unoptimised`.
- `alpha_motion` is found by brute force over three-word combinations of a 100-word vocabulary (about 2·10⁶ candidates for one target, chance of a false hit ≈ 5·10⁻⁴); no such string exists in the exe **[inf]**.
- The same hash names shader programs: 61 of the 2,074 distinct 8-digit parts of the `RDHS` block names are the hash of an exe string (`error` = `a222438e`, `PointLight`, `SpotLight`, `GaussianFilter`,
  `SSMask_Expand`, ...; chance of such a hit ≈ 0.01 for the whole set) **[obs]**. Names such as `GlobalLight OutputDepth` show that a block name can hash a space-separated list of features; the other
  2,013 are **[?]**. The leading digit of the block name (0 to 4) is not part of the hash.
- The IRDS record keys (14,768) and the material keys of the models match no string of the exe or of `analysis/ark-names.tsv` (19,577 strings, CRC or `h*31+c`, case kept or folded) **[obs]**. The exe does not compute them: `0x507f90` stores the first 32-bit value of the record read from the stream into the material and `0x512ee0` finds it by binary search, so a key is a build-time identifier and no string can be expected to match **[obs]** (`docs/33` § 4.1).

## 6. Relations between files: every link measured, none assumed

### 6.1 Internal references (measured by `tools/formats/relations.py`) **[obs]**

| Link | Result |
|---|---|
| name of an IRDS record → RDHS block of the same archive | 42,947 / 42,947 |
| groups 0 / 1 / samplers of an IRDS = groups B / D / S4 of the block | 42,947 / 42,947 / 42,931 |
| texture hash of a sampler → SXET table entry (hash at `0x2c + 0x40·k`, followed by `0x0000ffff`) | 51,240 / 51,334 (99.8%), of which 27,249 in the same archive |
| r0108 material key → IRDS record key (`.static` archives) | 251,123 / 251,501, in the level archive (typed IRDS files only; the 19 IRDS and 15 models under other extensions included: 317,389 / 317,767 for the 12,361 models, 378 unresolved, all in `.static` archives, `docs/33` § 7) |
| same (level archives, powerplays, resident) | 30,840 / 30,840, 16,362 / 16,362, 8,317 / 8,323 |

### 6.2 Streams: `.static` → `.stream` naming rule **[obs]**

The name of an entry is `h = h*31 + c` over the path (`docs/03`). For the pairs (static r0108, `.bin` valid by
geometry) of the 3,062 unambiguous cases of a first heuristic pass, the relation
`stem_bin = stem_static × 31⁷ + 0x4c33f52e (mod 2³²)` holds **without exception**, and `0x4c33f52e` is exactly the
hash of the string `.stream`: the `.bin` is named *model path + ".stream"*. Applied to all external r0108 files of
the `.static` archives: **4,165 / 4,165** have their `.bin`; with the 55 external models of resident (same rule), 4,220 / 4,220 have a
`.bin` whose payload size (header `0, size, 0`) is consistent with the buffers (end of the buffers − 40 ≤ size ≤ end),
and 4,219 / 4,220 models have ≥ 80% of their draws validated (169,385 meshes, all ≥ 95% inside their box). Among the 10,010 hex-named `.bin` files of the `.stream` archives and resident, 5,751 have no r0108:
they lack the `0, size, 0` header **[obs]**. They are streamed textures (§ 6.6): 5,409 in the `.stream` archives, all `u32 size` + a complete DDS image,
and 342 in resident (87 DDS, the others other payloads; 29 are under 12 bytes) **[obs]**.

### 6.3 File names by hash **[obs]**

| Family | Relation (`B = A × 31^k + c`) | Paired |
|---|---|---|
| levels and resident: rdhs → irds | k = 3, c = `0xfffd1f99` | 1,260 / 1,268 (the 11 levels: 100%) |
| powerplays: irds → r0108 | k = 2, c = `0x56313` | 2,624 / 2,635 |
| resident: r0108 → irds | k = 5, c = `0x39d5cd34` | 915 / 923 |

Each IRDS of a level therefore has an RDHS with the same base path (up to the extension), and each r0108 model of a
powerplays has an IRDS with the same path. The original extensions are not recovered (**[?]**). The 8,424 r0108 files of the `.static` archives
have **no** IRDS of the same name: they reference those of the level archive by material key (§ 6.1).

### 6.4 Relations graph **[obs]**

```mermaid
flowchart LR
  RDHS["RDHS (shader schema)"]
  IRDS["IRDS (material values)"]
  SXET["SXET (textures, hash table)"]
  R["r0108 (model)"]
  BIN[".bin of the .stream (stream)"]
  IRDS -->|"name 0x... = block name (100%)"| RDHS
  IRDS -->|"texture hash (99.8%)"| SXET
  R -->|"material key (99.85%+)"| IRDS
  R -->|"name + '.stream' (4,220 / 4,220)"| BIN
  RDHS -.->|"same base path (levels)"| IRDS
```

### 6.5 Flow level → sectors → resources **[inf]**

```mermaid
flowchart TB
  LVL["level NAME"] --> ARK["NAME.ark: IRDS, RDHS, CXF, SXET"]
  LVL --> ST["NAME.static.ark: r0108 (models)"]
  LVL --> SM["NAME.stream.ark: .bin (index + vertices)"]
  ST -->|"material key"| ARK
  ST -->|"path + .stream"| SM
  ARK --> SH["shader program: RDHS + CXF"]
  SM --> SEC["EnvironmentSS sectors (docs/15)"]
  ST --> SEC
```

The attachment to the `cSectorModel` / `cStreamModelResource` classes remains an inference (class names, `docs/15`).

### 6.6 Streamed textures: the `.bin` files without r0108 **[obs]**

A level `SXET` container (one per level, 11 in all) lists **two entries per texture, with the same hash**: the even entry is small (at most 16 pixels wide) and its DDS image is
embedded in the container; the odd entry gives the format, size and mip count of the full texture, whose image is in a `.bin` of the `.stream` archive. 5,409 pairs, 5,409 `.bin` files
(`check_formats_open.py`).

```mermaid
flowchart LR
  E0["SXET entry 2j<br/>hash h, small"] -->|"DDS embedded"| PH["placeholder image"]
  E1["SXET entry 2j+1<br/>hash h, format · size · mips"] -.->|"same order as the names"| BIN[".bin of NAME.stream<br/>u32 size + DDS"]
  PH -->|"= the small mips of"| BIN
```

- **`.bin` layout**: `u32` = file size − 4, then a DDS (`DDS ` header 124 bytes, DXT1 3,104, DXT4 2,275, uncompressed 30) whose size computed from the header (mips, 6 faces for the 170 cube
  maps) equals the file in 5,409 / 5,409 cases. The `r0108` streams have the header `0, size, 0` instead.
- **Link**: per level, the multiset (format, faces, width, height, mips) of the odd entries equals that of the `.bin` headers (5,409 / 5,409); sorted by name, the `.bin` files follow the entry order, size and mips included (5,409 / 5,409).
  **[obs]** The container does store the names of its own textures (tail `MN2C`: hash, length, name, `docs/23` § 5.2); only the names of the streamed `.bin` files are absent, so their match is by order.
  Container layout, as read by the `ss-assets` crate: image data at `W3 + 16`, a `u32` size before each image, directory table offsets per image, and a pair counts as a texture only when `hash(2j) == hash(2j+1)` (`docs/23` § 5.2).
- **Placeholders**: the small mips (up to 64 px) of 5,201 of the 5,239 non-cube `.bin` files are byte-identical to an embedded texture of the container (5,198 in the same level). The other textures
  of the `.stream` archives are therefore the same images at full size, not new ones.
- **Names**: the sorted names of a level differ by 1, 22 or 673 (5,398 of 5,398 gaps): the pattern of a decimal counter in the last characters of a string hashed with `h*31 + c`
  (`…9` → `…0` adds 31 − 9 = 22). The `.bin` is therefore named by the hash of *prefix + counter*; the prefix is **[?]** (the hash of the prefix cannot be isolated without a name).
- **Not decided**: whether the exe reads the order from the container (streaming code not traced); the 226 non-DDS payloads of resident are not decoded.

## 7. Reproducing

```bash
python3 tools/formats/irds.py            # 3899/3899
python3 tools/formats/rdhs.py            # 1274/1274
python3 tools/formats/r0108.py           # variante A / B
python3 tools/formats/sxet.py            # tables SXET
python3 tools/formats/cover_all.py       # couverture d'octets
python3 tools/formats/validate_bbox.py   # boîtes
python3 tools/formats/relations.py       # relations
python3 tools/formats/link_streams.py analysis/formats/r0108_stream_links.json
python3 tools/formats/export_obj.py <fichier.r0108> <sortie.obj>
```

## 8. Not decoded

- r0108 variant B: the extra unit of 673 groups, the exact role of the 24-byte records' element index, the reader in the exe; `0x02000020…` descriptors (fields of the row: one word may be word-swapped, as in variant A) **[?]**.
- Vertex attributes other than position (uv, normals, tangents): not extracted.
- Name hashes of 2,013 shader names (§ 5.6; the IRDS record keys and material keys are not hashes of strings, `docs/33` § 4.1); original extensions; the model-side lookup of a material key (`docs/33` § 6); the prefix of the streamed texture names (§ 6.6).
- The 226 non-DDS `.bin` payloads of resident; the meaning of the `CXF` header word 2 (the blocks are parsed, `docs/33` § 3).
- Unit of the draw offsets (×4) and role of the zero words of the nodes / entries.

## 9. Executable checks (`specs/checks/`)

Each `[obs]` statement above is measured by one of these checks over the **whole** corpus (total duration ≈ 1 min 30 s):

| Check | Statements measured | Counts |
|---|---|---|
| `check_irds_format.py` | 3,899 files, all parsed, no remaining byte, constant 8, `nvec` = sum of `count`, 8 states per sampler, class `unnamed`, SMAP | 3,899 files, 42,947 records, 628 SMAP |
| `check_rdhs_format.py` | 1,274 files, version 6, `nvec`, S1 = slot 3, S2 empty, slots 10..15, `pos` entry, names `<0-4>x…` | 36,987 blocks, 4,650 names |
| `check_r0108_format.py` | magic, variants A/B, boxes, links, footers, `.stream` naming rule, header and size of the `.bin` files, meshes inside their box, box of the union | 12,346 files, 299,460 nodes, 298,516 draws |
| `check_formats_links.py` | IRDS → RDHS, groups B/D/S4, SXET textures, material keys, file names by hash | 42,947 records, 51,334 samplers, 298,000+ references |
| `check_formats_open.py` | variant B prefix and streams, float16 outliers, SRDS and CXF names, streamed textures, CRC-32 pass keys and shader names | 961 variant B files, 3,473,222 rows, 5,409 textures, 317,608 pass entries |
| `check_materials.py` | CXF structure, RDHS/IRDS/CXF agreement, device variant digit, model-to-shader resolution, exe facts (`docs/33`) | 1,280 CXF, 37,815 blocks, 43,079 records, 317,767 entries |

History of the refinements in the docstring of each check (e.g. the hypothesis "draw = node index always" failed
on 183 nodes and became "≥ 99.9%"). Outside the checks (hence **[inf]**): byte coverage (`cover_all.py`),
family statistics, ids, sampler states, `X`, declaration signatures.

## 10. Errors

| What | Cause | Fix |
|---|---|---|
| `python3 -I` on the scripts: `ModuleNotFoundError: common` | `-I` removes the script folder from the path | `-I` reserved for scripts that read untrusted data; the parsers are run without it |
| IRDS: "11 NUL bytes" after a name, then wrong reading | the padding is not fixed | padding = `length % 4` (verified, 100%) |
| IRDS: groups read as `(n, n)`: 500 files failing | the second word is the number of vec4, not a duplicate | read as `(n, nvec)`, invariant measured at 100% |
| RDHS: 5 groups + 2 sampler lists, then reversed `END\0` terminator | wrong count, wrong reading direction | 4 groups + 4 lists; terminator `DNE\0`: 0 → 1,274 files |
| r0108: `u64` read as one little-endian value | the two 32-bit words are stored high word first | `u64` = two little-endian words, high word first; sizes stay little-endian (corrected: this row said "size big-endian", `tools/formats/r0108.py`, mistake 142) |
| r0108: positions "at byte 10" of the vertex | wrong buffer limits, draws wrongly decoded | positions at the declaration offset (≥ 99% inside the box) |
| r0108: vertex buffer chosen by stride then by box score | explicit link not found | node link (+0x40); the score becomes an independent validation |
| r0108: a single "bounds" entry read, 4,232 files without members | the element may be repeated (count > 1) | all elements read |
| SXET: empty table, constant `0xffff0000` | wrong word (it is `0x0000ffff`) | corrected: 99.8% of references found |
| `.static` → `.stream` link by size: 1,103 ambiguous cases | size not discriminating | naming rule `hash(path + '.stream')`: 100% |
| r0108 check: "draw == node index" fails (299,261 / 299,444) | hypothesis too strong | statement corrected to 99.94% (183 exceptions), check not weakened |
| `common.py` of the parsers conflicts with `specs/checks/common.py` | same module name | parsers: `fcommon.py` |
| Temporary files `rdhs/cxf/irds.txt` written in `/home/jroudaut/tmp_dir` (outside the allowed zones) | list comparison command | deleted immediately (the neighbouring `refl.txt` was not created by this work, untouched) |
| Lists of CXF and RDHS files built from the extension: 1,271 / 1,274 | named files keep another extension (6 RDHS, 9 CXF) | scan by magic: 1,280 each |
| SXET entry count read from the word at 0x20; width and height swapped | the count is at 0x10; the DDS header gives height first | entries 1,040 / 1,040 aligned with the images |
| Variant B body found by searching the declaration count at any offset | false positives (root alignment is modulo 16 on absolute positions) | the offset is W1 + 8, read from the header |
| "n entries = 2 × images means texture pairs" | true for the 11 level containers, false for 85 other containers | rule restricted to the level containers |
| The 8 float16 outliers attributed to the airport_test_03 model | two models share the stem `c14a787d`; they are in the graveyard one | the lookup is by path, not by stem |
| JSON output of `link_streams.py` redirected into `mesures.txt` (825 KB) | argument `/dev/stdout` | log regenerated with the JSON in its own file |

## 11. Questions, mostly answered

1. ~~What are the pass keys (`0xf7748979`…) and the `0x…` keys/ids: which name was hashed?~~ **Answered** (§ 5.6): the keys are the CRC-32 of the lower-case pass literal (`opaque`, ...), 18 of 19 from exe strings; 61 shader names resolve the same way. IRDS and material keys: not hashed by the exe (`docs/33` § 4.1). Open: 2,013 shader names.
2. Why are the draw offsets ×4 and the `u64` values word-swapped (inheritance of a console, big-endian authoring; a word order, not a byte order)? Still **[inferred]**, `docs/review/15-platforms.md` § 4. **[ctx]** The Xbox 360 and PlayStation 3 CPUs of the period were big-endian PowerPC, which is the usual source of word-order oddities in console tool chains; the files alone do not show which one produced this layout.
3. ~~What is r0108 variant B (header, 24 bytes per element)?~~ **Answered** (§ 5.5): the variant A body behind a prefix of 24-byte records and 36-byte groups that describe three extra vertex streams per buffer (position + normal, bone indices, weights). Open: the extra unit, the reader.
4. ~~What do the 5,751 `.bin` files without r0108 contain? Are they the texture pixels of the SXET files?~~ **Answered** (§ 6.6): streamed DDS textures, the full-size images of the odd SXET entries of the level containers; the SXET embeds only the small placeholder.
5. ~~Role of the always-empty `SRDS`: is the bytecode only in the `.cxf` files?~~ **Answered** (§ 4.1): yes, the 1,280 `.cxf` libraries store every one of the 5,330 block names.
6. ~~Why do 1,255 small half-float meshes fall outside the box of their node?~~ **Answered** (§ 5.4): float16 rounding for 1,247; 8 meshes of one model remain **[?]**.

## What this note settled

| Question | Answer | Mark |
|---|---|---|
| Do the three formats parse completely? | `IRDS` 3,899 / 3,899 and `RDHS` 1,274 / 1,274, all bytes consumed; `r0108` variant A 11,385 / 12,346 (92.2%), variant B 961 / 961 | **[obs]** |
| What is an `IRDS` record? | the parameter values of a shader program named by an `RDHS` block of the same archive (42,947 / 42,947) | **[obs]** |
| Where is the shader bytecode? | in the `CXF` files; the `SRDS` sections of `RDHS` are always empty, and the 5,330 block names match the `CXF` blocks archive by archive | **[obs]** |
| How are models linked to streams? | `.bin` name = hash of model path + `.stream` (4,220 / 4,220 external models) | **[obs]** |
| What are the pass keys? | CRC-32 (no final inversion) of lower-case pass names, 18 of 19 from exe strings | **[obs]** |
| Is the geometry right? | 297,171 of 298,426 meshes (99.58%) inside their node box; 11,024 / 11,265 models within 0.5% of the header box | **[obs]** |
| What is variant B? | variant A body behind a prefix, plus three vertex streams per buffer; read as bone indices and weights | **[inf]** |

**What is not known yet.** The role of the extra unit in 673 variant B groups and the reader of the prefix in the executable; vertex attributes other than position (uv, normals, tangents) are not extracted; the 2,013 shader names that match no string; the original file extensions; the prefix of the streamed texture names; the 226 non-DDS `.bin` payloads of resident; why draw offsets are expressed in units of four bytes (section 8 keeps the full list).
