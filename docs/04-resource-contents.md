# 04 — Contents of the resources

After a full extraction (37,113 entries in the 42 archives, 37,062 non-empty; 6.6 GB in `out/`): classification by the first 4 bytes.

> Corrected: this chapter first counted 15,466 entries, the 9 archives of `data/*.ark` only (mistake 19). The counts below are the sniffed magics of `specs/checks/check_chapter2.py`; the extracted-file counts of `docs/17` are slightly lower (12,346 `r0108`, 3,899 `IRDS`, 1,274 `RDHS`, 1,271 `CXF`).

| Magic | Ext | Count | What it is (state of knowledge) |
|---|---|---|---|
| `IRDS` | irds | 3,918 | **material instances** (a shader's parameter values), **decoded** (`docs/17`) |
| `01 00 08 00` | r0108 | 12,361 | **models** (nodes, draws, vertex buffers), **92% decoded** (variant A, `docs/17`) |
| `RDHS` / `CXF\0` | rdhs / cxf | 1,280 each | `rdhs` = **schema of a shader program**, **decoded** (`docs/17`); `cxf` = vs_3_0/ps_3_0 shader bytecode |
| `SXET` | sxet | 1,230 | texture container; standard DDS embedded |
| `GFX` | gfx | 136 | Scaleform (Flash) for the UI |
| `57 E0 E0 57 10 C0 C0 10` | w57 | 195 | **Havok 5.5 packfiles** (identified thanks to the known magic) |
| text/XML | txt/xml | 3,023 | "powerplays" timelines, params, tweak-variable dumps |
| none | bin | 13,639 | model streams and other payloads without a magic |

```mermaid
pie showData title Extracted entries by type (37,062 non-empty)
  "bin (no magic)" : 13639
  "r0108" : 12361
  "IRDS" : 3918
  "text / XML" : 3023
  "RDHS" : 1280
  "CXF (shaders)" : 1280
  "SXET (textures)" : 1230
  "w57 (Havok)" : 195
  "GFX (Scaleform)" : 136
```

## Textures
`tools/sxet_dds.py` finds the `DDS ` headers inside the `SXET` files and cuts them out, computing the size from
width/height/mips/format (DXT1 = 8 B/block, DXT3/4/5 = 16). The 1,230 containers hold 10,654 `DDS ` headers (DXT1 5,977, DXT4 4,015, DXT5 116, uncompressed 546), measured by `check_chapter2.py`.

> Corrected: the tool run behind the first note extracted 2,592 DDS when the table counted 716 containers (the same 9-archive extraction **[inf]**); the figure is superseded by `check_chapter2.py` and by mistake 154.
Visual check: a contact sheet of 10 textures (unfolded car body, floors, UI elements), correct.
Limits: the uncompressed DDS (no FourCC; 546 headers, the first run counted 248) are not extracted; DXT4 (premultiplied alpha) is not handled by Pillow, so the
FourCC was patched to DXT5 for preview only.

## False lead
Text files starting with `!directory: /Vehicles/...` suggested file listings. They are in fact dumps of
tweak parameters (`'Min Car Distance Factor' = 0.75 (0.0, 1.0)`), with no file names.
