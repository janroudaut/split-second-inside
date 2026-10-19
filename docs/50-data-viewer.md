# 50 — Data viewer

`tools/viewer/` is a local web viewer for the binary data of the original game. It reads the `.ark` archives and the loose files of the install, and shows each entry as bytes, as decoded header fields and, when the format is known, as a picture, a model, a sound, a video or a map. Everything is read-only and bound to `127.0.0.1`.

> Provenance: written by Claude (an AI assistant) under human direction. Tags: **[obs]** measured by `specs/checks/check_viewer.py`, **[inf]** inferred, **[?]** unknown.

## 1. Use

```
tools/viewer/run.sh        # http://127.0.0.1:8137/
python3 specs/checks/check_viewer.py
```

The first start sniffs the first bytes of every entry (about 10 s for 37,113 entries) and caches the result in `out/viewer/`. Requirements, API routes, URL scheme and keys are in `tools/viewer/README.md`.

![textures](viewer/textures.png)

## 2. What is reused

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

## 3. Interface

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

![hex](viewer/hex.png)

![model](viewer/model.png)

![audio](viewer/audio.png)

![lane](viewer/lip.png)

![video](viewer/video.png)

![narrow screen](viewer/mobile.png)

## 4. Anonymous entries

The index sniffs 37,113 entries **[obs]**. Types are decided from the first bytes (`IRDS`, `RDHS`, `CXF`, `SXET`, `GFX`, `FSB4`, `FEV1`, Havok `57e0e057`, `r0108`, Bink, XML, text); three have no magic and are recognised by layout: `streamtex` (`u32 size` then `DDS `), `lip` (the six record sizes `0x50 0x100 0x34 0x30 8 0x10`) and `tonic` (version 8 and a `.tonic` name). An anonymous entry gets its type, the entries with the same hash in other archives, its neighbours in table order and a hint per type (model streams, tweak dumps, XML root element). 5,501 entries have no name **[obs]**; the clues narrow the guess, they do not give a name.

## 5. Safety **[obs]**

- The socket is bound to `127.0.0.1`; a foreign `Host` header gets 403; paths are never taken from the request (an archive id must exist in the index and an entry is an integer).
- No `open()` for writing outside `out/viewer/`; the check compares the names, sizes and times of every file under `data/` before and after.
- The pages load no script, style or font from a network, and the Content-Security-Policy allows `self` only (plus `blob:` for audio and images generated locally).
- The save tree masks any field whose name contains `pass`.

## 6. Limits

- Decoding an entry that is large and compressed goes through `ssark-cat` and is held in an in-memory cache of 256 MB; loose files over 64 MB are served by ranges only (the hex view and the video work, the whole-file download does not).
- The Bink player decodes the first 120 frames and offers 120 more per click; one 1280 x 720 frame is 1.3 MB of YUV, so the cache under `out/viewer/yuv/` grows with it. Audio tracks of the videos are not decoded.
- Models: variant B of `r0108` (961 files) is refused with an explanation, because the reference parser draws variant A only (docs/17); only positions are drawn, with flat shading from the triangle normals, no materials or textures.
- Textures: DXT2 is decoded as DXT3, DXT4 as DXT5, with no un-premultiplying; cube maps show one face at a time; other FourCCs are reported.
- Size map: the largest archive is `resident.ark` (6,851 entries); blocks under 0.4 px are not drawn and blocks narrower than 46 px carry no label; entries of size 0 (23 in `resident.ark`) are not drawn in the treemap. Overlapping entries (12 in `resident.ark`) share bytes in the linear map and the hover returns one of them. Only archives have a map (install and save files have no offsets). Verified in headless Chromium through the DevTools protocol (hover tooltip, folder drill, leaf click, back button, linear hover and click) and by screenshots.
- The hint list for anonymous entries is heuristic; no name is proposed.
- Verified in headless Chromium (desktop, 390 px, light and dark) and by the check; the audio is verified by the WAV bytes, not played.

## 8. Cross-references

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

## 9. Search and filter syntax

The search field and the size-map filter accept the same three forms: plain text (case-insensitive substring of the name or the hash, the default), a **glob** when the text holds `*` or `?` (whole match, case-insensitive, on the full path or on the hash: `audio/tonic/*.tonic2`, `0725951*`), and a **regular expression** between slashes (`/muscle_1[0-4]\.tonic2$/` is case-insensitive; `/…/c` is case-sensitive). The server compiles with `re`, answers 400 with a message for an invalid pattern (shown under the field, the field turns red) and refuses patterns of more than 120 characters or with a quantified group that contains a quantifier (`(a+)+`), the usual cause of unbounded backtracking; `re` has no timeout, so this heuristic and the short length of names (a few hundred characters) are the bounds, and a search is cut after 20 s. Result highlighting follows the syntax. The map evaluates the same syntax in JavaScript on name, hash and type, with a `try/catch` around `new RegExp`.

![glob search](viewer/search-glob.png)

![invalid pattern](viewer/search-invalid.png)

## 10. Typed fields, hex labels and groups

Every decoded header field carries a type declared by its decoder (`u32`, `u16`, `u8`, `f32`, `magic4`, `offset`, `size`, `flags`, `hash`, `str`); nothing is guessed from the value. The Info table shows one `Value` column: the form of the type first (`'IRDS'`, `0x00080001`, `128.3 KB`), then grey secondary forms (hex with the width of the field, decimal, binary for flags, the 32-bit pattern of an `f32`), each a copy button. An `offset` field would link to the hex view at that offset (no decoded field is a pointer yet). In the hex view a margin to the right of the ASCII column labels the fields that start on each row (button `Field labels`, collapsed below 800 px); hovering a byte or a label lights the other. Zero bytes are dimmed in the grid and in the ASCII column; a zero inside a field keeps its tint. **Groups** exist only where the decoder walks repeated records: the 0x40-byte texture records of an SXET. Their bytes alternate two underline tints with a rule at the start of each record, the title (`texture record 3 of 5 · 0x…`) appears above the dump and `n` / `p` step through the records. Other formats keep the plain dump. Tables share one helper (`V.table`): a sticky header inside the scrolling container, numeric columns right-aligned with their header, tabular figures, columns shrunk to their content except the main one; the Info label grid is aligned on the baseline.

**Hex keyboard and status bar.** The dump is a tab stop (visible focus ring). With it focused: arrows move the byte cursor by 1 or 16, PageUp / PageDown by the visible page, Home / End to the row ends, Ctrl+Home / Ctrl+End to the file ends, Shift extends the selection (inside the loaded 4 KiB page), Enter or Esc clears it. Leaving the page loads the neighbouring one and keeps the cursor and the focus; the view scrolls to follow. Global keys keep their meaning (`/`, `m`, `1` to `4`, `j` / `k`); the arrows only move the byte while the dump is focused, otherwise they still step through entries. The status bar has a fixed height and two zones: a grid of fixed-width cells (offset hex and decimal, size, u8, i8, u16, i16, u32, i32, f32 in short notation, ASCII) with a line for the decoded field that holds the byte, and the copy buttons (hex, text, link) at a fixed place on the right; below 1250 px the secondary cells fold into the tooltip of the row.

**Layout.** The window never scrolls (`html, body` are `100dvh`, `overflow: hidden`): the sidebar and the main area scroll inside. For an open entry the header (crumbs, title, chips, tabs) stays and only the panel scrolls; the hex dump and the text preview take the remaining height, and the other previews, tables and the Refs list scroll once inside the panel with sticky table headers. Measured headless **[obs]** (`documentElement.scrollHeight == innerHeight`, no horizontal overflow) on the home page, an entry in Preview, Hex, Info and Refs, the size map and a search at 1366x768, 1280x720, 1920x1080 and 1024x768.

![typed fields in Info](viewer/info-fields.png)

![hex labels and cross highlight](viewer/hex-labels.png)

![table with a sticky header, dark](viewer/audio-table-dark.png)

## 11. Sidebar follows the map; tree shapes

A click on an archive, a folder or a type in the size map opens that node in the sidebar, marks it (`.here`, accent edge, `aria-current`) and scrolls it below the pinned headers; in the all-archives map the archives under the chosen folder are marked and the first scrolled into view. A click on an entry already revealed the entry. With `Group by type`: when no archive is open (home page, no `ark` in the hash), the roots are the **types** (badge, description, global count), each listing the archives that hold it (`/api/kindarks`) and then its entries, paged; as soon as an archive or entry is opened (tree, map or link) the roots become the archives with a type level, and the selection is revealed. Leaving the archive (home) returns to types. The tree therefore changes shape with the selection; the alternative (fixed shape) was rejected because the map and the links address archives. The state stays in the hash (`tree=type`).

## 7. Check

`specs/checks/check_viewer.py` starts the server on a free port and stops it afterwards. It verifies the loopback-only bind, the per-archive type counts and pages (`/api/types`, `/api/typelist`), the refused `Host` and traversal requests, the absence of network references, the index against `ssark list` and the independent LZSS decoder of `specs/checks/common.py`, hex pages as slices, names and filters, the SXET image offsets, the FSB (105 sounds, WAV length) and Tonic responses, a model (7 parts, 1,085 vertices, 1,092 triangles), a lane file (192 nodes, 198 links, 17 sections), a Bink video (1280 x 720, 530 frames, 1,382,400 bytes per frame), the size-map rows against `/api/entry` (offset, sizes, hash, name, type) and the 404 of unknown archives, the masked save tree, the reference graph (resolved / total of every relation against docs/17, the name-hash rules recomputed from `/api/map`, an IRDS against `irds.py` and `rdhs.py`, the stream name rule, FEV <-> FSB, cited paths), the glob, regex, invalid-pattern and refused-pattern answers, the typed fields and the SXET record groups, and that the install is unchanged.

![sidebar follows the map](viewer/map-sidebar-sync.png)

![hex keyboard and status bar](viewer/hex-keyboard-status.png)

![text preview filling the panel, dark, 1024 px](viewer/text-fill-dark.png)
