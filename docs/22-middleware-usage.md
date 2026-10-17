# 22 — What is linked, what is used: middleware and dead code (plan)

The user's request: eventually see how much of the third-party code (Havok, FMOD, D3D, XInput...) is **used**
compared with what was **linked** into the executable, in other words find the dead code. This document fixes the
method and its limits **before** any numbers are produced (backlog task T12). Only the measurements below are established; the full
reachability study remains open.

## Two different situations

| Family | Linking mode | What can be counted |
|---|---|---|
| **Dynamic libraries**: `d3d9`, `d3dx9_42`, `dinput8`, `xinput1_3`, `fmodex`, `fmod_event`, `binkw32`, `winmm`, `ws2_32`... | imported by name or by ordinal | functions **imported** and **actually called**, compared with the functions **exported** by the DLL (the DLL sits in the game folder or in Windows) |
| **Static libraries**: Havok 5.5, Scaleform GFx, Quazal, zlib, CRT | objects copied into the exe | functions **linked** compared with functions **reachable** from the game |

## Seed measurements **[obs]**
- **XInput**: the exe imports only **one** function from `XInput1_3.dll`, ordinal 3, which is `XInputSetState` (name checked
  in the `xinput1_3.dll` shipped with Windows). So it **never** calls `XInputGetState`: pads are read through
  **DirectInput 8** (`DirectInput8Create`) and XInput is only used for vibration (`docs/21`).
- **D3DX**: of the functions in `d3dx9_42.dll`, the exe imports only 7 (texture loading, shader compilation, surface copy):
  no matrix or projection function is used, the engine computes its own.

- **Havok, vehicle kit**: 13 `hkpVehicle*` classes are linked and the shared settings file reuses the names of their members
  (`check_vehicle_configs.py`): **probably used**, to be confirmed by reachability (`docs/19`).

## First numbers: how much of the executable is third-party

`.text` holds 7,970,705 bytes. Three statically linked libraries can be delimited by address zones; the remainder mixes the
game's own code with the CRT, STL, zlib and smaller libraries, which are not separated yet **[inf]**. Locked by
`check_middleware_pies.py` (arithmetic) and the chapter checks quoted in each caption.

```mermaid
pie showData title .text by origin (bytes)
    "Game code, CRT, STL, other (not separated)" : 4384918
    "Scaleform GFx zone (lower bound)" : 1374146
    "Havok 5.5 (blocks 1 and 2)" : 1355901
    "Quazal (four zones)" : 855740
```

Sources: Havok `check_havok_usage.py` [obs]; Quazal `check_network.py` [obs]; Scaleform = function sizes of
`0x8e0000..0xa40000` from `analysis/functions.tsv`, a lower bound because that export can truncate sizes, and the zone limits are an inference
(`docs/review/10-interface.md`).

### Havok: referenced versus never referenced

Upper bound **C** of `docs/12-havok.md` (everything referenced from game code, then Havok-internal closure). The strict
bounds A and B are lower (14 % and 46 % of the functions).

```mermaid
pie showData title Havok code, bytes (bound C)
    "Referenced from the game" : 763408
    "Linked, never referenced" : 592493
```

At least 44 % of Havok's bytes are linked and never referenced **[obs, bound]**. The vehicle kit (14 classes, 18 KB) is the
largest unused module: the driving model is the studio's own.

### FMOD: functions imported versus exported

```mermaid
pie showData title FMOD Ex + Event DLL exports
    "Imported by the exe" : 92
    "Not imported" : 1022
```

92 of 1,114 exported functions are imported (66 of 693 and 26 of 421) **[obs]** (`docs/review/09-audio.md`). The same
reading for other DLLs: Direct3D/D3DX imports 7 D3DX functions and no matrix function; XInput imports 1 function of its
interface (`XInputSetState`, vibration only).

Scaleform, Quazal and the game's use of them are bounded by reachability, not by a single share: Scaleform 12 % to 66 % of its zone
reached (`docs/review/10-interface.md`); Quazal's matchmaking classes (18 `Net::RV`) are not reached in the shipped
configuration (`docs/review/11-network.md`).

## Proposed method (each step will produce a check in `specs/checks/`)

```mermaid
flowchart TB
    A["1. Reachability roots<br/>entry point, TLS callbacks,<br/>functions registered with the system"] --> B
    B["2. Reachability graph<br/>direct calls + data references<br/>(vtables, function tables, jump tables)"] --> C
    C["3. Library membership<br/>hk* RTTI, GFx*, Quazal, source paths,<br/>grouping by address ranges"] --> D
    D["4. Classification of each function<br/>reached / address taken only / no reference"] --> E
    E["5. Tables per library<br/>functions, bytes, percentages"]
    F["Imports: used (referenced from reached code)<br/>and DLL exports"] --> E
```

The three classes of step 4, from the safest to the least safe:
1. **reached**: a chain of calls or references leads from the root to the function;
2. **address taken only**: the address is stored somewhere (function table, vtable) but no reached caller
   was found: a dead-code candidate, **not a proof** (an unknown indirect call may use it);
3. **no reference**: no call, no stored address, no jump table: a **strong** dead-code candidate.

## Limits to state up front
- The analysis is **static**: an indirect call whose target is not resolved can make a function classified as
  "dead" actually reachable. So the result gives a **lower bound and an upper bound**, never a single number presented as exact.
- Functions moved by the linker, thunks and non-contiguous bodies need the exact address ranges from Ghidra (the current
  export gives only the entry address and the size): `ExportAnalysis.java` will have to be extended.
- A library's "dead code" is not always avoidable: a class linked because another one needs it is not
  waste. The result is descriptive (what is linked but not used), not a judgment.

## What the result will bring to the port
- **Real scope of Havok** to reimplement (T5): only the reached functions count, not the 288 linked `hk*` classes.
- **FMOD / D3D / input scope**: the calls the game actually makes, hence the exact interface the replacement engine
  must offer.
