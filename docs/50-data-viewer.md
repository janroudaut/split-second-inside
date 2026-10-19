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
- State lives in the URL hash, so links, reloads and the back and forward buttons work; the theme follows the system and can be toggled; below 800 px the tree becomes a drawer.

| Type | Preview |
|---|---|
| `sxet`, `dds`, `streamtex` | every image of the container as a thumbnail; zoom, RGBA / RGB / R / G / B / A views, mip level, cube face, pixel readout, PNG save. A `.textures` file whose pixels are elsewhere links to its `.streamtex` |
| `r0108` | orbitable WebGL view of the parts (drag, wheel, shift-drag, pinch), part list, wireframe, Z-up switch; the stream is found by the `stream_stem` rule when external |
| `fsb`, `tonic`, `mp2` | sound table, waveform with playhead, player, WAV download |
| `bik` | frame-by-frame player (play, step, slider) over decoded YUV frames |
| `lip` | top view of nodes and links coloured by section, pan, zoom, node picking |
| `sav`, `cfg` | collapsible tree of sections and fields |
| `xml`, `txt` | text |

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
- The hint list for anonymous entries is heuristic; no name is proposed.
- Verified in headless Chromium (desktop, 390 px, light and dark) and by the check; the audio is verified by the WAV bytes, not played.

## 7. Check

`specs/checks/check_viewer.py` starts the server on a free port and stops it afterwards. It verifies the loopback-only bind, the refused `Host` and traversal requests, the absence of network references, the index against `ssark list` and the independent LZSS decoder of `specs/checks/common.py`, hex pages as slices, names and filters, the SXET image offsets, the FSB (105 sounds, WAV length) and Tonic responses, a model (7 parts, 1,085 vertices, 1,092 triangles), a lane file (192 nodes, 198 links, 17 sections), a Bink video (1280 x 720, 530 frames, 1,382,400 bytes per frame), the masked save tree, and that the install is unchanged.
