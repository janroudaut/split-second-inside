# 09 — MSVC RTTI: mapping the engine without symbols

**The question.** [08](08-signature-dead-end.md) closed the shortest route: the format readers do not test their signatures as constants. The executable has no symbols and 45,679 functions. **Where do names come from, when the only thing the compiler left behind is what the language needs at run time?** The answer is MSVC's run-time type information, which names every polymorphic class and points to its virtual table.

> Provenance: written by Claude under human direction, on the advice of a second opinion. Tags: **[obs]** measured on the file or observed in a command output (a named check locks it; otherwise it is a session observation), **[inf]** inferred, **[?]** unknown, **[ctx]** general historical knowledge, never measured here (**[ctx?]** when uncertain). Script: `tools/rtti.py`; dump: `analysis/rtti-all.txt`; the architecture drawn from it is [15](15-original-game-architecture.md).

## 1. Why work down from the classes

The decoder found in [07](07-ghidra-confirms-lzss.md) is a virtual method of a generic stream class, so it has thousands of callers and walking up from it goes nowhere. The alternative is to work **down from the classes**. The executable has MSVC RTTI (`.?AV…@@` names), which gives the class names **and** their vtables **[obs]**.

**[ctx]** MSVC emits RTTI by default for classes with virtual functions, and a release build does not strip it. **[inf]** A 2010 shipping binary therefore carries its own class list, whatever the studio chose to remove from symbols.

## 2. The algorithm: three pointer hops, in Python, on the file on disk

`tools/rtti.py` runs on the executable as it sits on disk and takes a few seconds, against minutes per Ghidra call ([06](06-rea-and-ghidra.md), [10](10-analysis-export.md)). On x86 the RTTI structures use absolute pointers, which makes the walk a chain of address lookups:

1. A class name `.?AVfoo@@` at address N gives the TypeDescriptor at N − 8.
2. A dword in `.rdata` holding the address of the TypeDescriptor identifies a CompleteObjectLocator (COL) at `ref − 12`.
3. A dword holding the address of the COL means the vtable starts 4 bytes further.

```mermaid
flowchart LR
  N["Name .?AVfoo@@<br/>at address N"] -->|"N − 8"| TD[TypeDescriptor]
  TD -->|"dword pointing to it, − 12"| COL[CompleteObjectLocator]
  COL -->|"dword pointing to it, + 4"| VT["vtable<br/>(virtual methods)"]
```

Result: 3,149 RTTI names and 4,552 vtables (full dump: `analysis/rtti-all.txt`) **[obs]**. The dump lists one line per vtable, i.e. 2,930 distinct class names; the other 219 names are not listed in the dump (no vtable reached) **[inf]**. [15](15-original-game-architecture.md) and the review count the 2,930 (`check_doc_figures.py`).

## 3. What it reveals

**Archive loading.** The loader classes and their vtables:

| Class | vtable |
|---|---|
| `ArkFactory` | 0xba0338 |
| `ArkLoader` | 0xba03a4 |
| `ArkFileFinder` | 0xba03ec |
| `CachedLoader` | 0xba08bc |
| `CachedLoaderFactory` | 0xba04e0 |

0xba0338 is exactly the value that the `%s.Static.ark` loader writes into the object it creates (seen in the disassembly): the link between the string and the class is confirmed **[obs]**.

**Resource managers.** `cResourceManager<…>` instances exist for `cCameraData`, `cBehaviorData`, `cCameraSplineData` (namespace `Tripod`), `cFrontendLoadedModel` and `cTextureBoxGroup` (namespace `Crayon`, the rendering engine) **[obs]**.

**Other visible subsystems.** `Quazal` (network), `GFx*` (Scaleform), `FMOD::LLAudio2`, `hkp*` (Havok), `GameLogicNew`, `InGame` and `GeometryParticles` **[obs]**.

## 4. First result on the `ArkLoader` side

Virtual method `0x571390` is "open an archive member" (error string `open archive member`). It looks the entry up through `FUN_005710c0`, which returns a structure with the offset at +4 and the size at +8; it then seeks in the stream and initializes the decompression **[obs]**. This is consistent with the entry table of [02](02-ark-format.md).

The second method of `ArkLoader`, `0x5715c0`, is close/release: it decrements the global open counter `DAT_00d751e8`. It is of little use for the format.

## 5. Data-side checks done at the same time (no exe)

- **CXF = shaders.** 1,271 files out of 1,271 `.cxf` files (typed extension; 1,280 `CXF` by magic) contain the D3D9 bytecode tokens `vs_3_0` and `ps_3_0` (corrected: 931 was the count of an earlier extraction of unrecorded scope; `check_cxf_links.py`, [17](17-irds-r0108-formats.md)) **[obs]**. They are to be excluded from the "level editor" path. `RDHS`: no shader token.
- **The ids are not path hashes.** The `0x%08x` ids in the `IRDS`/`RDHS`/`CXF` headers are **neither the hash of the file itself nor that of another entry** of the extracted archives (0 matches over 600 files per type) **[obs]**. They are therefore not references to other resources by path hash. Next hypothesis: type ids or internal name ids **[?]**.

## 6. The trap: names that Ghidra invents

In the pseudo-code, calls such as `GThread::OnExit(...)` appear, and an RTTI string such as `s___AVcWrongWayElement_Hud___00d1f7a4` is used as a variable. These are **artifacts** **[obs]**: Scaleform (`GThread`) is statically linked and Ghidra wrongly matches small utility functions by signature; the access `s___AV…[0x1b]` is a data field next to a string, not a test on a class name.

A name displayed by the decompiler is not proof: only the RTTI (vtables) and error message strings are.

## What this note settled

| Question | Answer | Mark |
|---|---|---|
| Can classes be named without symbols? | yes: 3,149 RTTI names, 4,552 vtables, 2,930 distinct classes with a vtable | **[obs]** |
| Is the `%s.Static.ark` loader tied to a class? | yes: it writes `0xba0338`, the vtable of `ArkFactory` | **[obs]** |
| What does `0x571390` do? | opens an archive member (offset +4, size +8 of the entry) | **[obs]** |
| Are the header ids path hashes? | no: 0 matches over 600 files per type | **[obs]** |
| Can a decompiler name be trusted? | no: only RTTI and error strings | **[obs]** |

**What is not known yet.** What the 219 names without a reachable vtable are (the walk reached no vtable for them); what the header ids are (type ids or internal name ids); how the `cResourceManager<T>` instances read the `IRDS`, `RDHS` and `r0108` data, which is not yet traced in the executable ([15](15-original-game-architecture.md) §2).
