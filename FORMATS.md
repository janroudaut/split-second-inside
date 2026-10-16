# Split/Second — data formats (status)

## .ark
See `ssark/src/lib.rs`. **42 archives** (4.3 GB; 9 in `data/`, 33 in `data/environments/levels/`). Everything decodes (0 failures, 37,113 files extracted into `out/`, 6.6 GB). The 4-byte prefix is authoritative for the decompressed size.
Names: only `frontendpowerplays.ark` embeds its paths; 594 others resolved by dictionary
(`tools/names.py`, `tools/names2.py` → `ssark/names.tsv`), the rest is `_unnamed/<hash>.<ext>`.

## Content types (magic of the first 4 bytes)
| Magic | Ext | Count | Notes |
|---|---|---|---|
| `IRDS` | irds | ~3560 | material instances; **decoded**: 3,899/3,899 files (`docs/17`, `specs/checks/check_irds_format.py`) |
| `01 00 08 00` | r0108 | ~3560 | models (nodes, draws, buffers); **variant A decoded**: 11,385/12,346; variant B (961) not decoded (`docs/17`) |
| `RDHS` / `CXF\0` | rdhs / cxf | ~930 each | CXF up to 3.2 MB, `0x…` ids in the header |
| `SXET` | sxet | 716 | texture container; standard DDS embedded (DXT1/4/5, `tools/sxet_dds.py`, 2592 DDS) |
| `GFX` | gfx | 136 | Scaleform (Flash) UI |
| text / XML | txt/xml | ~2370 | powerplays timelines, params, tweak var dumps |

## Leads
- Reference by path hash (`h*31+c`): texture/mesh names are not strings in the data.
- The exe is SecuROM-protected (`.secu`): code analysis only via a memory dump supplied by the user.

## Exe (static analysis)
`.text` readable on disk (entropy ~6.5). Ark loader: see the pushes of `%s.Static.ark` (0x7c6c1b),
`%s.Stream.ark` (0x7c73fd), `%sPowerplays.ark` (0x7a5213). `w57` = Havok 5.5 packfiles.

## `.params` files (settings)
Text: `!directory: /Path`, groups `/Path/To/Group:`, lines `'name' = value (min, max);`. These are tweak variables
(`Oats::cSerialiseTweakVar`): vehicle handling (`out/resident/_unnamed/90cdaf0b.txt`), rigid body families
(`generic/params/rigidbodies.params`), etc. Hand-editable. Details and examples: `docs/19`.
