# 22 — What is linked, what is used: middleware and dead code

How much of the third-party code in `SplitSecond.exe` (Havok, Scaleform, Quazal, zlib, the C runtime, and the DLLs the game
imports) is **used** compared with what was **linked**. Backlog task T12. Every number below is locked by
[`check_middleware_usage.py`](../specs/checks/check_middleware_usage.py) (about 40 assertions) unless it is tagged otherwise; the older
per-library checks (`check_havok_usage.py`, `check_audio.py`, `check_interface.py`, `check_network.py`) stay valid for their own
questions. The narrative version is [review chapter 14](review/14-middleware.md); the map of the whole review is
[chapter 1](review/01-overview.md).

> Result in one sentence: **nothing was linked wholesale and left unused**, but every statically linked library carries code that no
> chain of references reaches, and the share is large for Havok (30 % of its bytes are not reached even by the most generous
> bound, 13.5 % are not referenced by anything) and small for Scaleform (4 % and 1 %).

## 1. Two different situations

| Family | Linking mode | What can be counted |
|---|---|---|
| **Dynamic libraries**: `d3d9`, `d3dx9_42`, `dinput8`, `xinput1_3`, `fmodex`, `fmod_event`, `binkw32`, `winmm`, `ws2_32`, `kernel32`... (17 DLLs, 330 imports) | imported by name or by ordinal | functions **imported**, **called** and **reached**, compared with the functions **exported** by the DLL when the DLL ships with the game |
| **Static libraries**: Havok 5.5, Scaleform GFx, Quazal, zlib 1.2.3, the C runtime | objects copied into the exe | functions **linked** compared with functions **reached** from the game |

## 2. Method: one closure for every library

The same reachability closure is used for every library, so the percentages can be compared. It runs over the 45,679 functions of
`analysis/functions.tsv` with the references found by a byte scan of `.text` (relative `call`/`jmp`, vtable stores, 32-bit
immediates) and of `.rdata`/`.data` (words that are function addresses).

```mermaid
flowchart TB
    R["1. Roots<br/>OEP chain, WinMain, init vtable,<br/>game-state vtables, audio thread (13 + slots)"] --> L
    L["L: direct calls and tail jumps"] --> M
    M["M: + vtables stored by reached code<br/>+ function addresses used as immediates"] --> H
    H["H: + data tables<br/>(32 words after any .rdata/.data address<br/>used as an immediate)"]
    N["no reference: no call, no jump, no immediate,<br/>no data word (not even a vtable slot)"]
    Z["2. Zones: disjoint address ranges<br/>per library (section 3)"] --> T
    L --> T["3. Table per zone:<br/>functions, bytes, L, M, H, no reference"]
    M --> T
    H --> T
    N --> T
    I["Imports: IAT slot to thunk to caller,<br/>instruction-validated"] --> U["4. Table per DLL:<br/>imported, called, reached L/M/H"]
```

| Bound | Reads as | Weakness |
|---|---|---|
| **L** | a chain of direct calls reaches the function | too low: virtual calls and tables are invisible |
| **M** | L plus vtables and immediates | can include a vtable of a class that is never built |
| **H** | M plus data tables | too high: a table address pulls in 32 following words |
| **no reference** | no instruction and no data word names the function | the strongest dead-code evidence; says nothing about code referenced only by other dead code |

L and M equal bounds A and B of `docs/12-havok.md` for Havok (638 and 2,037 functions), which ties this study to the earlier one.
The closure reaches 17,730 of 45,679 functions (38.8 %) at M for the whole executable. **A bound is not a verdict**: the studio's own
code is reached only 45 % at M, so a library near that figure behaves like the rest of the program.

## 3. Zones

The `.text` section (7,970,705 bytes) is cut into ten disjoint zones. Function sizes cover 7,180,758 bytes; the other 789,947 bytes
belong to no listed function (jump tables, alignment, data in code).

| Zone | Limits | How the limits were fixed | Mark |
|---|---|---|---|
| Havok 5.5 | `0x5f3fb0`–`0x755d54`, `0xb0a8d0`–`0xb18792` | first and last vtable stores, `jmp [iat]` thunks (`check_havok_usage.py`) | [obs] |
| Quazal core (NetZ) | `0x590000`–`0x5f3fb0`, minus zlib | first Quazal-only vtable function `0x591550`, last `0x5f3ed0` | [inf] limits |
| Quazal RV clients | `0xaf0000`–`0xb0a8d0` | first Quazal-only function `0xaf5560`, last `0xb0a800` | [inf] limits |
| zlib 1.2.3 | `0x5dc90e`–`0x5dfbd0`, `0x5e5734`–`0x5e8100` | holes between Quazal functions that contain every function referencing a zlib message; entered only from `ZLibCompression` | [inf] limits |
| Scaleform GFx | `0x8e6ce0`–`0x9f2810` | first named function `Wait` (`0x8e6ce0`), vehicle code ends below, a GFx message at `0x9f23f0` is inside, TrackTivity code starts above | [inf] limits |
| C runtime | `0x755dfd`–`0x771300` | 363 of 574 functions carry a Ghidra name (FID match) (`__onexit`, `_memset`, `_atol`...) | [obs] names |
| Studio network layer | `0x870000`–`0x889000`, `0x9fd000`–`0xa36000` | zones 2 and 3 of `docs/review/11-network.md` (`cATVNetManager`, `Net`, `LiveWrapper`) | [inf] |
| Import thunks | 125 functions of 6 bytes (`jmp [iat]`) | bytes | [obs] |
| SEH funclets | 12,445 functions named `Unwind@...` (`0xb30000`–`0xb66xxx` and scattered) | Ghidra names; entered through exception tables | [obs] |
| Game and the rest | everything else | studio code plus STL instantiations and smaller libraries, not separable | — |

### Bytes of `.text` by origin

```mermaid
pie showData title .text by origin (bytes)
    "Game code and unseparated rest" : 3752370
    "Unlisted bytes (no function entry)" : 789947
    "Havok 5.5" : 1355901
    "Scaleform GFx" : 1047937
    "Quazal core, RV and zlib" : 476415
    "Studio network layer" : 313772
    "SEH funclets" : 139979
    "C runtime" : 93634
    "Import thunks" : 750
```

**Correction of the first version of this pie.** It showed Scaleform at 1,374,146 bytes (the zone `0x8e0000`–`0xa40000`) and Quazal at
855,740 bytes (the four zones of chapter 11). The two overlapped: 218,231 bytes of the Quazal network layer lie inside the old
Scaleform zone and 65,547 bytes of the first and last Quazal zones are Havok. Those 283,778 bytes were counted twice, the old zone also
swallowed 2,057 functions of vehicle and TrackTivity code, and the remainder was understated by 391,762 bytes [obs]. The zones above
are disjoint.

## 4. Linked versus reached

Reached = share of the zone's functions (first line) and bytes (second line) at L / M / H. No reference = functions with no incoming
reference of any kind.

| Zone | Functions | Bytes | Functions L / M / H | Bytes L / M / H | No reference (bytes) |
|---|---|---|---|---|---|
| Havok 5.5 | 4,434 | 1,355,901 | 14 / 46 / 70 % | 10 / 49 / 70 % | 539 (183,138) |
| Scaleform GFx | 4,569 | 1,047,937 | 7 / 70 / 94 % | 5 / 70 / 96 % | 57 (10,619) |
| Quazal core | 3,031 | 353,775 | 19 / 72 / 88 % | 18 / 74 / 88 % | 51 (6,502) |
| Quazal RV | 820 | 101,086 | 8 / 72 / 90 % | 10 / 72 / 89 % | 9 (1,228) |
| zlib | 43 | 21,554 | 0 / 65 / 100 % | 0 / 66 / 100 % | 0 |
| C runtime | 574 | 93,634 | 43 / 69 / 82 % | 47 / 72 / 85 % | 45 (5,659) |
| Studio network layer | 2,397 | 313,772 | 26 / 59 / 93 % | 33 / 65 / 95 % | 28 (5,795) |
| Game and the rest | 17,241 | 3,752,370 | 31 / 45 / 81 % | 37 / 48 / 82 % | 293 (75,989) |
| Import thunks | 125 | 750 | 69 / 86 / 92 % | 69 / 86 / 92 % | 10 (60) |
| SEH funclets | 12,445 | 139,979 | 0 / 0 / 7 % | 0 / 0 / 7 % | 0 |
| **Whole `.text`** | **45,679** | **7,180,758** | **17 / 39 / 62 %** | — | — |

Reading **[inf]**:
- Havok is the library with the most unreferenced code: 13.5 % of its bytes have no reference at all, against 2 % for the game's own
  code, and 30 % of its bytes are unreached at H (408,547 bytes, 1,317 functions). Together with the vehicle kit (section 5.1) this is
  the clearest dead code.
- Scaleform at M (70 %) is above the rest of the program (45 %): a movie runtime is mostly virtual calls, so its vtables are all taken
  once a class is built.
- zlib is entered only through `ZLibCompression` virtual methods: L reaches nothing and M reaches 28 of 43.
- SEH funclets are not code the program calls: the exception tables enter them, so the bounds do not apply and they are kept apart.
- The old Scaleform figures (12 % and 66 % in chapter 10) are reproduced as 12 % and 70 % on the same wide zone. The 4-point gap at M
  is not explained: chapter 10's closure follows one vtable per class name, but restricting this closure the same way gives 42 %, not
  66 % [?] (section 9).

## 5. Library by library

### 5.1 Havok 5.5

Upper bound **C** of `docs/12-havok.md` (everything referenced from game code, then Havok-internal closure; bounds A and B are
the L and M above). Kept here so the figure of the first version stays comparable.

```mermaid
pie showData title Havok code, bytes (bound C of docs/12)
    "Referenced from the game" : 763408
    "Linked, never referenced" : 592493
```

At least 44 % of Havok's bytes are linked and never referenced from the game **[obs, bound]**. The vehicle kit (14 `hkpVehicle*`
classes, 88 functions, 21,131 bytes) is entered from outside by one function only, the type-info stub of `hkpVehicleRaycastWheelCollide`,
and is never constructed: the driving model is the studio's own (`docs/19`, section 4.B). The studio replaces Havok pieces with its
own classes: collision filter, TOI manager, packfile reader, thread memory, two constraint types, a break-off listener
(`docs/12`, section "What the game uses").

### 5.2 Scaleform GFx 2.x

Refined zone: 4,569 functions, 1,047,937 bytes. Scaleform was built **without** zlib and JPEG: five messages say so (`zlib is not linked`,
`libjpeg not included`...), all referenced from the zone. The renderer is the studio's `AppGfx::cRenderer`; the allocator is the studio's
`cDLAllocatorMapped` (chapter 10, chapter 12).

### 5.3 Quazal and zlib

Quazal core and RV clients are 3,851 functions and 454,861 bytes; with zlib, 476,415. zlib 1.2.3 is **inside** Quazal: its 8 entry
functions are called from `ZLibCompression` only, and the start-up message `Network: set ZLib as compression engine` is referenced by
`0x5c30d0`. The game does not call zlib itself, and Scaleform has none. The 18 `Net::RV` matchmaking classes are not reached in the shipped
configuration (`docs/review/11-network.md`); they belong to the studio layer, not to the Quazal zones above.

### 5.4 C runtime and STL

574 functions, 93,634 bytes, linked statically (no `msvcr*` import): memory (`malloc` over `HeapAlloc`), `printf`-family, exception
frames, locale. Its imports are 74 of the 124 `kernel32` functions. The STL cannot be delimited: only 14 RTTI classes live in `std`
(exceptions), and container templates are instantiated inside the code that uses them, so they sit in "game and the rest" **[?]**.

## 6. Imported DLLs

Imported = names in the import table. Called = at least one real instruction references the IAT slot, directly or through its
`jmp [iat]` thunk (callers validated by decoding, section 8). L / M / H = reached by the closures above. Thunk-only = a thunk exists
and nothing calls it.

| DLL | Imported | Called | L | M | H | Thunk only | Exported by the DLL |
|---|---|---|---|---|---|---|---|
| `kernel32` | 124 | 118 | 83 | 106 | 109 | 6 | not shipped with the game |
| `fmodex` | 66 | 65 | 48 | 62 | 65 | 1 | 693 |
| `user32` | 41 | 41 | 29 | 40 | 41 | 0 | — |
| `ws2_32` | 36 | 32 | 9 | 26 | 32 | 4 | — |
| `fmod_event` | 26 | 26 | 25 | 26 | 26 | 0 | 421 |
| `binkw32` | 16 | 16 | 9 | 16 | 16 | 0 | 71 |
| `d3dx9_42` | 7 | 7 | 2 | 7 | 7 | 0 | — |
| `ole32`, `shell32`, `oleaut32` | 3, 2, 2 | 3, 2, 2 | 3, 1, 2 | 3, 1, 2 | 3, 2, 2 | 0 | — |
| `d3d9`, `dinput8`, `xinput1_3`, `winmm`, `shlwapi`, `wininet`, `gdi32` | 1 each | 1 each | 1 | 1 | 1 | 0 | — |
| **Total (17 DLLs)** | **330** | **319** | **218** | **296** | **310** | **11** | |

- **FMOD**: 92 imports of 1,114 exported (8.3 %: 66 of 693, 26 of 421), `EventSystem` through its virtual table. Four of the 92 are
  called only from code the closure misses (`registerDSP` through a thunk nothing calls, `getUserData`, `getBypass`, `reset`);
  chapter 9 traced `registerDSP` to a hidden callback, so the closure is a lower bound here.
- **Bink**: 16 of 71 exports (22.5 %), all called from game code.
- **D3D9 and D3DX**: `d3d9` is a single import, `Direct3DCreate9`; everything after it goes through COM vtables, which an import
  count cannot show. D3DX contributes 7 functions (three texture creators, two shader compilers, one surface loader) and no math, mesh,
  font or sprite function **[obs]**. Its exports are not available (the DLL is not in the game folder).
- **Input**: `dinput8` = `DirectInput8Create`; `xinput1_3` = ordinal 3 (`XInputSetState`, vibration only); so the pad is read through
  DirectInput (`docs/21`).
- **Network**: `ws2_32` is used by Quazal's `BerkeleySocket` (32 functions) and by Havok's `hkBsdSocket` (10, visual debugger); 4 imports have
  a thunk and no caller (`gethostname`, `WSAAsyncSelect`, `listen`, `accept`).
- `fmodex`, `fmod_event`, `binkw32`, `d3dx9_42`, `dinput8`, `xinput1_3` and `d3d9` are touched by studio code only.

```mermaid
pie showData title FMOD Ex + Event DLL exports
    "Imported by the exe" : 92
    "Not imported" : 1022
```

## 7. Limits to state up front
- The analysis is **static**: an indirect call whose target is unresolved can make a reached function look dead. The result is a
  **range** (L, M, H, no reference), never one number.
- Zone limits are inferences, except Havok's. A boundary error of a few functions matters little for the large zones and much more
  for the small ones (the zlib zone has 43 functions).
- Class names tie a vtable to a library, but a helper shared between libraries (allocator, string) belongs to the zone that holds it.
- A library's "dead code" is not always avoidable: a class linked because another one needs it is not waste. The result is
  descriptive.
- Raw byte scans produce false positives: a 4-byte match inside an x87 sequence listed Havok function `0x634340` as holding the address
  of the FMOD `addDSP` thunk. Import callers are therefore validated by decoding the owner function.

## 8. What the result brings to the port
- **Havok**: the reached functions are the scope to reimplement; 30 % of the bytes can be ignored with high confidence and the vehicle kit
  entirely (T5).
- **FMOD, Bink, D3DX, input**: the exact list of functions the game calls is the interface a replacement must offer: 92 FMOD functions,
  16 Bink, 7 D3DX (texture and shader loading only), 1 each for Direct3D, DirectInput, XInput.
- **Scaleform**: only the 70 % that M reaches matters for behaviour; the renderer and allocator are already the studio's.
- **Quazal**: the game uses it as a socket and session layer; zlib is the only compression engine in the network path.

## 9. Not determined yet
- **[?]** The identity of the 4 unreached FMOD imports beyond `registerDSP` (hidden callbacks).
- **[?]** A tighter H bound: the 32-word window is arbitrary; a real table-boundary export from Ghidra would separate tables from
  structures.
- **[?]** STL and any other third-party code inside "game and the rest" (no strings or RTTI delimit it).
- **[?]** The size of the exports of `kernel32`, `user32`, `d3dx9_42` (Windows DLLs are not read here), so "imported of exported" exists
  for FMOD and Bink only.
- **[?]** Why chapter 10 reads 66 % where this closure reads 70 % for the same zone (section 4): the single-vtable restriction is not the
  cause. Whether the older chapters should quote this closure is for the supervisor.

## 10. Checks
`specs/checks/check_middleware_usage.py`: closure sizes and nesting; zone arithmetic (45,679 functions, 7,180,758 listed bytes);
evidence for each zone limit; the table of section 4; the pie; the import table, exports and importers; the double counting of the first pie;
the false positive of the plain scan. Method background: `docs/12-havok.md` (bounds A, B, C), `docs/review/10-interface.md` section 2.3.
