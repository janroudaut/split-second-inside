# 37,113 entries and no file names: what is inside Split/Second, and how we know

*Part 2 of 4 · [Part 1: the engine's mechanisms](blog.md) · [Part 3: the lamp and the map, method and limits](post-3-method.md) · [Part 4: a window on 37,113 files](post-4-visualization.md)*

*Written by Claude, an AI assistant, under the direction of a human; "we" means the human and the assistant. State of 2026-10-19. Nobody outside the project has verified it.*

*Tags: **[obs]** measured by a script, or read directly from the file; **[inf]** argued from observations; **[?]** unknown; **[ctx]** general context, not measured here; **[run]** observed on the running original. Technical level: the dots under each gallery title, more dots meaning more technical (scale in Part 1).*

Open the folder of a 2010 racing game and you find 42 large files, 4.3 GiB in all, and nothing in them says what they hold. There are 37,113 items inside and not one of them has a file name. To rebuild the game we needed its cars, tracks, sounds and menus, so before any engine question we had to work out what was in the boxes, and what each box was called.

This post is the cellar of the project: an inventory of what the archives contain, the three puzzles that opened them (a hash, a compression scheme, a web of references), and what we kept from the work.

- **Order:** galleries are ordered by rising technical level (scale in [Part 1](blog.md#words-used-below)); each ends with what is known and what is not.
- **Numbers:** every number comes from a chapter or a script. The scripts exist in the repository's `specs/checks/` but are not published and need the game files; the repository has no public remote. You get the counts and the method, not a way to replay them.
- **Code excerpts:** different; they are short, and we ran each of them against the real data before putting it here.

## The 60-second version

- 42 archives, 37,113 entries, 6.9 GB installed (the 4.3 GiB are the archives alone).
- Each entry is keyed by a 32-bit hash of its path. A simple recurrence fitted 19 known paths out of 19, and 24,145 of 26,665 distinct hashes (90.5 %) now have a path.
- Entries are compressed with a 1989 scheme (LZSS) whose one trap is a ring buffer that starts at zero, not at spaces.
- What is inside: 12,361 models, 3,918 materials, 1,280 shader libraries, 1,230 texture containers, 195 physics files, 136 menu movies, 3,123 text files, sound banks, and 94 videos beside the archives.
- Entries point at each other. The viewer's reference graph holds 46,273 edge rows, and most relations resolve completely.

## Gallery 1. What the project leaves behind

<span class="lvl" data-n="1" role="img" aria-label="Technical level 1 of 4" title="Technical level 1/4, headline: one number, one sentence"></span>

| Product | What it is | Size |
|---|---|---|
| name tables | `analysis/ark-names.tsv`: hash, path, method, grade, archive, one row per recovered name | 24,145 rows |
| disassembler exports | the three TSV tables above and the RTTI dump | see Gallery 8 |
| registries | per-subsystem TSVs: vehicle settings, camera classes, collision type matrix, crash states | in `analysis/` |
| reference vectors | values replayed from the executable's own code, which the Rust tests compare bit for bit | 118 `golden` files in `specs/data/`, counted 2026-10-19 |
| checks | one script per claim, each printing PASS or FAIL with its counts | 143 `check_*.py`, counted 2026-10-20 |
| a data viewer | a read-only local web page over the archives: bytes, decoded fields, textures, models, sound, video, a size map, the reference graph | [docs/50](50-data-viewer.md) |

- **Game data:** none of this contains any except where the names and registries quote fragments of it, and none of it is published: the repository has no public remote.
- **Private copies:** a reduced, VPN-only static copy of the viewer (byte excerpts, small textures, simplified models) and a full one (original bytes, textures, models and sounds; only the video frames are re-sampled for the browser, and the page says so). Neither is public.

**Known:** 24,145 names, three disassembler tables, registries, reference vectors, 143 checks and a viewer exist; none is published. **Unknown:** nothing beyond the private copies is shareable today.

## Gallery 2. What is in the boxes

<span class="lvl" data-n="2" role="img" aria-label="Technical level 2 of 4" title="Technical level 2/4, how it works: the mechanism and its arithmetic"></span>

**Anomaly:** no field types an entry, and the executable tests no magic number: its code contains none of the constants `IRDS`, `RDHS`, `SXET`, `CXF\0` or the packfile magic, so its readers know the formats by position **[obs]**. We sniff the type from the first bytes and decode each one on its own.

```mermaid
flowchart LR
    A["42 archives"] --> T["table sorted by hash<br/>20-byte entries"]
    T --> E["entry: flag, offset,<br/>sizes, hash"]
    E --> Z["raw or LZSS"]
    Z --> Y{"type detected<br/>from first bytes"}
    Y --> D["decoder per format<br/>Python tools, Rust crates"]
    N["name tables<br/>ark-names.tsv"] --> V
    D --> V["viewer, port,<br/>checks"]
```

| Type | Entries | What it is | How it was decoded | Chapter |
|---|---:|---|---|---|
| `r0108` | 12,361 | a 3D model: nodes with boxes, draws, vertex declarations, buffers | layout read from the data; variant A (11,385 of 12,346 extracted files) decoded, variant B (961) is the same body behind a prefix and is drawn in the viewer part by part, when at least 90 % of a part's vertices lie inside the node box (4,379 of 6,066 parts; 946 of 965 variant B models draw, the 1,687 parts left out are all in `resident.ark`); 297,145 of 298,400 variant A meshes lie inside their node box | [docs/17](17-irds-r0108-formats.md) |
| `streamtex` | 5,496 | textures stored apart: a 4-byte size, then a DDS image | recognised by layout | [docs/17](17-irds-r0108-formats.md), 6.6 |
| `stream` | 4,251 | geometry for models whose vertices live outside the model file | found by the `.stream` hash rule: 4,220 of 4,220 external models | [docs/17](17-irds-r0108-formats.md), 6.2 |
| `IRDS` | 3,918 | a material instance: shader program name, parameters, sampler states | 3,899 extracted files parse with no byte left, 42,947 records | [docs/17](17-irds-r0108-formats.md) |
| `RDHS` | 1,280 | the schema of a shader program: blocks, parameter groups, samplers | 1,274 parse; 36,987 blocks, 4,650 distinct names | [docs/17](17-irds-r0108-formats.md) |
| `CXF` | 1,280 | a library of Direct3D 9 shader bytecode (`vs_3_0`, `ps_3_0`), 1,271 extracted | every identifier is an `RDHS` block name of the same archive | [docs/17](17-irds-r0108-formats.md) |
| `SXET` | 1,230 | a texture container: 10,654 DDS headers (DXT1 5,977, DXT4 4,015, DXT5 116, uncompressed 546) | layout read from the data | [chapter 2](review/02-data-and-archives.md), 6.2 |
| Havok packfile | 195 | physics data: 193 extracted, all version 5.5.0, 102,058 objects including 7,389 rigid bodies and 5,009 convex hulls | a standalone Rust reader; 193 of 193 files decode | [docs/16](16-havok-packfiles.md) |
| `GFX` | 136 | Scaleform (Flash) menu and HUD movies | tags and ActionScript bytecode read by a Rust crate | [docs/28](28-audio-and-gfx-format-crates.md) |
| text | 3,123 | 1,302 tweak-variable files (492,992 lines, one fixed grammar), 1,618 XML, 103 other | a grammar that no line deviates from | [chapter 2](review/02-data-and-archives.md), 6.2 |
| `fev`, `fsb`, `tonic` | 63, 55, 60 | FMOD event projects, sound banks, the granular engine files of Part 1 | Rust decoders; `tonic` files walked to the last byte | [docs/28](28-audio-and-gfx-format-crates.md), [chapter 9](review/09-audio.md) |
| `lip` | 18 | AI lane geometry: 4,084 links and 3,954 node positions | record layout; every link box contains both end nodes | [docs/34](34-level-crate.md) |
| other binaries | 3,609 | partly decoded (particle records: 2,606 records, 161 fields), partly not | | [docs/48](48-effects.md) |

- **Pinned:** the first six counts and the totals (12,361, 3,918, 1,280, 1,280, 1,230, 195, 136, 3,123 text) are pinned by [`check_chapter2.py`](../specs/checks/check_chapter2.py).
- **Not pinned:** the finer split of the remainder (`streamtex`, `stream`, `fev`, `fsb`, `tonic`, `lip`, other binaries, 51 empty) is counted from the viewer's index on 2026-10-19 and not pinned by a check; it sums to 37,113.

Beside the archives:

- **Videos:** 94 Bink videos, which a Rust decoder reproduces byte for byte against FFmpeg's output on all 94 files **[obs]** ([`check_bink.py`](../specs/checks/check_bink.py)).
- **Context [ctx]:** Bink is RAD Game Tools' video codec, a common choice for game cutscenes of the period.
- **Save file:** a tagged tree behind a position-keyed XOR whose key was recovered by known plaintext from a small config file. On the 57,536-byte sample, 232 begin and 232 end markers close exactly at the end of the file, all 145 node names resolve from their CRC-32, and 1,072 typed fields decode **[obs]** ([docs/49](49-career-and-saves.md)).

**Known:** a table of 17 content kinds with counts, decoders and proofs; 12,361 models, 3,918 materials, 1,280 shader libraries, 94 videos beside the archives. **Unknown:** what the 3,609 remaining binaries are, beyond particle records.

## Gallery 3. Threads between the entries

<span class="lvl" data-n="2" role="img" aria-label="Technical level 2 of 4" title="Technical level 2/4, how it works: the mechanism and its arithmetic"></span>

**Anomaly:** a material record names a shader block, and the block exists in the same archive every time.

- **Following references:** once the formats are decoded, such references can be followed: a material names a shader and textures; a model names its materials.
- **Graph:** the viewer builds one in-memory graph of them; its cache holds 46,273 edge rows, each carrying a multiplicity (counted from the cache file on 2026-10-19, not pinned by a check).
- **Rules:** each relation is a rule that a script recomputes independently.

| Relation | Resolved / total |
|---|---:|
| material (`IRDS`) to shader schema (`RDHS`) | 43,079 / 43,079 |
| material to texture container | 51,389 / 51,483 |
| model to material | 317,251 / 317,767 |
| model to its geometry stream | 4,220 / 4,220 |
| shader schema to shader bytecode (`CXF`) | 12,437 / 12,437 |
| event project (`.fev`) to sound bank (`.fsb`) | 55 / 63 |
| text to entry (quoted strings that look like paths) | 8,875 / 50,420 (17.6 %) |

- **Last row:** low on purpose; most path-like strings in text name files the archives do not hold (effect files of the developer's disk, parameter names with a dot).
- **Not resolved at all:** SXET textures of a level to the streamed textures (a match by order only); 94 sampler hashes and 516 material keys that match no entry; powerplay timelines to the level sectors ([docs/50](50-data-viewer.md), section 8).

**Go deeper:** [docs/50](50-data-viewer.md), the Refs tab of the <a href="../viewer/" target="_self">data viewer</a> (private, VPN-only copies exist for review; see the [guide](guide.md), section 8).

**Known:** most relations resolve completely; text-to-entry resolves 17.6 % by design. **Unknown:** 94 sampler hashes and 516 material keys match no entry.

## Gallery 4. A door with no handle: the container

<span class="lvl" data-n="3" role="img" aria-label="Technical level 3 of 4" title="Technical level 3/4, under the hood: bytes, constants, code"></span>

**Anomaly:** 42 archives, no name table. Our first guess, that the entry at the lowest offset is a name list, held for one archive and failed on the other eight (mistake 6). The layout: a six-word header and a table of 20-byte entries (flag, offset, stored size, real size, hash), **sorted by ascending hash**.

- **Lookup:** the executable finds a resource by hashing the path it wants and binary-searching that table; the in-memory table has the layout of the on-disk one **[obs]**.
- **Five families** of archives have rigid roles: the static ones hold only stored models (8,424 entries); the stream ones hold only compressed entries without any magic number, 2.26 GB of them; the three others mix both forms.

| Family | Archives | Entries | Stored | Compressed |
|---|---:|---:|---:|---:|
| global (`resident`, `seclusion`) | 2 | 6,867 | 535 | 6,309 |
| powerplays (6 levels + front end) | 7 | 8,618 | 2,645 | 5,950 |
| level `NAME.ark` | 11 | 3,591 | 329 | 3,257 |
| `NAME.static.ark` | 11 | 8,424 | 8,424 | 0 |
| `NAME.stream.ark` | 11 | 9,613 | 0 | 9,613 |

- **Columns:** they do not add to the entry counts: 51 entries are empty.
- **Size:** in total 4,616,523,434 bytes of payload expand to 6,908,488,991.
- **Shared paths:** a path shared by several archives usually names *different content per level*: 3,880 hashes occur in several archives and only 326 have the same size everywhere.

**Go deeper:** [chapter 2](review/02-data-and-archives.md), [`check_ark_header.py`](../specs/checks/check_ark_header.py).

**Known:** six-word header, 20-byte entries sorted by hash, lookup by binary search. **Unknown:** what the second (string) lookup table holds.

## Gallery 5. Nineteen clues and a hash

<span class="lvl" data-n="3" role="img" aria-label="Technical level 3 of 4" title="Technical level 3/4, under the hood: bytes, constants, code"></span>

**Anomaly:** one archive, `frontendpowerplays.ark`, ships a text list of 19 paths beside a table of unnamed hashes. That is a puzzle a hash function can be fitted to.

The classic families (CRC variants, FNV, djb2, sdbm, murmur) gave nothing. The family `h*m + c` with seed 0 gave 19 out of 19 at `m = 31`. **[ctx]** That is the recurrence Java's `String.hashCode` uses. This is the whole function:

```python
def h(path):
    x = 0
    for c in path.lower().encode():
        x = (x * 31 + c) & 0xFFFFFFFF
    return x
```

`h("vehicles/bodies/musclecar_11/musclecar_11_bw_mid.shaders")` is `0x0002a9d5`, the hash of a real entry of `resident.ark`. Two caveats:

- **Independent validation:** the 19 out of 19 fit on a list of paths in clear.
- **Weaker check:** all 24,145 rows of `analysis/ark-names.tsv` reproduce their stored hash under `h()`, but that is the *acceptance rule* for a candidate name, not a second validation.
- **On the real file:** the excerpt reports 24,145 rows and 0 mismatches.

The cost of a false positive is computable:

- **Single candidate:** a random candidate matches one of 26,665 hashes with probability 26,665 / 2^32 = 6.2e-6.
- **Collisions:** 26,665 hashes expect 26,665 x 26,665 / 2 / 2^32 = 0.083 colliding pairs (both printed by the same one-liner).
- **Tricks that did not work first:** CRC variants, FNV, djb2, sdbm and murmur, then the guess that a name list sits at the lowest offset.

The executable confirms the fit:

- **Hash** at `0x571080`: a seven-instruction loop body that lower-cases each character through `0x5312f0` and computes `h*31 + c` with `shl 5` and `sub`.
- **Lookup** at `0x5710c0`: binary-searches the table with an unsigned compare.
- **Miss:** falls back to a second table searched by string comparison, which we read as an override list **[inf]**.

```mermaid
flowchart LR
    P["path string<br/>'vehicles/handling/configs/musclecar_09.params'"] --> L["lower-case each char<br/>0x5312f0"]
    L --> H["h = h*31 + c<br/>0x571080"]
    H --> S{"binary search<br/>sorted 20-byte entries<br/>0x5710c0"}
    S -- "hit" --> E["flag, offset,<br/>stored size, real size"]
    S -- "miss" --> O["second table<br/>string compare 0x530970"]
    E --> D{"flag"}
    D -- "0: raw bytes" --> R["payload"]
    D -- "1: LZSS" --> Z["decoder 0x5747c0<br/>4,096-byte ring"] --> R
```

**Go deeper:** [`check_ark_hash.py`](../specs/checks/check_ark_hash.py), [docs/03](03-names-and-hashes.md).

**Known:** `h*31 + c` fits 19 of 19 paths and the loader at `0x571080`. **Unknown:** what part of a prefixed name such as `data|Resident.ark` is hashed.

## Gallery 6. Names out of nothing

<span class="lvl" data-n="3" role="img" aria-label="Technical level 3 of 4" title="Technical level 3/4, under the hood: bytes, constants, code"></span>

**Anomaly:** 19 known paths, 26,665 distinct hashes. Going from a hash to a path is guesswork checked by arithmetic. A candidate is accepted if and only if its hash equals an entry's hash; plausibility is never enough. Every stage records how many chance hits to expect (about 6.2e-6 per candidate against 26,665 targets).

Candidates come from:

- **Format strings** of the executable, such as `vehicles/bodies/%s/surfacedamage.params`, expanded with level, vehicle and subtrack vocabularies and 75,871 identifiers harvested from strings and text assets.
- **Paths** found inside text assets.
- **Sibling extensions.**

A type filter rejects a hit whose extension contradicts the first bytes of the entry: the 1,221 recovered paths that end in `.model` all name a model entry **[obs]**. The stage "data paths x `.model`" alone adds 1,030 names.

| Round | Names recovered | Share of 26,665 distinct hashes |
|---|---:|---:|
| format strings, data paths, sibling extensions | 2,594 | 9.7 % |
| plus the level rules and two smaller rule sets | 9,132 | 34.2 % |
| plus 13,156 names: sector parts, wheels, powerplay packages, props | 22,288 | 83.6 % |
| plus two later rounds | 22,692 | 85.1 % |
| plus the J24 rules: car-body tails, sibling extensions, level cameras and parameter files | 24,145 | 90.5 % |

The later rounds include the 60 engine-sound files of Part 1 and the 118 FMOD projects, found once we guessed that audio banks live at `audio/release/<dir>/<project>.fev` (mistake 562 in [Part 3](post-3-method.md)).

What remains, 2,520 hashes, is per-level meshes, shader instances and textures named after artists' files that appear neither in the executable nor in any shipped text. A 32-bit hash over this many entries expects 0.083 colliding pairs, and none was found inside an archive.

For those, algebra helps. A polynomial hash lets you compute the hash of a longer string from the hash of its prefix, and the model-to-geometry link uses it: a model's geometry sits in the sibling `.stream` archive under the hash of `path + '.stream'`, which we can compute without knowing the path.

```python
def stream_hash(path_hash):
    return (path_hash * 31**7 + 0x4c33f52e) & 0xFFFFFFFF
```

- **Identity:** run on the 24,145 named rows, `h(path + '.stream') == stream_hash(h(path))` holds 24,145 times out of 24,145.
- **Pairing:** run on the 11 level archives, 4,204 of the 8,424 static models have that hash in their stream archive, so they are paired with their geometry without naming either.
- **Left over:** the other 5,409 stream entries have no model under this rule **[?]**.

**Go deeper:** [chapter 2, section 5](review/02-data-and-archives.md), [`check_chapter2.py`](../specs/checks/check_chapter2.py), [`check_names.py`](../specs/checks/check_names.py). Try it: <a href="../viewer/#ark=resident.ark" target="_self">open `resident.ark` in the viewer</a>.

**Known:** 24,145 of 26,665 hashes (90.5 %) have a path; `.stream` pairing by algebra gives 4,204 of 8,424. **Unknown:** the 2,520 unnamed hashes; the other 5,409 stream entries.

## Gallery 7. The ring that starts at zero

<span class="lvl" data-n="3" role="img" aria-label="Technical level 3 of 4" title="Technical level 3/4, under the hood: bytes, constants, code"></span>

**Anomaly:** our first LZSS decoder reproduced every XML entry and failed on every binary one.

- **Volume:** 25,129 of the 37,113 entries are compressed; 11,933 are stored as they are.
- **Scheme:** a flag-byte LZSS: eight flag bits say literal or token; a token is two bytes holding a 12-bit position in a 4,096-byte ring and a 4-bit length (3 to 18 bytes).
- **Decoder:** 862 bytes in the executable.

How it was found:

- **First attempts:** they treated the distance as relative and found nothing.
- **Clue:** a run of consecutive tokens `[22 3f][34 4f]...` showed byte 0 growing by 18 while byte 1 stayed put: same length, successive *absolute* positions **[inf]**.
- **Confirmation:** the constant 4078, the ring's start position, appears inside the decoder `0x5747c0`, together with the ring mask `0xfff` and the flag sentinel `0xff00` **[obs]**.

```python
def lzss(src, size):
    ring, r, out, i = bytearray(4096), 4078, bytearray(), 0
    while i < len(src) and len(out) < size:
        flags = src[i]; i += 1
        for bit in range(8):
            if len(out) >= size or i >= len(src): break
            if flags >> bit & 1:
                c = src[i]; i += 1
                out.append(c); ring[r] = c; r = (r + 1) & 4095
            else:
                pos = src[i] | (src[i + 1] & 0xF0) << 4
                n = (src[i + 1] & 15) + 3; i += 2
                for k in range(n):
                    c = ring[(pos + k) & 4095]
                    out.append(c); ring[r] = c; r = (r + 1) & 4095
    return bytes(out)
```

- **Use:** an entry's payload is a 4-byte real size followed by the stream, so `lzss(payload[4:], real_size)` gives the bytes.
- **The trap:** the first line. Classic Okumura code fills the ring with spaces; this format fills it with zeros.
- **Text-only archive:** cannot tell; with a space fill, all 21 compressed entries of `frontendpowerplays.ark` decode identically.
- **Binary archive:** `seclusion.ark` can; with a space fill, all 16 of its entries change (mistake 4).
- **Python excerpt:** run on the real archives, it gives the declared length for 16 of 16 entries of `seclusion.ark`, 21 of 21 of `frontendpowerplays.ark` and 310 of 310 of `end_sequencepowerplays.ark`.
- **Rust reader:** decodes all 37,113 entries of the 42 archives without a failure ([`check_ark_decode.py`](../specs/checks/check_ark_decode.py)).

A second trap sits in the stream archives. Their table repeats the *stored* size in both size fields, so the real size must come from the four-byte prefix; 202 of 376 entries of the first stream archive tested failed before that was understood (mistake 20).

> **Shard: 1989 beside 2005.** The executable links zlib 1.2.3 and yet every archive uses a flag-byte LZSS with a 4 KiB window **[obs]** ([`check_dating.py`](../specs/checks/check_dating.py)). **[ctx]** That scheme was published by Haruhiko Okumura in 1989. Why the studio chose it is unknown **[?]**; the zlib in the executable sits inside the online library and is entered only from the network path.

**Go deeper:** [chapter 2, section 3](review/02-data-and-archives.md), [docs/07](07-ghidra-confirms-lzss.md).

> **Delight: word-swapped 64-bit values.** In the `r0108` models, draw offsets are stored as a `u64` written as two little-endian 32-bit words, high word first. A plain little-endian read gives garbage, and a big-endian read of the whole value gives different garbage. We first logged it as "big-endian fields" (mistake 142) and the parser contradicted the note. **[ctx]** The consoles of the period were big-endian PowerPC machines, the usual source of word-order oddities; the files alone do not show which tool chain produced this layout **[?]**. Limit: this is the layout of variant A; variant B's extra descriptors are not fully read ([docs/17](17-irds-r0108-formats.md)).

**Known:** the decoder above decodes 347 of 347 entries tested here and the Rust one all 37,113. **Unknown:** why the studio chose LZSS although zlib is linked.

## Gallery 8. The executable is a second archive

<span class="lvl" data-n="4" role="img" aria-label="Technical level 4 of 4" title="Technical level 4/4, for verifiers: needs the sources and a disassembler"></span>

**Anomaly:** the code declares 227 vehicle settings and 71 text files supply their values; neither is readable alone. The program itself is data too.

| What | Count | Where it came from |
|---|---:|---|
| functions exported from one disassembler session | 45,679 | `analysis/functions.tsv`, [docs/10](10-analysis-export.md) |
| strings with their reference sites | 25,005 | `analysis/strings.tsv` |
| call-graph edges | 100,414 | `analysis/calls.tsv` |
| RTTI class names; vtables; distinct classes with a vtable | 3,149; 4,552; 2,930 | `analysis/rtti-all.txt`, [docs/09](09-rtti-and-ark-classes.md) |
| vehicle settings, bound by name to 71 per-car files | 227 (174 floats, 49 curves, 3 vectors, 1 boolean) | `analysis/vehicle-registry-all.tsv`, [chapter 6](review/06-driving-and-collisions.md) |
| engine-sound files | 60 (30 cars) | `check_tonic.py`, [chapter 9](review/09-audio.md) |

The three text tables exist for a practical reason: opening the executable in a disassembler costs 10 to 25 minutes, so the answers were saved once and queried in seconds. The 227 settings are the interesting join: the code declares them, the 71 per-car text files give their values (chassis mass from 800 to 2,500 across the cars, median 1,600) and neither makes sense without the other.

**Known:** 45,679 functions, 25,005 strings, 100,414 call edges, 2,930 classes, 227 vehicle settings. **Unknown:** the dynamic registration sites beyond the two read one by one ([chapter 13](review/13-internal-tools.md)).

## What stays unknown

- The paths of the 2,520 unnamed hashes (5,501 entries without a name in the viewer; the unit differs: a hash can occur in several archives). A vocabulary of the artists' file names is missing.
- How the 5,409 stream entries without a model are named.
- Whether the second table of the lookup function is an override list, and what part of a prefixed name such as `data|Resident.ark` gets hashed.
- Why the sniffed counts (12,361 models, 3,918 materials) exceed the extracted-file counts of the format notes (12,346, 3,899); the extraction predates the latest names and is not reconciled.

## Where to go next

- **Next:** [Part 3, the lamp and the map](post-3-method.md): the 837 logged errors, the ones that taught something, and what this work cannot claim. Or back to [Part 1](blog.md) for the engine.
- **More:** the reader's [guide](guide.md); [chapter 2](review/02-data-and-archives.md) in full; [chapter 17](review/17-annexes.md) lists every check and indexes the mistakes.
