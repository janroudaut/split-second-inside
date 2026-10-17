# 17 — `IRDS`, `RDHS` and `r0108` formats

Decoding **from the extracted data alone** (`out/`), without the executable or Ghidra. Parsers: `tools/formats/`
(`irds.py`, `rdhs.py`, `r0108.py`, `link_streams.py`, `relations.py`). Raw measurements: `analysis/formats/mesures.txt`.

**Certainty levels**: **[obs]** measured by an executable check in `specs/checks/` (table in § 9); **[inf]** inferred, or measured only by a script outside any check (`analysis/formats/mesures.txt`); **[?]** unknown.

## 1. Summary

| Format | Files | Parse rate (measured) | What it is |
|---|---|---|---|
| `IRDS` | 3,899 | 3,899 / 3,899 analysed, all bytes consumed, invariants hold **[obs]** | material instances: parameter values of a shader |
| `RDHS` | 1,274 | 1,274 / 1,274, all bytes consumed, invariants hold **[obs]** | schema of a shader program: parameters, samplers, vertex inputs |
| `r0108` | 12,346 | variant A 11,385 / 12,346 (92.2%), variant B 961 not analysed **[obs]** | 3D model split into parts (indices + vertices + boxes) |

- Relations established between files: IRDS → RDHS (100%), IRDS → SXET textures (99.8%), r0108 → IRDS (99.85% to 100%
  depending on the family), r0108 `.static` → `.bin` of the `.stream` by a naming rule (4,220 / 4,220 external) **[obs]**.
- **Extracted geometry**: 298,400 meshes (internal streams + external streams of the `.static` files);
  the box of the union of the meshes equals the header box (deviation < 0.5% of the diagonal) for 11,021 / 11,265
  models (97.8%) **[obs]**. Footers [1,0,0,P,0]: 7,100 / 7,139; [1,1]: 4,220 / 4,246 **[obs]**. Viewable examples: `analysis/formats/*.obj` and `*.png`.
- What remains **[?]**: see § 8.

## 2. Method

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
File counts are **not paired one-to-one globally** (3,899 irds against 12,346 r0108); pairing by name
exists only in some families (§ 6.3).

## 3. `IRDS`: material instances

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
- Ids: group 0 from 68 to 111 and beyond, group 1 from 100 to 124 **[inf]** (VS / PS constant registers **[inf]**).
- Sampler: `str name, u32 3, u32 slot, u32 texture hash, u32 8, 8 × (state, value)`; slots 10 to 15; states
  `{0,1,2,4,5,6,7,9}` always in this order; value of state 7: `0` or the float −1.0 (65 cases) **[inf]**.
  Reading **[inf]**: keys = `D3DSAMP` − 1 (0..2 addressing U/V/W, 4/5 mag/min filters = 2 or 3, 6 mip filter, 7 LOD
  bias, 9 anisotropy 1/4/8); the exact meaning of the addressing values remains **[?]**.
- `PAMS` tail (628 files): `version 1, n, nsub`, then `n × (key, nsub × key)`; the `n` entry keys are always
  keys of records of the same file (628 / 628). The `nsub` values list variant keys per pass
  (0 = none) **[inf]**.
- 100% of the records have the class `unnamed`; the constant integer `8` of the header is not interpreted **[?]**.

### 3.2 What the `0x…` name designates **[obs]**

The 1,722 distinct names are **all** `RDHS` block names of the same archive (42,947 / 42,947 records).
The record supplies the values of the schema: its group 0 is identical to group B of the block, its group 1 to
group D, its samplers to S4 (42,947, 42,947 and 42,931 cases out of 42,947). The `0x…` ids are therefore neither file
hashes nor material ids, but **shader program names**.

## 4. `RDHS`: schema of a shader program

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
  `1`, `3`, `4` 3,301 times each **[inf]**; meaning of the variant (pass?) **[?]**.
- The byte markers are FourCCs read backwards: `BRDH`=HDRB, `ERDH`=HDRE, `SRDS`=SDRS, `ERDS`=SDRE,
  `RDHS`=SHDR, `SSNI`=INSS, `ESNI`=ENSS, `PAMS`=SMAP **[inf]**.
- The `SRDS` sections are **always empty** (0) in the 1,274 files; their probable role (bytecode) is **[?]**.
- Groups: observed ids A 68–100, B 68–112, C 100–108, D 100–124; S1 contains only slot 3, S2 is always
  empty, S3 and S4 slots 10 to 14 / 10 to 15 **[obs]**. Roles **[inf]**: A and C = parameters bound by the engine, B and D =
  material-specific parameters (confirmed by the comparison with IRDS, § 3.2), S1 = vertex texture.
- Vertex inputs: `pos` (fmt 3, usage 0), `uv` (fmt 2, usage 5), `color` (usage 10), `indices`, `uv2_tangent` (usage 6),
  `uv2_binormal` (usage 7)… `usage` is a `D3DDECLUSAGE` **[inf]**; `fmt` is a custom code **[?]**.

## 5. `r0108`: models

### 5.1 Variants **[obs]**

Word 0 = `0x00080001` (12,346 / 12,346). Word 1 is `0x10` for **11,385** files (variant A, analysed); the **961**
others (variant B: word 1 = 100 to 988, word 3 = `0x10`) also contain `0x88888888` nodes, pass records and
buffer descriptors, but their header differs and is not decoded **[?]**.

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
  93 distinct signatures; the most frequent: stride 24, FLOAT3 + FLOAT16_2 + 2 × UBYTE4N (151,791 declarations).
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
  `0xf7748979` (213,667 entries), `0x800c69b3`, `0xd926c6b4`, `0xebff0f9c`; 19 distinct keys. They are probably
  hashes of pass names **[inf]**, not recovered (no name in the `analysis/` exports gives these hashes **[inf]**).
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

- Check `check_r0108_format.py` (internal streams and external streams of the `.static` files): 298,400 meshes decoded out of 298,516 draws;
  **297,145 (99.58%)** have ≥ 95% of their vertices inside the box of their node (+5%) **[obs]**. Outside the check: the ≈ 1,250
  internal meshes outside the box are mostly (84%) under 30 triangles, in half-floats; cause **[?]**.
- Box of the union of the meshes against header box (`tools/formats/validate_bbox.py`): 11,265 models compared,
  11,021 (97.8%) within 0.5% of the diagonal (check) **[obs]**; outside the check: 11,254 within 5%, median deviation 0.
- Examples (`analysis/formats/`):
  - `downtown_001c0f98.obj/.png`: 12 parts, 13,199 vertices, 9,149 triangles; box `[-27.00 -12.51 -152.12]`..
    `[25.83 9.34 67.56]` against `[-27.01 -12.51 -152.12]`..`[25.83 9.34 67.57]` in the header; rendering: road deck
    on regularly spaced pillars **[inf]**.
  - `docks_000ecb73.obj/.png`: 88 parts, 21,493 triangles, box identical to the header; rendering: high-voltage
    pylon, palm trees, billboard **[inf]**.
  - `docks_008973fe.obj/.png`: 70 parts, 13,205 triangles.
- Limit: the rendering is wireframe, without materials; a few degenerate triangles (≈ 10% in `downtown_001c0f98`).

## 6. Relations between files

### 6.1 Internal references (measured by `tools/formats/relations.py`) **[obs]**

| Link | Result |
|---|---|
| name of an IRDS record → RDHS block of the same archive | 42,947 / 42,947 |
| groups 0 / 1 / samplers of an IRDS = groups B / D / S4 of the block | 42,947 / 42,947 / 42,931 |
| texture hash of a sampler → SXET table entry (hash at `0x2c + 0x40·k`, followed by `0x0000ffff`) | 51,240 / 51,334 (99.8%), of which 27,249 in the same archive |
| r0108 material key → IRDS record key (`.static` archives) | 251,123 / 251,501, in the level archive |
| same (level archives, powerplays, resident) | 30,840 / 30,840, 16,362 / 16,362, 8,317 / 8,323 |

### 6.2 Streams: `.static` → `.stream` naming rule **[obs]**

The name of an entry is `h = h*31 + c` over the path (`docs/03`). For the pairs (static r0108, `.bin` valid by
geometry) of the 3,062 unambiguous cases of a first heuristic pass, the relation
`stem_bin = stem_static × 31⁷ + 0x4c33f52e (mod 2³²)` holds **without exception**, and `0x4c33f52e` is exactly the
hash of the string `.stream`: the `.bin` is named *model path + ".stream"*. Applied to all external r0108 files of
the `.static` archives: **4,165 / 4,165** have their `.bin`; with the 55 external models of resident (same rule), 4,220 / 4,220 have a
`.bin` whose payload size (header `0, size, 0`) is consistent with the buffers (end of the buffers − 40 ≤ size ≤ end),
and 4,219 / 4,220 models have ≥ 80% of their draws validated (169,385 meshes, all ≥ 95% inside their box). Among the 10,010 `.bin` files of the levels and resident, 5,751 have no r0108:
they lack the `0, size, 0` header (another stream type, e.g. textures) **[?]**.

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

## 7. Reproducing

```bash
python3 tools/formats/irds.py            # 3899/3899
python3 tools/formats/rdhs.py            # 1274/1274
python3 tools/formats/r0108.py           # variante A / B
python3 tools/formats/cover_all.py       # couverture d'octets
python3 tools/formats/validate_bbox.py   # boîtes
python3 tools/formats/relations.py       # relations
python3 tools/formats/link_streams.py analysis/formats/r0108_stream_links.json
python3 tools/formats/export_obj.py <fichier.r0108> <sortie.obj>
```

## 8. Not decoded

- r0108 variant B (961 files); `0x02000020…` descriptors (fields of the row: one word may be word-swapped, as in variant A) **[?]**.
- Vertex attributes other than position (uv, normals, tangents): not extracted.
- Meaning of the pass keys and of the name hashes; original extensions; sampler addressing values.
- Format of the 5,751 `.bin` files without r0108; `.cxf` files (their name is that of 106 RDHS blocks, 1,271 files).
- Unit of the draw offsets (×4) and role of the zero words of the nodes / entries.

## 9. Executable checks (`specs/checks/`)

Each `[obs]` statement above is measured by one of these checks over the **whole** corpus (total duration ≈ 1 min 30 s):

| Check | Statements measured | Counts |
|---|---|---|
| `check_irds_format.py` | 3,899 files, all parsed, no remaining byte, constant 8, `nvec` = sum of `count`, 8 states per sampler, class `unnamed`, SMAP | 3,899 files, 42,947 records, 628 SMAP |
| `check_rdhs_format.py` | 1,274 files, version 6, `nvec`, S1 = slot 3, S2 empty, slots 10..15, `pos` entry, names `<0-4>x…` | 36,987 blocks, 4,650 names |
| `check_r0108_format.py` | magic, variants A/B, boxes, links, footers, `.stream` naming rule, header and size of the `.bin` files, meshes inside their box, box of the union | 12,346 files, 299,460 nodes, 298,516 draws |
| `check_formats_links.py` | IRDS → RDHS, groups B/D/S4, SXET textures, material keys, file names by hash | 42,947 records, 51,334 samplers, 298,000+ references |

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
| JSON output of `link_streams.py` redirected into `mesures.txt` (825 KB) | argument `/dev/stdout` | log regenerated with the JSON in its own file |

## 11. Questions

1. What are the pass keys (`0xf7748979`…) and the `0x…` keys/ids: which name was hashed (the `h*31+c` of a pass name
   matches no string of the exports)?
2. Why are the draw offsets ×4 and the `u64` values word-swapped (inheritance of a console, big-endian authoring; a word order, not a byte order)?
3. What is r0108 variant B (header, 24 bytes per element)?
4. What do the 5,751 `.bin` files without r0108 contain? Are they the texture pixels of the SXET files?
5. Role of the always-empty `SRDS`: is the bytecode only in the `.cxf` files?
6. Why do 1,255 small half-float meshes fall outside the box of their node?
