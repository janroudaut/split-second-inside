# 04 — Contents of the resources

After a full extraction (15,466 entries, 2 GB, 0 failures): classification by the first 4 bytes.

| Magic | Ext | Count | What it is (state of knowledge) |
|---|---|---|---|
| `IRDS` | irds | ~3,560 | **material instances** (a shader's parameter values), **decoded** (`docs/17`) |
| `01 00 08 00` | r0108 | ~3,560 | **models** (nodes, draws, vertex buffers), **92% decoded** (variant A, `docs/17`) |
| `RDHS` / `CXF\0` | rdhs / cxf | ~930 each | `rdhs` = **schema of a shader program**, **decoded** (`docs/17`); `cxf` = vs_3_0/ps_3_0 shader bytecode |
| `SXET` | sxet | 716 | texture container; standard DDS embedded |
| `GFX` | gfx | 136 | Scaleform (Flash) for the UI |
| `57 E0 E0 57 10 C0 C0 10` | w57 | 91 | **Havok 5.5 packfiles** (identified thanks to the known magic) |
| text/XML | txt/xml | ~2,370 | "powerplays" timelines, params, tweak-variable dumps |

```mermaid
pie showData title Extracted entries by type (≈ 15,466)
  "IRDS" : 3560
  "r0108" : 3560
  "text / XML" : 2370
  "RDHS" : 930
  "CXF (shaders)" : 930
  "SXET (textures)" : 716
  "GFX (Scaleform)" : 136
  "w57 (Havok)" : 91
```

## Textures
`tools/sxet_dds.py` finds the `DDS ` headers inside the `SXET` files and cuts them out, computing the size from
width/height/mips/format (DXT1 = 8 B/block, DXT3/4/5 = 16). 2,592 DDS extracted.
Visual check: a contact sheet of 10 textures (unfolded car body, floors, UI elements), correct.
Limits: 248 uncompressed DDS (no FourCC) not extracted; DXT4 (premultiplied alpha) is not handled by Pillow, so the
FourCC was patched to DXT5 for preview only.

## False lead
Text files starting with `!directory: /Vehicles/...` suggested file listings. They are in fact dumps of
tweak parameters (`'Min Car Distance Factor' = 0.75 (0.0, 1.0)`), with no file names.
