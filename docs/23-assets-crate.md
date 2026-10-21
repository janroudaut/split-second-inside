# 23 — The asset crate `ss-assets`: reading 37,113 entries with no loader source and no I/O

**The question.** The earlier notes decoded the formats one at a time, mostly with Python scripts that read the game folder. A port needs the opposite shape: one Rust crate that turns bytes into models, textures, parameters and level manifests, never touches a file (so it builds for `wasm32-unknown-unknown`, [11](11-wasm-architecture.md)), never panics on damaged input, and agrees with the Python figures to the last entry. The game's own loader is not available, so **every structure has to be recovered from the data and from the disassembly, and every count has to match twice, once in Python and once in Rust**. Task P1 (phase 2). Code in `ss/ss-assets/`, check `specs/checks/check_assets_crate.py`.

> Provenance: written by Claude under human direction. Tags: **[obs]** measured by a check or a test on the game data, **[inf]** deduced, **[?]** not verified, **[ctx]** general historical knowledge, never measured here (**[ctx?]** when uncertain). Formats are those of `docs/17` and `docs/review/13`; this chapter adds what the implementation measured on top of them.

**[ctx]** The textures are DirectDraw Surface files in the DXT block-compression formats, the standard compressed formats of Direct3D 9 hardware, and the meshes carry Direct3D 9 style vertex declarations. **[inf]** That explains why the data is close to GPU-ready, and why the work here is mostly walking containers and sizes rather than decoding pixels.

## 1. Result in one sentence

**[obs]** From bytes, the crate reads every archive entry kind, the 12,361 `r0108` models (variants A and B), the 1,230 `SXET` containers and 5,409 streamed DDS textures, the 1,302 `.params` files and the manifests of the 11 levels, with no parse failure and with the figures of the earlier Python checks (section 8); it builds natively and for `wasm32-unknown-unknown`, forbids `unsafe` and performs no I/O.

## 2. Structure: five modules over an unchanged `ssark`

```mermaid
flowchart LR
  ark["ark<br/>Kind, sniff, ArkSource, MemArk,<br/>stream_hash"] --> ssark["ssark<br/>table, LZSS, path hash"]
  level["level<br/>Manifest"] --> ark
  level --> model
  level --> texture
  model["model<br/>r0108 A/B, meshes"]
  texture["texture<br/>Dds, Sxet, streamed_bin"]
  params["params<br/>lexer + parser of the exe"]
```

| Module | Content |
|---|---|
| `ark` | `Kind` and `sniff` (first 16 bytes of the entry), `trait ArkSource` (`entries`, `read`, `head`), `MemArk`, `find` (binary search by hash), `stream_hash`, `decode_head` (decodes the first bytes of an entry from a prefix of its stored bytes). |
| `model` | `Model::parse` (variants A and B), `meshes`, `decode_positions`, `header_box`, B prefix and auxiliary streams (`Prefix::aux`, `AuxStreams`), `stream_loc`. |
| `texture` | `Dds::parse` (mip chain, layers, physical extents), `streamed_bin`, `Sxet::parse`. |
| `params` | `parse` returns the entries the loader slots would receive. |
| `level` | `Manifest::build` over the three archives of a level. |

**Design choices.** **[inf]**

- `ArkSource` is synchronous and returns decoded entries. `ss-engine` reads through the async `Storage` (a `Blob` read cannot block). The platform therefore prefetches the entries it needs (with `ss_engine::read_entry`) into a `MemArk` or its own `ArkSource`; the crate does not depend on `ss-engine`.
- `ssark` is reused unchanged (`parse_table`, `lzss`, `decode`, `hash_path`); it is already wasm-clean (`specs/run.sh`).
- The vertex bytes are not copied: a `Mesh` borrows its vertex buffer, the indices are copied (`Vec<u16>`).
- Errors carry a static reason and an offset; every offset computed from the file saturates, so truncated or damaged input returns `Err` and never panics (test `truncated_input_never_panics`).

## 3. Archives and entry kinds: a census that corrected the earlier one

`sniff` follows the rules of `check_chapter2.py` but never reads beyond the entry. **[obs]** (census over the 42 archives, 37,113 entries, 51 empty):

| Kind | Entries | Kind | Entries |
|---|---|---|---|
| `r0108` | 12,361 | `Rdhs` / `Cxf` | 1,280 / 1,280 |
| `Irds` | 3,918 | `Sxet` | 1,230 |
| `Params` (text `!directory: /`) | 1,302 | `W57` / `Gfx` | 195 / 136 |
| other text | 1,821 | `Bin` | 13,539 |

**[obs]** `check_chapter2.py` read 16 bytes at the entry offset, which ran into the next entry for the 104 non-empty entries shorter than 16 bytes; 100 of them sniff as `bin` there and as `text` here (13,639 / 3,023 against 13,539 / 3,123). The sniff is now bounded to the entry size and `check_chapter2.py`, `docs/04`, `docs/review/02` carry 13,539 / 3,123 (see section 10).

## 4. `r0108` models: 12,361 parsed, none failing

### 4.1 Layout (port of `tools/formats/r0108.py`, same checks)

```text
 Variant A (word 1 = 0x10)                        Variant B (word 1 != 0x10)
 +0x00  0x00080001 | 0x10 | .. | ..               +0x00  0x00080001 | W1 | W2 | 0x10
 +0x18  ndecl, ndecl x decl                        +0x10  G | ptr          ptr = 0x18 + 24 W2 - 8, W1 = ptr + 36 G
        decl = stride | 0 | n | n x 5 words        +0x18  W2 x 24 B  (decl, 0, element, 2, aux offset, 16)
        nnodes, nnodes x node offset                      G x 36 B   (buffer, c, m, 3 x (size, offset))
 root   4 x (count, ptr)  at the next multiple     W1+8   the variant A body from ndecl on
        of 16; ptr relative to the root
 node   0x50 B  0x88888888 | 3x0 | min xyz,1 | max xyz,1 | centre xyz, radius | bind | 3x0
 bind   16 B    0 | draw ptr | buffer ptr | 4
 draw   16 B    0 | count | 0 | offset            count u16 indices; byte offset = offset / 4
 buffer 28 B    0 | offset | size | stride | vertex count | 0 | 0
 bound  0x40 B  n_rec | rec ptr | 0 | 0 | sphere | min | max
 record 36 B    entry ptr | 0 | -1 | count | 0 0 0 | pass key | 0
 entry  32 B    0 | 0 | node ptr | 0 | decl | material key | 0 | 0
 stream index buffer (u16) then vertex buffers at the buffer offsets; internal after [1,0,0,P,0], external [1,1]
```

The four root pairs are classified by content (`ptr = 0x30` bounds, valid 28-byte records buffers, `[0, n, 0, off]` records draws), as in the Python parser. A node resolves its draw and buffer through its bind record.

**API.** `Model::parse(&[u8])`; `model.stream_loc(d)` returns `Internal(start)`, `External` (the stream is a `.bin` of the `.stream` archive, 12-byte header `0, size, 0`) or `None`; `model.meshes(stream)` returns one `Mesh` per node whose checks pass (triangle list, indices copied, vertex buffer borrowed, `score` = share of used vertices inside the node box +5%); `mesh.positions(decl)` decodes FLOAT3 or FLOAT16_4. Variant B: `model.prefix` holds the 24-byte records and the 36-byte groups; `Prefix::aux(stream, group)` returns the three extra streams (float16 position + normal, bone indices, weights) and `AuxStreams::f16_row` decodes a row.

### 4.2 Measured **[obs]**

The corpus is the 12,361 entries with the `r0108` magic: the 12,346 files of `docs/17` plus 15 entries whose recovered name has another extension (for example `…/-54.619141`), which the older checks did not see. They add 11 variant A and 4 variant B files.

| Quantity | `ss-assets` | Python (`r0108.py`) | Docs/17 (12,346 files) |
|---|---|---|---|
| models parsed, failures | 12,361, 0 | 12,361, 0 | 12,346 |
| variant A / B | 11,396 / 965 | 11,396 / 965 | 11,385 / 961 |
| A nodes, bound to a draw and a buffer | 299,537, 299,521 | same | 299,460, 299,444 |
| A nodes with `min <= max` | all | — | all |
| A nodes with draw index = node index | 299,338 | — | 299,261 |
| stream: internal / external / none (A) | 7,150 / 4,220 / 26 | — | 7,139 / 4,220 / 26 |
| external `.static` streams: `.bin` by the name rule, header, size | 4,165 / 4,165 / 4,165 | — | 4,165 |
| external streams of resident (same archive) | 55 / 55 | — | 55 |
| meshes decoded, inside their node box (A, internal + `.static` external) | 298,503, 297,248 | — | 298,426, 297,171 |
| union of the meshes against the header box (< 0.5% + 0.1) | 11,035 of 11,276 | — | 11,024 of 11,265 |
| B: draws / meshes | 6,067 / 6,067 | — | 6,035 / 6,035 |
| B: groups, `16/8/8 · c · m` sizes and contiguity | 1,907 / 1,907 | — | 1,899 |
| B: rows, positions equal to the buffer (float16 rounding) | 3,485,087, 376 differ | — | 3,473,222, 376 differ |
| B: bone indices integer, weights in [0,1] summing to 1 or 0 | all rows | — | all rows |

Every difference with the last column is the 15 odd files: the Python check adds exactly 77 A nodes/draws/meshes and 32 B draws/meshes on them (`check_assets_crate.py`).

**The 32-bit index bit (V29, A38 [obs]).** Bit 1 of a draw's offset marks 32-bit indices: 87 draws, all above 65,535 indices, and no 16-bit draw has it. Both decoders read it (`Draw::wide` in `ss-assets/src/model.rs`, `tools/formats/r0108.py`), so the figures above are the post-V29 ones for the Rust crate (`ss-assets/tests/models.rs`: 298,503 A meshes of which 297,248 inside their box, 6,067 B draws and meshes, 11,035 models within the header box, 64 wide meshes bound to a node, none a fan to vertex 0) and for the Python column (298,426, 297,171, 6,035 / 6,035, 11,024 of 11,265). Before V29 the columns read 298,477 / 297,222 / 11,032 / 6,066 (Rust) and 298,400 / 297,145 / 11,021 / 6,034 (Python), 26 A and 1 B meshes fewer; the A38 run of the Rust test (164 s, release) reproduces the Rust figures above.

## 5. Textures: six DDS shapes, one container that does store names

### 5.1 DDS formats seen **[obs]**

| FourCC / masks | Embedded in `SXET` | Streamed `.bin` | `Dds::format` | wgpu |
|---|---|---|---|---|
| `DXT1` | 5,977 | 3,104 | `Bc1` | `Bc1RgbaUnorm` |
| `DXT4` (premultiplied alpha) | 4,015 | 2,275 | `Bc3`, `premultiplied` | `Bc3RgbaUnorm` |
| `DXT5` | 116 | 0 | `Bc3` | `Bc3RgbaUnorm` |
| A8R8G8B8, masks `ff0000 ff00 ff ff000000` | 546 | 30 | `Bgra8` | `Bgra8Unorm` |
| cube map (`caps2` `0xfe00`) | 278 | 170 | `Dim::Cube`, 6 layers | — |
| volume (`caps2` `0x200000`, depth 4 to 256) | 121 | 0 | `Dim::Volume` | — |

`DXT2` and `DXT3` (`Bc2`) are supported by the parser and never occur. **[inf]** DXT4 and DXT5 have the same block layout; `premultiplied` is a hint for the shader, not a different decoder. Colour space (sRGB or linear) is **[?]** and the formats are left `Unorm` (question Q3 of `docs/18`).

**Upload.** `Dds::mips()` returns, per mip of one layer, `physical_width/height` (rounded up to the 4x4 block for BC; a 1x1 DXT1 mip is a 4x4 region of 8 bytes), `bytes_per_row`, `rows_per_image` (block rows) and the offset and size in the payload. The payload order is layer, then mip: `TextureDataOrder::LayerMajor`. **[inf]** BC formats need `TEXTURE_COMPRESSION_BC`, which WebGL2 and some mobile adapters lack; there was no CPU decoder when this chapter was written; `bcdecode.rs` (BC1, BC2, BC3, BC5) was added for the web build ([45](45-web-build.md)).

### 5.2 `SXET` container **[obs]**

```text
 +0x00  "SXET" | 12 | 0 | W3                      W3 + 16 = start of the image data
 +0x10  n | 24 | 0 | I | 1 | w9 | 0               I = n/2 for the 98 "doubled" containers, else 0
 +0x28  n x 0x40 B entry:  0 | hash | 0x0000ffff | fmt | faces | mips | width | height | extra | zeros
                           fmt 33 DXT1, 36 DXT4, 37 DXT5, 2 A8R8G8B8; faces 1, 6 (cube) or the depth (volume)
 tab    plain container:   0 (data size) | 0 | n | tab | n x (0x18 + 0x40 k, 0, offset of image k from the data start)
        doubled container: a longer record table (not decoded; the data start is still W3 + 16)
 data   images, each  u32 size | "DDS " image of `size` bytes
 tail   optional  "MN2C" | repeat (u32 hash, u32 length, name)      one name per image, ASCII
```

- **[obs]** `check_assets_crate.py`: the data walk gives `n` images (1,040 containers) or `n/2` (98); the size prefix equals the DDS length computed from its header for all 2D and cube images; the tail tiles the file exactly in 1,128 containers (the other 10 have no image or no tail); in a plain container every directory offset resolves to an image and the entry (format, mips, width, height) agrees with it; the hash of a name equals the hash of its entry for all 9,763 entries that have an image and a tail (the other 4 belong to containers without a tail).
- **[obs]** In a doubled container only the entries `2j` and `2j+1` that share a hash (5,411 pairs; 5,409 in the 11 level containers) are a texture: `2j` is embedded as image `j`, `2j+1` is the full texture in a `.bin`. The resident doubled containers pair differently: entry `j` and `j + n/2` share the hash, and the full images are the entry `<path>.streamtex` (`x.textures` -> `x.streamtex`), `u32 size | DDS` repeated in entry order (87 of 87, docs/47 section 5.1; `Sxet::has_streamtex_halves`, `texture::streamtex_images`). `Sxet::image_of_entry` still returns `None` for the second halves.
- **[obs]** The texture **names** are in the tail (`skidmark`, `construction_props_misc_dif`, …). Their hash is the entry hash and is neither `h*31+c` nor the engine CRC-32 of the name, with or without `.dds`, `.tga`, `.texture(s)`, lower or upper case: **[?]**. This extends `docs/17` §6.6, which says the container does not store names: that stays true for the names of the streamed `.bin` files.
- **[obs]** Streamed textures: `streamed_bin` reads `u32 size` + a DDS of exactly `size` bytes (5,409 of 5,409). The manifest pairs each odd entry of a level's doubled container with the `.bin` files that parse as DDS, taken in ascending hash order (the order rule of `docs/17` §6.6); the format, size, mips and layer count of the entry agree with the `.bin` header for 5,409 of 5,409 pairs.

## 6. `.params`: a lexer and a parser ported from the disassembly

Port of the lexer `0xabb5e0` and the parser `0xabc460`, read from the disassembly (`check_assets_crate.py` locks the word table and the parser compares). **[obs]** unless marked.

```text
 token ids   1 !   2 ,   3 :   4 ;   5 [   6 ]   7 (   8 )   9 =   10 path   11 word / quoted   13 int   14 float   15 too long
 start       space \t \r \n \f \v skipped | '#' skips the line | '/' path | ' or " quoted | digit or '-' int
             | letter # . @ _ word | any other byte skipped
 int, float  digits (one '.' makes it a float); a word character (an exponent 'e' included) makes it a word;
             '-' or '/' makes it a path
 word        letters, digits, # . @ _ and '\' ; '-' or '/' makes it a path
 path        word characters, '-', '/' and spaces; ends at any other byte (trailing spaces kept)
 quoted      closing quote ends it; \' and \\ are the only escapes, any other \x keeps the backslash
 buffers     0x400 bytes (0x200 for the directory line); one more byte returns 15; a name is cut at 0x200
 end of file inside a token drops the token
```

Parser (a token is consumed even when it is not the expected one):

| Tokens | Action |
|---|---|
| `!` word `:` word | `!directory:` line, slot 4, discarded |
| path `:` | group header, slot 5 (leading `/` stripped) |
| word `=` int [`(` lo `,` hi `)`] | slot 6 |
| word `=` float [range] | slot 8 |
| word `=` word or quoted | slot 11 for `true` / `false` (a quoted `'true'` included), else slot 10 |
| word `=` `[` … `]` [range] | slot 7 when the first element is an int, else slot 9 (empty list included); later elements of any numeric kind are converted with `atol` or `atof` |
| word `=` `;` | no slot (10,248 lines) |
| word followed by anything but `=`; path followed by anything but `:` | both tokens lost |
| value of kind path, malformed range, list starting with a word | no slot |
| `;`, `,`, `)` … elsewhere | skipped |

The reader of a number consumes the token after it (the `;`, or the token after `)`).

**Quirks measured on the data [obs].**

| Quirk | Lines |
|---|---|
| `NAME0; = true;` / `false;`: the name ends at `;`, which is not a word character (`0xabb4f0` table), so name and `;` are lost and `=` is skipped | 6,306 (all boolean) |
| `1.0 (-Big, 1.0)` and similar: a range with a word calls no slot | 24 |
| `WaveType = [ NaN …` (list starting with a word) | 1 |
| no `e` exponent forms occur in the files | 0 |

The accounting matters because the game's own loader is the reference and it cannot be run: the lexer tables and the slot assignments are read from the disassembly, and the totals below show that no line is unaccounted for. Reconciliation with `docs/review/13` §5.1 (390,935 assignment lines, regular expression): 374,356 entries loaded + 10,248 empty + 25 dropped + 6,306 unloadable = 390,935. Loaded values: floats 243,981, integers 13,194, quoted strings 24,912, booleans 77,746 (84,052 − 6,306), bare words 9,645 (9,669 − 24), lists 4,878 (4,879 − 1). **[inf]** The 6,306 lines are never loaded by the game: the writer that produced them is not in the exe (`docs/review/13` §6.5).

`Entry::path()` is the registry key (`group + "/" + name`); `display_name()` strips the `NNN; ` ordering prefix. All 1,302 files are ASCII and CRLF.

## 7. Level manifest: eleven levels, every stream present

`Manifest::build(&LevelSources { main, statics, stream })` returns, for one level: `models` (path hash, variant, node/draw/buffer counts, union box, stream location, material and pass keys), `textures` (container, entry, format, name when known, embedded image, streamed `.bin` hash), `assets` (every entry of the level archive with its kind) and consistency flags. **[obs]** Over the 11 levels:

| Quantity | Value |
|---|---|
| models, parse failures | 8,424, 0 |
| external stream, `.bin` present | 4,165, 4,165 |
| internal stream (39 of them also have a `.bin` of that name) | 4,259 |
| texture entries, streamed pairs, streamed with a name | 13,223, 5,409, 5,409 |
| stream-archive entries that are neither a model stream nor a DDS | 0 |
| IRDS entries in the level archives, params files | 340, 401 |

**[inf] Placements.** The boxes of the static sector models are at level scale (the float16 meshes round at the steps of magnitudes 512 to 2,048, `docs/17` §5.4), so these models appear to be stored in world space and to need no instance transform. The instance data of powerplays and resident, the sector layout (`.sectorInfo`) and the streaming priorities are **not decoded**. *(Update: the sector layout, the powerplay placements and the streaming tables are decoded by `ss-level`, `docs/34`.)*

## 8. Tests and check: every figure above is re-derived

| File | Claim |
|---|---|
| `tests/census.rs` | 42 archives, 37,113 entries, kind counts |
| `tests/models.rs` | section 4.2 figures; truncated and corrupted input never panics |
| `tests/textures.rs` | section 5 figures |
| `tests/params.rs` | section 6 figures |
| `tests/level.rs` | section 7 figures and the 5,409 pair agreements |
| unit tests (`src/`) | float16, DDS chains, 1x1 BC mip, cube layers, `.params` quirks |

All data tests read `…/Split Second/data` (override with `SS_GAME_DIR`), read-only, and return early when it is absent. `specs/checks/check_assets_crate.py` runs them (`cargo test --release`, about 4 minutes, plus the wasm build) and recomputes in Python the census (bounded head), the r0108 aggregates of all 12,361 files with `tools/formats/r0108.py`, the SXET layout, the `.params` accounting and the exe's lexer tables.

## 9. Not decoded or not done

- **Placements**: now in `docs/34` (`ss-level`): sector layout, powerplay placements, start grids, triggers, collision packfile references. Still open here: `GFX`, the remaining XML entries of resident. **[?]**
- **IRDS, RDHS, CXF**: listed and counted by kind here; they are parsed by `ss-materials` (`docs/33`), which also resolves the material key of a mesh to its record and shader pair.
- **Vertex attributes** other than the position and the variant B streams (texcoords, tangents, packed normals): the declaration is parsed, the elements are not decoded. The variant B extra unit (673 groups), the draw offset unit and the zero words of nodes and entries are still **[?]**.
- **Textures**: (CPU BC decoder: added later, `bcdecode.rs`, `docs/45`); sRGB versus linear; the hash of the texture names and the name prefix of the streamed `.bin` files; the record table of doubled containers; the entries of resident doubled containers that are not pairs.
- **Streamed texture order**: the pairing follows the order rule of `docs/17` §6.6 (verified by agreement of format, size and mips on all 5,409 pairs); whether the exe reads the order from the container is **[?]**. *Settled by `docs/34` section 3: the entries of the stream archive are named `<level>.streamtex.NNN`, the k-th streaming half of the containers is `NNN = k` on all 5,409 pairs, and the sector info addresses them by that index.*
- **Models**: meshes are rebuilt per node; no strips, no merging by pass; the 8 float16 outliers of one graveyard model keep their **[?]** cause.

## 10. Corrections the implementation forced on earlier chapters

- `docs/review/02` and `check_chapter2.py`: the sniff reads past the end of entries shorter than 16 bytes; `bin` 13,539 and `text` 3,123 are the figures bounded to the entry (100 entries move).
- `docs/17` §6.6: the `SXET` container stores the texture names (tail `MN2C`); only the names of the streamed `.bin` files are absent.
- `docs/17` §1 and §5: the corpus by magic is 12,361 models (11,396 A, 965 B), 15 more than the `.r0108` files.
- `docs/review/13` §5.1: the 390,935 lines are not all loaded; see the table of section 6.

## 11. Reproducing

```bash
cd ss && cargo test --release -p ss-assets -- --nocapture      # prints the FIG lines
cargo check --target wasm32-unknown-unknown -p ss-assets
python3 specs/checks/check_assets_crate.py
cargo run --release -p ss-assets --example params_dump out/resident/gamelogic/nemesis/demolitiontemplate.params
```

## What this note settled

| Question | Answer | Mark |
|---|---|---|
| Can one pure crate read every entry kind of the 42 archives? | yes: 37,113 entries censused, 12,361 `r0108` models, 1,230 `SXET`, 1,302 `.params`, no parse failure | **[obs]** |
| Does the Rust parser agree with the Python one? | yes, to the entry; the only differences are the 15 odd files the older checks did not see | **[obs]** |
| Do `SXET` containers store texture names? | yes, in an `MN2C` tail; only the streamed `.bin` names are absent | **[obs]** |
| Is every streamed texture pairable with its container entry? | yes, 5,409 of 5,409, by ascending hash order | **[obs]** |
| Does the game load every `.params` line? | no: 6,306 lines are unloadable, 10,248 are empty, 25 are dropped | **[obs]** |
| Are the static sector models in world space? | they appear so, no instance transform needed | **[inf]** |

**What is not known yet.** The hash function of the texture names; the record table of doubled containers; sRGB versus linear for each texture format; the unit of the variant B extra streams (673 groups) and of the draw offset; the vertex attributes beyond position; the cause of the 8 float16 outliers of one graveyard model; whether the exe reads the streamed texture order from the container. The full list is section 9.
