# Data viewer

A local, read-only web viewer for the binary data of the original game: the `.ark` archives, their entries (named or anonymous), and the files of the install that are not archives.

## Run

```
tools/viewer/run.sh            # or: python3 tools/viewer/serve.py [--port N]
```

Open <http://127.0.0.1:8137/>. The port is fixed (8137) unless `--port` is given. The server binds `127.0.0.1` only, answers only requests whose `Host` is `127.0.0.1` or `localhost`, and serves its own pages with a restrictive Content-Security-Policy. Stop it with Ctrl-C.

The first start reads the table of the 42 archives and the first bytes of all 37,113 entries to sniff their type (about 10 seconds); the result is cached in `out/viewer/index-v3.json`.

## Requirements

- Python 3 standard library for the server.
- `ssark/target/release/ssark-cat` (`cd ssark && cargo build --release`): decodes one entry without reading the whole archive.
- `ss/target/release/examples/audio_wav` (`cd ss && cargo build --release -p ss-audio-formats --example audio_wav`): Layer II, FSB and Tonic to WAV. Without it the audio preview reports the missing build.
- `ss/target/release/examples/bink_yuv` (`cargo build --release -p ss-gfx-formats --example bink_yuv`): Bink frames.
- `numpy` for the model preview (through `tools/formats/r0108.py`); without it only that preview is unavailable.
- A browser with WebGL for the 3D model preview. No library is loaded: the pages are plain JavaScript, no network is used at run time.

The game folder is `/mnt/c/Program Files (x86)/Disney Interactive Studios/Split Second`; override it with `SS_GAME`. Saves are looked up under `/mnt/c/Users/*/Documents/Disney Interactive Studios/Split Second` (override: `SS_SAVES`).

## Read-only guarantees

Nothing is written under the install. Every write goes to `out/viewer/` (gitignored): `index-v3.json`, `refs-v1.json`, `dec/` (entries decoded for the command-line decoders), `yuv/` (decoded Bink frames). Deleting that folder is always safe. Password fields of a save are masked.

## Layout

| File | Role |
|---|---|
| `serve.py` | HTTP server and JSON / binary API |
| `refs.py` | cross-reference graph (IRDS, RDHS, CXF, SXET, r0108, streams, names, text paths), cached in `out/viewer/refs-v1.json` |
| `arkindex.py` | archive tables, name resolution from `analysis/ark-names.tsv` and the archive's own name table, type sniffing, header field maps, hints for anonymous entries |
| `sections.py` | logical sections of an entry (header, tables, data, records), built from the format decoders of `tools/formats` |
| `static/app.js` | routing (the URL hash is the whole state), tree, search, info tab |
| `static/hex.js`, `hexfind.js`, `hexbm.js`, `hexsec.js` | hex view: virtualised dump, margin annotations, selection and copy, inspector; search; bookmarks; sections, records and minimap |
| `static/treemap.js` | size map: squarified treemap and linear offset map on a canvas (`/api/map`, `/api/archives`) |
| `static/previews.js` | text, DDS textures (decoded in JavaScript), WebGL model, audio, Bink, lane map, save tree |
| `static/style.css` | CSS tokens, light and dark themes, responsive layout |

## API

All routes are `GET`. `ark` is an archive id relative to `data/` (`resident.ark`, `environments/levels/docks.ark`), `@install` (non-archive files of the install) or `@saves`; `i` is the entry index in table order.

| Route | Returns |
|---|---|
| `/api/archives`, `/api/kinds` | sources with counts; sniffed types with counts |
| `/api/ls?ark&dir` | directories and files under a path |
| `/api/types?ark` | types present in one source with the count of that source (index built once per source, in memory) |
| `/api/typelist?ark&kind&offset&limit&upto` | one page of the entries of a type inside one source, named entries first by name; `upto=i` extends the page to the one holding entry `i` |
| `/api/search?q&kind&grade&anon&ark&limit&offset` | matches on name or hash |
| `/api/map?ark` | column arrays of one archive table (offset, stored and decoded size, type, name, hash) for the size map |
| `/api/entry?ark&i` | name, hash, type, sizes, method, grade, decoded header fields, hints |
| `/api/raw?ark&i&off&len` (`all=1`) | bytes of the decoded entry |
| `/api/sections?ark&i` | logical sections `{id, title, kind, off, len, n, stride, rtitle, recs, labels, rfields, children}`, `covered` bytes; empty for an entry without decoder |
| `/api/text`, `/api/tex`, `/api/mesh`, `/api/lip`, `/api/sav` | JSON for the previews |
| `/api/audio`, `/api/wav?id` | sound list; WAV bytes |
| `/api/video`, `/api/frames?start&count&max` | Bink header and audio track list; YUV 4:2:0 frames |
| `/api/binkwav?track` | one Bink audio track as WAV (built with `cargo build --release -p ss-audio --example movie_render`, cached in `out/viewer/binkwav/`) |
| `/api/refs?ark&i` | outgoing and incoming links of an entry, resolved to `{ark,i,name,hash,kind,rel,label,n,via}`, and the entries with the same hash |
| `/api/refsum`, `/api/hash?h`, `/api/kindarks?kind` | resolved / total per relation; entries with a table hash; archives holding a type |

## URLs

Every view has its own URL, for example `#ark=resident.ark&i=6&tab=hex&off=0&sel=16-20` (entry 6, hex tab, bytes 16 to 20 selected; `w` bytes per row, `hf` search `mode:text`, `bm` bookmarks `offset.length.name~...`). Search state is in the same hash (`q`, `kind`, `grade`, `anon`, `scope`; `tree=type` groups each archive of the sidebar by type; map: `view=map`, `mode=lin`, `by=dir`, `sz=real`, `grp`, `mf`), so the browser's back and forward buttons walk through the views.

Search and map filter: plain text, `*glob*` or `/regex/` (see `docs/50` section 9).

## Keys

`m` size map, `/` search, `j` / `k` next / previous entry, `1` `2` `3` `4` tabs (Preview, Hex, Info, Refs), `t` theme, `?` help. Hex view: `g` go to (hex, decimal, `+N` / `-N`, field or bookmark name), `f` / `F3` find, `[` `]` previous / next section, `,` `.` previous / next record, `n` `p` record group, `b` bookmark; with the dump focused: arrows, PageUp / PageDown, Home / End (Ctrl: file ends), Shift extends, Ctrl+C copies hex, Ctrl+Shift+C text, Ctrl+A selects all, Enter / Esc clears. Mouse: click, drag, Shift+click, click an offset (row), double-click a field, right-click (copy as hex, compact hex, C array, Rust array, Base64, ASCII).

## Check

`python3 specs/checks/check_viewer.py` starts the server on a free port, calls the API on known entries, and stops it. See `docs/50-data-viewer.md`.
