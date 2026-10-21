# 04 — What is inside the 42 archives: nine kinds of payload, half of them without a magic number

**The question.** Once the `.ark` container opens ([02](02-ark-format.md)), what do the 37,113 entries contain? The table gives a hash, a size and nothing else, so the only handle is the first four bytes of each decompressed payload. This note classifies the whole corpus that way and records what each class turned out to be.

> Provenance: written by Claude under human direction. Tags: **[obs]** measured, **[inf]** inferred, **[?]** unknown, **[ctx]** general historical knowledge, never measured here. Counts come from `specs/checks/check_chapter2.py`; the decoded formats are in [17](17-irds-r0108-formats.md), the Havok files in [16](16-havok-packfiles.md).

## 1. The corpus and its first correction

After a full extraction there are 37,113 entries in the 42 archives, of which 37,062 are non-empty; they make 6.6 GB in `out/`. The classification is by the first 4 bytes.

> Corrected: this chapter first counted 15,466 entries, the 9 archives of `data/*.ark` only (mistake 19). The counts below are the sniffed magics of `specs/checks/check_chapter2.py`; the extracted-file counts of `docs/17` are slightly lower (12,346 `r0108`, 3,899 `IRDS`, 1,274 `RDHS`, 1,271 `CXF`: typed extensions only, the 6 `RDHS` and 9 `CXF` files with another extension are not counted).

The lesson of the corrected count is about scope: a statistic taken on the 9 archives at the top of `data/` described 15,466 entries out of 37,113, under half of the corpus (see [01](01-first-contact.md) and `docs/15`).

## 2. Eight magics and one absence

| Magic | Ext | Count | What it is (state of knowledge) |
|---|---|---|---|
| `IRDS` | irds | 3,918 | **material instances** (a shader's parameter values), **decoded** ([17](17-irds-r0108-formats.md)) |
| `01 00 08 00` | r0108 | 12,361 | **models** (nodes, draws, vertex buffers), **decoded**: variant A (92%) and variant B (7.8%, same body behind a longer prefix) ([17](17-irds-r0108-formats.md) §5) |
| `RDHS` / `CXF\0` | rdhs / cxf | 1,280 each | `rdhs` = **schema of a shader program**, **decoded** ([17](17-irds-r0108-formats.md)); `cxf` = vs_3_0/ps_3_0 shader bytecode |
| `SXET` | sxet | 1,230 | texture container; standard DDS embedded |
| `GFX` | gfx | 136 | Scaleform (Flash) for the UI |
| `57 E0 E0 57 10 C0 C0 10` | w57 | 195 | **Havok 5.5 packfiles** (identified thanks to the known magic, [16](16-havok-packfiles.md)) |
| text/XML | txt/xml | 3,123 | "powerplays" timelines, params, tweak-variable dumps |
| none | bin | 13,539 | model streams and other payloads without a magic |

```mermaid
pie showData title Extracted entries by type (37,062 non-empty)
  "bin (no magic)" : 13539
  "r0108" : 12361
  "IRDS" : 3918
  "text / XML" : 3123
  "RDHS" : 1280
  "CXF (shaders)" : 1280
  "SXET (textures)" : 1230
  "w57 (Havok)" : 195
  "GFX (Scaleform)" : 136
```

Two things stand out in the table. The shader side is paired: 1,280 `rdhs` schemas for 1,280 `cxf` bytecodes, and `IRDS` instances (3,918) fill those schemas with values. The largest class is `bin`, 13,539 entries with no magic: model streams and other payloads without a magic (since identified in [17](17-irds-r0108-formats.md) § 6.2 and 6.6: the `.stream` files of external models and 5,409 streamed DDS textures). **[inf]** The two largest classes (`bin` and `r0108`) together are about 70% of the entries, and they are the same domain, geometry: a model is a description (`r0108`) plus raw streams (`bin`).

**[ctx]** Direct3D 9 shader bytecode, DDS textures and a Flash-based UI middleware (Scaleform) were all standard parts of a Windows game of 2010; only the Havok packfiles needed an outside reference to be recognised.

## 3. Textures: DDS hidden inside `SXET`

`tools/sxet_dds.py` finds the `DDS ` headers inside the `SXET` files and cuts them out, computing the size from width/height/mips/format (DXT1 = 8 B/block, DXT3/4/5 = 16). The 1,230 containers hold 10,654 `DDS ` headers (DXT1 5,977, DXT4 4,015, DXT5 116, uncompressed 546), measured by `check_chapter2.py`.

> Corrected: the tool run behind the first note extracted 2,592 DDS when the table counted 716 containers (the same 9-archive extraction **[inf]**); the figure is superseded by `check_chapter2.py` and by mistake 154.

Visual check: a contact sheet of 10 textures (unfolded car body, floors, UI elements), correct.

Limits:

- The uncompressed DDS (no FourCC; 546 headers, the first run counted 248) are not extracted.
- DXT4 (premultiplied alpha) is not handled by Pillow, so the FourCC was patched to DXT5 for preview only.

## 4. A false lead: the `!directory:` files

Text files starting with `!directory: /Vehicles/...` suggested file listings, which would have given names to hashes ([03](03-names-and-hashes.md)). They are in fact dumps of tweak parameters (`'Min Car Distance Factor' = 0.75 (0.0, 1.0)`), with no file names.

## What this note settled

| Question | Answer |
|---|---|
| How many entries? | 37,113 in 42 archives, 37,062 non-empty, 6.6 GB extracted |
| What are the classes? | `r0108` 12,361, `bin` 13,539, `IRDS` 3,918, text/XML 3,123, `RDHS` and `CXF` 1,280 each, `SXET` 1,230, `w57` 195, `GFX` 136 |
| Which are decoded? | `IRDS`, `RDHS`, `r0108` (variants A and B) fully; Havok packfiles identified |
| Where are the textures? | 10,654 `DDS ` headers inside 1,230 `SXET` containers |
| Do the `!directory:` files list file names? | no: tweak-parameter dumps |

**What is not known yet.** What the 13,539 `bin` payloads are one by one (they have no magic); the 546 uncompressed DDS, which are counted but not extracted; the meaning of the vertex attributes of `r0108` that are recognised but not decoded ([17](17-irds-r0108-formats.md)).
