# 50 — Data viewer: looking at 37,113 entries without a single name table to trust

**The question.** After the format work of [02](02-ark-format.md) to [17](17-irds-r0108-formats.md), the knowledge sits in parsers and checks. What do you need to see those 42 archives, 5,501 of whose entries have no name, as a person would: bytes, decoded fields, pictures, models, sound, video, links between entries? And how do you do it without writing to the install, without a network, and without inventing a name? The answer is a local viewer that reuses every decoder already written and adds none of its own guesses.

`tools/viewer/` is a local web viewer for the binary data of the original game. It reads the `.ark` archives and the loose files of the install, and shows each entry as bytes, as decoded header fields and, when the format is known, as a picture, a model, a sound, a video or a map. Everything is read-only and bound to `127.0.0.1`.

> Provenance: written by Claude (an AI assistant) under human direction. Tags: **[obs]** measured by `specs/checks/check_viewer.py`, **[inf]** inferred, **[?]** unknown, **[ctx]** general historical knowledge, never measured here. The formats shown are described in [02](02-ark-format.md), [04](04-resource-contents.md), [16](16-havok-packfiles.md) and [17](17-irds-r0108-formats.md).

## 1. Use

```
tools/viewer/run.sh        # http://127.0.0.1:8137/
python3 specs/checks/check_viewer.py
```

The first start sniffs the first bytes of every entry (about 10 s for 37,113 entries) and caches the result in `out/viewer/`. Requirements, API routes, URL scheme and keys are in `tools/viewer/README.md`.

![textures](viewer/textures.png)

## 2. What is reused: every decoder already written, one new reader

```mermaid
flowchart LR
  B["browser<br/>app.js, previews.js"] -->|"JSON, bytes"| S["serve.py<br/>127.0.0.1:8137"]
  S --> I["arkindex.py<br/>tables, names, sniffing"]
  I --> N["analysis/ark-names.tsv<br/>22,692 + older rules"]
  S -->|"ssark-cat"| A["ssark crate<br/>LZSS, one entry"]
  S -->|"audio_wav"| AU["ss-audio-formats<br/>Layer II, FSB4, Tonic IMA"]
  S -->|"bink_yuv"| BK["ss-gfx-formats<br/>Bink 1"]
  S --> R["tools/formats/r0108.py<br/>meshes"]
  S --> SV["tools/career/save.py<br/>save tree"]
  A --> G[("install, read only")]
  AU --> G
  BK --> G
```

| Need | Taken from | New code |
|---|---|---|
| table, LZSS, hash | `ssark` crate (`parse_table`, `decode`) | `ssark-cat`: reads the table and one stored range, never the whole archive (resident.ark is 833 MB) |
| names | `analysis/ark-names.tsv` (hash, path, group, method, grade, archives) and the archive's own name table | filter by archive column, grade shown in the interface |
| audio | `ss-audio-formats` | `examples/audio_wav.rs`: list and WAV writer for FSB4, Tonic and raw Layer II |
| video | `ss-gfx-formats` `bink_yuv` example | none; YUV is converted to RGB in the browser |
| models | `tools/formats/r0108.py` (`parse`, `stream_start`, `meshes`), `link_streams.stream_stem` | JSON with base64 buffers; WebGL viewer |
| saves | `tools/career/save.py` (scramble, tree, field dictionary) | JSON tree; password fields masked |
| textures | the SXET and DDS layouts of docs/04 and `tools/formats/sxet.py` | DXT1/3/4/5 and uncompressed decoders in JavaScript |

`analysis/analysis.sqlite` is not read: it describes the executable, not the archives.

**[ctx]** DXT1 to DXT5 are the block-compressed texture formats of Direct3D 9 hardware, which is why a browser viewer has to decode them in software; the video player plays Bink 1 (Rad Game Tools' codec) frames decoded by the Rust crate, since no browser plays them natively.

## 3. Interface: a tree, a map and three tabs, with the state in the URL

- **Tree**: one root per archive (42), plus the install files that are not archives and the player's save folder. Directories come from the resolved paths; entries without a name sit under `_unnamed`, labelled by hash. Each row shows the sniffed type; the archive rows show size and entry count.
- **Search**: name or hash substring, type, anonymous only, name grade (A exe string or rule, B derived, C template, L legacy table, T archive name table), one archive or all. The result list replaces the tree and supports the same navigation keys.
- **Entry header**: type, size, compression method (`stored` or `LZSS`), hash, grade or "anonymous", previous and next buttons.
- **Preview**, **Hex**, **Info** tabs. The hex tab pages 4 KiB at a time over a range request, highlights decoded fields in six colours with a legend of the fields on the page, selects bytes by click, drag or shift-click (offset, u8 to u32, i32 and f32 shown, copy as hex, text or link) and jumps to an offset. The Info tab lists every decoded field (a click opens it in the hex tab), the same hash in other archives and, for anonymous entries, clues.
- **Sidebar tree**: open folders stay pinned under the `N sources` header while their children scroll, stacked by depth, so the path to the visible rows is always in view; the selected entry is scrolled into view below the pinned headers. The header itself stacks above the pinned rows (a folder whose children have scrolled away slides under it) and its counter never wraps; a search that is still loading when its filter is cleared is discarded, so the counter always matches the visible tree. The `Group by type` switch (keyboard accessible, URL `tree=type`) keeps the archives as roots; an opened archive lists the types it contains (colour badge, description, count of that archive) and each type lists its entries of that archive page by page (200 per page, `Show more`), through `/api/types` and `/api/typelist`. Folders are not kept under a type: an entry shows its file name and, in small type, its folder path. Selection, keyboard navigation and pinned headers are those of the archive tree; the entry breadcrumb gains a type badge (`archive › type › #index`) that opens the type in the tree, and opening or deep-linking an entry expands archive, type and the page holding it. Search results highlight the matched text and an empty result says so. The filter cards of the home page (`anonymous` and the types) toggle: a click on the active card (tag `active · click to clear`) clears the filter and returns to the unfiltered home page.
- **Type colours**: every type has one fixed hue (`KIND_HUE` in `static/app.js`; `bin` and `empty` are neutral, unknown types get a hash-derived hue), used by the badges of the tree and of the results, the type chip of an entry, the left edge of the home page type cards and the blocks and legend of the size map, in both themes (lightness set by the `--kbg`, `--kfg`, `--kbd` tokens, light text on dark chips and the reverse). The colour of a type no longer depends on the archive. The hash chip of an entry and the values of the Info tab copy on click.
- **Size map** (`Map` button, key `m`, or the first card of the home page): a treemap of the `.ark` files of the install, grouped by folder, area = file size; a click on an archive opens its map. Inside an archive the entries are drawn with area proportional to the stored size (or the decoded size, switch `Stored` / `Decoded`), grouped **by type** or **by folder** (resolved name; entries without a name sit in `anonymous`), coloured by type. A click on a group drills into it (breadcrumb above the map, one URL per level), a click on an entry opens it in the Preview / Hex / Info view, and hovering shows name, type, index, offset and sizes. The filter box dims every block that does not match a name, hash or type (the legend entries set it too) and reports the match count and size. `Linear map` switches to the file laid out from offset 0 in rows (each row covers `size / rows` bytes, 0x-offset at the left): one coloured span per entry, uncovered bytes (the table, padding, unreferenced data) left as the background, hover and click resolve the entry under the pointer by offset; the header line counts the gaps and their total. The layout (squarified) is computed in `static/treemap.js` on a canvas from `/api/map` (column arrays of the table) and `/api/archives`; a 6,851-entry archive redraws in about 50 ms.
- State lives in the URL hash, so links, reloads and the back and forward buttons work; the theme follows the system and can be toggled; below 800 px the tree becomes a drawer.

| Type | Preview |
|---|---|
| `sxet`, `dds`, `streamtex` | every image of the container as a thumbnail; zoom, RGBA / RGB / R / G / B / A views, mip level, cube face, pixel readout, PNG save. A `.textures` file whose pixels are elsewhere links to its `.streamtex` |
| `r0108` | orbitable WebGL view of the parts (drag, wheel, shift-drag, pinch), part list, wireframe, Z-up switch; the stream is found by the `stream_stem` rule when external |
| `fsb`, `tonic`, `mp2` | sound table, waveform with playhead, player, WAV download |
| `bik` | frame-by-frame player (play, step, slider) over decoded YUV frames |
| `lip` | top view of nodes and links coloured by section, pan, zoom, node picking |
| `sav`, `cfg` | collapsible tree of sections and fields |
| `xml`, `txt` | text; cited paths are in the Refs tab |

![size map of resident.ark by type](viewer/map-treemap.png)

![sidebar grouped by type](viewer/tree-by-type.png)

![sticky tree headers](viewer/tree-sticky.png)

![size map by folder](viewer/map-folders.png)

![linear map of resident.ark](viewer/map-linear.png)

![linear map, narrow screen, dark](viewer/map-mobile-dark.png)

![hex](viewer/hex-annotations.png)

![model](viewer/model.png)

![audio](viewer/audio.png)

![lane](viewer/lip.png)

![video](viewer/video.png)

![narrow screen](viewer/mobile.png)

## 4. Anonymous entries: 5,501 without a name, and the viewer proposes none

The index sniffs 37,113 entries **[obs]** and decides each type from its first bytes.

- **By magic:** `IRDS`, `RDHS`, `CXF`, `SXET`, `GFX`, `FSB4`, `FEV1`, Havok `57e0e057`, `r0108`, Bink, XML, text.
- **By layout, for the three types that have no magic:**
  - `streamtex`: a `u32` size, then `DDS `;
  - `lip`: the six record sizes `0x50 0x100 0x34 0x30 8 0x10`;
  - `tonic`: version 8 and a `.tonic` name.

An anonymous entry shows, in this order:

1. its type;
2. the entries with the same hash in other archives;
3. its neighbours in table order;
4. a hint per type (model streams, tweak dumps, the XML root element).

5,501 entries have no name **[obs]**; the clues narrow the guess, they do not give a name.

## 5. Safety **[obs]**

- The socket is bound to `127.0.0.1`; a foreign `Host` header gets 403; paths are never taken from the request (an archive id must exist in the index and an entry is an integer).
- No `open()` for writing outside `out/viewer/`; the check compares the names, sizes and times of every file under `data/` before and after.
- The pages load no script, style or font from a network, and the Content-Security-Policy allows `self` only (plus `blob:` for audio and images generated locally).
- The save tree masks any field whose name contains `pass`.

## 6. Limits

- Decoding an entry that is large and compressed goes through `ssark-cat` and is held in an in-memory cache of 256 MB; loose files over 64 MB are served by ranges only (the hex view and the video work, the whole-file download does not).
- The Bink player decodes the first 120 frames and offers 120 more per click; one 1280 x 720 frame is 1.3 MB of YUV, so the cache under `out/viewer/yuv/` grows with it. The audio tracks are listed and played (WebAudio, WAV decoded by `movie_render`, docs/42 section 10).
- Models: variant A and variant B of `r0108` are drawn; only positions are drawn, with flat shading from the triangle normals, no materials or textures. Variant B (float16 vertices, 965 models in the viewer index; [docs/17](17-irds-r0108-formats.md)) is read through its prefix and drawn **part by part, only when at least 90% of the part's vertices lie inside its node box** **[obs]** (`check_r0108_variant_b_preview.py`): 4,379 of its 6,066 parts pass, all 3,233 of the powerplay archives and 1,146 of `resident.ark`. The 1,687 parts of `resident.ark` that do not pass are not drawn (their positions are probably in bone space **[inf]**) and the viewer says how many were left out; 19 models have no part that passes and show a message instead, so 946 of the 965 models draw (docs/17 section 5.5).
- Textures: DXT2 is decoded as DXT3, DXT4 as DXT5, with no un-premultiplying; cube maps show one face at a time; other FourCCs are reported.
- Size map: the largest archive is `resident.ark` (6,851 entries); blocks under 0.4 px are not drawn and blocks narrower than 46 px carry no label; entries of size 0 (23 in `resident.ark`) are not drawn in the treemap. Overlapping entries (12 in `resident.ark`) share bytes in the linear map and the hover returns one of them. Only archives have a map (install and save files have no offsets). Verified in headless Chromium through the DevTools protocol (hover tooltip, folder drill, leaf click, back button, linear hover and click) and by screenshots.
- The hint list for anonymous entries is heuristic; no name is proposed.
- Verified in headless Chromium (desktop, 390 px, light and dark) and by the check; the audio is verified by the WAV bytes, not played.

## 7. Check: one script asserts the bind, the counts and that the install did not change

`specs/checks/check_viewer.py` starts the server on a free port and stops it afterwards. It verifies the loopback-only bind, the per-archive type counts and pages (`/api/types`, `/api/typelist`), the refused `Host` and traversal requests, the absence of network references, the index against `ssark list` and the independent LZSS decoder of `specs/checks/common.py`, hex pages as slices, names and filters, the SXET image offsets, the FSB (105 sounds, WAV length) and Tonic responses, a model (7 parts, 1,085 vertices, 1,092 triangles), a lane file (192 nodes, 198 links, 17 sections), a Bink video (1280 x 720, 530 frames, 1,382,400 bytes per frame), the size-map rows against `/api/entry` (offset, sizes, hash, name, type) and the 404 of unknown archives, the masked save tree, the reference graph (resolved / total of every relation against docs/17, the name-hash rules recomputed from `/api/map`, an IRDS against `irds.py` and `rdhs.py`, the stream name rule, FEV <-> FSB, cited paths), the glob, regex, invalid-pattern and refused-pattern answers, the typed fields and the SXET record groups, and that the install is unchanged.

![sidebar follows the map](viewer/map-sidebar-sync.png)

![text preview filling the panel, dark, 1024 px](viewer/text-fill-dark.png)

## 8. Cross-references: every link is a rule that a check recomputes

`tools/viewer/refs.py` builds one in-memory graph of links between entries at start (about 45 s the first time, then loaded from `out/viewer/refs-v1.json`, which is keyed on the size and mtime of every archive). It reuses the decoders of `tools/formats/` (`irds`, `rdhs`, `cxf`, `r0108`) and the name table; nothing is guessed. `/api/refs?ark&i` returns the outgoing and incoming links of an entry as `{ark, i, name, hash, kind, rel, label, n, via}` (at most 300 per direction, with the true total), plus the entries sharing its table hash; `/api/refsum` returns the per-relation counts; `/api/hash?h` lists the entries with a hash. Every link is a real `<a href="#ark=…&i=…">`: copyable, middle-click and "open in a new tab" work, and the sidebar rows are anchors too. The **Refs** tab (key `4`, with the link count) lists the links grouped by relation with a coloured type badge; every preview ends with a short "Linked entries" strip; the Info tab links hash-valued fields to the entry with that hash; the home page shows the coverage table.

| Relation | Basis | Resolved / total **[obs]** |
|---|---|---|
| IRDS -> RDHS (shader program) | record name = RDHS block name, same archive (docs/17 6.1) | 43,079 / 43,079 |
| IRDS -> SXET (sampler texture) | texture hash = SXET table hash; same archive, then the level archive, resident, any (docs/17 6.1) | 51,389 / 51,483 |
| r0108 -> IRDS (material) | material key = record key; own archive, level archive (for `.static`), resident (docs/17 6.1) | 317,251 / 317,767 |
| r0108 -> stream `.bin` | `hash x 31^7 + hash(".stream")` in the `.stream` archive of the level or in resident (docs/17 6.2) | 4,220 / 4,220 external models |
| RDHS -> IRDS, IRDS -> r0108 (powerplays), r0108 -> IRDS (resident) | name-hash rules of docs/17 6.3, recomputed independently by the check | 1,272 / 1,274; 2,646 / 2,646; 927 / 927 |
| RDHS -> CXF | same block names in both files, same archive | 12,437 / 12,437 |
| `.textures` -> `.streamtex` and back | same path, resolved by hash | 47 / 469 (the other 422 containers hold their pixels) |
| `.fev` <-> `.fsb` | same path | 55 / 63 |
| text -> entry | quoted strings (and lines of plain lists) that look like paths, `\` turned into `/`, lower-cased, a leading `c:\...\resource\` removed, hashed as a name; without extension, the stem of a named entry | 8,875 / 50,420 |
| name table | an entry named by the archive's name table points to that table | per entry |
| same level by file name | `docks.ark`, its `.static`, `.stream` and `dockspowerplays.ark` (docs/17 6.5, inferred); shown as links in the Refs tab | name only |

The text relation resolves 17.6% of the path-like strings: the others name files the archives do not hold (`.cat` effect files of the developer's disk, parameter names with a dot, tweak keys). The count is of strings, not of distinct targets.

**Not implemented or not resolved:** SXET entries of a level to the streamed `.bin` textures (documented only as a match by order, docs/17 6.6; the same level archive family link is shown instead); the 94 sampler hashes and 516 material keys that match no entry; hex ids such as `Effect_EventID` (event ids, not entry hashes); `.params` and tweak references; FEV wave names to the FSB samples; save items to game data (the `.sav` fields name no archive entry); powerplay timelines to the level `.stream` sectors (docs/46 describes the data, no key is decoded); `bin` entries without a decoded format.

![Refs tab](viewer/refs.png)

![Refs tab, 390 px, dark](viewer/refs-mobile-dark.png)

![home page with the coverage table and types as roots](viewer/type-root-coverage.png)

## 9. Search and filter syntax: text, glob or regular expression

The search field and the size-map filter accept the same three forms: plain text (case-insensitive substring of the name or the hash, the default), a **glob** when the text holds `*` or `?` (whole match, case-insensitive, on the full path or on the hash: `audio/tonic/*.tonic2`, `0725951*`), and a **regular expression** between slashes (`/muscle_1[0-4]\.tonic2$/` is case-insensitive; `/…/c` is case-sensitive). The server compiles with `re`, answers 400 with a message for an invalid pattern (shown under the field, the field turns red) and refuses patterns of more than 120 characters or with a quantified group that contains a quantifier (`(a+)+`), the usual cause of unbounded backtracking; `re` has no timeout, so this heuristic and the short length of names (a few hundred characters) are the bounds, and a search is cut after 20 s. Result highlighting follows the syntax. The map evaluates the same syntax in JavaScript on name, hash and type, with a `try/catch` around `new RegExp`.

![glob search](viewer/search-glob.png)

![invalid pattern](viewer/search-invalid.png)

## 10. Typed fields, hex labels and groups: nothing is guessed from a value

Every decoded header field carries a type declared by its decoder (`u32`, `u16`, `u8`, `f32`, `magic4`, `offset`, `size`, `flags`, `hash`, `str`); nothing is guessed from the value. The Info table shows one `Value` column: the form of the type first (`'IRDS'`, `0x00080001`, `128.3 KB`), then grey secondary forms (hex with the width of the field, decimal, binary for flags, the 32-bit pattern of an `f32`), each a copy button. An `offset` field would link to the hex view at that offset (no decoded field is a pointer yet). In the hex view the decoded fields are annotated in a margin (section 12). **Groups** exist only where the decoder walks repeated records: the 0x40-byte texture records of an SXET. Their bytes alternate two underline tints with a rule at the start of each record, the title (`texture record 3 of 5`) is the first label of the record in the margin and `n` / `p` step through the records. Tables share one helper (`V.table`): a sticky header inside the scrolling container, numeric columns right-aligned with their header, tabular figures, columns shrunk to their content except the main one; the Info label grid is aligned on the baseline.

**Hex view (V7).** The hex dump was rebuilt: see section 12 (fixed-height virtualised rows, annotation margin, selection, copy, search, inspector, bookmarks, sections, minimap).

**Layout.** The window never scrolls (`html, body` are `100dvh`, `overflow: hidden`): the sidebar and the main area scroll inside. For an open entry the header (crumbs, title, chips, tabs) stays and only the panel scrolls; the hex dump and the text preview take the remaining height, and the other previews, tables and the Refs list scroll once inside the panel with sticky table headers. Measured headless **[obs]** (`documentElement.scrollHeight == innerHeight`, no horizontal overflow) on the home page, an entry in Preview, Hex, Info and Refs, the size map and a search at 1366x768, 1280x720, 1920x1080 and 1024x768.

![typed fields in Info](viewer/info-fields.png)

![table with a sticky header, dark](viewer/audio-table-dark.png)

## 11. The sidebar follows the map; the tree changes shape with the selection

A click on an archive, a folder or a type in the size map opens that node in the sidebar, marks it (`.here`, accent edge, `aria-current`) and scrolls it below the pinned headers; in the all-archives map the archives under the chosen folder are marked and the first scrolled into view. A click on an entry already revealed the entry. With `Group by type`: when no archive is open (home page, no `ark` in the hash), the roots are the **types** (badge, description, global count), each listing the archives that hold it (`/api/kindarks`) and then its entries, paged; as soon as an archive or entry is opened (tree, map or link) the roots become the archives with a type level, and the selection is revealed. Leaving the archive (home) returns to types. The tree therefore changes shape with the selection; the alternative (fixed shape) was rejected because the map and the links address archives. The state stays in the hash (`tree=type`).

## 12. Hex view: fixed-height rows, a margin of decoded fields, a virtualised dump

**Fixed-height rows.** The dump is not a table any more. Rows are absolutely positioned `div`s of exactly 20 px (`line-height` 20 px, `height` 20 px); nothing a row contains can change its height. Annotations live in a separate margin layer to the right of the ASCII column and are positioned in absolute coordinates, so they can never push a row. Measured headless **[obs]** with `getBoundingClientRect` on every rendered row: one distinct height, 20.0 px, for an SXET, a `.lip`, an IRDS, an r0108 model and a 31.8 MB SXET, at 1366x768, 1024x768 and 390x844, light and dark, after scrolling (the window never scrolls and never overflows horizontally in any of these). The bug that prompted the rewrite (rows with several labels taller than the others) came from the labels being stacked inside the table row.

**Annotation margin.** An annotation is a decoded field (`label · type = value`), a group title or a section title; nothing else is ever drawn. It sits on the row where its field starts; when the margin line of that row is full, it moves to one of the next five rows that have room (several annotations share a line and shrink with an ellipsis before they leave it), and never beyond. Each field has a thin connector line from the dump to its label at the start row (an elbow when the label has moved down) and a vertical bar along the dump for a field that spans several rows, all in the tint of the field's bytes. Every annotation carries a tooltip with its full text, offset and size. Hovering a byte or a label lights the other (outline), hovering a byte also lights its twin in the ASCII column and shows a tooltip (offset, decimal, value, field, group, section and record). The margin hides itself when less than 150 px remain (390 px screens, 32 bytes per row); `Labels` switches it off. The former legend of coloured buttons under the dump is removed: it repeated the margin.

**Virtualised dump.** Only the visible rows exist in the DOM (about 20 to 60). The bytes come from `/api/raw` in 64 KiB chunks fetched on demand (at most 96 kept); the scroller's height is `rows x 20 px`, capped at 8,000,000 px with a proportional scroll mapping above that (a file over 6.4 MB at 16 bytes per row), so the scrollbar and the minimap always cover the whole file. A 31.8 MB SXET opens, jumps to its end and to its middle in half a second. The URL keeps `off` (first visible offset, row-aligned) and `sel`; the old 4 KiB pages and the `[` `]` page keys are gone (`[` `]` now step through sections).

**Selection.** Click selects a byte; drag selects a range and the view scrolls when the pointer is within 14 px of an edge or beyond it; Shift+click extends; a click on the offset selects the row; a double click selects the decoded field; right click selects the byte under the pointer (if outside the selection) and opens a menu. The keyboard keeps the V6 behaviour (arrows, PageUp / PageDown, Home / End, Ctrl+Home / Ctrl+End, Shift extends, Enter / Esc clears) and now extends across the whole file, plus Ctrl+A. The cursor has a ring (accent, thinner when the dump has no focus); the range is tinted; the hovered byte and its ASCII twin are tinted.

**Copy.** Ctrl+C copies the selection as spaced hex, Ctrl+Shift+C as text; the right-click menu and the `Copy as` button of the inspector offer spaced hex, compact hex, C array, Rust array, Base64, ASCII, the offset and a link to the selection. Selections over 4 MiB are refused with a message.

**Go to.** The field accepts `0x1f0`, a decimal `496`, a bare hex number containing a-f, a relative `+16` / `-8` from the cursor (or the top of the view), a decoded field label (`tex[1] width`, exact then substring, with a list of suggestions) or a bookmark name; an invalid value turns the field red and says why.

**Search.** `f` or the field in the toolbar; six types: hex (spaces optional, `??` for any byte, `4?` / `?4` for a nibble), ASCII, UTF-16LE, u16, u32, f32 (little- or big-endian following the `LE` / `BE` switch). The search scans the whole decoded entry in 1 MiB segments through `/api/raw` (no new route), shows `n / total` and a percentage while it runs, highlights every occurrence in the dump (the current one in orange), marks them on the minimap, and `Enter` / `Shift+Enter` / `F3` step with wrap-around; the query is in the hash (`hf=hex:44 ?? 53 20`). A 31.8 MB entry is scanned in about 1.2 s for a 4-byte pattern **[obs]**; matches are capped at 200,000.

**Inspector.** A bar of fixed height (96 px) under the dump: the field or section of the cursor, then up to 16 cells in a grid that loses its last cells when narrow (offset, size, u8, u16, u32, u64, f32, f64, ASCII, UTF-16, RGBA with a swatch, time, i8, i16, i32, i64); a click on a cell copies its full value. Time is shown only when plausible: a u32 between 2000 and 2040 as Unix seconds, or a u64 as FILETIME in the same range. `LE` / `BE` switches the byte order of all numeric cells and of the numeric searches. Buttons: `Copy` and `Copy as`.

**View options.** Bytes per row: Auto (the widest of 32, 16, 8 that leaves 190 px for the margin), 8, 16 or 32; grouping of the hex cells by 4 or 8; `Runs` tints runs of four or more 0xFF bytes (red) and of printable ASCII (green) where no decoded field applies, zero bytes stay dimmed. The choices persist in `localStorage`; the width is also in the hash (`w`). No slider anywhere: selects, segmented buttons and switches.

**Bookmarks.** The star button opens a list; `b` adds one at the cursor (default name: the field or section under it, else `@0x…`), names are edited in place, `x` deletes. They are kept per entry in `localStorage` and in the hash (`bm=offset.length.name~...`), so a link carries them; a star marks the offset column and the minimap shows them.

**Sections (server).** `tools/viewer/sections.py` builds, per entry, a list of non-overlapping logical sections from the format decoders (`irds`, `rdhs`, `cxf`, `r0108`, `sxet` and the `.lip` layout of docs/34 section 5); `/api/sections?ark&i` returns it with a cache. A section has an id, a title, a kind (`hdr`, `table`, `data`, `extra`, which decide the tint), an offset and a length; a table of records also has `n` and either a `stride` (nodes 0x50, links 0x100, sections 0x34, extras 0x30 / 8 / 0x10, SXET 0x40, r0108 nodes 0x50, draws 16, buffers 28, bounds 0x40, records 36, entries 32) or the exact byte range of each record and its label (IRDS material name, RDHS and CXF block name), and for `.lip` nodes, links and sections, r0108 nodes, the layout of one record (`rfields`: offset, length, label, type) taken from the decoded layouts. An r0108 stream has children (one per buffer descriptor). A format without decoder, or a file the decoder rejects, has no section: one raw dump and no section navigation. Measured over `resident.ark` and `docks.ark`, files up to 8 MB **[obs]**:

| Type | Files | With sections | Sections | Bytes in a section |
|---|---|---|---|---|
| `.lip` (docks) | 3 | 3 | 21 | 100.0% |
| SXET | 791 | 791 | 5,501 | 95.9% (the rest: DDS bytes not reached by the level walker) |
| FSB | 55 | 55 | 165 | 100.0% |
| IRDS | 999 | 999 | 2,977 | 100.0% |
| RDHS | 1,001 | 1,001 | 3,003 | 100.0% |
| CXF | 1,001 | 1,001 | 3,003 | 100.0% |
| r0108 | 984 | 781 | 13,835 | 99.5% (variant B and unparsable files have none) |

The check asserts for a sample of every type that sections stay in the file, never overlap, children stay in their parent, `n x stride` equals the length, and that the counts equal those of the decoders (nodes, links and sections of the `.lip`; texture records and images of an SXET; materials, shader blocks, samples, r0108 nodes).

**Sections (view).** A bar above the dump shows the current section (title, range, `n x stride`) and, inside a table of records, `node [123] of 3954` with previous / next buttons and a number field. The current section follows the cursor (or the top of the view when the cursor is out of sight); its rows carry an accent bar on the offset column and each section start has a rule across the row with its title in the margin. `[` / `]` step through sections (a child section included), `,` / `.` through records; the `Sections` menu lists them with their offsets. Inside the current record the bytes carry a faint tint, its first byte a left rule, and the margin shows the known fields of that record (for a `.lip` node: quaternion, position, in- and out-links, width, link counts, own index) with their values read from the bytes. Records whose fields are already annotated as header fields (SXET) are not annotated twice.

**Minimap.** A 46 px bar right of the dump stands for the whole entry from top to bottom: grey bars for the density of non-zero bytes (1,024 buckets, computed in the browser by reading the entry once in the background; entries over 48 MiB get none), a strip at the right with the sections in the tint of their kind (children inside), a rule at each section start, orange ticks for the search matches, accent lines for bookmarks and the selection, and the visible window as a framed rectangle. Click or drag moves the view; the hover tooltip gives the offset, the section and the record. It redraws on theme change.

![hex view with margin annotations](viewer/hex-annotations.png)

![sections, record fields and minimap of a .lip](viewer/hex-sections.png)

![search, dark, 1024 px](viewer/hex-search-dark.png)

**Not done.** Side-by-side comparison of two entries (needs a second scroll-synchronised dump and an alignment rule; not attempted); a collapsible horizontal minimap; sections for Tonic, GFX, w57 and Bink (no decoder walks them); fields of the records of formats other than the `.lip` and the r0108 nodes; a server-side search route for entries over 48 MiB (the client scan reads them whole).

## 13. The static copy: the same viewer without a server, in two sizes **[obs]**

`tools/preview/export_viewer.py` runs the server-side code once over every entry and writes JSON and binary files that any static server with `Range` support can serve; `static-mode.js` answers the viewer's `/api/…` calls from them. Two copies exist, both private (nothing is public, the game data stays private). The reduced one is on a private preview reachable over a VPN only; the full one is built locally and its upload is pending:

| | `--full` (`viewer-full/`) | reduced (`viewer/`) |
|---|---|---|
| Size | about 16 GB, 101,259 files | 1.3 GB |
| Raw bytes | the whole decoded entry (9.66 GB over 37,286 entries: the 37,113 of the archives and the 173 install files); textures are read from the same file by range | text and small types whole, otherwise 4 to 64 KB |
| Models | float32, every triangle | clustered to 3,000 triangles, 16-bit positions |
| Sounds | every sound of a bank, full length | 3 s, mono, 24 per bank |
| Video | complete `.bik`, frames 320 px wide, first 240 | 12 frames |

The size of the full copy was measured before it was built, on a sample of 10 entries per type (`--spike`): 17.0 GB, of which 2.8 GB were duplicate texture bytes, which the final copy avoids. The one reduction left, the video frames, carries a `degraded` chip that says which size and how many frames of the original are shown; the `Decode more` button of a video stays inert in the static copy.

## What this note settled

| Question | Answer | Mark |
|---|---|---|
| Does the viewer write to the install or reach the network? | no: bound to `127.0.0.1`, foreign `Host` gets 403, writes only under `out/viewer/`, CSP `self` only, the check compares every file under `data/` before and after | **[obs]** |
| How many entries are indexed, how many unnamed? | 37,113 and 5,501 | **[obs]** |
| How are the three magic-less types recognised? | by layout: `streamtex`, `lip` (record sizes `0x50 0x100 0x34 0x30 8 0x10`), `tonic` (version 8 and a `.tonic` name) | **[obs]** |
| How much of each format is walked into sections? | `.lip`, FSB, IRDS, RDHS, CXF 100.0%, SXET 95.9%, r0108 99.5% (984 files, 781 with sections) | **[obs]** |
| How many cross-references resolve? | between 17.6% (text paths, 8,875 / 50,420) and 100% (IRDS -> RDHS 43,079 / 43,079) | **[obs]** |
| Does it propose names for anonymous entries? | no: type, same-hash entries, neighbours and a hint only | **[inf]** |

**What is not known yet.** What the 5,501 unnamed entries are called; the coordinate space of the 1,687 `resident.ark` variant B parts that fall outside their node box (not drawn); side-by-side comparison of two entries; sections for Tonic, GFX, w57 and Bink; the references listed above as not implemented or not resolved (SXET to streamed `.bin` textures, FEV wave names to FSB samples, save items to game data, powerplay timelines to level `.stream` sectors).
