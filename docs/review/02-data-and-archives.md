# Chapter 2 — Data and archives: 42 containers, one hash, and two thirds of the names missing

**The question.** Everything the game shows or plays is inside 42 `.ark` files totalling 4.3 GiB, and none of them stores a file name.
How does the executable find a resource, how is a payload unpacked, and how much of what is inside can be named again from the outside?
The chapter follows the data from the container to its contents: the inventory (§1), the container format (§2), the compression (§3), the path hash (§4),
the recovery of names (§5), the kinds of content (§6), then what a port must reproduce (§7) and what is not known.

Tags: **[obs]** is measured by [`specs/checks/check_chapter2.py`](../../specs/checks/check_chapter2.py) (about 40 s) or by a check named next to the claim;
**[inf]** is inferred; **[?]** is unknown; **[ctx]** is general historical knowledge, never measured here. Code excerpts are
**disassembler output**, not original source.

## Summary: what the data settled

| Question | Answer | Mark |
|---|---|---|
| How many archives, how big? | **42**, 4,617,290,039 bytes (4.30 GiB), 37,113 table entries, 37,062 of them non-empty | [obs] |
| How is an entry addressed? | by a **32-bit hash of the lower-cased path**, `h = h*31 + c`; the table of each archive is sorted by ascending hash and the exe binary-searches it | [obs] |
| How is it packed? | **11,933** entries stored as they are, **25,129** compressed with a byte-oriented **LZSS** (4,096-byte ring, 12-bit position, 4-bit length); the flag field has no other value | [obs] |
| Does the exe contain a path list? | **no**; 19 paths are shipped inside `frontendpowerplays.ark` and all the others were recovered from outside (§5) | [obs] |
| How many names are known? | **24,145 of 26,665** distinct hashes (90.5 %; 22,692 before the J24 rules of `docs/03`, 22,288 before the R7 names and the W3 rules of `docs/03`, 9,132 before the R1 rules of `docs/03`, 9,119 before the P18 rules, 8,114 before the P11 rules of `docs/03` and 2,594 before the level rules of `docs/34` were merged); 23,964 of them are trusted enough to be exported | [obs] |
| Are entries typed? | **no field says so**; the first bytes do (`IRDS`, `RDHS`, `CXF`, `SXET`, `GFX`, a packfile magic, `01 00 08 00` for models) and the exe's code contains none of these constants | [obs] |
| Is a path shared between archives? | 3,880 hashes occur in several archives; only 326 of them have the same size everywhere, so a shared path usually names **different content per level** | [obs] |

---

## 1. The inventory

```mermaid
flowchart TB
    subgraph G["data/"]
        R["resident.ark<br/>794.5 MiB"]
        S["seclusion.ark"]
        F["frontendpowerplays.ark"]
        P["6 level powerplays<br/>NAMEpowerplays.ark"]
    end
    subgraph L["data/environments/levels/"]
        LV["11 x NAME.ark"]
        subgraph SEC["NAME/sectors/"]
            ST["11 x NAME.static.ark"]
            SM["11 x NAME.stream.ark"]
        end
    end
```

| Family | Archives | Entries | Empty | Stored | Compressed | File bytes | Payload stored -> real | Ratio |
|---|---:|---:|---:|---:|---:|---:|---|---:|
| global (`resident`, `seclusion`) | 2 | 6,867 | 23 | 535 | 6,309 | 834,770,944 | 834,631,752 -> 1,423,344,780 | 0.586 |
| powerplays (6 levels + front end) | 7 | 8,618 | 23 | 2,645 | 5,950 | 312,936,448 | 312,754,265 -> 602,204,296 | 0.519 |
| level `NAME.ark` | 11 | 3,591 | 5 | 329 | 3,257 | 651,421,696 | 651,337,734 -> 1,155,272,973 | 0.564 |
| `NAME.static.ark` | 11 | 8,424 | 0 | 8,424 | 0 | 558,019,366 | 557,850,622 (stored) | 1.000 |
| `NAME.stream.ark` | 11 | 9,613 | 0 | 0 | 9,613 | 2,260,141,585 | 2,259,949,061 -> 3,169,816,320 | 0.713 |

**[obs]** The five families have a rigid division of roles. The static archives hold only stored models (8,424 entries, all `r0108`); the stream archives hold
only compressed entries that carry no magic (9,613, "bin"), which is where most of the 2.26 GB sits; the three other families mix both
forms and hold the text and the small binary assets. Empty entries (offset 0, size 0) are rare (51) and occur only in the powerplays, level and global archives. In total, 4,616,523,434
bytes of payload expand to 6,908,488,991 (ratio 0.668, about 6.4 GiB).

The names of the archives are built by the executable: the format strings `%s.Static.ark` and `%s.Stream.ark` (both referenced by `0x7c6140`) and `%sPowerplays.ark` (`0x7a5100`),
plus the literal names `Resident.ark`, `Seclusion.ark`, `FrontendPowerplays.ark` and `Data/resident.ark`, and a `-noark` command-line switch **[obs]**. The case differs
from the files on disk (`.Static.ark` against `.static.ark`), which a case-insensitive Windows file system hides **[inf]**.

---

## 2. The container

Every archive has the same skeleton **[obs]** (42 of 42, on all 37,113 entries; also [`check_ark_header.py`](../../specs/checks/check_ark_header.py)):

```text
        +0      +4      +8      +12     +16     +20
      +-------+-------+-------+-------+-------+-------+
 0x00 |0x10000| end of| count |  0x10 |   0   | end of|    header, 6 words;
      |       | table |   n   |       |       | table |    end of table = 0x10 + 20 * n
      +-------+-------+-------+-------+-------+-------+
 0x18 | flag  | offset|stored |  real |  hash |            entry 0 ... entry n-1, 20 bytes each,
      |       |       | size  |  size |       |            sorted by ascending hash
      +-------+-------+-------+-------+-------+
 off  | u32 real size | LZSS stream ...                    (flag = 1)
 off  | raw bytes ...                                      (flag = 0, size > 0)
```

- **flag** is 0 or 1. With flag 1 the payload starts with a `u32` decompressed size followed by the LZSS stream. With flag 0 and a non-zero size, the bytes are stored
  as they are (all of `.static.ark`); with a zero size, the entry is empty.
- **Two size fields, one of them unreliable in the stream archives.** In every archive except `.stream.ark`, the 4-byte prefix equals the table's real size. In a stream archive the table
  repeats the *stored* size in both fields, and `prefix == stored` never happens. The prefix is therefore the authority (mistake 20).
- **Order.** Every table is sorted by ascending hash (42 of 42) and no hash occurs twice inside an archive. The executable relies on this order (§4).
- **No names.** Neither the header nor the table stores a path. Exactly one entry of `frontendpowerplays.ark`, the one stored right after the table, is a text list of 19 paths; the 21 entries
  of that archive are those 19, the list itself and one other **[obs]** (`check_ark_hash.py`).

```mermaid
flowchart LR
    A["ArkFactory<br/>vtable 0xba0338"] -->|creates| B["ArkLoader<br/>vtable 0xba03a4<br/>do_open 0x571390"]
    B --> C["lookup 0x5710c0"]
    C -->|"hash + binary search"| D["entry: flag, offset,<br/>stored, real, hash"]
    D --> E["CachedLoader<br/>vtable 0xba08bc"]
    E --> F["LZSS decoder 0x5747c0"]
```

**[obs]** The RTTI places the four classes at those vtables, and `0x5710c0` is called from `0x571390` (`ArkLoader::do_open`, named by its own log string) and from `0x571a60`.
**[inf]** The chain `ArkFactory -> ArkLoader -> CachedLoader` is the one `docs/15` section 2 describes; the order of creation is not re-traced here.

---

## 3. The compression: a flag-byte LZSS

A flag byte is read; its eight bits, least significant first, say literal (1) or token (0). A literal is copied to the output and to a 4,096-byte ring buffer. A token is two bytes
`b0 b1`: the ring position is `b0 | (b1 & 0xf0) << 4` and the length is `(b1 & 0x0f) + 3`, so a copy is 3 to 18 bytes. The ring write position starts at **4,078** (`0xfee`).

```mermaid
flowchart TD
    R["read a flag byte<br/>flags = byte or 0xFF00"] --> B{"bit 0"}
    B -- "1: literal" --> Lit["copy one byte to output and ring[pos]"]
    B -- "0: token b0 b1" --> Tok["src = b0 or (b1 and 0xF0) shl 4<br/>len = (b1 and 0x0F) + 3"]
    Tok --> Copy["copy len bytes from ring[src]<br/>indices and 0xFFF"]
    Lit --> N{"flags shr 1<br/>sentinel used up?"}
    Copy --> N
    N -- no --> B
    N -- yes --> R
```

**How it was found.** The first attempts treated the distance as relative and found nothing. A run of consecutive tokens `[22 3f][34 4f]...` showed byte 0 growing by 18 while byte 1
stayed put: same length, successive *absolute* positions. That is the layout of Okumura's LZSS **[inf]**, which the executable later confirmed: the constant 4078 appears twice in `.text`, once inside
`0x5747c0`, the incremental decoder, which also contains the ring mask `0xfff`, the flag sentinel `0xff00`, the nibble masks `0xf0` and `0xf` and a `0x400`-byte read block **[obs]**.
The second occurrence (`0x8b2f0e`, inside `0x8b2e80`) sits in a function that has none of those other constants.

**The trap: the initial ring fill.** Classic Okumura code fills the ring with spaces (`0x20`); this format fills it with `0x00`. The XML-only archive cannot tell them apart, because its text never
reads the untouched part of the ring: with a `0x20` fill the output of all 21 compressed entries of `frontendpowerplays.ark` is identical. The binary `seclusion.ark` can tell: with a `0x20` fill all 16 of its entries
change **[obs]**. The decoder in the exe does not initialise the ring itself, which agrees with a zeroed object **[inf]**.

**Independent decoding [obs].** A 30-line Python decoder reproduces, in length, all 16 entries of `seclusion.ark`, all 21 of `frontendpowerplays.ark` and all 310 compressed entries of
`end_sequencepowerplays.ark`, each equal to its prefix and to the table size; the Rust reader (`ssark verify`) agrees on the two small archives and decodes all 37,113 entries
of the 42 archives without a failure (`check_ark_decode.py`).

> **Dig: an algorithm from 1989 beside a library from 2005.** The executable links **zlib 1.2.3** (`docs/review/digs.md`, E4, `check_dating.py`) yet every archive uses a flag-byte LZSS with a
> 4 KiB window, whose decoder is 862 bytes long (`0x5747c0`) **[obs]**. **[ctx]** This scheme was published by Haruhiko Okumura in 1989 and is simple to run in small
> steps, which suits a reader fed in 0x400-byte blocks; the reason for the choice is not documented in the executable **[?]**.

---

## 4. The path hash

### 4.1 In the archives
`h = h * 31 + c` on 32 bits, seed 0 (the function Java calls `String.hashCode` **[ctx]**). All 19 paths of `frontendpowerplays.ark` hash to entries of its own table **[obs]**
(`check_ark_hash.py`). The search is told in `docs/03`: a battery of CRC, FNV, djb2 and other hashes failed first, then the `h*m + c` family gave 19 out of 19.

### 4.2 In the executable
The function the loader uses is `0x571080`; its loop body is seven instructions **[obs]**:

```text
0x571090  movsx eax, al
0x571093  push  eax
0x571094  call  0x5312f0      ; lower-case the character
0x571099  mov   ecx, esi      ; esi = h
0x57109b  shl   ecx, 5
0x57109e  sub   ecx, esi      ; ecx = h * 31
0x5710a0  add   eax, ecx      ; h = h * 31 + lower(c)
```

`0x5312f0` maps `A` to `Z` to `a` to `z` in its first four instructions (and handles Latin-1 letters further down). **The hash is therefore case-insensitive in the executable.** All 24,145 recovered paths
are lower case with `/` separators and hash to their entry, and upper-casing a path changes its hash (200 samples tested): without the lower-casing step only the lower-case form could match **[obs]**.

The lookup is `0x5710c0`: it hashes the name, then binary-searches a table of 20-byte entries by the `u32` at `+0x10` (the hash field of the on-disk entry) with an **unsigned** compare;
the count is at `[this]` and the table at `[this+4]`. If the hash is not found it falls back to a second table, searched by string comparison (`0x530970`). The in-memory table has therefore the
layout of the on-disk table **[obs]**; that the second table is a name-based override list is **[inf]**.

Two things are **not traced** **[?]**: which part of a path string reaches the hash, and how a backslash is treated. The executable also holds names with a prefix and a bar, such as `data|Resident.ark`,
`installData|%s.ARK`, `installData|%sPOWERPLAYS.ARK` and `Resident(noassert)|Vehicles/Handling/Configs/` **[obs]**; `0x571080` itself does no slash normalisation, so either a caller strips the prefix and normalises, or the
prefix selects a source rather than being part of the hashed text. A port needs this detail before it hashes paths built from the executable's own strings.

### 4.3 Collisions
A 32-bit hash over 26,665 distinct values gives n(n-1)/2 / 2^32 = **0.083** expected colliding pairs **[obs]** (computed in the check). No hash repeats inside an archive; a hash shared across archives is
treated as one path, which the data supports where sizes agree (326 of 3,880) and leaves open elsewhere.

---

## 5. Recovering names

### 5.1 The size of the problem
There are **26,665** distinct hashes of non-empty entries. They split cleanly by family of archive, with one exception **[obs]**:

| Hashes found only in | Distinct | Resolved |
|---|---:|---:|
| powerplays archives | 8,328 | 8,294 |
| stream archives | 6,998 | 6,998 |
| resident / seclusion | 6,842 | 4,915 |
| static archives | 3,182 | 3,182 |
| level archives | 1,313 | 754 |
| both powerplays and resident | 2 | 2 |
| **total** | **26,665** | **24,145 (90.5 %)** |

> Corrected: the table read powerplays 8,216, resident 3,690 and level 604 (22,692 in all) before the J24 rules (`docs/03`) were merged, and powerplays 8,193, resident 3,417 and level 496 (22,288 in all) before the R7 names and the W3 rules (`docs/03`) were merged.

> Corrected: the table read powerplays 1,435, stream 5,413, resident 1,796, static 6, level 480 and a total of 9,132 (34.2 %) before the R1 rules were merged (13,156 names: sector parts, wheels, powerplay packages, props; `docs/03`).

> Corrected: the table read powerplays 1,429, stream 8, level 258 and a total of 2,594 (9.7 %) before the level rules were merged (5,520 names, 5,405 of them streamed textures); the resident and level cells read 891 and 367 (8,114 in all) before the P11 rules were merged (1,134 names, `docs/03`); the resident cell read 1,783 and the total 9,119 before the P18 rules (13 names: nine camera files and four shader-combo files, `docs/03`).

### 5.2 The method
A candidate path is accepted if and only if its hash equals the hash of an entry; plausibility is never enough. The pipeline, in `tools/names/`, generates candidates from three sources and filters
the hits:

```mermaid
flowchart LR
    A["exe strings<br/>analysis/strings.tsv"] --> T["format strings<br/>%s / %d slots"]
    V["vocabularies: levels, vehicle ids,<br/>subtracks, directory.txt"] --> T
    D["paths read in the<br/>extracted data"] --> X["x resource extensions"]
    T --> H{"hash in the<br/>entry tables?"}
    X --> H
    H -- yes --> F{"type, content,<br/>level filters"}
    F -- pass --> N["ark-names.tsv"]
    N --> S["sibling extensions"]
    S --> H
```

The filters reject a hit when the extension disagrees with the sniffed type of the entry (`.model` must be a model entry, `.shaderinst` an `IRDS`, and so on), when a text extension does not match the
first bytes of the payload, or when a path that names a level occurs in another level's archive. The `.model` hits are the cleanest case: **1,221** recovered paths end in `.model` and every one names an `r0108` entry **[obs]**.

Because a 32-bit hash against 26,665 entries gives a chance hit with probability about 6.2e-6 per candidate, every stage records its number of candidates and the bound `candidates x targets / 2^32`
(`analysis/ark-names-stages.tsv`). Grades follow from that bound per stage: **A** below 0.05 expected chance hits, **B** below 1, **C** above; **L** is the table inherited from the first round.

| Grade | Rows | Meaning |
|---|---:|---|
| A | 7,149 | stage bound under 0.05 chance hits (500 from the stages, 5,520 from the level rules, 1,129 from the P11 rules) |
| B | 1,256 | stage bound under 1 (1,251 from the stages, 5 from the P11 rules) |
| L | 528 | first-round table, every row hash-matches |
| C | 186 | stage bound above 1; kept in `analysis/ark-names.tsv`, not exported to `ssark/names.tsv` |

**[obs]** The summed chance-hit bound of the first stages as run is **27.74** for their 1,852 grade A and B rows (1.5 %) and **99.79** for their 214 grade C rows (47 %): the C rows are mostly noise (28 of them were later shown to be chance hits by the P11 rules and replaced), and the
bound is loose since it ignores the type filter. The new names per stage add up exactly to the grade counts of the 2,594 stage rows, less 129 that left the set (28 grade C and 5 grade B chance hits replaced, 96 grade B rows upgraded to A by a P11 rule with the same path); the 5,520 level-rule rows have no chance-hit bound: they come from rules read in the level data, not from guessed candidates. The 1,134 P11 rows (summed bound 0.19) are entry-targeted or database-driven rules, listed in `docs/03`. The file `ssark/names.tsv` carries the 8,933 rows that are not grade C.

The stage that scales is the **format string**: the exe holds strings such as `vehicles/bodies/%s/surfacedamage.params` or `ui/ingame/carunlock/%s/carunlock_%s.gfx`, and expanding them with the
vehicle, level and subtrack vocabularies and with 75,871 identifiers harvested from strings and text assets resolves the bulk of the vehicle and interface files. The other rich source is the data itself:
the stage "data paths x `.model`" alone adds **1,030** names **[obs]**, from paths found in text assets.

### 5.3 What stays anonymous
**2,520** hashes stay unresolved **[obs]** (corrected: 3,973 before the J24 rules, 4,377 before the R7 names and the W3 rules, 17,533 before the R1 rules, 24,071 before the level rules, 18,551 before the P11 rules, 17,546 before the P18 rules); what is left is small and irregular:

| Unresolved | Hashes | What the entry is |
|---|---:|---|
| powerplays | 24 / 10 | text / no magic |
| resident and seclusion | 221 / 223 / 220 / 218 / 153 / 749 / 121 | `RDHS` / `CXF` / `IRDS` / `r0108` / `SXET` / text / no magic |
| level archives | 57 / 57 / 57 / 39 / 59 / 140 / 149 | `RDHS` / `CXF` / `IRDS` / `r0108` / `SXET` / text / no magic |

> Corrected: before the J24 rules the table read powerplays 48 / 20 / 25 (`IRDS` / no magic / `r0108`, 19 text entries not listed), resident 376 / 379 / 375 / 372 / 502 / 800 / 280 and level 57 / 57 / 57 / 39 / 71 / 278 / 149.

> Corrected: before the R7 names and the W3 rules the table read powerplays 59 / 32 / 25, resident 392 / 394 / 391 / 387 / 506 / 835 / 452 and level 69 / 69 / 69 / 90 / 92 / 278 / 149.

> Corrected: before the R1 rules the table read stream 1,585 (no magic), static 3,176 (`r0108`), powerplays 2,646 / 2,601 / 1,615 and resident 786 / 787 / 784 / 780 / 554 / 835 / 452.

**[inf]** These are per-level meshes, shader instances and textures whose paths are built from artists' file names that occur neither in the executable nor in the shipped text, and a model's own
path is not stored in its payload. A **sibling rule** helps only when one member of a family is known. Since the hash is a polynomial and `hash('.stream') = 0x4c33f52e`,
`hash(path + '.stream') = hash(path) * 31^7 + 0x4c33f52e`; 4,204 of the 8,424 static models have that hash in their sibling stream archive **[obs]**, so those stream entries are paired with their model
without being named. The other 5,409 stream entries have no model under this rule **[?]**.

---

## 6. What is inside

### 6.1 By magic and by family
No field of the container types an entry. The first bytes do, and the table below counts all 37,062 non-empty entries by them **[obs]**:

| Family | `r0108` | `IRDS` | `RDHS` | `CXF` | `SXET` | `GFX` | packfile | text | no magic |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| global | 927 | 932 | 934 | 934 | 716 | 136 | 93 | 1,608 | 564 |
| powerplays | 2,646 | 2,646 | 6 | 6 | - | - | - | 668 | 2,623 |
| level | 364 | 340 | 340 | 340 | 514 | - | 102 | 847 | 739 |
| static | 8,424 | - | - | - | - | - | - | - | - |
| stream | - | - | - | - | - | - | - | - | 9,613 |
| **all** | **12,361** | **3,918** | **1,280** | **1,280** | **1,230** | **136** | **195** | **3,123** | **13,539** |

The packfile column counts the Havok 5.5 files whose 8-byte magic is `57 e0 e0 57 10 c0 c0 10` (193 are extracted as `.w57`, the sniffed count is 195, see the open questions). The executable's code contains
none of the constants `IRDS`, `RDHS`, `SXET`, `CXF\0` or the packfile magic, so its readers do not test a signature: the formats are known by position **[obs]**.

```mermaid
pie showData title Non-empty entries by content (37,062)
    "no magic (streams, binaries)" : 13539
    "r0108 models" : 12361
    "IRDS materials" : 3918
    "text" : 3123
    "RDHS shader schemas" : 1280
    "CXF shader bytecode" : 1280
    "SXET textures" : 1230
    "Havok packfiles" : 195
    "GFX (Scaleform)" : 136
```

### 6.2 The formats, in one paragraph each
All of the following are decoded from the extracted data alone and locked by their own checks; the layouts and the measurements are in [`docs/17`](../17-irds-r0108-formats.md), and chapter 4 uses them for rendering.

- **`IRDS`**, a material instance: a list of records (shader program name, vector parameters for the vertex and pixel stage, samplers with texture hash and 8 sampler states). All 3,899 extracted files parse with no
  remaining byte, 42,947 records ([`check_irds_format.py`](../../specs/checks/check_irds_format.py)).
- **`RDHS`**, the schema of a shader program: version 6, 36,987 blocks with 4,650 distinct names, four parameter groups, four sampler lists and the vertex inputs. All 1,274 parse
  ([`check_rdhs_format.py`](../../specs/checks/check_rdhs_format.py)). Each `IRDS` record names an `RDHS` block of the same archive in 42,947 of 42,947 cases
  ([`check_formats_links.py`](../../specs/checks/check_formats_links.py)).
- **`CXF`**, the bytecode of those programs: 1,271 extracted files, magic `CXF\0`, version 2, each holding `vs_3_0` and `ps_3_0` tokens and no Shader Model 2 token; every identifier is an `RDHS` block name of
  the same archive ([`check_cxf_links.py`](../../specs/checks/check_cxf_links.py)). Counting the 9 `CXF` and 6 `RDHS` files stored under other extensions there are 1,280 of each; a `CXF` is a library that stores several
  block names, and all 5,330 distinct block names are stored in the `CXF` files of their own archive, which is why every `SRDS` section of the schemas is empty ([`check_formats_open.py`](../../specs/checks/check_formats_open.py)) **[obs]**.
  Shader names and render-pass keys are CRC-32 hashes of strings (the pass keys of the models: `opaque`, `alphatest`, `shadow_opaque`, ...; `docs/17` §5.6) **[obs]**.
- **`r0108`**, a model: nodes with boxes, draws, vertex declarations and buffers, with the geometry either inside the file or in a `.bin` stream. Variant A (11,385 of 12,346 extracted files) is decoded; the 961
  files of variant B carry the same body behind a prefix that describes three extra vertex streams per buffer (position and normal, bone indices, blend weights; powerplays and resident only) **[obs]**
  ([`check_r0108_format.py`](../../specs/checks/check_r0108_format.py), about a minute; [`check_formats_open.py`](../../specs/checks/check_formats_open.py)). The 1,255 meshes that fall outside their node box are float16 rounding
  at coordinates above 512 (1,247 of them). The `.stream` rule of §5.3 pairs static models with stream entries.
- **`SXET`**, a texture container: 1,230 containers hold **10,654 DDS headers** (DXT1 5,977, DXT4 4,015, DXT5 116, uncompressed 546), and 100 hold none **[obs]**. `tools/sxet_dds.py` does not extract the
  uncompressed ones. The level containers list two entries per streamed texture: the small one is embedded, the full-size one is a DDS in a `.bin` of the `.stream` archive (5,409 textures; the
  5,751 `.bin` files without a model header are these and 342 files of `resident`; `docs/17` §6.6) **[obs]**.
- **Settings text**: 3,123 text entries, of which **1,302** start with `!directory: /`. These are the tweak-variable files; every one of the 492,992 lines of the extracted files follows a fixed grammar
  ([`check_params_format.py`](../../specs/checks/check_params_format.py)), and chapters 6 and 13 use them. The remaining text is XML (1,618) and 103 other texts.
- **`GFX`** (136) are Scaleform movies and the 195 packfiles are Havok data ([`docs/16`](../16-havok-packfiles.md), chapter 5); neither is re-decoded here.

---

## 7. What the port must reproduce

| Requirement | Why | Source |
|---|---|---|
| Hash the path **lower-cased**, with `h*31 + c` on 32 bits, and binary-search the sorted table with an unsigned compare | this is what the original does; a case-sensitive hash would miss every mixed-case path | §4.2 |
| Read the **prefix** as the decompressed size; never trust the table in stream archives | the table repeats the stored size there | §2 |
| LZSS with a **zero-filled** ring and a write position of 4,078 | the only combination that decodes the binary entries | §3 |
| Type entries by position, not by magic | the original does not test any magic; a port may sniff for tooling only | §6.1 |
| Treat a path shared by several archives as **per-archive content** | 3,554 of 3,880 shared hashes differ in size | §1 |
| Names are not required to run | the engine hashes the path it wants; `ssark/names.tsv` is a debugging aid | §4.2, §5 |

---

## Port update (2026-10-18): what the port decoded in these archives

The chapter's inventory has been used since by the Rust asset crates (`ss-assets`, `ss-materials`, `ss-level`, `ss-audio-formats`; docs/23, 33, 34, 28). What they added about the data:

- **Names.** The figure of §5.1 is 24,145 of 26,665 (90.5 %). Task J24 (`docs/03` section J24, `check_names_j24.py`) added 1,453 names (1,424 grade A, 29 grade B) by sibling extensions, the car-body families, level camera and parameter files and the tokens of the extracted text files, and left 2,520 anonymous; before it the figure was 22,692 (85.1 %). Two earlier rounds had moved it from 22,288 (83.6 %). Task R7 (`docs/03` addendum, `check_tonic.py`) resolved 211 hashes, all resident and all grade A, in `analysis/ark-names-r7.tsv`: the 60 `.tonic` / `.tonic2` engine banks and the 118 FMOD projects of `resident.ark` (six of the 211 replaced an older name): 22,493 with 4,172 anonymous. Task W3 (`docs/03` section W3, `check_names_w3.py`) added 199 names by digit and sibling variants and a decoy-controlled vocabulary sweep (`physicsdebris/*.model`, the PhysicsInstances packages, `sectors/<level>.{fxc,shaderinst,shaders,textures}`): 3,973 anonymous **[obs]**. The rule it adds: audio banks are addressed as `audio/release/<dir>/<project>.fev`, which answers the audio bullet of "What is not known yet" below.
- **The `.sav` file** (`docs/49`). The player's save is a tagged tree behind a position-keyed xor (`byte ^ (i & 0xff) ^ KEY[i & 3]`, `KEY = 2a 91 24 4c`, recovered by known plaintext from `config_ss.cfg`). On the 57,536-byte sample **[obs]** 232 begin and 232 end markers close exactly at the end of the file, all 145 node names resolve from their CRC-32 (table at `0xbc53d8`, seed `ffffffff`, no final xor; not the path hash), and 1,072 typed fields decode; the only opaque bytes are the 45,180-byte controls table.
- **The HUD pixels** (`docs/43`). `ui/hud/textures/hud.textures` is a doubled bank (116 stub entries and 116 real-size entries; entries *j* and *j*+116 share a hash) and the images sit in the resident entry named like the bank with `.streamtex` in place of `.textures` (2,939,856 bytes: `u32 size | DDS`, repeated, 116 images) **[obs]**. It had been in the extraction as one of the 87 resident DDS `.bin` files.
- **Anonymous `.bin` entries that are particle data** (`docs/48`). One vehicle file in `resident.ark` (29 classes of 896-byte records) and 70 standard files spread over the 11 level archives (736-byte records) hold 2,606 records in all; the class layout (161 fields with offsets, slider ranges and enums) comes from the executable's own visitors, and 316,486 values fall inside their declared ranges **[obs]**.
- **Materials are not keyed by hash** (`docs/33`). The IRDS and material keys are export-time identifiers, not path hashes; 317,389 of 317,767 (pass, material) entries resolve on the 12,361 models, through 37,815 CXF shader blocks **[obs]**.
- **The AI track.** The `.lip` lane geometry is decoded (`docs/34` section 5, task R4): 4,084 links and 3,954 node positions across 18 tracks, each track paired with one of the text dumps stored in the same archives; all 4,084 link boxes contain both end nodes **[obs]**.
- **Power plays.** The 19 `.hkpps` packfiles hold in all 2,742 animated systems, 2,721 clips and 2,570 keyframed bodies (`docs/46`, chapter 7 update).

Counts that did not move: 42 archives, 26,665 distinct hashes, the 37,062 non-empty entries of §6.1.

## What is not known yet
- **[?]** The paths of **2,520** entries: resident props and particle packages, resident texture sets, settings text entries, empty camera placeholders, level backdrop and debris packages (`docs/03`, section "What stays anonymous"). A vocabulary of the artists' file names is missing for them.
- **[?]** Whether shaders and textures are addressed through a path hash with a prefix other than the plain path (the hit rate of `.shaderinst`, `.shaders`, `.fxc` and `.textures` candidates is 3 to 11 against thousands
  of entries), and how the 5,409 stream entries without a model under the `.stream` rule are named.
- **[?]** Whether the second table of `0x5710c0` (searched by string) holds override names or something else, and who fills it.
- **[?]** Which part of a prefixed name (`data|...`, `installData|...`) is hashed and how `\` is handled (§4.2).
- **[?]** Why the studio chose LZSS although zlib is linked (§3). [Chapter 14](14-middleware.md) §5 refines the premise: that zlib sits inside Quazal and is entered only from the network compression path, so it was never available to the archive loader as a game service **[obs]**; the reason for LZSS stays unknown.
- **[?]** Why the sniffed counts (12,361 `r0108`, 3,918 `IRDS`, 1,280 `RDHS`, 1,280 `CXF`, 195 packfiles) exceed the extracted-file counts of `docs/17` and `docs/16` (12,346, 3,899, 1,274, 1,271, 193). The
  extraction predates the latest names and counts files by extension, so renamed files may account for the gap; this is not reconciled.
- ~~**[?]** Audio: no `.fev` or `.fsb` candidate from 272,583 FMOD identifiers gave a hit~~ — answered by the R7 round (port update above): the banks are `audio/release/<dir>/<project>.fev`, a directory the identifiers did not carry.
- **[?]** Whether two different paths collide inside one archive family: the bound (0.083 expected pairs) is small but no measurement can exclude it without the paths.

## Checks that lock this chapter
[`specs/checks/check_chapter2.py`](../../specs/checks/check_chapter2.py): the inventory and the family table; header skeleton, table order, absence of repeated hashes; entry kinds and byte totals; the 26,665 distinct
hashes, shared hashes and their sizes; the independent LZSS decode of three archives, the ring-fill trap, the decoder constants in `0x5747c0`; the hash functions `0x571080`, `0x5312f0`, `0x5710c0` and the loader
classes; the 22,692 recovered paths, their grades, stages and families, the unresolved table; the `.stream` rule; the magic table, text kinds and DDS counts. Related: `check_ark_header.py`,
`check_ark_decode.py`, `check_ark_hash.py`, `check_names.py`, `check_names_p11.py`, `check_irds_format.py`, `check_rdhs_format.py`, `check_r0108_format.py`, `check_formats_links.py`, `check_cxf_links.py`, `check_params_format.py`.

## Mistakes related to this chapter
See `docs/mistakes.md` and the entries proposed in this chapter's report: a count of 15,199 hashes that no table reproduces (corrected to 26,665); an initial-ring-fill assumption borrowed from classic Okumura code (`0x20`
instead of `0x00`); a stream archive read through its table sizes (the prefix is authoritative); the statement that the exe "probably" lower-cases paths, which stayed an inference until `0x5312f0` was read;
a byte-string regular expression containing `\x7c`, which the regex engine reads as an alternation, that first made the DDS count 300 times too large.
