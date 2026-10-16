# 22 — What is linked, what is used: middleware and dead code (plan)

The user's request: eventually see how much of the third-party code (Havok, FMOD, D3D, XInput...) is **used**
compared with what was **linked** into the executable, in other words find the dead code. This document fixes the
method and its limits **before** any numbers are produced (backlog task T12). No result is announced here yet, except the
two seed measurements below.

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
