# 09 — MSVC RTTI: mapping the engine without symbols

## Why
After the signature dead end (08) and on the advice of a second opinion: instead of working back from the decoder
(a virtual method of a generic stream class, hence thousands of callers), **work down from the classes**.
The exe has MSVC RTTI (`.?AV…@@` names), which gives the class names AND their vtables.

## Algorithm (`tools/rtti.py`, Python on the exe on disk — a few seconds, against minutes per Ghidra call)
x86: the RTTI uses absolute pointers.
1. Class name `.?AVfoo@@` at address N → TypeDescriptor at N − 8.
2. A dword in `.rdata` = address of the TypeDescriptor → this is a CompleteObjectLocator (COL) at `ref − 12`.
3. A dword = address of the COL → the vtable starts 4 bytes further.
Result: 3,149 RTTI names, 4,552 vtables (full dump: `analysis/rtti-all.txt`). The dump lists one line per vtable, i.e. 2,930 distinct class names; the other 219 names are not listed in the dump (no vtable reached) **[inf]**. `docs/15` and the review count the 2,930 (`check_doc_figures.py`).

```mermaid
flowchart LR
  N["Name .?AVfoo@@<br/>at address N"] -->|"N − 8"| TD[TypeDescriptor]
  TD -->|"dword pointing to it, − 12"| COL[CompleteObjectLocator]
  COL -->|"dword pointing to it, + 4"| VT["vtable<br/>(virtual methods)"]
```

## What it reveals (engine classes)
- Archive loading: `ArkFactory` (vtable 0xba0338), `ArkLoader` (0xba03a4), `ArkFileFinder` (0xba03ec),
  `CachedLoader` (0xba08bc), `CachedLoaderFactory` (0xba04e0). 0xba0338 is exactly the value that the `%s.Static.ark`
  loader writes into the object it creates (seen in the disassembly): the link is confirmed.
- Resource managers: `cResourceManager<…>` for `cCameraData`, `cBehaviorData`, `cCameraSplineData`
  (namespace `Tripod`), `cFrontendLoadedModel`, `cTextureBoxGroup` (namespace `Crayon`, the rendering engine).
- Other visible subsystems: `Quazal` (network), `GFx*` (Scaleform), `FMOD::LLAudio2`, `hkp*` (Havok),
  `GameLogicNew`, `InGame`, `GeometryParticles`.

## First result on the `ArkLoader` side
Virtual method `0x571390` is "open an archive member" (error string `open archive member`): it looks the entry up
through `FUN_005710c0` (returns a structure with offset at +4 and size at +8), seeks in the stream, then
initializes the decompression. Consistent with the entry table of `02-ark-format.md`.

## Data-side checks (no exe) done at the same time
- **CXF = shaders**: 1,271 files out of 1,271 contain D3D9 bytecode tokens `vs_3_0` and `ps_3_0` (corrected: 931 was the count of an earlier extraction of unrecorded scope; `check_cxf_links.py`, `docs/17`)
  → to be excluded from the "level editor" path. `RDHS`: no shader token.
- The `0x%08x` ids in the `IRDS`/`RDHS`/`CXF` headers are **neither the hash of the file itself nor that of another
  entry** of the extracted archives (0 matches over 600 files per type): they are not references to other
  resources by path hash. Next hypothesis: type ids or internal name ids.

## Trap: names that Ghidra invents
In the pseudo-code, calls such as `GThread::OnExit(...)` appear, and an RTTI string such as
`s___AVcWrongWayElement_Hud___00d1f7a4` is used as a variable. These are **artifacts**: Scaleform (`GThread`)
is statically linked and Ghidra wrongly matches small utility functions by signature; the access
`s___AV…[0x1b]` is a data field next to a string, not a test on a class name. A name displayed by the
decompiler is not proof: only the RTTI (vtables) and error message strings are.

`0x5715c0` (2nd method of `ArkLoader`) = close/release (decrements the global open counter
`DAT_00d751e8`), of little use for the format.
